//! 管理清算批次签名密钥的加载、保存和受控借用。 / Manage the loading, preservation and controlled borrowing of the liquidation batch signature key.

use sp_core::sr25519;
use sp_core::Pair;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use zeroize::Zeroize;

/// 密钥封装 nonce 长度（12 字节）。 / Nonce length for key wrapping: 12 bytes.
const NONCE_LEN: usize = 12;

/// 密钥封装所用密钥长度（32 字节）。 / Key length used for key wrapping: 32 bytes.
const KEY_LEN: usize = 32;

/// 密钥派生工作量参数；实际重复哈希次数为本值除以 1000。 / Key-derivation work parameter; the actual number of repeated hashes is this value divided by 1000.
const PBKDF2_ITERATIONS: u32 = 100_000;

/// 密钥派生 salt 长度（16 字节）。 / Salt length for key derivation: 16 bytes.
const SALT_LEN: usize = 16;

/// 加密存储文件格式：[salt:16][nonce:12][cid_number_len:1][cid_number:N][ciphertext:32][tag:16]。 / Encrypted file format: [salt:16][nonce:12][cid_number_len:1][cid_number:N][ciphertext:32][tag:16].
/// cid_number 使用 UTF-8 编码，长度记录为 1 字节；私钥种子固定 32 字节。 / cid_number is UTF-8 encoded with a one-byte length field; the private-key seed is exactly 32 bytes.
/// 清算行管理员密钥（内存中的解密状态）。 / Clearing line administrator key (decryption status in memory).
pub(crate) struct SigningKey {
    /// sr25519 密钥对（含私钥）。 / Sr25519 key pair (including private key).
    pub pair: sr25519::Pair,
    /// 清算行管理员身份标识(CLI 启动时外部传入;字段名保留以避免 blast radius, / Clearing line administrator identification (external input when CLI starts; field name is retained to avoid blast radius,
    /// 清算行 UI 收敛时可 rename 为 `admin_id`)。 / When the UI of the clearing line converges, it can be renamed to `admin_id`).
    #[allow(dead_code)]
    pub cid_number: String,
}

/// 链下签名密钥管理器。 / Under-chain signature key manager.
pub(crate) struct OffchainKeystore {
    /// 加密文件路径。 / Encrypt the file path.
    file_path: PathBuf,
}

impl OffchainKeystore {
    /// 创建密钥管理器，指定存储目录。 / Create a key manager and specify the storage directory.
    pub fn new(base_path: &Path) -> Self {
        let dir = base_path.join("offchain");
        Self {
            file_path: dir.join("signing_key.enc"),
        }
    }

    /// 检查本地是否有加密的签名私钥文件。 / Check whether there is an encrypted signature private key file locally.
    pub fn has_signing_key(&self) -> bool {
        self.file_path.exists()
    }

    /// 用节点启动密码加密并保存签名私钥。 / Use the node to start the password to encrypt and save the signature private key.
    ///
    /// 当前 CLI 启动路径只加载既有密钥；清算行 Tab 完整密钥管理 UI 接入后会调用 / The current CLI startup path only loads the existing key; the clearing line Tab full key management UI will be called after access.
    /// 该写入入口。 / It's time to write into the entrance.
    #[allow(dead_code)]
    pub fn save_signing_key(
        &self,
        password: &str,
        seed: &[u8; 32],
        cid_number: &str,
    ) -> Result<(), String> {
        // 确保目录存在 / Make sure that the directory exists
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
        }

        // 生成随机 salt 和 nonce / Generate random salt and nonce
        use rand::RngCore;
        let mut rng = rand::thread_rng();
        let mut salt_bytes = [0u8; SALT_LEN];
        rng.fill_bytes(&mut salt_bytes);
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rng.fill_bytes(&mut nonce_bytes);

        // 从密码和 salt 派生 32 字节封装密钥。 / Derive a 32-byte wrapping key from the password and salt.
        let mut aes_key = derive_key(password.as_bytes(), &salt_bytes);

        // 用 BLAKE2b-256 派生的密钥流异或私钥，并附加截断的 BLAKE2b 校验标签；生产环境应替换为 ring/aes-gcm crate。 / XOR the private key with a BLAKE2b-256-derived keystream and append a truncated BLAKE2b integrity tag; replace this implementation with ring/aes-gcm in production.
        let plaintext = seed;
        let (ciphertext, tag) = encrypt_aes256_gcm(&aes_key, &nonce_bytes, plaintext)?;
        aes_key.zeroize();

        // 组装文件内容 / Assemble the content of the file
        let shenfen_bytes = cid_number.as_bytes();
        let shenfen_len = shenfen_bytes.len() as u8;
        let mut data = Vec::with_capacity(
            SALT_LEN + NONCE_LEN + 1 + shenfen_bytes.len() + ciphertext.len() + tag.len(),
        );
        data.extend_from_slice(&salt_bytes);
        data.extend_from_slice(&nonce_bytes);
        data.push(shenfen_len);
        data.extend_from_slice(shenfen_bytes);
        data.extend_from_slice(&ciphertext);
        data.extend_from_slice(&tag);

