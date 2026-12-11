//! 组织CID静态码表、号码生成与校验及内置机构派生。 / Organize CID static code table, number generation and verification, and built-in mechanism derivation.

#[path = "../country/mod.rs"]
pub mod country;
pub mod code;
pub mod generator;
pub mod number;
pub mod official;
pub use official as official_derive;
pub use official as official_template;
pub mod seed;
