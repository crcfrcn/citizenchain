//! 初始化GPU矿工并执行批量搜索，转换难度目标和统计哈希率。 / Initialize the GPU miner and perform batch search to convert the difficulty target and statistical hash rate.

use crate::pow::SimplePow;
use codec::Encode;
use ocl::Buffer;
use ocl::MemFlags;
use ocl::ProQue;
use runtime::opaque::Block;
use sc_consensus_pow::MiningHandle;
use sp_core::U256;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;

/// GPU 哈希率（hashes/sec），以 f64 的 bits 存储在 AtomicU64 中。 / GPU hash rate (hashes/sec) is stored in AtomicU64 in f64 bits.
/// 全局变量，供 RPC 接口读取。 / Global variables for RPC interface to read.
static GPU_HASHRATE: AtomicU64 = AtomicU64::new(0);

/// 获取当前 GPU 哈希率（hashes/sec）。 / Get the current GPU hash rate (hashes/sec).
pub fn gpu_hashrate() -> f64 {
    f64::from_bits(GPU_HASHRATE.load(Ordering::Relaxed))
}

/// 编译时嵌入的 OpenCL 内核源码。 / OpenCL kernel source embedded at compile time.
const KERNEL_SRC: &str = include_str!("pow.cl");

/// 每次 GPU 批处理测试的 nonce 数量。2^24 约为 1600 万，兼顾 GPU 利用率与响应速度。
/// Number of nonces to test per GPU batch dispatch.
/// 2^24 = ~16 million — good balance between GPU utilization and responsiveness.
const DEFAULT_BATCH_SIZE: u32 = 1 << 24;

/// 持有 OpenCL 资源的 GPU 矿工状态。 / GPU miner state holding OpenCL resources.
pub(crate) struct GpuMiner {
    pro_que: ProQue,
    // 持久 GPU 缓冲区，在不同批次间复用。 / Persistent GPU buffers (reused across batches).
    buf_pre_hash: Buffer<u8>,
    buf_target: Buffer<u64>,
    buf_result_nonce: Buffer<u64>,
    buf_found: Buffer<u32>,
    batch_size: u32,
}

impl GpuMiner {
    /// 尝试在指定设备上初始化 GPU 矿工；没有可用 GPU 或 OpenCL 初始化失败时返回 Err。
    /// Try to initialize the GPU miner on the given device.
    /// Returns Err if no GPU is available or OpenCL initialization fails.
    fn try_init(device_index: usize) -> Result<Self, String> {
        let platform = ocl::Platform::default();
        let devices = ocl::Device::list(platform, Some(ocl::flags::DeviceType::GPU))
            .map_err(|e| format!("failed to list GPU devices: {e}"))?;

        if devices.is_empty() {
            return Err("no GPU devices found".into());
        }

        let device = devices
            .get(device_index)
            .ok_or_else(|| {
                format!(
                    "GPU device index {} out of range (found {} devices)",
                    device_index,
                    devices.len()
                )
            })?
            .clone();

        let device_name = device.name().unwrap_or_else(|_| "unknown".into());
        log::info!(
            "Initializing GPU miner on device {}: {}",
            device_index,
            device_name
        );

        let batch_size = DEFAULT_BATCH_SIZE;

        let pro_que = ProQue::builder()
            .platform(platform)
            .device(device)
            .src(KERNEL_SRC)
            .dims(batch_size as usize)
            .build()
            .map_err(|e| format!("failed to build OpenCL program: {e}"))?;

        let buf_pre_hash = Buffer::<u8>::builder()
            .queue(pro_que.queue().clone())
            .flags(MemFlags::new().read_only())
            .len(32)
            .build()
            .map_err(|e| format!("failed to create pre_hash buffer: {e}"))?;

        let buf_target = Buffer::<u64>::builder()
            .queue(pro_que.queue().clone())
            .flags(MemFlags::new().read_only())
            .len(4)
            .build()
            .map_err(|e| format!("failed to create target buffer: {e}"))?;

        let buf_result_nonce = Buffer::<u64>::builder()
            .queue(pro_que.queue().clone())
            .flags(MemFlags::new().write_only())
            .len(1)
            .build()
            .map_err(|e| format!("failed to create result_nonce buffer: {e}"))?;

        let buf_found = Buffer::<u32>::builder()
            .queue(pro_que.queue().clone())
            .flags(MemFlags::new().read_write())
            .len(1)
            .build()
            .map_err(|e| format!("failed to create found buffer: {e}"))?;

        Ok(GpuMiner {
            pro_que,
            buf_pre_hash,
            buf_target,
            buf_result_nonce,
            buf_found,
            batch_size,
        })
    }

