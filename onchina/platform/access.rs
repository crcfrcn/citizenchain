// Institution and registry access rules.

#[cfg(test)]
include!("tests/access.rs");

// 导出按机构行政层级派生的可见范围规则。 / Export the visible range rules derived from the administrative level of the institution.

pub mod rules {
    //! 按管理员机构和行政层级计算数据可见范围，核对注册局权限。 / Calculate the visible range of data according to the administrator and administrative level, and check the authority of the registry.

    use crate::api_error;
    use crate::authentication::login::AdminAuthContext;
    use axum::http::StatusCode;

    /// 登录管理员可见的数据范围。 / The data range visible to the login administrator.
    #[derive(Debug, Clone)]
    pub struct VisibleScope {
        /// 非注册局只允许访问本机构；不能用同市关系替代机构归属。 / Non-registration bureaus are only allowed to access this institution; the affiliation of the institution cannot be replaced by the same city relationship.
        pub institution_cid_number: Option<String>,
        /// 全国可见(NATIONAL 档);为 true 时 `includes_province` 恒真,不看 provinces。 / National visible (NATIONAL file); when it is true, `includes_province` is always true, not looking at provinces.
        pub nationwide: bool,
        /// 可见省份列表。空 vec 表示无可见省(非全国时即无可见范围)。 / You can see the list of provinces. Empty vec means no visible province (no visible range when it is not nationwide).
        pub provinces: Vec<String>,
        /// 可见城市列表。空 vec 表示"不限市"(全国/省级)。 / You can see the list of cities. Empty vec means "unlimited city" (national/provincial).
        pub cities: Vec<String>,
        /// 可见镇列表。空 vec 表示"不限镇"(全国/省级/市级)。 / You can see the list of towns. Empty vec means "unlimited town" (national/provincial/municipal level).
        pub towns: Vec<String>,
        /// 注册局范围是否具备办理条件；本机构专属写入仍由业务与链上岗位授权。 / Whether the scope of the registry meets the processing conditions; the exclusive entry of the institution is still authorized by the business and on-chain positions.
        pub can_write: bool,
        /// 进入 tab 时是否跳过省份列表直接进入详情(省级及以下锁定本省)。 / When entering the tab, whether to skip the list of provinces and go directly to the details (provincial and below pinned provinces).
        /// 前端 tab 跳级预留:VisibleScope 暂不序列化,当前后端不读,留待 UI 接线。 / Front-end tab jump reservation: VisibleScope is not serialized for the time being, and the current back-end is not read, leaving for UI wiring.
        #[allow(dead_code)]
        pub skip_province_list: bool,
        /// 进入 tab 时是否跳过市列表(市级及以下锁定本市)。 / Whether to skip the city list when entering the tab (pinned city at the municipal level and below).
        #[allow(dead_code)]
        pub skip_city_list: bool,
        /// 进入 tab 时是否跳过镇列表(镇级锁定本镇)。 / Whether to skip the town list when entering the tab (town-level pinned this town).
        #[allow(dead_code)]
        pub skip_town_list: bool,
        /// 锁定的省名称(省级及以下进入时自动填)。 / The name of the province of pinned (automatically filled in when entering at the provincial level and below).
        pub locked_province_name: Option<String>,
        /// 锁定的市名称(市级及以下进入时自动填)。 / The city name of pinned (automatically filled in when entering at the municipal level and below).
        pub locked_city_name: Option<String>,
        /// 锁定的镇名称(镇级进入时自动填)。 / The town name of pinned (fill in automatically when the town level enters).
        pub locked_town_name: Option<String>,
    }

    impl VisibleScope {
        /// 全国:不限省/市/镇,可写。 / Nationwide: not limited to provinces/cities/towns, can be written.
        pub fn national() -> Self {
            Self {
                institution_cid_number: None,
                nationwide: true,
                provinces: vec![],
                cities: vec![],
                towns: vec![],
                can_write: true,
                skip_province_list: false,
                skip_city_list: false,
                skip_town_list: false,
                locked_province_name: None,
                locked_city_name: None,
                locked_town_name: None,
            }
        }

