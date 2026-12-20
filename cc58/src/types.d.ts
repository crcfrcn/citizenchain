// Copyright (C) 2021-2022 Parity Technologies (UK) Ltd.
// SPDX-License-Identifier: Apache-2.0
//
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

export interface RegistryEntry {
  description: string;
  name: string;
  id: string;
  chainType: 'Live' | 'Development' | 'Local';
  protocolId: string;
  properties: {
    countryCode: string;
    countryName: CountryName;
    cc58Format: number;
    tokenSymbol: string | null;
    tokenDecimals: number | null;
    genesisHash: string | null;
    signatureAlgorithms: {
      transaction: string[];
      finality: string[];
    };
    website: string;
    /** 国家链公共HTTPS RPC；未部署时为null。 / National chain public HTTPS RPC; null until deployed. */
    rpcUrl: string | null;
  };
}

export type Registry = RegistryEntry[];

export interface CountryName {
  full_name: string;
  short_name: string;
  full_name_zh: string;
  short_name_zh: string;
  full_name_en: string;
  short_name_en: string;
}
