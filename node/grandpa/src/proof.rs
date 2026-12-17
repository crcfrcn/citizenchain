// This file is part of Substrate.

// Copyright (C) Parity Technologies (UK) Ltd.
// SPDX-License-Identifier: GPL-3.0-or-later WITH Classpath-exception-2.0

// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU General Public License for more details.

// You should have received a copy of the GNU General Public License
// along with this program. If not, see <https://www.gnu.org/licenses/>.

//! 构建、校验、查询和订阅最终性证明。

use std::{
    collections::{HashMap, HashSet},
    marker::PhantomData,
    sync::Arc,
};

use codec::{Decode, DecodeAll, Encode};
use finality_grandpa::{voter_set::VoterSet, Error as GrandpaError};
use sp_blockchain::{Error as ClientError, HeaderBackend};
use sp_consensus_grandpa::AuthorityId;
use sp_runtime::traits::{Block as BlockT, Header as HeaderT, NumberFor};

use crate::{AuthorityList, Commit, Error};

/// A GRANDPA justification for block finality, it includes a commit message and
/// an ancestry proof including all headers routing all precommit target blocks
/// to the commit target block. Due to the current voting strategy the precommit
/// targets should be the same as the commit target, since honest voters don't
/// vote past authority set change blocks.
///
/// This is meant to be stored in the db and passed around the network to other
/// nodes, and are used by syncing nodes to prove authority set handoffs.
#[derive(Clone, Encode, Decode, PartialEq, Eq, Debug)]
pub struct GrandpaJustification<Block: BlockT> {
    /// The GRANDPA justification for block finality.
    pub justification: sp_consensus_grandpa::GrandpaJustification<Block::Header>,
    _block: PhantomData<Block>,
}

impl<Block: BlockT> From<sp_consensus_grandpa::GrandpaJustification<Block::Header>>
    for GrandpaJustification<Block>
{
    fn from(justification: sp_consensus_grandpa::GrandpaJustification<Block::Header>) -> Self {
        Self {
            justification,
            _block: Default::default(),
        }
    }
}

impl<Block: BlockT> Into<sp_consensus_grandpa::GrandpaJustification<Block::Header>>
    for GrandpaJustification<Block>
{
    fn into(self) -> sp_consensus_grandpa::GrandpaJustification<Block::Header> {
        self.justification
    }
}

impl<Block: BlockT> GrandpaJustification<Block> {
    /// Create a GRANDPA justification from the given commit. This method
    /// assumes the commit is valid and well-formed.
    pub fn from_commit<C>(
        client: &Arc<C>,
        round: u64,
        commit: Commit<Block::Header>,
    ) -> Result<Self, Error>
    where
        C: HeaderBackend<Block>,
    {
        let mut votes_ancestries_hashes = HashSet::new();
        let mut votes_ancestries = Vec::new();

        let error = || {
            let msg = "invalid precommits for target commit".to_string();
            Err(Error::Client(ClientError::BadJustification(msg)))
        };

        // we pick the precommit for the lowest block as the base that
        // should serve as the root block for populating ancestry (i.e.
        // collect all headers from all precommit blocks to the base)
        let (base_hash, base_number) = match commit
            .precommits
            .iter()
            .map(|signed| &signed.precommit)
            .min_by_key(|precommit| precommit.target_number)
            .map(|precommit| (precommit.target_hash, precommit.target_number))
        {
            None => return error(),
            Some(base) => base,
        };

        for signed in commit.precommits.iter() {
            let mut current_hash = signed.precommit.target_hash;
            loop {
                if current_hash == base_hash {
                    break;
                }

                match client.header(current_hash)? {
                    Some(current_header) => {
                        // NOTE: this should never happen as we pick the lowest block
                        // as base and only traverse backwards from the other blocks
                        // in the commit. but better be safe to avoid an unbound loop.
                        if *current_header.number() <= base_number {
                            return error();
                        }

                        let parent_hash = *current_header.parent_hash();
                        if votes_ancestries_hashes.insert(current_hash) {
                            votes_ancestries.push(current_header);
                        }

                        current_hash = parent_hash;
                    }
                    _ => return error(),
                }
            }
        }

        Ok(sp_consensus_grandpa::GrandpaJustification {
            round,
            commit,
            votes_ancestries,
        }
        .into())
    }

