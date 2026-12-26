//! 独立的清算岗位密钥。口令保护与操作系统凭据保护缺一不可。
use aes_gcm::{
    aead::{AeadInPlace, KeyInit},
    Aes256Gcm, Nonce, Tag,
};
use codec::Encode;
use nodedesktop::security;
use runtime::extrinsic::AccountAlgorithm;
use serde::{Deserialize, Serialize};
use sp_core::{sr25519, Pair, H256};
use sp_runtime::AccountId32;
use std::{path::Path, sync::RwLock};
use zeroize::Zeroizing;

type Secret = Zeroizing<Vec<u8>>;
type Seed = Zeroizing<[u8; 32]>;
const FILE: &str = "offbank-signing.json";

pub(crate) enum SigningKey {
    Sr(sr25519::Pair),
    Ml {
        child: Seed,
        public: Box<runtime::mldsa::PublicKey>,
    },
}

impl SigningKey {
    pub(crate) fn from_child(algorithm: u8, child: Seed) -> Result<Self, String> {
        if algorithm == 0 {
            return Err("必须明确指定岗位算法".into());
        }
        match AccountAlgorithm::from_option(algorithm.into()).map_err(|_| "岗位算法不允许")? {
            AccountAlgorithm::Sr25519 => Ok(Self::Sr(sr25519::Pair::from_seed(&child))),
            AccountAlgorithm::Mldsa65 => Ok(Self::Ml {
                public: Box::new(runtime::mldsa::public_key(&child)),
                child,
            }),
        }
    }

    pub(crate) fn account(&self) -> AccountId32 {
        match self {
            Self::Sr(pair) => pair.public().into(),
            Self::Ml { public, .. } => AccountId32::new(runtime::mldsa::account_id(public)),
        }
    }

    pub(crate) fn with_key<R>(
        slot: &RwLock<Option<Self>>,
        f: impl FnOnce(&Self) -> Result<R, String>,
    ) -> Result<R, String> {
        let guard = slot.read().map_err(|_| "清算签名密钥锁异常")?;
        f(guard.as_ref().ok_or("清算行签名密钥未加载")?)
    }

    pub(crate) fn sign_batch(slot: &RwLock<Option<Self>>, message: &[u8]) -> Result<Vec<u8>, String> {
        Self::with_key(slot, |key| match key {
            Self::Sr(pair) => Ok(pair.sign(message).0.to_vec()),
            Self::Ml {
                child,
                public: expected,
            } => {
                let (public, signature) =
                    runtime::mldsa::sign_with_public(child, message).map_err(|_| "清算岗位签名失败")?;
                if expected.as_ref() != &public {
                    return Err("岗位签名公钥不符".into());
                }
                Ok(runtime::mldsa::encode_pq_signature(&public, &signature))
            }
        })
    }
}

#[cfg(test)]
use onapp_offbank::operations::settlement::verify;

/// 由启动方显式提供一次，禁止 Debug、序列化或复制口令及子账户材料。
pub struct Access {
    password: Zeroizing<String>,
}

impl Access {
    /// 命令行只保留解锁，首次设置与更换统一走本机设置入口。
    pub fn read(mut input: impl std::io::BufRead) -> Result<Self, String> {
        use std::io::{BufRead, Read};
        let mut value = Zeroizing::new(String::with_capacity(4097));
        input.by_ref().take(4097).read_line(&mut value).map_err(|_| "岗位口令读取失败")?;
        if value.len()>4096 {return Err("岗位口令过长".into());}
        if value.ends_with('\n'){value.pop();}
        if value.ends_with('\r'){value.pop();}
        if value.is_empty(){return Err("岗位口令不能为空".into());}
        Ok(Self{password:value})
    }
}

