// Copyright (C) Parity Technologies (UK) Ltd.
// This file is part of Substrate.
// SPDX-License-Identifier: GPL-3.0-or-later WITH Classpath-exception-2.0

// Substrate is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

// Substrate is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU General Public License for more details.

// You should have received a copy of the GNU General Public License
// along with Substrate. If not, see <https://www.gnu.org/licenses/>.

//! 生成和验证跨权威集的快速同步证明。
//! Utilities for generating and verifying GRANDPA warp sync proofs.

use codec::{Decode, DecodeAll, Encode};

use crate::{
    best_justification, find_scheduled_change, AuthoritySetChanges, AuthoritySetHardFork,
    BlockNumberOps, GrandpaJustification, SharedAuthoritySet,
};
use sc_client_api::{backend::TrieCacheContext, Backend as ClientBackend, StateBackend};
use genesis::core_const::{FinalityRule, FINALITY_RULE_STORAGE};
use finality_grandpa::voter_set::VoterSet;
use sc_network_sync::strategy::warp::{
    EncodedProof, VerificationResult, Verifier, WarpSyncProvider,
};
use sp_blockchain::{Backend as BlockchainBackend, HeaderBackend};
use sp_consensus_grandpa::{AuthorityList, SetId, GRANDPA_ENGINE_ID};
use sp_runtime::{
    generic::BlockId,
    traits::{Block as BlockT, Header as HeaderT, NumberFor, One, Zero},
    Justifications,
};

use std::{collections::HashMap, sync::Arc};

