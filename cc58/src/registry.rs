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

use super::*;

/// Registered chain metadata and signature capabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct RegistryEntry {
	/// 国家记录简介。 / Country registration description.
	pub description: &'static str,
	/// Chain spec name.
	pub name: &'static str,
	/// Chain spec identifier.
	pub id: &'static str,
	/// Chain spec type.
	pub chain_type: &'static str,
	/// Peer protocol identifier.
	pub protocol_id: &'static str,
	/// Registered country properties.
	pub properties: RegistryProperties,
}

/// Country names use the same six fields as CitizenChain primitives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct CountryName {
	/// 本国语言全称。 / Native full name.
	pub full_name: &'static str,
	/// 本国语言简称。 / Native short name.
	pub short_name: &'static str,
	/// 中文全称。 / Chinese full name.
	pub full_name_zh: &'static str,
	/// 中文简称。 / Chinese short name.
	pub short_name_zh: &'static str,
	/// 英文全称。 / English full name.
	pub full_name_en: &'static str,
	/// 英文简称。 / English short name.
	pub short_name_en: &'static str,
}

/// Properties shared with the chain spec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct RegistryProperties {
	/// Two-letter country code.
	pub country_code: &'static str,
	/// Complete country names.
	pub country_name: CountryName,
	/// Registered CC58 format number.
	pub cc58_format: u16,
	/// Native token symbol, or None until determined.
	pub token_symbol: Option<&'static str>,
	/// Native ledger decimal precision, or None until available.
	pub token_decimals: Option<u8>,
	/// Frozen genesis hash.
	pub genesis_hash: Option<&'static str>,
	/// Registered signature algorithms.
	pub signature_algorithms: SignatureAlgorithms,
	/// Official website.
	pub website: &'static str,
	/// 国家链公共HTTPS RPC；未部署时为None。 / National chain public HTTPS RPC; None until deployed.
	pub rpc_url: Option<&'static str>,
}

/// Supported signatures; current chain state determines actual authorization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SignatureAlgorithms {
	/// Native transaction algorithms.
	pub transaction: &'static [&'static str],
	/// Finality algorithms.
	pub finality: &'static [&'static str],
}

include!(concat!(env!("OUT_DIR"), "/registry_gen.rs"));

#[cfg(feature = "std")]
impl std::fmt::Display for Cc58AddressFormatRegistry {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		let lookup = PREFIX_TO_INDEX
			.binary_search_by_key(&from_known_address_format(*self), |(prefix, _)| *prefix)
			.expect("always be found");
		let (_, idx) = PREFIX_TO_INDEX[lookup];
		write!(f, "{}", ALL_CC58_ADDRESS_FORMAT_NAMES[idx])
	}
}

impl TryFrom<Cc58AddressFormat> for Cc58AddressFormatRegistry {
	type Error = ParseError;

	fn try_from(x: Cc58AddressFormat) -> Result<Cc58AddressFormatRegistry, ParseError> {
		PREFIX_TO_INDEX
			.binary_search_by_key(&x.prefix(), |(prefix, _)| *prefix)
			.map(|lookup| {
				let (_, idx) = PREFIX_TO_INDEX[lookup];
				ALL_CC58_ADDRESS_FORMATS[idx]
			})
			.map_err(|_| ParseError)
	}
}

/// const function to convert [`Cc58AddressFormat`] to u16
pub const fn from_known_address_format(x: Cc58AddressFormatRegistry) -> u16 {
	x as u16
}

impl core::fmt::Debug for TokenRegistry {
	fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
		let token: Token = (*self).into();
		f.debug_struct("TokenRegistry")
			.field("name", &token.name)
			.field("decimals", &token.decimals)
			.finish()
	}
}