#[derive(Serialize, Deserialize, Encode, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Binding {
    genesis: [u8; 32],
    cid: String,
    role: String,
    registration: [u8; 32],
    algorithm: u8,
    pub(crate) signer: [u8; 32],
}
impl Binding {
    fn aad(&self) -> Vec<u8> {
        (b"offbank/role/v1", self).encode()
    }
    fn label(&self) -> String {
        format!(
            "offbank-role-{}",
            hex::encode(sp_io::hashing::blake2_256(&self.aad()))
        )
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    pub(crate) binding: Binding,
    protected: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transition: Option<Transition>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Transition {
    Staged { next: Box<Record>, expires: u64 },
    Retiring {
        previous: Box<Record>,
        #[serde(default)]
        confirmation: Option<Confirmation>,
    },
}

/// 本地接管凭据绑定实际新签名钱包及前一代记录。
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirmation {
    nonce: [u8;32],
    signature: Vec<u8>,
}

impl Confirmation {
    fn digest(nonce:[u8;32], next:&Binding, previous:Option<&Binding>) -> [u8;32] {
        sp_io::hashing::blake2_256(&(b"offbank/local-key-takeover/v1",next,previous,nonce).encode())
    }

    fn verify(&self,next:&Binding,previous:Option<&Binding>)->bool {
        onapp_offbank::operations::settlement::verify(&AccountId32::new(next.signer),
            &Self::digest(self.nonce,next,previous),&self.signature)
    }

    fn sign(next:&Binding,previous:Option<&Binding>,
        sign:impl FnOnce(&[u8;32])->Result<Vec<u8>,String>) -> Result<Self,String> {
        let nonce=rand::random::<[u8;32]>();
        let confirmation=Self{nonce,signature:sign(&Self::digest(nonce,next,previous))?};
        if !confirmation.verify(next,previous){return Err("新钱包本地接管签名无效".into());}
        Ok(confirmation)
    }
}

impl Record {
    /// 没有有效本地接管签名的记录不能在重启后选择新钱包。
    fn confirmed_or_previous(mut self) -> Self {
        self.transition=match self.transition.take() {
            Some(Transition::Retiring{previous,confirmation})=>{
                if !confirmation.as_ref().is_some_and(|proof|proof.verify(&self.binding,Some(&previous.binding))) {
                    return previous.confirmed_or_previous();
                }
                Some(Transition::Retiring{previous,confirmation})
            }
            other=>other,
        };
        self
    }

    pub(crate) fn pending(&self, now:u64) -> Option<[u8;32]> {
        match &self.transition {
            Some(Transition::Staged{next,expires}) if *expires>now => Some(next.binding.signer),
            _ => None,
        }
    }

    pub(crate) fn retiring(&self) -> bool {
        matches!(self.transition, Some(Transition::Retiring{..}))
    }
}


fn cipher(password: &str, salt: &[u8]) -> Result<Aes256Gcm, String> {
    if password.is_empty() {
        return Err("岗位口令为空".into());
    }
    let mut key = Zeroizing::new([0u8; 32]);
    let params = scrypt::Params::new(17, 8, 1, 32).map_err(|_| "岗位密钥参数无效")?;
    scrypt::scrypt(password.as_bytes(), salt, &params, key.as_mut()).map_err(|_| "岗位口令派生失败")?;
    Aes256Gcm::new_from_slice(key.as_ref()).map_err(|_| "岗位保护密钥无效".into())
}

// 固定布局为随机盐、随机 nonce、子账户密文及完整认证标签。身份字段全部参与认证。
fn encrypt(binding: &Binding, password: &str, child: &[u8; 32]) -> Result<Secret, String> {
    let salt = rand::random::<[u8; 16]>();
    let nonce = rand::random::<[u8; 12]>();
    let mut bytes = Zeroizing::new(Vec::with_capacity(76));
    bytes.extend_from_slice(&salt);
    bytes.extend_from_slice(&nonce);
    bytes.extend_from_slice(child);
    let tag = cipher(password, &salt)?
        .encrypt_in_place_detached(Nonce::from_slice(&nonce), &binding.aad(), &mut bytes[28..])
        .map_err(|_| "岗位密钥封装失败")?;
    bytes.extend_from_slice(&tag);
    Ok(bytes)
}

fn decrypt(binding: &Binding, password: &str, bytes: &[u8]) -> Result<Seed, String> {
    if bytes.len() != 76 {
        return Err("岗位凭据长度无效".into());
    }
    let mut child = Zeroizing::new([0u8; 32]);
    child.copy_from_slice(&bytes[28..60]);
    cipher(password, &bytes[..16])?
        .decrypt_in_place_detached(
            Nonce::from_slice(&bytes[16..28]),
            &binding.aad(),
            child.as_mut(),
            Tag::from_slice(&bytes[60..]),
        )
        .map_err(|_| "岗位口令或身份不匹配")?;
    Ok(child)
}

impl Record {
    fn unlock(&self, password: &str) -> Result<Seed, String> {
        let bytes = platform::open(&self.binding.label(), &self.protected)?;
        decrypt(&self.binding, password, &bytes)
    }
}

pub(crate) struct OffbankKeystore<'a> {
    pub base: &'a Path,
    pub genesis: H256,
    pub cid: &'a str,
    pub role: &'a str,
    pub registration: [u8; 32],
}

impl OffbankKeystore<'_> {
    pub(crate) fn record(&self) -> Result<Option<Record>,String> {
        let Some(text)=security::read_text(&self.base.join(FILE))? else {return Ok(None);};
        let record:Record=serde_json::from_str(&text).map_err(|_|"岗位凭据记录损坏")?;
        Ok(Some(record.confirmed_or_previous()))
    }

