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
use nodeon::offbank::verify;

/// 由启动方显式提供一次，禁止 Debug、序列化或复制口令及子账户材料。
pub struct Access {
    password: Zeroizing<String>,
    action: Action,
}

enum Action {
    Unlock,
    Import {
        algorithm: u8,
        child: Seed,
    },
    Rotate {
        algorithm: u8,
        child: Seed,
        next: Zeroizing<String>,
    },
    Remove,
}

impl Access {
    pub(crate) fn management(&self) -> bool {
        !matches!(self.action, Action::Unlock)
    }
    pub(crate) fn removal(&self) -> bool {
        matches!(self.action, Action::Remove)
    }
    pub fn read(action: Option<&str>, mut input: impl std::io::BufRead) -> Result<Self, String> {
        use std::io::{BufRead, Read};
        let mut line = || -> Result<Zeroizing<String>, String> {
            let mut value = Zeroizing::new(String::with_capacity(4097));
            input
                .by_ref()
                .take(4097)
                .read_line(&mut value)
                .map_err(|_| "岗位凭据读取失败")?;
            if value.len() > 4096 {
                return Err("岗位凭据过长".into());
            }
            if value.ends_with('\n') {
                value.pop();
            }
            if value.ends_with('\r') {
                value.pop();
            }
            if value.is_empty() {
                return Err("岗位凭据不能为空".into());
            }
            Ok(value)
        };
        let password = line()?;
        let action = match action {
            None => Action::Unlock,
            Some("remove") => Action::Remove,
            Some(name) => {
                let algorithm = match name {
                    "import-sr25519" | "rotate-sr25519" => runtime::extrinsic::SR25519_ALGORITHM,
                    "import-ml-dsa-65" | "rotate-ml-dsa-65" => runtime::extrinsic::MLDSA65_ALGORITHM,
                    _ => return Err("无效岗位密钥操作".into()),
                };
                let next = if name.starts_with("rotate-") {
                    Some(line()?)
                } else {
                    None
                };
                let raw = line()?;
                let mut child = Zeroizing::new([0u8; 32]);
                hex::decode_to_slice(raw.as_bytes(), child.as_mut()).map_err(|_| "子账户材料无效")?;
                if *child == [0; 32] {
                    return Err("子账户材料无效".into());
                }
                match next {
                    Some(next) => Action::Rotate {
                        algorithm,
                        child,
                        next,
                    },
                    None => Action::Import { algorithm, child },
                }
            }
        };
        Ok(Self { password, action })
    }
}

#[derive(Serialize, Deserialize, Encode, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Binding {
    genesis: [u8; 32],
    cid: String,
    role: String,
    registration: [u8; 32],
    algorithm: u8,
    signer: [u8; 32],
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
struct Record {
    binding: Binding,
    protected: String,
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
    /// 轮换须先验证原口令，再核对新签名人的链上岗位。管理操作不自动开放资金入口。
    pub fn apply(
        &self,
        access: Access,
        authorize: impl Fn(&SigningKey) -> Result<(), String>,
    ) -> Result<Option<SigningKey>, String> {
        let path = self.base.join(FILE);
        if self.cid.is_empty() || self.role.trim().is_empty() || self.role.trim() != self.role {
            return Err("岗位身份无效".into());
        }
        let old = security::read_text(&path)?
            .map(|text| serde_json::from_str::<Record>(&text))
            .transpose()
            .map_err(|_| "岗位凭据记录损坏")?;
        let Access { password, action } = access;
        if let Some(record) = &old {
            let b = &record.binding;
            if b.genesis != self.genesis.0 || b.cid != self.cid || b.role != self.role {
                return Err("岗位凭据归属不符".into());
            }
            if matches!(action, Action::Import { .. }) {
                return Err("已有岗位凭据，请显式轮换".into());
            }
            let child = record.unlock(&password)?;
            match action {
                Action::Unlock => {
                    if b.registration != self.registration {
                        return Err("登记已变化，请显式轮换".into());
                    }
                    let key = SigningKey::from_child(b.algorithm, child)?;
                    if key.account() != AccountId32::new(b.signer) {
                        return Err("签名账户不符".into());
                    }
                    authorize(&key)?;
                    return Ok(Some(key));
                }
                Action::Remove => {
                    platform::retire(&record.protected)?;
                    std::fs::remove_file(&path).map_err(|_| "岗位凭据记录移除失败")?;
                    return Ok(None);
                }
                _ => {}
            }
        }
        let (algorithm, child, password) = match action {
            Action::Import { algorithm, child } => (algorithm, child, password),
            Action::Rotate {
                algorithm,
                child,
                next,
            } if old.is_some() => (algorithm, child, next),
            _ => return Err("未配置岗位凭据".into()),
        };
        let key = SigningKey::from_child(algorithm, child.clone())?;
        authorize(&key)?;
        let binding = Binding {
            genesis: self.genesis.0,
            cid: self.cid.to_owned(),
            role: self.role.to_owned(),
            registration: self.registration,
            algorithm,
            signer: key.account().into(),
        };
        let sealed = encrypt(&binding, &password, &child)?;
        let protected = platform::seal(&binding.label(), &sealed)?;
        let record = Record { binding, protected };
        let result = (|| -> Result<(), String> {
            let restored = record.unlock(&password)?;
            if *restored != *child {
                return Err("系统凭据复核失败".into());
            }
            authorize(&key)?;
            let text = serde_json::to_string(&record).map_err(|_| "岗位凭据编码失败")?;
            security::write_secret_text_atomic(&path, &text)
        })();
        if let Err(e) = result {
            platform::retire(&record.protected)?;
            return Err(e);
        }
        if let Some(previous) = old {
            platform::retire(&previous.protected).map_err(|_| "新岗位凭据已保存，旧系统凭据回收失败")?;
        }
        Ok(None)
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
    const SERVICE: &str = "citizenchain.offbank.signing";
    pub(super) fn seal(name: &str, bytes: &[u8]) -> Result<String, String> {
        let slot = format!("{name}-{}", hex::encode(rand::random::<[u8; 16]>()));
        set_generic_password(SERVICE, &slot, bytes).map_err(|_| "清算岗位钥匙串写入失败")?;
        Ok(slot)
    }
    pub(super) fn open(name: &str, slot: &str) -> Result<Secret, String> {
        if !slot.starts_with(&format!("{name}-")) {
            return Err("岗位钥匙串归属错误".into());
        }
        get_generic_password(SERVICE, slot)
            .map(Zeroizing::new)
            .map_err(|_| "岗位钥匙串不可用".into())
    }
    pub(super) fn retire(slot: &str) -> Result<(), String> {
        delete_generic_password(SERVICE, slot).map_err(|_| "旧岗位钥匙串记录未能清除".into())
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
    pub(super) fn open(name: &str, value: &str) -> Result<Secret, String> {
        protect(name, &STANDARD.decode(value).map_err(|_| "密文错误")?, false)
    }
    pub(super) fn retire(_: &str) -> Result<(), String> {
        Ok(())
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
    pub(super) fn open(name: &str, value: &str) -> Result<Secret, String> {
        transform(name, &STANDARD.decode(value).map_err(|_| "密文错误")?, "decrypt")
    }
    pub(super) fn retire(_: &str) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/signer.rs"]
mod signer_tests;
