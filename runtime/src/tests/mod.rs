//! 挂载 Runtime 测试及共用导入。 / Register Runtime tests and shared imports.

#![cfg(test)]
// runtime 测试夹具异常必须立即中止，断言式解包仅限测试模块。 / The runtime test fixtures exception must be stopped immediately, and assertions unpacking is limited to the test module.
#![allow(clippy::expect_used, clippy::unwrap_used)]

extern crate alloc;
use alloc::vec::Vec;

use super::*;
use crate::configs::is_nrc_member;
use crate::configs::*;
use crate::Destroy;
use voteengine::{CitizenIdentityReader, JointVoteResultCallback};
use entitybase::accounts::{InstitutionAsset, InstitutionAssetAction};
use entitybase::InstitutionRoleAuthorizationQuery;
use frame_support::traits::{Contains, Currency, FindAuthor};
use frame_support::{assert_noop, assert_ok};
use genesis::accounts::ReservedAccountGuard;
use genesis::cid::country::country_cb::COUNTRY_CB;
use sp_core::{sr25519, Pair};
#[cfg(not(feature = "runtime-benchmarks"))]
use sp_runtime::traits::Hash as HashT;
use sp_runtime::{traits::IdentifyAccount, BuildStorage, MultiSigner};

use codec::{Decode, Encode};
use frame_support::weights::Weight;
use sp_runtime::generic;

mod citizens;
mod entities;
mod ethereum;
mod funds;
mod exchange;
#[cfg(feature = "std")]
#[path = "genesis.rs"]
mod genesis_state;
mod governance;
mod institution_cleanup;
mod metadata;
mod migrations;
mod payments;
mod performance;
mod roles;
mod setup;
#[cfg(feature = "std")]
mod signing;

use setup::*;
