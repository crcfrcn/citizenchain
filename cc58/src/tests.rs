// Copyright (C) 2021-2022 Parity Technologies (UK) Ltd.
// SPDX-License-Identifier: Apache-2.0

// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
// 	http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

// 同一测试入口覆盖登记表生成逻辑与对外公开接口。
#[path = "build.rs"]
mod generator;

use cc58::{
	next_available_prefix, Cc58AddressFormat, Cc58AddressFormatRegistry, Token, TokenRegistry,
	CHINA_PREFIX,
};

#[test]
fn china_registration_and_allocation_are_valid() {
	let all = Cc58AddressFormat::all();
	assert!(all.contains(&Cc58AddressFormatRegistry::CitizenchainCnAccount));
	let china: Cc58AddressFormat = Cc58AddressFormatRegistry::CitizenchainCnAccount.into();
	assert_eq!(china.prefix(), CHINA_PREFIX);
	assert_eq!(CHINA_PREFIX, 2027);
	if let Some(next) = next_available_prefix() {
		assert!((1..2027).contains(&next));
		assert!(Cc58AddressFormat::custom(next).is_custom());
	}
}

#[test]
fn cc58_range_includes_46_and_47_but_excludes_zero_and_overflow() {
	for prefix in [1, 2, 5, 42, 46, 47, 100, 2026, 2027] {
		assert!(!Cc58AddressFormat::custom(prefix).is_reserved());
	}
	for prefix in [0, 2028, 16384, u16::MAX] {
		assert!(Cc58AddressFormat::custom(prefix).is_reserved());
	}
}

#[cfg(feature = "std")]
#[test]
fn names_round_trip_and_removed_names_are_rejected() {
	for name in ["citizenchain-cn", "CITIZENCHAIN-CN"] {
		let registered = Cc58AddressFormatRegistry::try_from(name).unwrap();
		assert_eq!(registered.to_string(), "citizenchain-cn");
	}
	for name in ["substrate", "polkadot", "kusama"] {
		assert!(Cc58AddressFormatRegistry::try_from(name).is_err());
	}
}

#[test]
fn china_token_uses_native_fen_precision() {
	let china = Cc58AddressFormatRegistry::CitizenchainCnAccount;
	assert_eq!(china.tokens(), &[TokenRegistry::Gmb]);
	let token: Token = china.tokens()[0].into();
	assert_eq!(token.name, "GMB");
	assert_eq!(token.decimals, 2);
}

#[cfg(feature = "std")]
#[test]
fn token_formatting_supports_native_two_decimal_currency() {
	let token: Token = TokenRegistry::Gmb.into();
	assert_eq!(format!("{}", token.amount(123)), "1.230 GMB");
	assert_eq!(format!("{:?}", token.amount(123)), "1.230 GMB (123)");
	let whole = Token { name: "UNIT", decimals: 0 };
	assert_eq!(format!("{}", whole.amount(2)), "2.000 UNIT");
}

// 以唯一登记表原文为金标，覆盖 Rust 公开模型的195条完整输出及每层顺序。 / Use the registry source as the golden for every public Rust entry and field order.
#[cfg(feature = "serde")]
#[test]
fn serialized_entries_match_the_complete_registry_in_order_and_value() {
	let source: serde_json::Value = serde_json::from_str(include_str!("../cc58.json")).unwrap();
	let rows = source["registry"].as_array().unwrap();
	assert_eq!(rows.len(), 195);
	assert_eq!(cc58::REGISTRY.len(), rows.len());
	for entry in &cc58::REGISTRY {
		let expected = rows.iter().find(|row| row["id"] == entry.id).unwrap();
		let actual = serde_json::to_value(entry).unwrap();
		// Value 相等不检查键序，比较紧凑 JSON 字节才能同时锁住层级、顺序和值。 / Compact JSON bytes lock nesting, key order and values together.
		assert_eq!(
			serde_json::to_vec(&actual).unwrap(),
			serde_json::to_vec(expected).unwrap(),
			"{}",
			entry.id
		);
		let format = Cc58AddressFormat::custom(entry.properties.cc58_format);
		assert_eq!(Cc58AddressFormatRegistry::try_from(format).unwrap().entry(), entry);
	}
}

/// 195条真实登记即国家身份金标，产品软件名不进入国家链标识。 / All real records are national identity goldens, independent of the software display name.
#[test]
fn every_country_has_canonical_network_identity() {
	for entry in cc58::REGISTRY.iter() {
		assert_eq!(entry.name, format!("CitizenChain{}", entry.properties.country_code));
		assert_eq!(
			entry.id,
			format!("citizenchain-{}", entry.properties.country_code.to_ascii_lowercase())
		);
		assert_eq!(entry.protocol_id, entry.id);
	}
}