    fn write(&self, record:&Record) -> Result<(),String> {
        let text=serde_json::to_string(record).map_err(|_|"岗位凭据编码失败")?;
        security::write_secret_text_atomic(&self.base.join(FILE),&text)
    }

    /// 候选先在本机密封并复核；首次设置只在完成接管确认后落盘。
    pub(crate) fn candidate(&self,
        (key,algorithm,child,password):(SigningKey,u8,Seed,Zeroizing<String>),
    ) -> Result<(SigningKey,Record),String> {
        let binding=Binding{genesis:self.genesis.0,cid:self.cid.into(),role:self.role.into(),
            registration:self.registration,algorithm,signer:key.account().into()};
        let protected=platform::seal(&binding.label(),&encrypt(&binding,&password,&child)?)?;
        let record=Record{binding,protected,transition:None};
        if *record.unlock(&password)?!=*child {return Err("新凭据复核失败".into());}
        Ok((key,record))
    }

    fn matches(&self,record:&Record)->bool {
        record.binding.genesis==self.genesis.0 && record.binding.registration==self.registration &&
            record.binding.cid==self.cid && record.binding.role==self.role && record.transition.is_none()
    }

    /// 暂存更换只附加候选，旧签名钱包仍是唯一可解锁的凭据。
    pub(crate) fn stage(&self, expected:[u8;32], next:Record, expires:u64) -> Result<(),String> {
        let mut old=self.record()?.ok_or("缺少原签名钱包")?;
        if old.binding.signer!=expected || old.binding.genesis!=self.genesis.0 || old.binding.cid!=self.cid {
            return Err("当前签名钱包或归属已变化".into());
        }
        if old.retiring(){return Err("上次更换的旧凭据尚未回收".into());}
        if !self.matches(&next) || next.binding.signer==expected {
            return Err("候选钱包或登记不符".into());
        }
        old.transition=Some(Transition::Staged{next:Box::new(next),expires});
        self.write(&old)
    }

    pub(crate) fn install(&self, next:Record, signer:[u8;32], expires:u64,
        now:impl Fn()->Result<u64,String>, sign:impl FnOnce(&[u8;32])->Result<Vec<u8>,String>,
    ) -> Result<(),String> {
        if self.record()?.is_some() || !self.matches(&next) || next.binding.signer!=signer {
            return Err("已有签名钱包或登记已变化".into());
        }
        if expires<=now()? {return Err("首次设置已过期".into());}
        Confirmation::sign(&next.binding,None,sign)?;
        if expires<=now()? {return Err("首次设置已过期".into());}
        self.write(&next)
    }

    /// 预检失败或启动中断时只丢弃候选，绝不解封或回收原钱包。
    pub(crate) fn discard_staged(&self) -> Result<(),String> {
        if let Some(mut current)=self.record()? {
            if matches!(current.transition,Some(Transition::Staged{..})) {
                current.transition=None;
                self.write(&current)?;
            }
        }
        Ok(())
    }