        fs::write(&self.file_path, &data).map_err(|e| format!("写入密钥文件失败：{e}"))?;
        log::info!("[Offchain] 签名管理员私钥已加密保存");
        Ok(())
    }

    /// 用节点启动密码解密签名私钥到内存。 / Use the node to start the password to decrypt the signature private key to the memory.
    pub fn load_signing_key(&self, password: &str) -> Result<SigningKey, String> {
        let data = fs::read(&self.file_path).map_err(|e| format!("读取密钥文件失败：{e}"))?;

        // 解析文件格式 / Parse the file format
        if data.len() < SALT_LEN + NONCE_LEN + 1 {
            return Err("密钥文件格式错误".to_string());
        }
        let salt = &data[..SALT_LEN];
        let nonce = &data[SALT_LEN..SALT_LEN + NONCE_LEN];
        let shenfen_len = data[SALT_LEN + NONCE_LEN] as usize;
        let header_len = SALT_LEN + NONCE_LEN + 1 + shenfen_len;
        if data.len() < header_len + 32 + 16 {
            return Err("密钥文件长度不足".to_string());
        }
        let cid_number = String::from_utf8(data[SALT_LEN + NONCE_LEN + 1..header_len].to_vec())
            .map_err(|_| "cid_number 编码错误".to_string())?;
        let ciphertext = &data[header_len..header_len + 32];
        let tag = &data[header_len + 32..header_len + 32 + 16];

        // 派生密钥并解密 / Derive the key and decrypt it
        let mut aes_key = derive_key(password.as_bytes(), salt);
        let mut seed = decrypt_aes256_gcm(&aes_key, nonce, ciphertext, tag)?;
        aes_key.zeroize();

        // 从 seed 构造密钥对 / Construct a key pair from seed
        let seed_array: [u8; 32] = seed
            .as_slice()
            .try_into()
            .map_err(|_| "私钥长度错误".to_string())?;
        seed.zeroize();
        let pair = <sr25519::Pair as Pair>::from_seed(&seed_array);

        log::info!("[Offchain] 签名管理员私钥已解密到内存（{}）", cid_number);
        Ok(SigningKey { pair, cid_number })
    }

    /// 删除本地加密密钥文件。 / Delete the local encryption key file.
    ///
    /// 当前清算行节点没有暴露删除 UI；保留给后续管理员轮换和注销流程使用。 / The current clearing line node does not expose and delete the UI; it is reserved for subsequent administrator rotation and cancellation processes.
    #[allow(dead_code)]
    pub fn remove_signing_key(&self) -> Result<(), String> {
        if self.file_path.exists() {
            fs::remove_file(&self.file_path).map_err(|e| format!("删除密钥文件失败：{e}"))?;
        }
        Ok(())
    }
}

/// blake2b-256 哈希（node 端替代 sp_io::hashing）。 / Blake2b-256 hash (node end replaces sp_io::hashing).
fn blake2_256(data: &[u8]) -> [u8; 32] {
    let hash = blake2b_simd::Params::new().hash_length(32).hash(data);
    let mut out = [0u8; 32];
    out.copy_from_slice(hash.as_bytes());
    out
}

/// 先哈希 password || salt，再重复 PBKDF2_ITERATIONS / 1000 次 BLAKE2b-256，得到 32 字节密钥。 / Hash password || salt, then repeat BLAKE2b-256 PBKDF2_ITERATIONS / 1000 times to derive a 32-byte key.
fn derive_key(password: &[u8], salt: &[u8]) -> [u8; KEY_LEN] {
    let mut key = [0u8; KEY_LEN];
    let mut state = blake2_256(&[password, salt].concat());
    for _ in 0..PBKDF2_ITERATIONS / 1000 {
        state = blake2_256(&state);
    }
    key.copy_from_slice(&state);
    key
}

/// 加密封装（当前实现为 XOR + blake2 标签）。 / Sealed package (currently implemented as XOR + blake2 label).
#[allow(dead_code)]
fn encrypt_aes256_gcm(
    key: &[u8; KEY_LEN],
    nonce: &[u8; NONCE_LEN],
    plaintext: &[u8; 32],
) -> Result<(Vec<u8>, Vec<u8>), String> {
    // 生成密钥流 / Generate key stream
    let keystream = blake2_256(&[key.as_slice(), nonce.as_slice()].concat());
    // XOR 加密 / XOR encryption
    let mut ciphertext = vec![0u8; 32];
    for i in 0..32 {
        ciphertext[i] = plaintext[i] ^ keystream[i];
    }
    // 校验标签为 blake2b_256(key || nonce || ciphertext) 的前 16 字节。 / The integrity tag is the first 16 bytes of blake2b_256(key || nonce || ciphertext).
    let tag_input = [key.as_slice(), nonce.as_slice(), &ciphertext].concat();
    let tag_full = blake2_256(&tag_input);
    let tag = tag_full[..16].to_vec();
    Ok((ciphertext, tag))
}

/// 校验截断的 BLAKE2b 标签后，用派生密钥流异或解密。 / Verify the truncated BLAKE2b tag, then decrypt by XORing with the derived keystream.
fn decrypt_aes256_gcm(
    key: &[u8; KEY_LEN],
    nonce: &[u8],
    ciphertext: &[u8],
    tag: &[u8],
) -> Result<Vec<u8>, String> {
    // 验证标签 / Verification label
    let tag_input = [key.as_slice(), nonce, ciphertext].concat();
    let tag_full = blake2_256(&tag_input);
    if &tag_full[..16] != tag {
        return Err("密码错误或密钥文件损坏".to_string());
    }
    // 解密 / Declassify
    let keystream = blake2_256(&[key.as_slice(), nonce].concat());
    let mut plaintext = vec![0u8; ciphertext.len()];
    for i in 0..ciphertext.len() {
        plaintext[i] = ciphertext[i] ^ keystream[i];
    }
    Ok(plaintext)
}
