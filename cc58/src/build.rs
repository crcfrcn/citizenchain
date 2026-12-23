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

//! 从CC58国家登记表生成Rust公开接口。 / Generate Rust interfaces from the CC58 country registry.
use proc_macro2::Ident;
use quote::{format_ident, quote};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use unicode_xid::UnicodeXID;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Registry {
	#[serde(rename = "schema")]
	_schema: serde_json::Value,
	registry: Vec<ChainEntry>,
	reserved_prefixes: Vec<u16>,
	allocation_start: u16,
	allocation_end: u16,
	retired_prefixes: Vec<u16>,
}

// 字段次序也是登记合同的一部分；Rust 单独构建同样拒绝乱序。 / Field order is part of the registry contract, including standalone Rust builds.
fn fields(value: &serde_json::Value, expected: &[&str]) -> Result<(), String> {
	if !value
		.as_object()
		.is_some_and(|object| object.keys().map(String::as_str).eq(expected.iter().copied()))
	{
		return Err("Invalid CC58 fields".into());
	}
	Ok(())
}

fn entry_fields(row: &serde_json::Value) -> Result<(), String> {
	fields(row, &["description", "name", "id", "chainType", "protocolId", "properties"])?;
	let properties = &row["properties"];
	fields(
		properties,
		&[
			"countryCode",
			"countryName",
			"cc58Format",
			"tokenSymbol",
			"tokenDecimals",
			"genesisHash",
			"signatureAlgorithms",
			"website",
			"rpcUrl",
		],
	)?;
	fields(
		&properties["countryName"],
		&[
			"full_name",
			"short_name",
			"full_name_zh",
			"short_name_zh",
			"full_name_en",
			"short_name_en",
		],
	)?;
	fields(&properties["signatureAlgorithms"], &["transaction", "finality"])
}

fn schema_text(value: &serde_json::Value) -> bool {
	match value {
		serde_json::Value::Object(object) => object.values().all(schema_text),
		serde_json::Value::String(text) => {
			let parts: Vec<_> = text.split(" / ").collect();
			parts.len() == 2 && parts.iter().all(|part| !part.trim().is_empty())
		},
		_ => false,
	}
}

fn structure(json: &str) -> Result<(), String> {
	let value: serde_json::Value =
		serde_json::from_str(json).map_err(|e| format!("json parsing error: {e}"))?;
	fields(
		&value,
		&[
			"schema",
			"registry",
			"reservedPrefixes",
			"allocationStart",
			"allocationEnd",
			"retiredPrefixes",
		],
	)?;
	entry_fields(&value["schema"])?;
	if !schema_text(&value["schema"]) {
		return Err("Invalid CC58 schema".into());
	}
	for row in value["registry"].as_array().ok_or("Invalid CC58 registry")? {
		entry_fields(row)?;
	}
	Ok(())
}

fn is_valid_rust_identifier(id: &str) -> Result<(), String> {
	let mut chars = id.chars();
	if !chars.next().is_some_and(|c| c.is_xid_start()) || !chars.all(|c| c.is_xid_continue()) {
		return Err(format!("Invalid Rust identifier: {id}"));
	}
	Ok(())
}

fn text(value: &str) -> bool {
	!value.is_empty() && !value.chars().any(char::is_whitespace)
}

fn identifier(value: &str) -> bool {
	value.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
		&& value.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
		&& !value.ends_with('-')
		&& !value.contains("--")
}