    /// 调用方持有交接锁。签名确认和第二次期限检查通过前，磁盘仍指向旧凭据。
    pub(crate) fn promote(&self, old:[u8;32], signer:[u8;32],
        now:impl Fn()->Result<u64,String>, sign:impl FnOnce(&[u8;32])->Result<Vec<u8>,String>,
    ) -> Result<(),String> {
        let mut current=self.record()?.ok_or("缺少原签名钱包")?;
        let Some(Transition::Staged{mut next,expires})=current.transition.take()
        else {return Err("没有待接管签名钱包".into());};
        if current.binding.signer!=old || next.binding.signer!=signer || !self.matches(&next) {
            return Err("签名钱包或登记状态已变化".into());
        }
        if expires<=now()? {return Err("更换授权已过期".into());}
        let confirmation=Confirmation::sign(&next.binding,Some(&current.binding),sign)?;
        if expires<=now()? {return Err("本地接管确认期间更换授权已过期".into());}
        next.transition=Some(Transition::Retiring{previous:Box::new(current),confirmation:Some(confirmation)});
        self.write(&next)
    }

    /// 仅已上线的新签名器能签署这个本机回收挑战。
    pub(crate) fn finish_retirement(&self, signer:&AccountId32,
        sign:impl FnOnce(&[u8;32])->Result<Vec<u8>,String>) -> Result<(),String> {
        let Some(mut current)=self.record()? else {return Ok(());};
        let Some(Transition::Retiring{previous,..})=current.transition.take() else {return Ok(());};
        if AccountId32::new(current.binding.signer)!=*signer ||
            current.binding.genesis!=self.genesis.0 || current.binding.registration!=self.registration ||
            current.binding.cid!=self.cid || current.binding.role!=self.role {
            return Err("仅已接管的新签名钱包可以回收旧凭据".into());
        }
        let digest=sp_io::hashing::blake2_256(&(b"offbank/local-key-retire/v1", &current.binding,
            &previous.binding,rand::random::<[u8;32]>()).encode());
        if !onapp_offbank::operations::settlement::verify(signer,&digest,&sign(&digest)?) {
            return Err("新钱包本地回收签名无效".into());
        }
        platform::retire_previous(&previous.binding.label(),&previous.protected)?;
        self.write(&current)
    }

    pub(crate) fn apply(
        &self,
        access: Access,
        authorize: impl Fn(&SigningKey) -> Result<(), String>,
    ) -> Result<Option<SigningKey>, String> {
        let record=self.record()?.ok_or("未配置岗位凭据")?;
        let binding=&record.binding;
        if binding.genesis!=self.genesis.0 || binding.cid!=self.cid || binding.role!=self.role
            || binding.registration!=self.registration {
            return Err("岗位凭据归属或登记不符".into());
        }
        let key=SigningKey::from_child(binding.algorithm,record.unlock(&access.password)?)?;
        if key.account()!=AccountId32::new(binding.signer){return Err("签名账户不符".into());}
        authorize(&key)?;
        Ok(Some(key))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use security_framework::passwords::{delete_generic_password,get_generic_password,set_generic_password};
    const SERVICE: &str = "citizenchain.offbank.signing";
    const WRAPPER: &str = "node-record-wrap-v1";

    fn wrapper(allow_create:bool) -> Result<Aes256Gcm,String> {
        let key=match get_generic_password(SERVICE,WRAPPER) {
            Ok(key)=>Zeroizing::new(key),
            // 只在明确没有该项时生成包装密钥；拒绝覆写不可访问的凭据。
            Err(e) if allow_create&&e.code()==-25300=>{
                let key=Zeroizing::new(rand::random::<[u8;32]>().to_vec());
                set_generic_password(SERVICE,WRAPPER,&key).map_err(|_|"岗位系统保护不可用")?;
                key
            }
            Err(_)=>return Err("岗位系统保护不可用".into()),
        };
        Aes256Gcm::new_from_slice(&key).map_err(|_|"岗位保护密钥无效".into())
    }

    // 系统凭据库保存包装密钥；钱包只存在于单一原子替换的加密记录内。
    pub(super) fn seal(name:&str, bytes:&[u8])->Result<String,String>{
        let nonce=rand::random::<[u8;12]>();
        let mut out=Zeroizing::new(bytes.to_vec());
        let tag=wrapper(true)?.encrypt_in_place_detached(Nonce::from_slice(&nonce),name.as_bytes(),out.as_mut())
            .map_err(|_|"系统凭据封装失败")?;
        Ok(STANDARD.encode([nonce.as_slice(),out.as_slice(),tag.as_slice()].concat()))
    }
    pub(super) fn open(name:&str,value:&str)->Result<Secret,String>{
        let mut bytes=Zeroizing::new(STANDARD.decode(value).map_err(|_|"密文错误")?);
        if bytes.len()!=104{return Err("岗位系统凭据长度无效".into());}
        let (nonce,body)=bytes.split_at_mut(12);
        let (data,tag)=body.split_at_mut(76);
        wrapper(false)?.decrypt_in_place_detached(Nonce::from_slice(nonce),name.as_bytes(),data,Tag::from_slice(tag))
            .map_err(|_|"岗位系统凭据归属错误")?;
        Ok(Zeroizing::new(data.to_vec()))
    }
    pub(super) fn retire_previous(label:&str,value:&str)->Result<(),String>{
        let Some(index)=value.strip_prefix(&format!("{label}-")) else {return Ok(());};
        if index.len()!=32 || !index.bytes().all(|b|b.is_ascii_hexdigit()) {return Err("旧凭据引用异常".into());}
        match delete_generic_password(SERVICE,value) {
            Ok(())=>Ok(()),
            Err(e) if e.code()==-25300=>Ok(()),
            Err(_)=>Err("旧凭据回收失败".into()),
        }
    }

}
#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    use zeroize::Zeroize;

