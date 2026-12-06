//! Atomic assignment of the original CitizenChainCN institution catalogue.

use codec::Encode;
use frame_support::{
    storage::{TransactionOutcome, unhashed, with_transaction},
    traits::OnRuntimeUpgrade,
    weights::Weight,
};
use sp_runtime::DispatchError;

use crate::{Runtime, System};

type Cid = publicentity::CidNumberOf<Runtime>;

pub(crate) const RESULT: &[u8] = b":citizenchain:genesis-registry-assignment:v1";
const GENESIS: [u8; 32] =
    hex_literal::hex!("18847a5dfd263272f2e7727836fe6582f8c4463ff48609df7b96d5e4d9dd24dd");
const CID_BYTES: usize = 26;
const PUBLIC: &[u8; 49_593 * CID_BYTES] = include_bytes!("genesis-public-cids.bin");
const PRIVATE: &[u8; CID_BYTES] = include_bytes!("genesis-private-cids.bin");

pub(crate) fn catalogue() -> impl Iterator<Item = (bool, &'static [u8])> {
    PUBLIC
        .chunks_exact(CID_BYTES)
        .map(|cid| (true, cid))
        .chain(PRIVATE.chunks_exact(CID_BYTES).map(|cid| (false, cid)))
}

pub struct GenesisRegistry;

impl GenesisRegistry {
    fn apply() -> Result<u64, DispatchError> {
        let registrar: Cid = primitives::governance_skeleton::federal_registry_institution()
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .map_err(|_| DispatchError::Other("Invalid fixed FRG CID"))?;
        if !publicentity::Institutions::<Runtime>::contains_key(&registrar) {
            return Err(DispatchError::Other("Missing fixed federal registry"));
        }
        let mut written = 0;
        for (public, bytes) in catalogue() {
            let cid: Cid = bytes
                .to_vec()
                .try_into()
                .map_err(|_| DispatchError::Other("Invalid CID in frozen genesis catalogue"))?;
            let current = if public {
                publicentity::InstitutionRegistrarByCid::<Runtime>::get(&cid)
            } else {
                privateentity::InstitutionRegistrarByCid::<Runtime>::get(&cid)
            };
            match current {
                Some(current) if current == registrar => (),
                Some(_) => return Err(DispatchError::Other("Conflicting institution registrar")),
                None => {
                    if public {
                        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(
                            &cid, &registrar,
                        );
                    } else {
                        privateentity::InstitutionRegistrarByCid::<Runtime>::insert(
                            &cid, &registrar,
                        );
                    }
                    written += 1;
                }
            }
        }
        unhashed::put_raw(RESULT, &(49_593u32, 1u32, registrar).encode());
        Ok(written)
    }
}

impl OnRuntimeUpgrade for GenesisRegistry {
    fn on_runtime_upgrade() -> Weight {
        let db = <Runtime as frame_system::Config>::DbWeight::get();
        if System::block_hash(0u32).as_bytes() != GENESIS || sp_io::storage::exists(RESULT) {
            return db.reads(2);
        }

        // The catalogue is frozen from block zero and reconciled against the finalized
        // state before release. Reading each institution body is unnecessary here.
        let writes = with_transaction(|| match Self::apply() {
            Ok(writes) => TransactionOutcome::Commit(Ok(writes)),
            Err(error) => TransactionOutcome::Rollback(Err(error)),
        })
        .expect("Atomic genesis registry assignment failed");
        // Replay will check the elapsed time and compact state proof against this charge.
        Weight::from_parts(3_000_000_000_000, 2 * 1024 * 1024)
            .saturating_add(db.reads_writes(49_597, writes + 1))
    }
}