        /// 省级:只看本省,所有市,可写。 / Provincial level: only look at the province, all cities, can be written.
        pub fn province(province_name: String) -> Self {
            Self {
                institution_cid_number: None,
                nationwide: false,
                provinces: vec![province_name.clone()],
                cities: vec![],
                towns: vec![],
                can_write: true,
                skip_province_list: true,
                skip_city_list: false,
                skip_town_list: false,
                locked_province_name: Some(province_name),
                locked_city_name: None,
                locked_town_name: None,
            }
        }

        /// 市级:只看本市,所有镇,可写。 / Municipal level: Only look at the city, all towns, can be written.
        pub fn city(province_name: String, city_name: String) -> Self {
            Self {
                institution_cid_number: None,
                nationwide: false,
                provinces: vec![province_name.clone()],
                cities: vec![city_name.clone()],
                towns: vec![],
                can_write: true,
                skip_province_list: true,
                skip_city_list: true,
                skip_town_list: false,
                locked_province_name: Some(province_name),
                locked_city_name: Some(city_name),
                locked_town_name: None,
            }
        }

        /// 镇级:只看本镇,可写。 / Town level: only look at the town, you can write.
        pub fn town(province_name: String, city_name: String, town_name: String) -> Self {
            Self {
                institution_cid_number: None,
                nationwide: false,
                provinces: vec![province_name.clone()],
                cities: vec![city_name.clone()],
                towns: vec![town_name.clone()],
                can_write: true,
                skip_province_list: true,
                skip_city_list: true,
                skip_town_list: true,
                locked_province_name: Some(province_name),
                locked_city_name: Some(city_name),
                locked_town_name: Some(town_name),
            }
        }

        /// 空范围。缺省域代表登录投影错误,调用方应优先拒绝请求。 / Empty range. The missing province represents a login projection error, and the caller should reject the request first.
        pub fn empty() -> Self {
            Self {
                institution_cid_number: None,
                nationwide: false,
                provinces: vec![],
                cities: vec![],
                towns: vec![],
                can_write: false,
                skip_province_list: false,
                skip_city_list: false,
                skip_town_list: false,
                locked_province_name: None,
                locked_city_name: None,
                locked_town_name: None,
            }
        }

        /// 本机构范围不授予注册局地理办理权；专属链业务另走自身岗位授权。 / The scope of this institution does not grant the geographical processing right of the registry; the exclusive chain business is authorized by its own position.
        pub fn own(cid_number: &str) -> Self {
            let mut scope = Self::empty();
            scope.institution_cid_number = Some(cid_number.to_string());
            scope
        }

        pub fn includes_institution(&self, cid: &str, province: &str, city: &str, town: &str) -> bool {
            if let Some(own) = &self.institution_cid_number {
                return !own.is_empty() && own == cid;
            }
            self.includes_province(province) && self.includes_city(city) && self.includes_town(town)
        }

        /// 判断某省是否在范围内。全国范围恒真。 / Judge whether a province is within range. Nationwide Hengzhen.
        pub fn includes_province(&self, province: &str) -> bool {
            self.nationwide || self.provinces.iter().any(|p| p == province)
        }

        pub fn select_province<'a>(&'a self, requested: Option<&'a str>) -> Option<&'a str> {
            let province = requested.map(str::trim).filter(|name| !name.is_empty())
                .or(self.locked_province_name.as_deref())?;
            self.includes_province(province).then_some(province)
        }

        /// 判断某市是否在范围内。cities 为空时视为"不限市"。 / Judge whether a city is within the scope. When cities are empty, they are regarded as "unlimited cities".
        pub fn includes_city(&self, city: &str) -> bool {
            self.cities.is_empty() || self.cities.iter().any(|c| c == city)
        }

        /// 判断某镇是否在范围内。两种"不限"放行:scope 的 towns 为空(全国/省/市档)、 / Judge whether a town is within range. Two types of "unlimited" release: the towns of scope are empty (national/provincial/city file),
        /// 或记录本身无镇维度(town 空,如手动创建机构 town_code 恒空)。镇级管理员因此只排除 / Or record itself without town dimension (town empty, such as manually creating agency town_code constant empty). Therefore, the township administrator only excludes
        /// "明确标记在其他镇"的记录(对账目录里的镇级机构),不会被无镇维度记录误锁。 / Records of "clearly marked in other towns" (town-level institutions in the reconciliation catalog) will not be mistakenly locked by non-town dimension records.
        pub fn includes_town(&self, town: &str) -> bool {
            self.towns.is_empty() || town.trim().is_empty() || self.towns.iter().any(|t| t == town)
        }
    }