    /// Decode a GRANDPA justification and validate the commit and the votes'
    /// ancestry proofs finalize the given block.
    pub fn decode_and_verify_finalizes(
        encoded: &[u8],
        finalized_target: (Block::Hash, NumberFor<Block>),
        set_id: u64,
        voters: &VoterSet<AuthorityId>,
        rule: genesis::core_const::FinalityRule,
    ) -> Result<Self, ClientError>
    where
        NumberFor<Block>: finality_grandpa::BlockNumberOps,
    {
        let justification = GrandpaJustification::<Block>::decode_all(&mut &*encoded)
            .map_err(|_| ClientError::JustificationDecode)?;

        if (
            justification.justification.commit.target_hash,
            justification.justification.commit.target_number,
        ) != finalized_target
        {
            let msg = "invalid commit target in grandpa justification".to_string();
            Err(ClientError::BadJustification(msg))
        } else {
            justification
                .verify_rule(set_id, voters, rule)
                .map(|_| justification)
        }
    }

    /// Validate the commit and the votes' ancestry proofs.
    pub fn verify(&self, set_id: u64, authorities: &AuthorityList) -> Result<(), ClientError>
    where
        NumberFor<Block>: finality_grandpa::BlockNumberOps,
    {
        let voters = VoterSet::new(authorities.iter().cloned()).ok_or(ClientError::Consensus(
            sp_consensus::Error::InvalidAuthoritiesSet,
        ))?;

        self.verify_with_voter_set(set_id, &voters)
    }

    /// Verify with the rule authenticated by this authority set.
    pub(crate) fn verify_rule(
        &self, set_id: u64, voters: &VoterSet<AuthorityId>, rule: genesis::core_const::FinalityRule,
    ) -> Result<(), ClientError>
    where NumberFor<Block>: finality_grandpa::BlockNumberOps {
        use genesis::core_const::FinalityRule;
        if rule != FinalityRule::Single {
            return self.verify_with_voter_set(set_id, voters);
        }
        let commit = &self.justification.commit;
        let [signed] = commit.precommits.as_slice() else {
            return Err(ClientError::BadJustification("单签模式要求恰好一票".into()));
        };
        if voters.len().get() != 44 || voters.get(&signed.id).is_none()
            || signed.precommit.target_hash != commit.target_hash
            || signed.precommit.target_number != commit.target_number
            || !self.justification.votes_ancestries.is_empty()
        {
            return Err(ClientError::BadJustification("单签证明目标或权威无效".into()));
        }
        let singleton = VoterSet::new([(signed.id.clone(), 1)]).expect("one authority with weight 1");
        self.verify_with_voter_set(set_id, &singleton)
    }

    /// Validate the commit and the votes' ancestry proofs.
    pub(crate) fn verify_with_voter_set(
        &self,
        set_id: u64,
        voters: &VoterSet<AuthorityId>,
    ) -> Result<(), ClientError>
    where
        NumberFor<Block>: finality_grandpa::BlockNumberOps,
    {
        use finality_grandpa::Chain;

        let ancestry_chain = AncestryChain::<Block>::new(&self.justification.votes_ancestries);

        match finality_grandpa::validate_commit(&self.justification.commit, voters, &ancestry_chain)
        {
            Ok(ref result) if result.is_valid() => {}
            _ => {
                let msg = "invalid commit in grandpa justification".to_string();
                return Err(ClientError::BadJustification(msg));
            }
        }

        // we pick the precommit for the lowest block as the base that
        // should serve as the root block for populating ancestry (i.e.
        // collect all headers from all precommit blocks to the base)
        let base_hash = self
            .justification
            .commit
            .precommits
            .iter()
            .map(|signed| &signed.precommit)
            .min_by_key(|precommit| precommit.target_number)
            .map(|precommit| precommit.target_hash)
            .expect(
                "can only fail if precommits is empty; \
				 commit has been validated above; \
				 valid commits must include precommits; \
				 qed.",
            );

        let mut buf = Vec::new();
        let mut visited_hashes = HashSet::new();
        for signed in self.justification.commit.precommits.iter() {
            let signature_result = sp_consensus_grandpa::check_message_signature_with_buffer(
                &finality_grandpa::Message::Precommit(signed.precommit.clone()),
                &signed.id,
                &signed.signature,
                self.justification.round,
                set_id,
                &mut buf,
            );
            match signature_result {
                sp_consensus_grandpa::SignatureResult::Invalid => {
                    return Err(ClientError::BadJustification(
                        "invalid signature for precommit in grandpa justification".to_string(),
                    ))
                }
                sp_consensus_grandpa::SignatureResult::OutdatedSet => {
                    return Err(ClientError::OutdatedJustification)
                }
                sp_consensus_grandpa::SignatureResult::Valid => {}
            }

            if base_hash == signed.precommit.target_hash {
                continue;
            }

            match ancestry_chain.ancestry(base_hash, signed.precommit.target_hash) {
                Ok(route) => {
                    // ancestry starts from parent hash but the precommit target hash has been
                    // visited
                    visited_hashes.insert(signed.precommit.target_hash);
                    for hash in route {
                        visited_hashes.insert(hash);
                    }
                }
                _ => {
                    return Err(ClientError::BadJustification(
                        "invalid precommit ancestry proof in grandpa justification".to_string(),
                    ))
                }
            }
        }

        let ancestry_hashes: HashSet<_> = self
            .justification
            .votes_ancestries
            .iter()
            .map(|h: &Block::Header| h.hash())
            .collect();

        if visited_hashes != ancestry_hashes {
            return Err(ClientError::BadJustification(
                "invalid precommit ancestries in grandpa justification with unused headers"
                    .to_string(),
            ));
        }

        Ok(())
    }

