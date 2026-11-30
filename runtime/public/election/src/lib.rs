//! 保留选举pallet的Runtime位置，当前不提供业务调用、存储或事件。 / Keep the Runtime location of the election pallet, and do not provide business calls, storage or events at present.

#![cfg_attr(not(feature = "std"), no_std)]

// Cargo库入口与FRAME定义分离，唯一公开出口保持原形状。 / The entrance of the Cargo warehouse is separated from the FRAME definition, and the only public exit remains in its original shape.
mod election;
pub use election::pallet;
pub use pallet::*;

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