    /// 根据登录管理员上下文派生 VisibleScope。 / Derive VisibleScope according to the context of the login administrator.
    ///
    /// Tier1 创世注册局(FRG)的 admin_level 虽为 NATIONAL,但其管理员按省分区 / Although the admin_level of Tier1 Genesis Registry (FRG) is NATIONAL, its administrators are divided by province.
    /// (每节点单省,省作用域来自节点 env / 链上省组),故先于 admin_level 经 `is_tier1_registry` / (Each node is single province, and the province scope comes from the node env / on-chain province group), so before admin_level through `is_tier1_registry`
    /// 谓词特判为省级范围。注册局按行政层级收窄；其余机构只返回准确机构范围。 / Predicates are specially judged to be provincial-level. The registry is narrowed according to the administrative hierarchy; the rest of the institutions only return to the exact scope of institutions.
    /// 任一档缺必要 scope 字段返回空范围,不制造伪行政区参与查询。 / If any file lacks the necessary scope field, it will return to an empty range, and do not create pseudo-administricts to participate in the query.
    pub fn get_visible_scope(ctx: &AdminAuthContext) -> VisibleScope {
        if !crate::chain_runtime::is_tier1_registry(&ctx.institution_code)
            && !crate::chain_runtime::is_subordinate_registry(&ctx.institution_code)
        {
            return VisibleScope::own(&ctx.institution_cid_number);
        }
        if crate::chain_runtime::is_tier1_registry(&ctx.institution_code) {
            let provinces = ctx.province_names();
            return match provinces.as_slice() {
                [] => VisibleScope::empty(),
                [province] => VisibleScope::province(province.clone()),
                _ => VisibleScope { provinces, can_write: true, ..VisibleScope::empty() },
            };
        }
        match ctx.admin_level.as_deref() {
            Some("NATIONAL") => VisibleScope::national(),
            Some("PROVINCE") => ctx
                .scope_province_name
                .clone()
                .map(VisibleScope::province)
                .unwrap_or_else(VisibleScope::empty),
            Some("CITY") => scope_city_or_empty(ctx),
            Some("TOWN") => {
                let (Some(province), Some(city), Some(town)) = (
                    ctx.scope_province_name.clone(),
                    ctx.scope_city_name.clone(),
                    ctx.scope_town_name.clone(),
                ) else {
                    return VisibleScope::empty();
                };
                VisibleScope::town(province, city, town)
            }
            // 私权法人/非法人(无 admin_level):暂沿用本市范围;精确"仅本机构"范围留 admin 泛化卡。 / Private legal person/unincorporated person (no admin_level): Temporarily use the scope of the city; leave the admin generalized card within the scope of "only this institution".
            None => scope_city_or_empty(ctx),
            // 防御性兜底:admin_level_label_for 只产出 NATIONAL/PROVINCE/CITY/TOWN 或 None(均已覆盖), / Defensive fallback: admin_level_label_for returns only NATIONAL, PROVINCE, CITY, TOWN, or None, all of which are already covered,
            // 出现未知层级一律 fail-closed 空范围。 / If there is an unknown level, all fail-closed empty range.
            _ => VisibleScope::empty(),
        }
    }

    fn scope_city_or_empty(ctx: &AdminAuthContext) -> VisibleScope {
        let (Some(province), Some(city)) =
            (ctx.scope_province_name.clone(), ctx.scope_city_name.clone())
        else {
            return VisibleScope::empty();
        };
        VisibleScope::city(province, city)
    }

    #[cfg(test)]
    mod tests {
        access_tests!(authorization_rules);
    }

    // 共用原注册局资格检查，检查条件及错误保持。 / Share the qualification inspection of the original registry, and maintain the inspection conditions and errors.
    pub fn ensure_registry_admin(
        ctx: &crate::authentication::login::AdminAuthContext,
    ) -> Result<(), axum::response::Response> {
        if crate::chain_runtime::is_tier1_registry(&ctx.institution_code)
            || crate::chain_runtime::is_subordinate_registry(&ctx.institution_code)
        {
            Ok(())
        } else {
            Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "只有注册局管理员可以办理该业务",
            ))
        }
    }
}

pub use rules::get_visible_scope;
