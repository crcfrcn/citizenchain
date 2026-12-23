//! QR 分帧、恢复和完整性检查。 / QR framing, recovery, and integrity checks.

use crc::{Crc, CRC_32_ISO_HDLC};

pub const FRAGMENT_BYTES: usize = 400;
pub const INTERVAL_MS: u64 = 800;
pub const FOREGROUND: &str = "#007A74";
pub const BACKGROUND: &str = "#FFFFFF";
pub const QUIET_ZONE: usize = 4;
pub const MAX_VERSION: usize = 20;
pub const IDLE_MS: u64 = 300_000;
pub const MAX_FRAME_BYTES: usize = 2048;
// 宿主设置各自的业务大小上限。 / Hosts enforce their own payload size limits.
pub const MAX_MESSAGE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_PARTS: usize = (MAX_MESSAGE_BYTES + 9).div_ceil(FRAGMENT_BYTES);
pub fn profile() -> String {
    format!(r##"{{"fragment_bytes":{FRAGMENT_BYTES},"interval_ms":{INTERVAL_MS},"foreground":"{FOREGROUND}","background":"{BACKGROUND}","quiet_zone":{QUIET_ZONE},"max_version":{MAX_VERSION},"frame_bytes":{MAX_FRAME_BYTES},"message_bytes":{MAX_MESSAGE_BYTES},"idle_ms":{IDLE_MS}}}"##)
}

const UR_TYPE: &str = "citizen";
const CRC: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);

// 平台提供单调时钟。 / The platform supplies a monotonic clock.
#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
// SAFETY: 宿主提供不读写 Rust 内存、无参数且返回 f64 的单调时钟。
#[expect(unsafe_code, reason = "WASM 导入的时钟由浏览器宿主提供")]
unsafe extern "C" { safe fn qr_now_ms() -> f64; }
fn now_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    { qr_now_ms().max(0.0) as u64 }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
    }
}

fn cbor_message(text: &str) -> Result<Vec<u8>, String> {
    if text.is_empty() || text.len() > MAX_MESSAGE_BYTES {
        return Err("二维码消息长度超限".into());
    }
    let mut writer = minicbor::Encoder::new(Vec::new());
    writer.bytes(text.as_bytes()).map_err(|_| "二维码消息封装失败")?;
    Ok(writer.into_writer())
}

fn message_text(bytes: &[u8]) -> Result<String, String> {
    let mut reader = minicbor::Decoder::new(bytes);
    let text = reader.bytes().map_err(|_| "二维码消息不是字节串")?;
    if text.is_empty() || text.len() > MAX_MESSAGE_BYTES || reader.position() != bytes.len() {
        return Err("二维码消息封装无效".into());
    }
    String::from_utf8(text.to_vec()).map_err(|_| "二维码消息不是UTF-8".into())
}

/// 短消息用单帧，长消息持续生成冗余帧。 / Short messages use one frame. Long messages generate redundancy.
pub struct Encoder {
    single: Option<String>,
    fountain: Option<ur::Encoder>,
    sequence: usize,
}

impl Encoder {
    pub fn new(text: &str) -> Result<Self, String> {
        let message = cbor_message(text)?;
        let frame = ur::encode(&message, UR_TYPE).to_ascii_uppercase();
        // 单帧上限为 970 个字母数字字符。 / The static frame limit is 970 alphanumeric characters.
        if frame.len() <= 970 {
            return Ok(Self { single: Some(frame), fountain: None, sequence: 0 });
        }
        let fountain = ur::Encoder::new(&message, FRAGMENT_BYTES, UR_TYPE)
            .map_err(|error| format!("二维码分片失败：{error}"))?;
        Ok(Self { single: None, fountain: Some(fountain), sequence: 0 })
    }

    pub fn animated(&self) -> bool { self.fountain.is_some() }

