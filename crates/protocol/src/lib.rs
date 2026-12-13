//! 签名与 QR_V1 协议。 / Signing and QR_V1 protocol.

#![cfg_attr(not(any(feature = "registry", feature = "transport")), no_std)]

#[cfg(feature = "signing")]
extern crate alloc;

#[cfg(feature = "registry")]
pub mod qr;
#[cfg(feature = "registry")]
pub mod registry;
#[cfg(any(feature = "registry", feature = "signing", feature = "transport"))]
pub mod sign;
#[cfg(feature = "transport")]
pub mod transport;

#[cfg(feature = "registry")]
pub use qr as codec;
#[cfg(feature = "registry")]
pub use qr as decision;
#[cfg(feature = "registry")]
pub use registry as export;
#[cfg(feature = "transport")]
pub use transport::wasm;

#[cfg(feature = "registry")]
pub use qr::{
    b64_to_prefixed_hex, bytes_to_b64, public_key_b64, validate_qr_value, CodecError,
    SignDecision, SignNormal, SignReject, PUBLIC_KEY_BYTES, QR_V1,
    SIGNATURE_BYTES,
};
#[cfg(feature = "registry")]
pub use sign::{
    decode_node_deploy_intent, encode_node_deploy_intent, node_deploy_signing_preimage,
    NodeDeployIntent, NodeDeployKind, NODE_DEPLOY_SIGNING_DOMAIN,
};
#[cfg(feature = "registry")]
pub use registry::{
    action_by_code, action_by_key, field_label_zh, kind_by_code, kinds, reject_reason_zh,
    ActionEntry, ActionKind, FieldEntry, QrFieldConstraint, QrFieldEntry, QrKindEntry,
    RegistryError, RejectReasonEntry, SigningCategory,
};
