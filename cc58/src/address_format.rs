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

/// A custom address format. See also [`Cc58AddressFormatRegistry`]
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Cc58AddressFormat {
	prefix: u16,
}

/// An enumeration of unique networks.
/// Some are reserved.
impl Cc58AddressFormat {
	/// Custom constructor
	#[inline]
	pub fn custom(prefix: u16) -> Self {
		Cc58AddressFormat { prefix }
	}

	/// Address prefix used on the network
	pub const fn prefix(&self) -> u16 {
		self.prefix
	}

	/// names of all address formats
	pub fn all_names() -> &'static [&'static str] {
		&ALL_CC58_ADDRESS_FORMAT_NAMES
	}

	/// All known address formats.
	pub fn all() -> &'static [Cc58AddressFormatRegistry] {
		&ALL_CC58_ADDRESS_FORMATS
	}
}

/// Display the name of the address format (not the description).
#[cfg(feature = "std")]
impl std::fmt::Display for Cc58AddressFormat {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		if let Ok(lookup) =
			PREFIX_TO_INDEX.binary_search_by_key(&self.prefix, |(prefix, _)| *prefix)
		{
			let (_, idx) = PREFIX_TO_INDEX[lookup];
			write!(f, "{}", ALL_CC58_ADDRESS_FORMAT_NAMES[idx])
		} else {
			write!(f, "{}", self.prefix)
		}
	}
}

/// const function to convert [`Cc58AddressFormat`] to u16
pub const fn from_address_format(x: Cc58AddressFormat) -> u16 {
	x.prefix
}

impl From<Cc58AddressFormatRegistry> for Cc58AddressFormat {
	fn from(x: Cc58AddressFormatRegistry) -> Cc58AddressFormat {
		Cc58AddressFormat { prefix: x as u16 }
	}
}

impl From<u8> for Cc58AddressFormat {
	#[inline]
	fn from(x: u8) -> Cc58AddressFormat {
		Cc58AddressFormat::from(u16::from(x))
	}
}

impl From<Cc58AddressFormat> for u16 {
	#[inline]
	fn from(x: Cc58AddressFormat) -> u16 {
		from_address_format(x)
	}
}

impl From<u16> for Cc58AddressFormat {
	#[inline]
	fn from(prefix: u16) -> Cc58AddressFormat {
		Cc58AddressFormat { prefix }
	}
}

impl<'a> TryFrom<&'a str> for Cc58AddressFormat {
	type Error = ParseError;

	fn try_from(x: &'a str) -> Result<Cc58AddressFormat, Self::Error> {
		Cc58AddressFormatRegistry::try_from(x).map(|a| a.into())
	}
}

impl<'a> TryFrom<&'a str> for Cc58AddressFormatRegistry {
	type Error = ParseError;

	fn try_from(x: &'a str) -> Result<Cc58AddressFormatRegistry, Self::Error> {
		ALL_CC58_ADDRESS_FORMAT_NAMES
			.into_iter()
			.position(|n| n.eq_ignore_ascii_case(x))
			.map(|lookup| ALL_CC58_ADDRESS_FORMATS[lookup])
			.ok_or(ParseError)
	}
}

#[cfg(feature = "std")]
impl From<Cc58AddressFormat> for String {
	fn from(x: Cc58AddressFormat) -> String {
		x.to_string()
	}
}

#[cfg(feature = "std")]
impl std::str::FromStr for Cc58AddressFormatRegistry {
	type Err = ParseError;

	fn from_str(data: &str) -> Result<Self, Self::Err> {
		TryFrom::try_from(data)
	}
}
