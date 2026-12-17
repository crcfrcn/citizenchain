//! CID 码表、号码和内置机构派生。 / CID codes, numbers, and built-in institution derivation.

#[path = "../country/mod.rs"]
pub mod country;
pub mod code;
pub mod generator;
pub mod number;
pub mod official;
pub use official as official_derive;
pub use official as official_template;
pub mod seed;