/// Warp proof processing error.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Decoding error.
    #[error("Failed to decode block hash: {0}.")]
    DecodeScale(#[from] codec::Error),
    /// Client backend error.
    #[error("{0}")]
    Client(#[from] sp_blockchain::Error),
    /// Invalid request data.
    #[error("{0}")]
    InvalidRequest(String),
    /// Invalid warp proof.
    #[error("{0}")]
    InvalidProof(String),
    /// Missing header or authority set change data.
    #[error("Missing required data to be able to answer request.")]
    MissingData,
}

/// The maximum size in bytes of the `WarpSyncProof`.
pub(super) const MAX_WARP_SYNC_PROOF_SIZE: usize = 8 * 1024 * 1024;

/// A proof of an authority set change.
#[derive(Decode, Encode, Debug)]
pub struct WarpSyncFragment<Block: BlockT> {
    /// The last block that the given authority set finalized. This block should contain a digest
    /// signaling an authority set change from which we can fetch the next authority set.
    pub header: Block::Header,
    /// A justification for the header above which proves its finality. In order to validate it the
    /// verifier must be aware of the authorities and set id for which the justification refers to.
    pub justification: GrandpaJustification<Block>,
}

/// An accumulated proof of multiple authority set changes.
#[derive(Decode, Encode)]
pub struct WarpSyncProof<Block: BlockT> {
    proofs: Vec<WarpSyncFragment<Block>>,
    is_finished: bool,
}

impl<Block: BlockT> WarpSyncProof<Block> {
    /// Generates a warp sync proof starting at the given block. It will generate authority set
    /// change proofs for all changes that happened from `begin` until the current authority set
    /// (capped by MAX_WARP_SYNC_PROOF_SIZE).
    fn generate<Backend>(
        backend: &Backend,
        begin: Block::Hash,
        set_changes: &AuthoritySetChanges<NumberFor<Block>>,
    ) -> Result<WarpSyncProof<Block>, Error>
    where
        Backend: ClientBackend<Block>,
    {
        // 按请求起点即时生成证明，避免缓存把不同 finalized 起点的响应混用。 / Generate certificates instantly according to the starting point of the request to avoid the cache mixing the responses of different finalized starting points.
        let blockchain = backend.blockchain();

        let begin_number = blockchain
            .block_number_from_id(&BlockId::Hash(begin))?
            .ok_or_else(|| Error::InvalidRequest("Missing start block".to_string()))?;

        if begin_number > blockchain.info().finalized_number {
            return Err(Error::InvalidRequest(
                "Start block is not finalized".to_string(),
            ));
        }

        let canon_hash = blockchain.hash(begin_number)?.expect(
            "begin number is lower than finalized number; \
			 all blocks below finalized number must have been imported; \
			 qed.",
        );

        if canon_hash != begin {
            return Err(Error::InvalidRequest(
                "Start block is not in the finalized chain".to_string(),
            ));
        }

        let mut proofs = Vec::new();
        let mut proofs_encoded_len = 0;
        let mut proof_limit_reached = false;

        let set_changes = set_changes
            .iter_from(begin_number)
            .ok_or(Error::MissingData)?;

        for (_, last_block) in set_changes {
            let hash = blockchain.block_hash_from_id(&BlockId::Number(*last_block))?
				.expect("header number comes from previously applied set changes; corresponding hash must exist in db; qed.");

            let header = blockchain
				.header(hash)?
				.expect("header hash obtained from header number exists in db; corresponding header must exist in db too; qed.");

            // the last block in a set is the one that triggers a change to the next set,
            // therefore the block must have a digest that signals the authority set change
            if find_scheduled_change::<Block>(&header).is_none() {
                // if it doesn't contain a signal for standard change then the set must have changed
                // through a forced changed, in which case we stop collecting proofs as the chain of
                // trust in authority handoffs was broken.
                break;
            }

            let justification = blockchain
                .justifications(header.hash())?
                .and_then(|just| just.into_justification(GRANDPA_ENGINE_ID))
                .ok_or_else(|| Error::MissingData)?;

            let justification = GrandpaJustification::<Block>::decode_all(&mut &justification[..])?;

            let proof = WarpSyncFragment {
                header: header.clone(),
                justification,
            };
            let proof_size = proof.encoded_size();

            // Check for the limit. We remove some bytes from the maximum size, because we're only
            // counting the size of the `WarpSyncFragment`s. The extra margin is here to leave
            // room for rest of the data (the size of the `Vec` and the boolean).
            if proofs_encoded_len + proof_size >= MAX_WARP_SYNC_PROOF_SIZE - 50 {
                proof_limit_reached = true;
                break;
            }

            proofs_encoded_len += proof_size;
            proofs.push(proof);
        }

        let is_finished = if proof_limit_reached {
            false
        } else {
            let latest_justification = best_justification(backend)?.filter(|justification| {
                // the existing best justification must be for a block higher than the
                // last authority set change. if we didn't prove any authority set
                // change then we fallback to make sure it's higher or equal to the
                // initial warp sync block.
                let limit = proofs
                    .last()
                    .map(|proof| proof.justification.target().0 + One::one())
                    .unwrap_or(begin_number);

                justification.target().0 >= limit
            });

            if let Some(latest_justification) = latest_justification {
                let header = blockchain.header(latest_justification.target().1)?
					.expect("header hash corresponds to a justification in db; must exist in db as well; qed.");

                let proof = WarpSyncFragment {
                    header,
                    justification: latest_justification,
                };

                // Check for the limit. We remove some bytes from the maximum size, because we're
                // only counting the size of the `WarpSyncFragment`s. The extra margin is here
                // to leave room for rest of the data (the size of the `Vec` and the boolean).
                if proofs_encoded_len + proof.encoded_size() >= MAX_WARP_SYNC_PROOF_SIZE - 50 {
                    false
                } else {
                    proofs.push(proof);
                    true
                }
            } else {
                true
            }
        };

        let final_outcome = WarpSyncProof {
            proofs,
            is_finished,
        };
        debug_assert!(final_outcome.encoded_size() <= MAX_WARP_SYNC_PROOF_SIZE);
        Ok(final_outcome)
    }

    /// Verifies the warp sync proof starting at the given set id and with the given authorities.
    /// Verification stops when either the proof is exhausted or finality for the target header can
    /// be proven. If the proof is valid the new set id and authorities is returned.
    fn verify(
        &self,
        set_id: SetId,
        authorities: AuthorityList,
        mut rule: FinalityRule,
        hard_forks: &HashMap<(Block::Hash, NumberFor<Block>), (SetId, AuthorityList)>,
    ) -> Result<(SetId, AuthorityList, FinalityRule), Error>
    where
        NumberFor<Block>: BlockNumberOps,
    {
        let mut current_set_id = set_id;
        let mut current_authorities = authorities;

        for (fragment_num, proof) in self.proofs.iter().enumerate() {
            let hash = proof.header.hash();
            let number = *proof.header.number();

            if let Some((set_id, list)) = hard_forks.get(&(hash, number)) {
                current_set_id = *set_id;
                current_authorities = list.clone();
            } else {
                let voters = VoterSet::new(current_authorities.iter().cloned())
                    .ok_or_else(|| Error::InvalidProof("invalid authorities".into()))?;
                proof
                    .justification
                    .verify_rule(current_set_id, &voters, rule)
                    .map_err(|err| Error::InvalidProof(err.to_string()))?;

                if proof.justification.target().1 != hash {
                    return Err(Error::InvalidProof(
                        "Mismatch between header and justification".to_owned(),
                    ));
                }

                let announced = FinalityRule::announced(proof.header.digest())
                    .map_err(|error| Error::InvalidProof(error.into()))?;
                if let Some(scheduled_change) = find_scheduled_change::<Block>(&proof.header) {
                    if let Some(next) = announced {
                        if !rule.successors(next) || !scheduled_change.delay.is_zero()
                            || scheduled_change.next_authorities.len() != 44
                            || scheduled_change.next_authorities.iter().any(|(_, weight)| *weight != 1)
                            || VoterSet::new(scheduled_change.next_authorities.iter().cloned())
                                .is_none_or(|voters| voters.len().get() != 44)
                        {
                            return Err(Error::InvalidProof("invalid finality rule transition".into()));
                        }
                        rule = next;
                    }
                    current_authorities = scheduled_change.next_authorities;
                    current_set_id += 1;
                } else if announced.is_some() || fragment_num != self.proofs.len() - 1 || !self.is_finished {
                    // Only the last fragment of the last proof message is allowed to be missing the
                    // authority set change.
                    return Err(Error::InvalidProof(
                        "Header is missing authority set change digest".to_string(),
                    ));
                }
            }
        }
        Ok((current_set_id, current_authorities, rule))
    }
}

/// Implements network API for warp sync.
pub struct NetworkProvider<Block: BlockT, Backend: ClientBackend<Block>>
where
    NumberFor<Block>: BlockNumberOps,
{
    backend: Arc<Backend>,
    authority_set: SharedAuthoritySet<Block::Hash, NumberFor<Block>>,
    hard_forks: HashMap<(Block::Hash, NumberFor<Block>), (SetId, AuthorityList)>,
}

impl<Block: BlockT, Backend: ClientBackend<Block>> NetworkProvider<Block, Backend>
where
    NumberFor<Block>: BlockNumberOps,
{
    /// Create a new instance for a given backend and authority set.
    pub fn new(
        backend: Arc<Backend>,
        authority_set: SharedAuthoritySet<Block::Hash, NumberFor<Block>>,
        hard_forks: Vec<AuthoritySetHardFork<Block>>,
    ) -> Self {
        NetworkProvider {
            backend,
            authority_set,
            hard_forks: hard_forks
                .into_iter()
                .map(|fork| (fork.block, (fork.set_id, fork.authorities)))
                .collect(),
        }
    }
}

/// GRANDPA warp sync 验证器状态。 / GRANDPA warp sync validator status.
struct VerifierState<Block: BlockT> {
    set_id: SetId,
    authorities: AuthorityList,
    next_proof_context: Block::Hash,
    rule: Option<FinalityRule>,
}

/// GRANDPA warp sync 验证器。 / GRANDPA warp sync validator.
struct GrandpaVerifier<Block: BlockT> {
    state: VerifierState<Block>,
    hard_forks: HashMap<(Block::Hash, NumberFor<Block>), (SetId, AuthorityList)>,
    eras_synced: u64,
}

impl<Block: BlockT> Verifier<Block> for GrandpaVerifier<Block>
where
    NumberFor<Block>: BlockNumberOps,
{
    fn verify(
        &mut self,
        proof: &EncodedProof,
    ) -> Result<VerificationResult<Block>, Box<dyn std::error::Error + Send + Sync>> {
        let EncodedProof(proof) = proof;
        let proof = WarpSyncProof::<Block>::decode_all(&mut proof.as_slice())
            .map_err(|error| format!("Proof decoding error: {:?}", error))?;
        let last_header = proof
            .proofs
            .last()
            .map(|proof| proof.header.clone())
            .ok_or_else(|| "Empty proof".to_string())?;

        let (current_set_id, current_authorities) =
            (self.state.set_id, self.state.authorities.clone());
        let rule = self.state.rule.ok_or("missing finalized GRANDPA rule context")?;
        let (next_set_id, next_authorities, rule) = proof
            .verify(current_set_id, current_authorities, rule, &self.hard_forks)
            .map_err(Box::new)?;

        self.state = VerifierState {
            set_id: next_set_id,
            authorities: next_authorities,
            next_proof_context: last_header.hash(),
            rule: Some(rule),
        };
        self.eras_synced += proof.proofs.len() as u64;

        let justifications = proof
            .proofs
            .into_iter()
            .map(|proof| {
                let justifications =
                    Justifications::new(vec![(GRANDPA_ENGINE_ID, proof.justification.encode())]);
                (proof.header, justifications)
            })
            .collect::<Vec<_>>();

        if proof.is_finished {
            Ok(VerificationResult::Complete(last_header, justifications))
        } else {
            Ok(VerificationResult::Partial(justifications))
        }
    }

    fn next_proof_context(&self) -> Block::Hash {
        self.state.next_proof_context
    }

    fn status(&self) -> Option<String> {
        Some(format!("{} eras synced", self.eras_synced))
    }
}

impl<Block: BlockT, Backend: ClientBackend<Block>> WarpSyncProvider<Block>
    for NetworkProvider<Block, Backend>
where
    NumberFor<Block>: BlockNumberOps,
{
    fn generate(
        &self,
        start: Block::Hash,
    ) -> Result<EncodedProof, Box<dyn std::error::Error + Send + Sync>> {
        let proof = WarpSyncProof::<Block>::generate(
            &*self.backend,
            start,
            &self.authority_set.authority_set_changes(),
        )
        .map_err(Box::new)?;
        Ok(EncodedProof(proof.encode()))
    }

    fn create_verifier(&self) -> Box<dyn Verifier<Block>> {
        let authority_set = self.authority_set.inner();
        let info = self.backend.blockchain().info();
        let rule = self.backend.state_at(info.finalized_hash, TrieCacheContext::Untrusted)
            .ok().and_then(|state| state.storage(FINALITY_RULE_STORAGE).ok())
            .and_then(|value| match value {
                Some(bytes) => FinalityRule::decode_all(&mut bytes.as_slice()).ok(),
                None => Some(FinalityRule::Standard),
            });
        Box::new(GrandpaVerifier {
            state: VerifierState {
                set_id: authority_set.set_id,
                authorities: authority_set.current_authorities.clone(),
                next_proof_context: info.finalized_hash,
                rule,
            },
            hard_forks: self.hard_forks.clone(),
            eras_synced: 0,
        })
    }
}#[cfg(test)]
#[path = "../tests/warp.rs"]
mod tests;