    /// 在 GPU 上执行一批 nonce 搜索；找到有效 nonce 时返回 Some(nonce)，否则返回 None。
    /// Run a single batch of nonce searches on the GPU.
    /// Returns Some(nonce) if a valid nonce is found, None otherwise.
    fn search_batch(
        &self,
        pre_hash: &[u8],
        target_be: &[u64; 4],
        nonce_base: u64,
    ) -> Result<Option<u64>, String> {
        // 把 pre_hash 和 target 上传到 GPU。 / Upload pre_hash and target to GPU.
        self.buf_pre_hash
            .write(pre_hash)
            .enq()
            .map_err(|e| format!("write pre_hash: {e}"))?;
        self.buf_target
            .write(target_be.as_slice())
            .enq()
            .map_err(|e| format!("write target: {e}"))?;

        // 把 found 标记重置为 0。 / Reset found flag to 0.
        self.buf_found
            .write(&[0u32] as &[u32])
            .enq()
            .map_err(|e| format!("reset found: {e}"))?;

        // 构建内核并加入执行队列。 / Build and enqueue the kernel.
        let kernel = self
            .pro_que
            .kernel_builder("blake2b_pow_mine")
            .arg(&self.buf_pre_hash)
            .arg(nonce_base)
            .arg(&self.buf_target)
            .arg(&self.buf_result_nonce)
            .arg(&self.buf_found)
            .build()
            .map_err(|e| format!("build kernel: {e}"))?;

        unsafe {
            kernel.enq().map_err(|e| format!("enqueue kernel: {e}"))?;
        }

        // 读回执行结果。 / Read back results.
        let mut found = [0u32; 1];
        self.buf_found
            .read(&mut found as &mut [u32])
            .enq()
            .map_err(|e| format!("read found: {e}"))?;

        if found[0] != 0 {
            let mut result_nonce = [0u64; 1];
            self.buf_result_nonce
                .read(&mut result_nonce as &mut [u64])
                .enq()
                .map_err(|e| format!("read result_nonce: {e}"))?;
            Ok(Some(result_nonce[0]))
        } else {
            Ok(None)
        }
    }
}

/// 将 U256 难度转换为 GPU 内核使用的大端目标值。target = U256::MAX / difficulty，以 4 个 u64 按大端字序保存。
/// Convert U256 difficulty to big-endian target bytes for the GPU kernel.
/// target = U256::MAX / difficulty, stored as 4 x u64 in big-endian word order.
fn difficulty_to_target_be(difficulty: U256) -> [u64; 4] {
    if difficulty.is_zero() {
        return [0u64; 4];
    }
    let target = U256::MAX / difficulty;
    let bytes: [u8; 32] = target.to_big_endian();
    // 把 32 个大端字节转换为 4 个大端 u64 字。 / Convert 32 big-endian bytes to 4 big-endian u64 words.
    let mut words = [0u64; 4];
    for i in 0..4 {
        let offset = i * 8;
        words[i] = u64::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]);
    }
    words
}

