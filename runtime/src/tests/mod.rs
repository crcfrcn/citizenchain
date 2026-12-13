//! Runtime 单元测试模块及共享测试导入。

#![cfg(test)]
// runtime 测试夹具异常必须立即中止，断言式解包仅限测试模块。 / The runtime test fixtures exception must be stopped immediately, and assertions unpacking is limited to the test module.
#![allow(clippy::expect_used, clippy::unwrap_used)]

extern crate alloc;
use alloc::vec::Vec;

use super::*;
use crate::configs::is_nrc_member;
use crate::configs::*;
use crate::Destroy;
use engingcore::{CitizenIdentityReader, JointVoteResultCallback};
use entitybase::InstitutionRoleAuthorizationQuery;
use frame_support::traits::{Contains, Currency, FindAuthor};
use frame_support::{assert_noop, assert_ok};
use primitives::cid::country::country_cb::COUNTRY_CB;
use primitives::institution_asset::{InstitutionAsset, InstitutionAssetAction};
use primitives::multisig::ReservedAccountGuard;
use sp_core::{sr25519, Pair};
#[cfg(not(feature = "runtime-benchmarks"))]
use sp_runtime::traits::Hash as HashT;
use sp_runtime::{traits::IdentifyAccount, BuildStorage, MultiSigner};

mod citizen_identity;
mod citizen_pay;
mod ethereum;
mod exchange;
mod fixtures;
#[cfg(feature = "std")]
mod genesis_state;
mod golden;
mod governance;
mod metadata;
mod migrations;
mod performance;
#[cfg(feature = "std")]
mod signing;
mod transactions;
mod unit;

use fixtures::*;
