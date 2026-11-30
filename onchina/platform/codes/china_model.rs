//! 定义省市镇及完整地址的行政区划运行模型。 / Define the administrative division operation model of provinces, cities, towns and complete addresses.

/// 镇行政区划。 / Town administrative division.
///
/// CID 公权机构名录只覆盖到镇目录。镇下面的完整地址保存在 / The CID list of public authorities only covers the town directory. The full address below the town is saved in
/// `china.sqlite.addresses` 中,不参与公权机构目录和 CID 行政区编码。 / In `china.sqlite.addresses`, it does not participate in the directory of public authorities and the CID administrative district code.

#[derive(Debug)]
pub struct TownDivision {
    pub town_name: &'static str,
    pub town_code: &'static str,
}

#[derive(Debug)]
pub struct CityDivision {
    pub city_name: &'static str,
    pub city_code: &'static str,
    pub towns: &'static [TownDivision],
}

#[derive(Debug)]
pub struct ProvinceDivision {
    pub province_name: &'static str,
    pub province_code: &'static str,
    pub cities: &'static [CityDivision],
}