/// 尝试启动 GPU 矿工并创建后台线程；GPU 初始化成功时返回 Ok(())，否则返回 Err。
/// Try to start the GPU miner. Spawns a background thread.
/// Returns Ok(()) if GPU initialization succeeded, Err otherwise.
pub fn try_start(
    worker: MiningHandle<Block, SimplePow, ()>,
    device_index: usize,
    pool_ready: std::sync::Arc<dyn Fn() -> usize + Send + Sync>,
    keystore: sp_keystore::KeystorePtr,
    author_public: sp_core::sr25519::Public,
) -> Result<(), String> {
    let miner = crate::gpu::GpuMiner::try_init(device_index)?;

    thread::spawn(move || {
        let batch_size = miner.batch_size;

        loop {
            let Some(metadata) = worker.metadata() else {
                thread::sleep(Duration::from_millis(200));
                continue;
            };

            // 空块不提交：交易池无待打包交易时不挖矿，避免产生空块。 / Empty blocks are not submitted: do not mine when the trading pool is not to be packaged and traded, so as to avoid generating empty blocks.
            if pool_ready() == 0 {
                thread::sleep(Duration::from_millis(500));
                continue;
            }

            let build_version = worker.version();

            // GPU 使用 nonce 空间的高半区，即第 63 位为 1。 / GPU uses upper nonce space (bit 63 = 1).
            let random_base = {
                let seed_bytes = metadata.pre_hash.as_ref();
                let seed = u64::from_le_bytes(seed_bytes[..8].try_into().unwrap_or([0u8; 8]));
                seed | 0x8000000000000000
            };
            let mut nonce_base = random_base;

            let target_be = difficulty_to_target_be(metadata.difficulty);

            loop {
                if worker.version() != build_version {
                    break;
                }

                let batch_start = Instant::now();
                match miner.search_batch(metadata.pre_hash.as_ref(), &target_be, nonce_base) {
                    Ok(Some(nonce)) => {
                        let elapsed = batch_start.elapsed();
                        if elapsed.as_nanos() > 0 {
                            let hr = batch_size as f64 / elapsed.as_secs_f64();
                            GPU_HASHRATE.store(hr.to_bits(), Ordering::Relaxed);
                        }
                        // 有效工作量证明找到后立即提交；只防止提交已经过期的工作。 / Submit the valid workload certificate as soon as it is found; only prevent the submission of expired work.
                        if worker.version() != build_version {
                            break;
                        }

                        // 签名 pre_hash 证明矿工身份，签名失败则丢弃该 nonce。 / The signature pre_hash proves the miner identity, and the nonce is discarded if the signature fails.
                        let signature = match keystore.sr25519_sign(
                            sp_core::crypto::KeyTypeId(*b"powr"),
                            &author_public,
                            metadata.pre_hash.as_ref(),
                        ) {
                            Ok(Some(sig)) => sig,
                            _ => {
                                log::warn!("GPU PoW: keystore 签名失败，丢弃 nonce");
                                break;
                            }
                        };
                        let seal = (nonce, sp_core::sr25519::Signature::from(signature)).encode();
                        let _submitted = futures::executor::block_on(worker.submit(seal));
                        break;
                    }
                    Ok(None) => {
                        // 更新哈希率统计。 / Update the hash rate statistics.
                        let elapsed = batch_start.elapsed();
                        if elapsed.as_nanos() > 0 {
                            let hr = batch_size as f64 / elapsed.as_secs_f64();
                            GPU_HASHRATE.store(hr.to_bits(), Ordering::Relaxed);
                        }
                        // 本批次没有找到解，推进 nonce_base。 / No solution in this batch, advance nonce_base.
                        nonce_base = nonce_base.wrapping_add(batch_size as u64);
                    }
                    Err(e) => {
                        log::error!("GPU mining error: {e}");
                        // 重试前退避等待，避免日志刷屏。 / Back off before retrying to avoid spamming logs.
                        thread::sleep(Duration::from_secs(5));
                        break;
                    }
                }
            }
        }
    });

    Ok(())
}
#[cfg(test)]
#[path = "../tests/gpu.rs"]
mod tests;