    /// The target block number and hash that this justifications proves finality for.
    pub fn target(&self) -> (NumberFor<Block>, Block::Hash) {
        (
            self.justification.commit.target_number,
            self.justification.commit.target_hash,
        )
    }
}

/// A utility trait implementing `finality_grandpa::Chain` using a given set of headers.
/// This is useful when validating commits, using the given set of headers to
/// verify a valid ancestry route to the target commit block.
struct AncestryChain<Block: BlockT> {
    ancestry: HashMap<Block::Hash, Block::Header>,
}

impl<Block: BlockT> AncestryChain<Block> {
    fn new(ancestry: &[Block::Header]) -> AncestryChain<Block> {
        let ancestry: HashMap<_, _> = ancestry
            .iter()
            .cloned()
            .map(|h: Block::Header| (h.hash(), h))
            .collect();

        AncestryChain { ancestry }
    }
}

impl<Block: BlockT> finality_grandpa::Chain<Block::Hash, NumberFor<Block>> for AncestryChain<Block>
where
    NumberFor<Block>: finality_grandpa::BlockNumberOps,
{
    fn ancestry(
        &self,
        base: Block::Hash,
        block: Block::Hash,
    ) -> Result<Vec<Block::Hash>, GrandpaError> {
        let mut route = Vec::new();
        let mut current_hash = block;
        loop {
            if current_hash == base {
                break;
            }
            match self.ancestry.get(&current_hash) {
                Some(current_header) => {
                    current_hash = *current_header.parent_hash();
                    route.push(current_hash);
                }
                _ => return Err(GrandpaError::NotDescendent),
            }
        }
        route.pop(); // remove the base

        Ok(route)
    }
}

use sc_utils::notification::{NotificationSender, NotificationStream, TracingKeyStr};


/// The sending half of the Grandpa justification channel(s).
///
/// Used to send notifications about justifications generated
/// at the end of a Grandpa round.
pub type GrandpaJustificationSender<Block> = NotificationSender<GrandpaJustification<Block>>;

/// The receiving half of the Grandpa justification channel.
///
/// Used to receive notifications about justifications generated
/// at the end of a Grandpa round.
/// The `GrandpaJustificationStream` entity stores the `SharedJustificationSenders`
/// so it can be used to add more subscriptions.
pub type GrandpaJustificationStream<Block> =
    NotificationStream<GrandpaJustification<Block>, GrandpaJustificationsTracingKey>;

/// Provides tracing key for GRANDPA justifications stream.
#[derive(Clone)]
pub struct GrandpaJustificationsTracingKey;
impl TracingKeyStr for GrandpaJustificationsTracingKey {
    const TRACING_KEY: &'static str = "mpsc_grandpa_justification_notification_stream";
}