    fn protect(name: &str, input: &[u8], encrypt: bool) -> Result<Secret, String> {
        if input.is_empty() || input.len() > 131072 {
            return Err("DPAPI 凭据长度无效".into());
        }
        let blob = |s: &[u8]| CRYPT_INTEGER_BLOB {
            cbData: s.len() as u32,
            pbData: s.as_ptr().cast_mut(),
        };
        let data = blob(input);
        let scope = blob(name.as_bytes());
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        // 输入在调用期间保持有效。采用当前用户 DPAPI，输出由系统分配且必须用 LocalFree 释放。
        unsafe {
            let ok = if encrypt {
                CryptProtectData(
                    &data,
                    null(),
                    &scope,
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            } else {
                CryptUnprotectData(
                    &data,
                    null_mut(),
                    &scope,
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            };
            if ok == 0 || output.pbData.is_null() {
                return Err("当前用户 DPAPI 身份不可用".into());
            }
            let bytes = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
            let result = Zeroizing::new(bytes.to_vec());
            bytes.zeroize();
            LocalFree(output.pbData.cast());
            Ok(result)
        }
    }
    pub(super) fn seal(name: &str, key: &[u8]) -> Result<String, String> {
        Ok(STANDARD.encode(protect(name, key, true)?.as_slice()))
    }
    pub(super) fn retire_previous(_: &str, _: &str)->Result<(),String>{Ok(())}

    pub(super) fn open(name: &str, value: &str) -> Result<Secret, String> {
        protect(name, &STANDARD.decode(value).map_err(|_| "密文错误")?, false)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    // systemd 用户凭据仅通过管道输入输出。系统不支持时禁止退回明文存储。
    fn transform(name: &str, data: &[u8], action: &str) -> Result<Secret, String> {
        if data.is_empty() || data.len() > 131072 {
            return Err("系统凭据长度无效".into());
        }
        let mut child = Command::new("/usr/bin/systemd-creds")
            .args([
                "--user",
                "--no-ask-password",
                &format!("--name={name}"),
                action,
                "-",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "需要支持用户凭据的 systemd-creds")?;
        let written = child.stdin.take().ok_or("凭据输入不可用")?.write_all(data);
        let result = child.wait_with_output().map_err(|_| "系统凭据服务失败")?;
        let bytes = Zeroizing::new(result.stdout);
        if written.is_err() || !result.status.success() || bytes.is_empty() {
            return Err("systemd 用户凭据不可用".into());
        }
        Ok(bytes)
    }
    pub(super) fn seal(name: &str, key: &[u8]) -> Result<String, String> {
        Ok(STANDARD.encode(transform(name, key, "encrypt")?.as_slice()))
    }
    pub(super) fn retire_previous(_: &str, _: &str)->Result<(),String>{Ok(())}

    pub(super) fn open(name: &str, value: &str) -> Result<Secret, String> {
        transform(name, &STANDARD.decode(value).map_err(|_| "密文错误")?, "decrypt")
    }
}

#[cfg(test)]
#[path = "../tests/signer.rs"]
mod signer_tests;