    pub fn next_frame(&mut self) -> Result<String, String> {
        if let Some(frame) = &self.single { return Ok(frame.clone()); }
        // 序号须在上游 u16 范围内。 / Sequence numbers must fit the upstream u16 limit.
        if self.sequence >= u16::MAX as usize { return Err("二维码播放会话已结束，请重新打开".into()); }
        self.sequence += 1;
        let frame = self.fountain.as_mut().ok_or("二维码编码器已关闭")?
            .next_part().map_err(|error| format!("二维码编码失败：{error}"))?
            .to_ascii_uppercase();
        if frame.len() > MAX_FRAME_BYTES { return Err("二维码帧长度超限".into()); }
        Ok(frame)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Metadata { count: usize, length: usize, checksum: u32, fragment: usize }

/// 通过恢复、CRC 和封装检查才交付完整消息。 / Deliver a message after recovery, CRC, and envelope checks.
#[derive(Debug, PartialEq)]
pub struct Received { pub progress: u8, pub text: Option<String> }

#[derive(Default)]
pub struct Decoder {
    fountain: ur::Decoder,
    metadata: Option<Metadata>,
    received: usize,
    completed: Option<String>,
    updated: Option<u64>,
    seen: std::collections::BTreeMap<u32, u32>,
}

impl Decoder {
    pub fn receive(&mut self, raw: &str) -> Result<Received, String> {
        self.receive_at(raw, now_ms())
    }

    pub fn receive_at(&mut self, raw: &str, now: u64) -> Result<Received, String> {
        if self.updated.is_some_and(|updated| now.saturating_sub(updated) >= IDLE_MS) { *self = Self::default(); }
        if let Some(text) = &self.completed { return Ok(Received { progress: 100, text: Some(text.clone()) }); }
        if raw.is_empty() || raw.len() > MAX_FRAME_BYTES || !raw.is_ascii() {
            return Err("二维码帧长度或字符无效".into());
        }
        let frame = raw.to_ascii_lowercase();
        let body = frame.strip_prefix("ur:citizen/").ok_or("二维码传输类型不符")?;
        let (kind, bytes) = ur::decode(&frame).map_err(|error| format!("二维码帧校验失败：{error}"))?;
        if matches!(kind, ur::ur::Kind::SinglePart) {
            if self.metadata.is_some() { return Err("二维码不属于当前消息".into()); }
            let text = message_text(&bytes)?;
            self.updated = Some(now);
            self.completed = Some(text.clone());
            return Ok(Received { progress: 100, text: Some(text) });
        }
        let (indices, _) = body.split_once('/').ok_or("二维码帧缺少编号")?;
        let (sequence, count) = indices.split_once('-').ok_or("二维码帧编号无效")?;
        let sequence: u32 = sequence.parse().map_err(|_| "二维码帧编号无效")?;
        let count: usize = count.parse().map_err(|_| "二维码帧数量无效")?;
        let mut reader = minicbor::Decoder::new(&bytes);
        if reader.array().map_err(|_| "二维码帧结构无效")? != Some(5) { return Err("二维码帧结构无效".into()); }
        let part_sequence = reader.u32().map_err(|_| "二维码帧编号无效")?;
        let part_count = reader.u32().map_err(|_| "二维码帧数量无效")? as usize;
        let length = reader.u32().map_err(|_| "二维码消息长度无效")? as usize;
        let checksum = reader.u32().map_err(|_| "二维码校验值无效")?;
        let fragment = reader.bytes().map_err(|_| "二维码分片无效")?.len();
        if sequence == 0 || sequence != part_sequence || count != part_count || count == 0 || count > MAX_PARTS
            || length == 0 || length > MAX_MESSAGE_BYTES + 9 || fragment == 0 || fragment > FRAGMENT_BYTES
            || length.div_ceil(fragment) != count || reader.position() != bytes.len() {
            return Err("二维码分片边界无效".into());
        }
        let metadata = Metadata { count, length, checksum, fragment };
        if self.metadata.is_some_and(|previous| previous != metadata) { return Err("二维码不属于当前消息".into()); }
        let digest = CRC.checksum(&bytes);
        if let Some(previous) = self.seen.get(&sequence) {
            if *previous != digest { return Err("二维码同一帧内容冲突".into()); }
            self.updated = Some(now);
            return Ok(Received { progress: self.fountain.progress().min(99), text: None });
        }
        // 限制处理窗口内的有效帧数。 / Limit accepted frames per processing window.
        if self.received >= MAX_PARTS * 4 { return Err("二维码接收会话超限，请重新扫描".into()); }
        self.fountain.receive(&frame).map_err(|error| format!("二维码恢复失败：{error}"))?;
        self.seen.insert(sequence, digest);
        self.updated = Some(now);
        self.metadata = Some(metadata);
        self.received += 1;
        if self.fountain.complete() {
            let message = match self.fountain.message() {
                Ok(Some(message)) => message,
                result => { let error=format!("二维码恢复失败：{result:?}"); *self=Self::default(); return Err(error); }
            };
            if message.len() != length || CRC.checksum(&message) != checksum { *self=Self::default(); return Err("二维码完整性校验失败".into()); }
            let text = match message_text(&message) { Ok(text)=>text,Err(error)=>{*self=Self::default();return Err(error)} };
            self.completed = Some(text.clone());
            return Ok(Received { progress: 100, text: Some(text) });
        }
        Ok(Received { progress: self.fountain.progress().min(99), text: None })
    }
}

/// 宿主和浏览器共用有界会话。 / Bounded sessions shared by hosts and browsers.
pub mod wasm {
    #![deny(unsafe_op_in_unsafe_fn)]
    use std::collections::BTreeMap;
    use std::sync::{Mutex, OnceLock};
    use super::{profile, Decoder, Encoder, MAX_FRAME_BYTES, MAX_MESSAGE_BYTES};

    enum Session { Encode(Encoder), Decode(Decoder) }
    struct Entry { session: Session, pending: Option<Vec<u8>> }
    #[derive(Default)]
    struct Store { next: u32, entries: BTreeMap<u32, Entry> }
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    fn store() -> &'static Mutex<Store> { STORE.get_or_init(|| Mutex::new(Store::default())) }

    pub fn create(mode: u32, input: &[u8]) -> Result<u32, String> {
        let session = match mode {
            1 => Session::Encode(Encoder::new(std::str::from_utf8(input).map_err(|_| "二维码消息不是UTF-8")?)?),
            2 if input.is_empty() => Session::Decode(Decoder::default()),
            _ => return Err("二维码会话类型无效".into()),
        };
        let mut owner = store().lock().map_err(|_| "二维码会话不可用")?;
        if owner.entries.len() >= 128 { return Err("二维码会话数量超限".into()); }
        owner.next = owner.next.checked_add(1).ok_or("二维码会话编号耗尽")?;
        let handle = owner.next;
        owner.entries.insert(handle, Entry { session, pending: None });
        Ok(handle)
    }

    pub fn release(handle: u32) { if let Ok(mut owner) = store().lock() { owner.entries.remove(&handle); } }

    /// 首字节区分接收、帧、消息、配置或错误，次字节携带进度或动画标志。 / The first byte tags the result. The second carries progress or the animation flag.
    pub fn step(handle: u32, input: &[u8], capacity: usize) -> Result<Vec<u8>, usize> {
        if handle == 0 {
            let mut value = vec![3, 0]; value.extend_from_slice(profile().as_bytes());
            return if capacity < value.len() { Err(value.len()) } else { Ok(value) };
        }
        let Ok(mut owner) = store().lock() else { return Ok(vec![255, 0]); };
        let Some(entry) = owner.entries.get_mut(&handle) else { return Ok(vec![255, 0]); };
        if entry.pending.is_none() {
            let result: Result<Vec<u8>, String> = (|| match &mut entry.session {
                Session::Encode(encoder) => {
                    if !input.is_empty() { return Err("编码会话不接受扫描输入".into()); }
                    let mut value = vec![1, u8::from(encoder.animated())];
                    value.extend_from_slice(encoder.next_frame()?.as_bytes()); Ok(value)
                }
                Session::Decode(decoder) => {
                    let raw = std::str::from_utf8(input).map_err(|_| "二维码帧不是UTF-8")?;
                    let received = decoder.receive(raw)?;
                    let mut value = vec![if received.text.is_some() { 2 } else { 0 }, received.progress];
                    if let Some(text) = received.text { value.extend_from_slice(text.as_bytes()); }
                    Ok(value)
                }
            })();
            entry.pending = Some(result.unwrap_or_else(|error| { let mut value = vec![255, 0]; value.extend_from_slice(error.as_bytes()); value }));
        }
        let value = entry.pending.as_ref().expect("刚准备的输出必须存在");
        if capacity < value.len() { return Err(value.len()); }
        Ok(entry.pending.take().expect("已核对的输出必须存在"))
    }

    /// C 和 Wasm 调用方须提供有效指针及长度。 / C and Wasm callers must supply valid pointers and lengths.
    ///
    /// # Safety
    /// 非零长度的输入须为本次调用期间有效的连续可读区域。
    #[expect(unsafe_code, reason = "仅在外部调用边界借用调用方的输入缓冲区")]
    pub unsafe fn open(mode: u32, input: *const u8, length: usize) -> u32 {
        if length > MAX_MESSAGE_BYTES || input.is_null() && length != 0 { return 0; }
        let bytes = if length == 0 { &[] } else { unsafe { std::slice::from_raw_parts(input, length) } };
        create(mode, bytes).unwrap_or(0)
    }

    /// 缓冲不足返回负的所需长度，重试复用缓存结果。 / Return negative required capacity and reuse the cached result on retry.
    ///
    /// # Safety
    /// 输入必须可读，输出须可写且容量真实，两者不可重叠。
    #[expect(unsafe_code, reason = "按调用方提供的缓冲区容量复制已核对长度的结果")]
    pub unsafe fn copy(handle: u32, input: *const u8, length: usize, output: *mut u8, capacity: usize) -> isize {
        if length > MAX_FRAME_BYTES || input.is_null() && length != 0 || output.is_null() && capacity != 0 { return -1; }
        let bytes = if length == 0 { &[] } else { unsafe { std::slice::from_raw_parts(input, length) } };
        match step(handle, bytes, capacity) {
            Err(required) => -(required as isize),
            Ok(value) => { if !value.is_empty() { unsafe { std::ptr::copy_nonoverlapping(value.as_ptr(), output, value.len()); } } value.len() as isize }
        }
    }

    // 为调用方导出指定的会话入口。 / Export session functions under caller-specified names.
    #[macro_export]
    macro_rules! export_transport {
        ($open:ident, $step:ident, $close:ident) => {
            #[expect(unsafe_code, reason = "C 与 WASM 的固定 ABI 符号，指针校验由共用缓冲区入口执行")]
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn $open(mode: u32, input: *const u8, length: usize) -> u32 {
                std::panic::catch_unwind(|| unsafe { $crate::wasm::open(mode, input, length) }).unwrap_or(0)
            }
            #[expect(unsafe_code, reason = "C 与 WASM 的固定 ABI 符号，指针校验由共用缓冲区入口执行")]
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn $step(handle: u32, input: *const u8, length: usize, output: *mut u8, capacity: usize) -> isize {
                std::panic::catch_unwind(|| unsafe { $crate::wasm::copy(handle, input, length, output, capacity) }).unwrap_or(-1)
            }
            #[expect(unsafe_code, reason = "C 与 WASM 的固定 ABI 符号，指针校验由共用缓冲区入口执行")]
            #[unsafe(no_mangle)]
            pub extern "C" fn $close(handle: u32) { $crate::wasm::release(handle); }
        };
    }

    #[cfg(feature = "wasm")]
    crate::export_transport!(qr_open, qr_step, qr_close);

    #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
    #[expect(unsafe_code, reason = "浏览器按固定 ABI 名称分配二维码缓冲区")]
    #[unsafe(no_mangle)]
    pub extern "C" fn qr_alloc(length: usize) -> *mut u8 {
        if length == 0 || length > MAX_MESSAGE_BYTES + 2048 { return std::ptr::null_mut(); }
        Box::into_raw(vec![0u8; length].into_boxed_slice()).cast::<u8>()
    }

    #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
    /// # Safety
    /// 仅接受 qr_alloc 返回的原始地址与长度，外部视图释放后只调用一次。
    #[expect(unsafe_code, reason = "归还同一 WASM 实例分配的二维码缓冲区")]
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn qr_free(pointer: *mut u8, length: usize) {
        if !pointer.is_null() && length > 0 && length <= MAX_MESSAGE_BYTES + 2048 {
            drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(pointer, length)) });
        }
    }
}