mod serving {
    //! GRANDPA block finality proof generation and check.
    //!
    //! Finality of block B is proved by providing:
    //! 1) the justification for the descendant block F;
    //! 2) headers sub-chain (B; F] if B != F;
    //! 3) proof of GRANDPA::authorities() if the set changes at block F.
    //!
    //! Since earliest possible justification is returned, the GRANDPA authorities set
    //! at the block F is guaranteed to be the same as in the block B (this is because block
    //! that enacts new GRANDPA authorities set always comes with justification). It also
    //! means that the `set_id` is the same at blocks B and F.
    //!
    //! Let U be the last finalized block known to caller. If authorities set has changed several
    //! times in the (U; F] interval, multiple finality proof fragments are returned (one for each
    //! authority set change) and they must be verified in-order.
    //!
    //! Finality proof provider can choose how to provide finality proof on its own. The incomplete
    //! finality proof (that finalizes some block C that is ancestor of the B and descendant
    //! of the U) could be returned.

    use log::{trace, warn};
    use std::sync::Arc;

    use codec::{Decode, Encode};
    use sc_client_api::backend::Backend;
    use sp_blockchain::{Backend as BlockchainBackend, HeaderBackend};
    use sp_consensus_grandpa::GRANDPA_ENGINE_ID;
    use sp_runtime::{
        generic::BlockId,
        traits::{Block as BlockT, Header as HeaderT, NumberFor, One},
    };

    use crate::{
        authorities::{AuthoritySetChangeId, AuthoritySetChanges},
        best_justification,
        proof::GrandpaJustification,
        SharedAuthoritySet, LOG_TARGET,
    };

    const MAX_UNKNOWN_HEADERS: usize = 100_000;

    /// Finality proof provider for serving network requests.
    #[derive(Clone)]
    pub struct FinalityProofProvider<BE, Block: BlockT> {
        backend: Arc<BE>,
        shared_authority_set: Option<SharedAuthoritySet<Block::Hash, NumberFor<Block>>>,
    }

    impl<B, Block> FinalityProofProvider<B, Block>
    where
        Block: BlockT,
        B: Backend<Block>,
    {
        /// Create new finality proof provider using:
        ///
        /// - backend for accessing blockchain data;
        /// - authority_provider for calling and proving runtime methods.
        /// - shared_authority_set for accessing authority set data
        pub fn new(
            backend: Arc<B>,
            shared_authority_set: Option<SharedAuthoritySet<Block::Hash, NumberFor<Block>>>,
        ) -> Self {
            FinalityProofProvider {
                backend,
                shared_authority_set,
            }
        }

        /// Create new finality proof provider for the service using:
        ///
        /// - backend for accessing blockchain data;
        /// - storage_provider, which is generally a client.
        /// - shared_authority_set for accessing authority set data
        pub fn new_for_service(
            backend: Arc<B>,
            shared_authority_set: Option<SharedAuthoritySet<Block::Hash, NumberFor<Block>>>,
        ) -> Arc<Self> {
            Arc::new(Self::new(backend, shared_authority_set))
        }
    }

    impl<B, Block> FinalityProofProvider<B, Block>
    where
        Block: BlockT,
        B: Backend<Block>,
    {
        /// Prove finality for the given block number by returning a Justification for the last block of
        /// the authority set in bytes.
        pub fn prove_finality(
            &self,
            block: NumberFor<Block>,
        ) -> Result<Option<Vec<u8>>, FinalityProofError> {
            Ok(self
                .prove_finality_proof(block, true)?
                .map(|proof| proof.encode()))
        }

        /// Prove finality for the given block number by returning a Justification for the last block of
        /// the authority set.
        ///
        /// If `collect_unknown_headers` is true, the finality proof will include all headers from the
        /// requested block until the block the justification refers to.
        pub fn prove_finality_proof(
            &self,
            block: NumberFor<Block>,
            collect_unknown_headers: bool,
        ) -> Result<Option<FinalityProof<Block::Header>>, FinalityProofError> {
            let authority_set_changes = if let Some(changes) = self
                .shared_authority_set
                .as_ref()
                .map(SharedAuthoritySet::authority_set_changes)
            {
                changes
            } else {
                return Ok(None);
            };

            prove_finality(
                &*self.backend,
                authority_set_changes,
                block,
                collect_unknown_headers,
            )
        }
    }

    /// Finality for block B is proved by providing:
    /// 1) the justification for the descendant block F;
    /// 2) headers sub-chain (B; F] if B != F;
    #[derive(Debug, PartialEq, Encode, Decode, Clone)]
    pub struct FinalityProof<Header: HeaderT> {
        /// The hash of block F for which justification is provided.
        pub block: Header::Hash,
        /// Justification of the block F.
        pub justification: Vec<u8>,
        /// The set of headers in the range (B; F] that we believe are unknown to the caller. Ordered.
        pub unknown_headers: Vec<Header>,
    }

