//! 公共签名域、交易审阅与组装、QR_V1 编解码及传输。 / Shared signing domains, transaction review and assembly, QR_V1 codecs and transport.

#![cfg_attr(not(any(feature = "registry", feature = "transport", feature = "native-transaction")), no_std)]

#[cfg(feature = "signing")]
extern crate alloc;

#[cfg(feature = "registry")]
pub mod qr;
#[cfg(feature = "registry")]
pub mod registry;
#[cfg(any(feature = "registry", feature = "signing", feature = "transport"))]
pub mod sign;
#[cfg(feature = "native-transaction")]
pub mod transaction;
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
pub use registry::{
    action_by_code, action_by_key, field_label_zh, kind_by_code, kinds, reject_reason_zh,
    ActionEntry, ActionKind, FieldEntry, QrFieldConstraint, QrFieldEntry, QrKindEntry,
    RegistryError, RejectReasonEntry, SigningCategory,
};
