//! 定义节点全客户端、后端及服务共享Rust类型。 / Define the node full client, back-end and service sharing Rust types.

#![allow(clippy::result_large_err)]
use runtime;
use sp_core::traits::FetchRuntimeCode;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

type Versions = BTreeMap<Vec<u8>, Result<sc_executor::RuntimeVersion, String>>;
type Prepared = BTreeMap<(Vec<u8>, Option<u64>), Result<(), String>>;
type Metadata = BTreeMap<(Vec<u8>, String, Vec<u8>), Vec<u8>>;

use runtime::apis::RuntimeApi;
use runtime::opaque::Block;

pub type FullClient = sc_service::TFullClient<Block, RuntimeApi, Executor>;

pub type FullBackend = sc_service::TFullBackend<Block>;

pub type FullSelectChain = sc_consensus::LongestChain<FullBackend, Block>;

// 版本查询只读取 WASM 自带版本段。实际执行另行准备，准备失败后不得由轮询重复编译。
// 缓存随当前客户端存在，克隆共享。Runtime 字节码或堆页变化后使用独立结果。
#[derive(Clone)]
pub struct Executor {
    inner: sc_executor::WasmExecutor<sp_io::SubstrateHostFunctions>,
    versions: Arc<Mutex<Versions>>,
    metadata: Arc<Mutex<Metadata>>,
    prepared: Arc<Mutex<Prepared>>,
}

impl Executor {
    pub fn new(inner: sc_executor::WasmExecutor<sp_io::SubstrateHostFunctions>) -> Self {
        Self {
            inner,
            versions: Default::default(),
            metadata: Default::default(),
            prepared: Default::default(),
        }
    }

    fn prepare(
        &self,
        ext: &mut dyn sp_core::traits::Externalities,
        code: &sp_core::traits::RuntimeCode,
    ) -> Result<(), String> {
        use sc_executor::RuntimeVersionOf;
        let mut cache = self
            .prepared
            .lock()
            .map_err(|_| "Runtime准备结果不可用".to_owned())?;
        let key = (code.hash.clone(), code.heap_pages);
        if let Some(value) = cache.get(&key) {
            return value.clone();
        }
        // 锁覆盖首次准备，避免并发请求在同一份失败代码上依次重新编译。
        let prepared = self.inner.runtime_version(ext, code);
        if matches!(
            &prepared,
            Err(sc_executor::error::Error::RuntimeConstruction(
                sc_executor::error::WasmError::CodeNotFound
            ))
        ) {
            return Err("链上Runtime代码暂不可读".into());
        }
        let result = prepared.map(|_| ()).map_err(|e| e.to_string());
        cache.insert(key, result.clone());
        result
    }
}

impl sp_core::traits::ReadRuntimeVersion for Executor {
    fn read_runtime_version(
        &self,
        wasm: &[u8],
        ext: &mut dyn sp_core::traits::Externalities,
    ) -> Result<Vec<u8>, String> {
        sp_core::traits::ReadRuntimeVersion::read_runtime_version(&self.inner, wasm, ext)
    }
}

impl sc_executor::RuntimeVersionOf for Executor {
    fn runtime_version(
        &self,
        ext: &mut dyn sp_core::traits::Externalities,
        code: &sp_core::traits::RuntimeCode,
    ) -> sc_executor::error::Result<sc_executor::RuntimeVersion> {
        use codec::DecodeAll;
        use sp_core::traits::ReadRuntimeVersion;
        let mut versions = self
            .versions
            .lock()
            .map_err(|_| sc_executor::error::Error::Other("Runtime版本缓存不可用".into()))?;
        if let Some(value) = versions.get(&code.hash) {
            return value.clone().map_err(sc_executor::error::Error::Other);
        }
        let value = code
            .fetch_runtime_code()
            .ok_or_else(|| sc_executor::error::Error::Other("链上Runtime代码缺失".into()))?;
        let result = self
            .inner
            .read_runtime_version(&value, ext)
            .and_then(|bytes| {
                sc_executor::RuntimeVersion::decode_all(&mut bytes.as_slice())
                    .map_err(|e| e.to_string())
            });
        versions.insert(code.hash.clone(), result.clone());
        result.map_err(sc_executor::error::Error::Other)
    }
}

impl sp_core::traits::CodeExecutor for Executor {
    type Error = sc_executor::error::Error;

    fn call(
        &self,
        ext: &mut dyn sp_core::traits::Externalities,
        code: &sp_core::traits::RuntimeCode,
        method: &str,
        data: &[u8],
        context: sp_core::traits::CallContext,
    ) -> (Result<Vec<u8>, Self::Error>, bool) {
        // Metadata 两个标准接口只由代码和API参数决定。历史查询复用完整结果，
        // 不以历史版本的轮询挤出当前运行时；其它执行和交易结果绝不缓存。
        let key = match (method, data.len()) {
            ("Metadata_metadata", 0) | ("Metadata_metadata_at_version", 4) => {
                Some((code.hash.clone(), method.to_owned(), data.to_vec()))
            }
            _ => None,
        };
        let mut metadata = if key.is_some() {
            match self.metadata.lock() {
                Ok(cache) => Some(cache),
                Err(_) => {
                    return (
                        Err(sc_executor::error::Error::Other(
                            "Runtime元数据缓存不可用".into(),
                        )),
                        false,
                    )
                }
            }
        } else {
            None
        };
        if let Some(value) = key
            .as_ref()
            .and_then(|key| metadata.as_ref().and_then(|cache| cache.get(key)))
        {
            return (Ok(value.clone()), false);
        }
        if let Err(error) = self.prepare(ext, code) {
            return (Err(sc_executor::error::Error::Other(error)), false);
        }
        let result = self.inner.call(ext, code, method, data, context);
        if let (Some(cache), Some(key), Ok(bytes)) = (metadata.as_mut(), key, &result.0) {
            // 不支持版本返回的 None 同样由代码决定，仍复用，避免历史版本协商反复准备。
            cache.insert(key, bytes.clone());
        }
        result
    }
}
