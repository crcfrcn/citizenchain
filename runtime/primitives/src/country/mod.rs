//! 组织内置机构常量并计算机构名称目录摘要。 / Organize the built-in institution constant and calculate the summary of the institution name directory.

pub mod area;
pub mod country_cb;
pub mod country_ch;
pub mod country_jc;
pub mod country_jy;
pub mod country_lf;
pub mod country_sf;
pub mod country_zb;
pub mod country_zf;
pub mod citizenchain;

/// 内置机构六字段名称的 runtime 指纹。 / Runtime fingerprint of all six built-in institution name fields.
pub fn builtin_institution_name_digest() -> [u8; 32] {
    let mut digest = [0x47u8; 32];
    fold_builtin_names(&mut digest, country_zf::COUNTRY_ZF);
    fold_builtin_names(&mut digest, country_lf::COUNTRY_LF);
    fold_builtin_names(&mut digest, country_sf::COUNTRY_SF);
    fold_builtin_names(&mut digest, country_jc::COUNTRY_JC);
    fold_builtin_names(&mut digest, country_jy::COUNTRY_JY);
    fold_builtin_names(&mut digest, country_cb::COUNTRY_CB);
    fold_builtin_names(&mut digest, country_ch::COUNTRY_CH);
    fold_builtin_names(
        &mut digest,
        core::slice::from_ref(&citizenchain::CITIZENCHAIN_FOUNDATION),
    );
    digest
}

sp_api::decl_runtime_apis! {
    pub trait BuiltinInstitutionNameApi {
        /// 返回当前内置机构名称指纹。 / Return the current built-in institution name fingerprint.
        fn builtin_institution_name_digest() -> [u8; 32];
    }
}

fn fold_builtin_names<T: BuiltinInstitutionName>(digest: &mut [u8; 32], items: &[T]) {
    for item in items {
        fold_names(
            digest,
            item.full_name(),
            item.short_name(),
            item.full_name_zh(),
            item.short_name_zh(),
            item.full_name_en(),
            item.short_name_en(),
        );
    }
}

fn fold_names(
    digest: &mut [u8; 32],
    full_name: &str,
    short_name: &str,
    full_name_zh: &str,
    short_name_zh: &str,
    full_name_en: &str,
    short_name_en: &str,
) {
    fold_bytes(digest, full_name.as_bytes());
    fold_bytes(digest, &[0]);
    fold_bytes(digest, short_name.as_bytes());
    fold_bytes(digest, &[1]);
    fold_bytes(digest, full_name_zh.as_bytes());
    fold_bytes(digest, &[2]);
    fold_bytes(digest, short_name_zh.as_bytes());
    fold_bytes(digest, &[3]);
    fold_bytes(digest, full_name_en.as_bytes());
    fold_bytes(digest, &[4]);
    fold_bytes(digest, short_name_en.as_bytes());
    fold_bytes(digest, &[255]);
}

fn fold_bytes(digest: &mut [u8; 32], bytes: &[u8]) {
    for (index, byte) in bytes.iter().copied().enumerate() {
        let slot = index & 31;
        let mixed = byte.wrapping_add((index as u8).wrapping_mul(17));
        digest[slot] = digest[slot]
            .wrapping_mul(31)
            .wrapping_add(mixed)
            .rotate_left(((index as u32) & 7) + 1);
        digest[(slot * 7 + 3) & 31] ^= mixed.wrapping_mul(13);
    }
}

trait BuiltinInstitutionName {
    fn full_name(&self) -> &'static str;
    fn short_name(&self) -> &'static str;
    fn full_name_zh(&self) -> &'static str;
    fn short_name_zh(&self) -> &'static str;
    fn full_name_en(&self) -> &'static str;
    fn short_name_en(&self) -> &'static str;
}

macro_rules! impl_builtin_institution_name {
    ($ty:path) => {
        impl BuiltinInstitutionName for $ty {
            fn full_name(&self) -> &'static str {
                self.full_name
            }

            fn short_name(&self) -> &'static str {
                self.short_name
            }

            fn full_name_en(&self) -> &'static str {
                self.full_name_en
            }

            fn full_name_zh(&self) -> &'static str {
                self.full_name_zh
            }

            fn short_name_zh(&self) -> &'static str {
                self.short_name_zh
            }

            fn short_name_en(&self) -> &'static str {
                self.short_name_en
            }
        }
    };
}

impl_builtin_institution_name!(country_zf::CountryZf);
impl_builtin_institution_name!(country_lf::CountryLf);
impl_builtin_institution_name!(country_sf::CountrySf);
impl_builtin_institution_name!(country_jc::CountryJc);
impl_builtin_institution_name!(country_jy::CountryJy);
impl_builtin_institution_name!(country_cb::CountryCb);
impl_builtin_institution_name!(country_ch::CountryCh);
impl_builtin_institution_name!(citizenchain::CountryCitizenChain);