    /// Errors occurring when trying to prove finality
    #[derive(Debug, thiserror::Error)]
    pub enum FinalityProofError {
        /// The requested block has not yet been finalized.
        #[error("Block not yet finalized")]
        BlockNotYetFinalized,
        /// The requested block is not covered by authority set changes. Likely this means the block is
        /// in the latest authority set, and the subscription API is more appropriate.
        #[error("Block not covered by authority set changes")]
        BlockNotInAuthoritySetChanges,
        /// Errors originating from the client.
        #[error(transparent)]
        Client(#[from] sp_blockchain::Error),
    }

    /// Prove finality for the given block number by returning a justification for the last block of
    /// the authority set of which the given block is part of, or a justification for the latest
    /// finalized block if the given block is part of the current authority set.
    ///
    /// If `collect_unknown_headers` is true, the finality proof will include all headers from the
    /// requested block until the block the justification refers to.
    fn prove_finality<Block, B>(
        backend: &B,
        authority_set_changes: AuthoritySetChanges<NumberFor<Block>>,
        block: NumberFor<Block>,
        collect_unknown_headers: bool,
    ) -> Result<Option<FinalityProof<Block::Header>>, FinalityProofError>
    where
        Block: BlockT,
        B: Backend<Block>,
    {
        // Early-return if we are sure that there are no blocks finalized that cover the requested
        // block.
        let finalized_number = backend.blockchain().info().finalized_number;
        if finalized_number < block {
            let err = format!(
                "Requested finality proof for descendant of #{} while we only have finalized #{}.",
                block, finalized_number,
            );
            trace!(target: LOG_TARGET, "{}", err);
            return Err(FinalityProofError::BlockNotYetFinalized);
        }

        let (justification, just_block) = match authority_set_changes.get_set_id(block) {
            AuthoritySetChangeId::Latest => {
                if let Some(justification) = best_justification(backend)?
                    .map(|j: GrandpaJustification<Block>| (j.encode(), j.target().0))
                {
                    justification
                } else {
                    trace!(
                        target: LOG_TARGET,
                        "No justification found for the latest finalized block. \
                        Returning empty proof.",
                    );
                    return Ok(None);
                }
            }
            AuthoritySetChangeId::Set(_, last_block_for_set) => {
                let last_block_for_set_id = backend
                    .blockchain()
                    .expect_block_hash_from_id(&BlockId::Number(last_block_for_set))?;
                let justification = if let Some(grandpa_justification) = backend
                    .blockchain()
                    .justifications(last_block_for_set_id)?
                    .and_then(|justifications| justifications.into_justification(GRANDPA_ENGINE_ID))
                {
                    grandpa_justification
                } else {
                    trace!(
                        target: LOG_TARGET,
                        "No justification found when making finality proof for {}. \
                        Returning empty proof.",
                        block,
                    );
                    return Ok(None);
                };
                (justification, last_block_for_set)
            }
            AuthoritySetChangeId::Unknown => {
                warn!(
                    target: LOG_TARGET,
                    "AuthoritySetChanges does not cover the requested block #{} due to missing data. \
                     You need to resync to populate AuthoritySetChanges properly.",
                    block,
                );
                return Err(FinalityProofError::BlockNotInAuthoritySetChanges);
            }
        };

        let mut headers = Vec::new();
        if collect_unknown_headers {
            // Collect all headers from the requested block until the last block of the set
            let mut current = block + One::one();
            loop {
                if current > just_block || headers.len() >= MAX_UNKNOWN_HEADERS {
                    break;
                }
                let hash = backend
                    .blockchain()
                    .expect_block_hash_from_id(&BlockId::Number(current))?;
                headers.push(backend.blockchain().expect_header(hash)?);
                current += One::one();
            }
        };

        Ok(Some(FinalityProof {
            block: backend
                .blockchain()
                .expect_block_hash_from_id(&BlockId::Number(just_block))?,
            justification,
            unknown_headers: headers,
        }))
    }#[cfg(test)]
    mod tests { include!("../tests/proof.rs"); }
}
pub use serving::{FinalityProof, FinalityProofError, FinalityProofProvider};
