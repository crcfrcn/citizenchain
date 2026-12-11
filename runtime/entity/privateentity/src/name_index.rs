//! Indexes institution full names alongside the CID-keyed institution records.

use crate::pallet::{
    CidNumberOf, Config, Error, InstitutionNameCounts, InstitutionNameIndex, Institutions, Pallet,
};
use entitybase::InstitutionCidQuery;
use entitybase::institution_name::{self, NameKey, Scope};
use frame_support::{ensure, traits::Get, weights::Weight};
use sp_runtime::DispatchResult;

impl<T: Config> Pallet<T> {
    pub(crate) fn update_name_index(
        cid: &CidNumberOf<T>,
        old: [&[u8]; 3],
        new: [&[u8]; 3],
    ) -> DispatchResult {
        if old == new {
            return Ok(());
        }
        ensure!(
            InstitutionNameIndex::<T>::get().ready
                && T::SiblingInstitutionQuery::institution_names_ready(),
            Error::<T>::InstitutionNameIndexBuilding
        );
        let scope =
            Scope::for_cid(cid.as_slice()).map_err(|_| Error::<T>::InvalidInstitutionCode)?;
        institution_name::update_names(
            old,
            new,
            scope,
            |key| {
                InstitutionNameCounts::<T>::get(key) != 0
                    || T::SiblingInstitutionQuery::institution_name_count(key) != 0
            },
            Self::change_name_count,
        )
        .map_err(|_| Error::<T>::InstitutionNameInUse)?;
        Ok(())
    }

    fn change_name_count(key: NameKey, add: bool) {
        InstitutionNameCounts::<T>::mutate_exists(key, |count| {
            let previous = count.unwrap_or_default();
            let next = if add {
                previous.saturating_add(1)
            } else {
                previous.saturating_sub(1)
            };
            *count = (next != 0).then_some(next);
        });
    }

    /// Historic duplicates are counted, so renaming one institution cannot free the other one's name.
    /// The cursor and counts advance together in the same block; name writes wait for both indexes.
    pub(crate) fn backfill_names(remaining: Weight) -> Weight {
        let db = T::DbWeight::get();
        let base = db.reads(1).saturating_add(Weight::from_parts(0, 4096));
        let finish = db.writes(1);
        let row = db
            .reads_writes(8, 6)
            .saturating_add(Weight::from_parts(15_000_000, 32_768));
        if !base.all_lte(remaining) {
            return Weight::zero();
        }
        let mut progress = InstitutionNameIndex::<T>::get();
        if progress.ready
            || !base
                .saturating_add(finish)
                .saturating_add(row)
                .all_lte(remaining)
        {
            return base;
        }
        let mut entries = match progress.cursor.as_ref() {
            Some(cid) => Institutions::<T>::iter_from_key(cid),
            None => Institutions::<T>::iter(),
        };
        let mut used = base.saturating_add(finish);
        for _ in 0..128 {
            if !used.saturating_add(row).all_lte(remaining) {
                break;
            }
            used = used.saturating_add(row);
            let Some((cid, info)) = entries.next() else {
                progress.ready = true;
                progress.cursor = None;
                break;
            };
            if let Ok(scope) = Scope::for_cid(cid.as_slice()) {
                institution_name::index_existing_names(
                    [&info.full_name, &info.full_name_zh, &info.full_name_en],
                    scope,
                    |key| Self::change_name_count(key, true),
                );
            }
            progress.cursor = Some(cid);
        }
        InstitutionNameIndex::<T>::put(progress);
        used
    }
}
