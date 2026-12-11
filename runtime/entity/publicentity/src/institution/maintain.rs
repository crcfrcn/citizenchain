//! 按登记权限更新公权机构资料和名称。 / Update the information and name of the public authority according to the registration authority.

extern crate alloc;

use alloc::vec::Vec;
use frame_support::ensure;
use sp_runtime::DispatchResult;

use crate::pallet::{self, AccountNameOf, CidNumberOf, Error, Event, Institutions, Pallet};
use crate::traits::RegistryAuthority;

/// 注册局改机构全称/简称:链是唯一真源;机构码/CID/省市码不可改故不给参数。 / The full name/abbreviation of the registration bureau: the chain is the only true source; the institution code/CID/provincial and city code cannot be changed, so the parameters are not given.
pub(crate) fn do_update_institution_info<T: pallet::Config>(
    submitter: T::AccountId,
    cid_number: CidNumberOf<T>,
    full_name: AccountNameOf<T>,
    short_name: AccountNameOf<T>,
    full_name_zh: AccountNameOf<T>,
    short_name_zh: AccountNameOf<T>,
    full_name_en: AccountNameOf<T>,
    short_name_en: AccountNameOf<T>,
    actor_cid_number: Vec<u8>,
    actor_role_code: Vec<u8>,
) -> DispatchResult {
    ensure!(!cid_number.is_empty(), Error::<T>::EmptyCidNumber);
    ensure!(!full_name.is_empty(), Error::<T>::EmptyAccountName);
    ensure!(!short_name.is_empty(), Error::<T>::EmptyAccountName);
    ensure!(!full_name_zh.is_empty(), Error::<T>::EmptyAccountName);
    ensure!(!short_name_zh.is_empty(), Error::<T>::EmptyAccountName);
    ensure!(!full_name_en.is_empty(), Error::<T>::EmptyAccountName);
    ensure!(!short_name_en.is_empty(), Error::<T>::EmptyAccountName);


    for name in [&full_name, &short_name, &full_name_zh, &short_name_zh, &full_name_en, &short_name_en] {
        let text = core::str::from_utf8(name.as_slice()).map_err(|_| Error::<T>::EmptyAccountName)?;
        ensure!(text.trim() == text && !text.chars().any(char::is_control), Error::<T>::EmptyAccountName);
    }

    let info = Institutions::<T>::get(&cid_number).ok_or(Error::<T>::InstitutionNotFound)?;
    ensure!(
        crate::pallet::InstitutionRegistrarByCid::<T>::get(&cid_number)
            .is_some_and(|registered| registered.as_slice() == actor_cid_number.as_slice()),
        Error::<T>::RegistryAuthorityDenied
    );
    // 授权唯一真源:签名人须任职有登记权限的注册局岗位。 / The sole authorization source: the signer must hold a registrar role with registration permission.
    ensure!(
        T::RegistryAuthority::can_register_institution_origin(
            &submitter,
            actor_cid_number.as_slice(),
            actor_role_code.as_slice(),
            cid_number.as_slice(),
            info.institution_code,
        ),
        Error::<T>::RegistryAuthorityDenied
    );

    Pallet::<T>::update_name_index(
        &cid_number,
        [&info.full_name, &info.full_name_zh, &info.full_name_en],
        [&full_name, &full_name_zh, &full_name_en],
    )?;
    Institutions::<T>::mutate(&cid_number, |maybe| {
        if let Some(info) = maybe {
            info.full_name = full_name.clone();
            info.short_name = short_name.clone();
            info.full_name_zh = full_name_zh.clone();
            info.short_name_zh = short_name_zh.clone();
            info.full_name_en = full_name_en.clone();
            info.short_name_en = short_name_en.clone();

        }
    });
    Pallet::<T>::deposit_event(Event::<T>::InstitutionInfoUpdated {
        cid_number,
        full_name,
        short_name,
        full_name_zh,
        short_name_zh,
        full_name_en,
        short_name_en,
        submitter,
    });
    Ok(())
}