impl Registry {
	fn validate(self) -> Result<(Vec<ChainEntry>, Vec<TokenType>), String> {
		if self.allocation_start != 1
			|| self.allocation_end != 2027
			|| self.reserved_prefixes != [0]
		{
			return Err("CC58 range must be 1–2027; 0 is forbidden".into());
		}
		let mut tokens = BTreeMap::<String, TokenType>::new();
		let mut countries = BTreeSet::new();
		let (mut formats, mut ids, mut hashes, mut variants, mut symbols) =
			(BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
		for row in &self.registry {
			let names = &row.properties.country_name;
			if [&names.full_name, &names.short_name, &names.full_name_zh, &names.short_name_zh,
				&names.full_name_en, &names.short_name_en].iter().any(|value|
					value.trim().is_empty() || value.trim() != value.as_str() || value.chars().any(|c| c.is_control() || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))) {
				return Err("Invalid complete country names".into());
			}
			let parts: Vec<_> = row._description.split(" / ").collect();
			if parts.len() != 2 || parts.iter().any(|part| part.trim().is_empty()) {
				return Err("Invalid bilingual description".into());
			}
			let p = &row.properties;
			// 所有国家使用同一命名标准；protocolId等于已唯一的id。 / Every country follows one naming standard; protocolId equals the already unique id.
			let expected_id = format!("citizenchain-{}", p.country_code.to_ascii_lowercase());
			if row.name != format!("CitizenChain{}", p.country_code)
				|| row.id != expected_id
				|| row.protocol_id != row.id
			{
				return Err("CC58 name, id and protocolId must match countryCode".into());
			}
			if !text(&row.name)
				|| !identifier(&row.id)
				|| !identifier(&row.protocol_id)
				|| !["Live", "Development", "Local"].contains(&row.chain_type.as_str())
				|| row.properties.country_code.len() != 2
				|| !row.properties.country_code.bytes().all(|c| c.is_ascii_uppercase())
				|| row.properties.genesis_hash.as_ref().is_some_and(|hash| {
					hash.len() != 66
						|| !hash.starts_with("0x")
						|| !hash[2..]
							.bytes()
							.all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
				}) || !text(&row.properties.website)
				|| !row.properties.website.starts_with("https://")
				|| p.rpc_url.as_ref().is_some_and(|url| !text(url) || !url.starts_with("https://") || url.len() <= 8)
			{
				return Err("Invalid CC58 chain identity".into());
			}
			if !(1..=2027).contains(&p.cc58_format)
				|| p.token_symbol.as_ref().is_some_and(|symbol| !text(symbol))
			{
				return Err("Invalid CC58 properties".into());
			}
			for algorithms in [
				&row.properties.signature_algorithms.transaction,
				&row.properties.signature_algorithms.finality,
			] {
				if algorithms.is_empty()
					|| algorithms.iter().any(|a| !identifier(a))
					|| algorithms.iter().collect::<BTreeSet<_>>().len() != algorithms.len()
				{
					return Err("Invalid CC58 signature algorithms".into());
				}
			}
			if (p.cc58_format == 2027) != (row.id == "citizenchain-cn")
				|| (row.id == "citizenchain-cn"
					&& (row.properties.genesis_hash.is_none()
						|| row.name != "CitizenChainCN"
						|| row.properties.country_code != "CN"
						|| row.protocol_id != row.id
						|| p.token_symbol.as_deref() != Some("GMB")
						|| p.token_decimals != Some(2)))
			{
				return Err("CitizenChainCN must retain its registered identity and 2027".into());
			}
			if !countries.insert(p.country_code.clone())
				|| !formats.insert(p.cc58_format)
				|| !ids.insert(row.id.clone())
				|| row
					.properties
					.genesis_hash
					.as_ref()
					.is_some_and(|hash| !hashes.insert(hash.clone()))
				|| !variants.insert(row.variant_name())
			{
				return Err("Duplicate CC58 identity".into());
			}
			is_valid_rust_identifier(&row.variant_name())?;
			if let Some(symbol) = &p.token_symbol {
				is_valid_rust_identifier(&inflector::cases::pascalcase::to_pascal_case(symbol))?;
				if !symbols.insert(symbol.clone()) {
					return Err("Duplicate tokenSymbol".into());
				}
			}
			if let (Some(symbol), Some(decimals)) = (&p.token_symbol, p.token_decimals) {
				tokens.insert(
					symbol.clone(),
					TokenType { symbol: symbol.clone(), decimals, chains: vec![row.name.clone()] },
				);
			}
		}
		if !ids.contains("citizenchain-cn") {
			return Err("CitizenChainCN is required".into());
		}
		let mut issued: Vec<_> = formats
			.into_iter()
			.filter(|p| *p != 2027)
			.chain(self.retired_prefixes.iter().copied())
			.collect();
		issued.sort_unstable();
		if issued.iter().enumerate().any(|(i, p)| usize::from(*p) != i + 1 || *p >= 2027) {
			return Err(
				"CC58 formats must be consecutive from 1; retired formats stay occupied".into()
			);
		}
		Ok((self.registry, tokens.into_values().collect()))
	}
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChainEntry {
	#[serde(rename = "description")]
	_description: String,
	name: String,
	id: String,
	chain_type: String,
	protocol_id: String,
	properties: EntryProperties,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EntryProperties {
	country_code: String,
	country_name: CountryName,
	cc58_format: u16,
	#[serde(deserialize_with = "Option::deserialize")]
	token_symbol: Option<String>,
	#[serde(deserialize_with = "Option::deserialize")]
	token_decimals: Option<u8>,
	#[serde(deserialize_with = "Option::deserialize")]
	genesis_hash: Option<String>,
	signature_algorithms: EntryAlgorithms,
	website: String,
	#[serde(deserialize_with = "Option::deserialize")]
	rpc_url: Option<String>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct CountryName {
	full_name: String,
	short_name: String,
	full_name_zh: String,
	short_name_zh: String,
	full_name_en: String,
	short_name_en: String,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct EntryAlgorithms {
	transaction: Vec<String>,
	finality: Vec<String>,
}

impl ChainEntry {
	fn variant_name(&self) -> String {
		format!("{}Account", inflector::cases::pascalcase::to_pascal_case(&self.id))
	}

	fn tokens(&self) -> impl Iterator<Item = Ident> + '_ {
		self.properties
			.token_symbol
			.as_ref()
			.filter(|_| self.properties.token_decimals.is_some())
			.map(|symbol| token_symbol_to_variant(symbol))
			.into_iter()
	}

	fn definition(&self) -> proc_macro2::TokenStream {
		let Self { _description, name, id, chain_type, protocol_id, .. } = self;
		let EntryProperties {
			country_code,
			country_name,
			cc58_format,
			token_symbol,
			token_decimals,
			genesis_hash,
			signature_algorithms,
			website,
			rpc_url,
		} = &self.properties;
		let EntryAlgorithms { transaction, finality } = signature_algorithms;
		let CountryName {
			full_name,
			short_name,
			full_name_zh,
			short_name_zh,
			full_name_en,
			short_name_en,
		} = country_name;
		let genesis_hash =
			genesis_hash.as_ref().map_or_else(|| quote!(None), |hash| quote!(Some(#hash)));
		let rpc_url = rpc_url.as_ref().map_or_else(|| quote!(None), |url| quote!(Some(#url)));
		let token_symbol = token_symbol
			.as_ref()
			.map_or_else(|| quote!(None), |symbol| quote!(Some(#symbol)));
		let token_decimals =
			token_decimals.map_or_else(|| quote!(None), |decimals| quote!(Some(#decimals)));
		quote! {
			RegistryEntry {
				description: #_description,
				name: #name, id: #id, chain_type: #chain_type, protocol_id: #protocol_id,
				properties: RegistryProperties { country_code: #country_code,
				country_name: CountryName { full_name: #full_name, short_name: #short_name, full_name_zh: #full_name_zh, short_name_zh: #short_name_zh, full_name_en: #full_name_en, short_name_en: #short_name_en },
				cc58_format: #cc58_format, token_symbol: #token_symbol, token_decimals: #token_decimals, genesis_hash: #genesis_hash,
				signature_algorithms: SignatureAlgorithms { transaction: &[#(#transaction),*], finality: &[#(#finality),*] },
				website: #website, rpc_url: #rpc_url, },
			}
		}
	}
}

fn token_symbol_to_variant(symbol: &str) -> Ident {
	format_ident!("{}", inflector::cases::pascalcase::to_pascal_case(symbol))
}

struct TokenType {
	symbol: String,
	decimals: u8,
	chains: Vec<String>,
}

impl TokenType {
	fn doc_string(&self) -> String {
		format!("{} token used on {}", self.symbol, self.chains.join(", "))
	}
}

fn consecutive_runs(data: &[u16]) -> (Vec<u16>, Vec<u16>) {
	let mut slice_start = data.first().copied().unwrap_or(0);
	let (mut starts, mut ends) = (Vec::new(), Vec::new());
	for i in 1..data.len() {
		if data[i - 1] + 1 != data[i] {
			starts.push(slice_start);
			ends.push(data[i - 1]);
			slice_start = data[i];
		}
	}
	if !data.is_empty() {
		starts.push(slice_start);
		ends.push(data[data.len() - 1]);
	}
	(starts, ends)
}

fn create_cc58(json: &str) -> Result<proc_macro2::TokenStream, String> {
	structure(json)?;
	let registry: Registry =
		serde_json::from_str(json).map_err(|e| format!("json parsing error: {}", e))?;

	let retired_prefixes = registry.retired_prefixes.clone();
	let (mut accounts, tokens) = registry.validate()?;

	// Keep string lookup and complete entries sorted by chain id.
	accounts.sort_by_key(|a| a.id.clone());

	// Variables to insert into quote template:
	let identifier: Vec<_> =
		accounts.iter().map(|r| format_ident!("{}", r.variant_name())).collect();

	let count = accounts.len();
	let prefix: Vec<_> = accounts.iter().map(|r| r.properties.cc58_format).collect();

	let name = accounts.iter().map(|r| r.id.clone());
	let desc = accounts.iter().map(|r| format!("{} - <{}>", r.name, r.properties.website));
	let entries = accounts.iter().map(ChainEntry::definition);
	let indices = 0..count;

	let mut prefix_to_idx: Vec<_> = prefix.iter().enumerate().map(|(a, b)| (b, a)).collect();
	prefix_to_idx.sort_by_key(|(prefix, _)| *prefix);
	let prefix_to_idx = prefix_to_idx.iter().map(|(prefix, idx)| quote! { (#prefix, #idx) });

	let ident_to_tokens: Vec<_> = accounts
		.iter()
		.map(|r| {
			let t = r.tokens();
			quote! { #( TokenRegistry::#t ,)* }
		})
		.collect();

	// Format reservations do not register other networks.
	let reserved_prefixes = [0u16];

	let mut ordered_prefixes =
		accounts.iter().map(|i| i.properties.cc58_format).collect::<Vec<_>>();
	ordered_prefixes.sort_unstable();
	let (prefix_starts, prefix_ends) = consecutive_runs(ordered_prefixes.as_slice());

	let token_defs: Vec<_> = tokens.iter().map(|t| token_symbol_to_variant(&t.symbol)).collect();
	let token_names = tokens.iter().map(|t| t.symbol.to_owned());
	let token_docs = tokens.iter().map(|t| t.doc_string());
	let token_decimals = tokens.iter().map(|t| t.decimals);

	Ok(quote! {
		/// Entries sorted by chain id.
		pub static REGISTRY: [RegistryEntry; #count] = [#(#entries),*];
		/// Permanently retired CC58 numbers; never reassigned.
		pub const RETIRED_PREFIXES: &[u16] = &[#(#retired_prefixes),*];
		/// A registered CC58 format number.
		#[non_exhaustive]
		#[repr(u16)]
		#[derive(Copy, Clone, PartialEq, Eq, Debug)]
		pub enum Cc58AddressFormatRegistry {
			#(#[doc = #desc] #identifier = #prefix),*,
		}

		/// All non-custom address formats (Sorted by chain id)
		pub(crate) static ALL_CC58_ADDRESS_FORMATS: [Cc58AddressFormatRegistry; #count] = [
			 #(Cc58AddressFormatRegistry::#identifier),*,
		];

		/// Names of all address formats (Sorted by chain id)
		pub(crate) static ALL_CC58_ADDRESS_FORMAT_NAMES: [&str; #count] = [
			#(#name),*,
		];

		/// (Sorted) prefixes to index of ALL_CC58_ADDRESS_FORMATS
		pub(crate) static PREFIX_TO_INDEX: [(u16, usize); #count] = [
			#(#prefix_to_idx),*,
		];

		impl Cc58AddressFormatRegistry {
			/// Complete registration for this address format.
			pub fn entry(&self) -> &'static RegistryEntry {
				match self {
					#(Cc58AddressFormatRegistry::#identifier => &REGISTRY[#indices],)*
				}
			}

			/// Tokens with confirmed native precision used on the given network.
			pub fn tokens(&self) -> &'static[TokenRegistry] {
				match self {
					#(Cc58AddressFormatRegistry::#identifier => &[#ident_to_tokens],)*
				}
			}

		}

		impl Cc58AddressFormat {
			/// Network/AddressType is reserved for future use.
			pub fn is_reserved(&self) -> bool {
				self.prefix() > 2027 || matches!(self.prefix(), #(#reserved_prefixes)|*)
			}

			/// A custom format is one that is not already known.
			pub fn is_custom(&self) -> bool {
				// A match is faster than bin search
				// as most hits will be in the first group.
				!matches!(self.prefix(), #(#prefix_starts..=#prefix_ends)|*)
			}
		}

		/// List of well-known tokens used on some network in the ecosystem.
		#[non_exhaustive]
		#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
		pub enum TokenRegistry {
			#(#[doc = #token_docs]
			#token_defs,)*
		}

		impl From<TokenRegistry> for Token {
			fn from(x: TokenRegistry) -> Self {
				match x {
					#(TokenRegistry::#token_defs => Token { name: #token_names, decimals: #token_decimals },)*
				}
			}
		}
	})
}

#[cfg(not(test))]
fn main() {
	use std::{env, fs, path::Path};
	println!("cargo:rerun-if-changed=src/build.rs");
	println!("cargo:rerun-if-changed=cc58.json");

	let out_dir = env::var_os("OUT_DIR").expect("OUT_DIR should exist");

	let code = match create_cc58(include_str!("../cc58.json")) {
		Ok(result) => result.to_string(),
		Err(msg) => {
			eprintln!("failed to generate code from json: {}", &msg);
			std::process::exit(-1);
		},
	};

	let dest_path = Path::new(&out_dir).join("registry_gen.rs");
	if let Err(err) = fs::write(&dest_path, code) {
		eprintln!("failed to write generated code to {}: {}", &dest_path.display(), err);
		std::process::exit(-1);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::Value;

	fn source() -> Value {
		serde_json::from_str(include_str!("../cc58.json")).unwrap()
	}
	fn check(value: &Value) -> Result<proc_macro2::TokenStream, String> {
		create_cc58(&serde_json::to_string(value).unwrap())
	}

	#[test]
	fn complete_registry_builds() {
		assert!(check(&source()).is_ok());
	}

	#[test]
	fn public_rpc_is_required_and_nullable_until_deployment() {
		let source = source();
		assert_eq!(source["registry"][0]["properties"]["rpcUrl"], "https://nrcrpc.crcfrcn.com/");
		for value in [Value::Null, Value::String("https://rpc.example/".into())] {
			let mut changed = source.clone();
			changed["registry"][0]["properties"]["rpcUrl"] = value;
			assert!(check(&changed).is_ok());
		}
		for value in ["", "https://", "http://rpc.example/", "https://rpc. example/"] {
			let mut changed = source.clone();
			changed["registry"][0]["properties"]["rpcUrl"] = Value::String(value.into());
			assert!(check(&changed).is_err());
		}
		let mut missing = source.clone();
		missing["registry"][0]["properties"].as_object_mut().unwrap().remove("rpcUrl");
		assert!(check(&missing).is_err());
	}

	#[test]
	fn reordered_fields_are_rejected_at_every_level() {
		for pointer in [
			"",
			"/schema",
			"/schema/properties",
			"/schema/properties/countryName",
			"/schema/properties/signatureAlgorithms",
			"/registry/0",
			"/registry/0/properties",
			"/registry/0/properties/countryName",
			"/registry/0/properties/signatureAlgorithms",
		] {
			let mut value = source();
			let object = value.pointer_mut(pointer).unwrap().as_object_mut().unwrap();
			let first = object.keys().next().unwrap().clone();
			let removed = object.shift_remove(&first).unwrap();
			object.insert(first, removed);
			assert_eq!(check(&value).unwrap_err(), "Invalid CC58 fields", "{pointer}");
		}
	}

	#[test]
	fn schema_must_be_complete_and_bilingual() {
		for pointer in [
			"/schema",
			"/schema/properties/countryCode",
			"/schema/properties/countryName/full_name",
		] {
			for invalid in [
				Value::Null,
				Value::Bool(true),
				Value::String(String::new()),
				Value::String("not bilingual".into()),
			] {
				let mut value = source();
				*value.pointer_mut(pointer).unwrap() = invalid;
				assert!(check(&value).is_err(), "{pointer}");
			}
		}
		let mut value = source();
		value["schema"]["properties"]["countryName"]
			.as_object_mut()
			.unwrap()
			.shift_remove("full_name");
		assert!(check(&value).is_err());
	}

	#[test]
	fn every_country_requires_canonical_network_names() {
		for (key, bad) in [
			("name", "CitizenChain US"),
			("name", "CitizenChainCN"),
			("id", "citizenchain"),
			("id", "citizenchain-cn"),
			("protocolId", "citizenchain-cn"),
		] {
			let mut value = source();
			value["registry"][1][key] = Value::String(bad.into());
			assert_eq!(
				check(&value).unwrap_err(),
				"CC58 name, id and protocolId must match countryCode"
			);
		}
	}

	#[test]
	fn duplicate_country_is_rejected() {
		let mut value = source();
		value["registry"][2]["properties"]["countryCode"] =
			value["registry"][1]["properties"]["countryCode"].clone();
		for key in ["name", "id", "protocolId"] {
			value["registry"][2][key] = value["registry"][1][key].clone();
		}
		assert_eq!(check(&value).unwrap_err(), "Duplicate CC58 identity");
	}

	#[test]
	fn legacy_fields_incomplete_names_and_direction_marks_are_rejected() {
		let mut value = source();
		value["specification"] = Value::String("https://invalid.example/".into());
		assert!(check(&value).is_err());
		let mut value = source();
		value["registry"][0]["countryCode"] = Value::String("CN".into());
		assert!(check(&value).is_err());
		for key in [
			"full_name",
			"short_name",
			"full_name_zh",
			"short_name_zh",
			"full_name_en",
			"short_name_en",
		] {
			for invalid in ["", " ", "\u{200f}name", "name\u{202e}"] {
				let mut value = source();
				value["registry"][0]["properties"]["countryName"][key] =
					Value::String(invalid.into());
				assert_eq!(check(&value).unwrap_err(), "Invalid complete country names");
			}
		}
		let mut value = source();
		value["registry"][0]["properties"]
			.as_object_mut()
			.unwrap()
			.shift_remove("genesisHash");
		assert!(check(&value).is_err());
	}
}
