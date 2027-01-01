//! 遍历用于创世机构派生的省、市、镇数据。 / Traverse province, city, and town data for genesis institutions.

pub const AREA_DATA: &[u8] = include_bytes!("area_data.bin");

/// 零拷贝读取。省、市有英文名，镇记录保留原布局。 / Read without copying. Provinces and cities include English names. Town records retain their layout.
struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    const fn u16(&mut self) -> u16 {
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        v
    }

    const fn skip(&mut self, size: usize) {
        self.pos += size;
        assert!(self.pos <= self.data.len(), "area data truncated");
    }

    const fn skip_name(&mut self) {
        let size = self.data[self.pos] as usize;
        self.skip(1 + size);
    }

    fn fixed(&mut self, n: usize) -> &'a str {
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        // 解析生成器保证的 ASCII 数据，失败即中止。 / Parse generator-validated ASCII and panic on invalid data.
        core::str::from_utf8(s).expect("area code ascii")
    }

    fn var(&mut self) -> &'a str {
        let len = self.data[self.pos] as usize;
        self.pos += 1;
        let s = &self.data[self.pos..self.pos + len];
        self.pos += len;
        core::str::from_utf8(s).expect("area name utf-8")
    }
}

/// 用于机构派生的市行政区。 / City division for institution derivation.
pub struct CityArea<'a> {
    pub province_code: &'a str,
    pub province_name: &'a str,
    pub province_name_en: &'a str,
    pub city_code: &'a str,
    pub city_name: &'a str,
    pub city_name_en: &'a str,
}

/// 用于机构派生的镇行政区。 / Town division for institution derivation.
pub struct TownArea<'a> {
    pub province_code: &'a str,
    pub province_name: &'a str,
    pub province_name_en: &'a str,
    pub city_code: &'a str,
    pub city_name: &'a str,
    pub city_name_en: &'a str,
    pub town_code: &'a str,
    pub town_name: &'a str,
}

/// 单回调遍历省、市、镇。 / Enumerate provinces, cities, and towns with one callback.
pub enum AreaItem<'a> {
    /// 省级机构取 001 市，缺省取首市。 / Provincial institutions use city 001 or the first city.
    Province {
        province_code: &'a str,
        province_name: &'a str,
        province_name_en: &'a str,
        home_city_code: &'a str,
        home_city_name: &'a str,
    },
    City(CityArea<'a>),
    Town(TownArea<'a>),
}

/// 按二进制顺序遍历，每省先发市、镇，再发省记录。 / Traverse in binary order, emitting cities and towns before their province.
pub fn for_each_area<F>(mut f: F)
where
    F: FnMut(AreaItem),
{
    let mut cur = Cursor::new(AREA_DATA);
    let province_count = cur.u16();
    for _ in 0..province_count {
        let province_code = cur.fixed(2);
        let province_name = cur.var();
        let province_name_en = cur.var();
        let city_count = cur.u16();
        let mut home_city: Option<(&str, &str)> = None;
        for _ in 0..city_count {
            let city_code = cur.fixed(3);
            let city_name = cur.var();
            let city_name_en = cur.var();
            // 优先选择市码 001，缺省使用首市。 / Prefer city 001 and fall back to the first city.
            if home_city.is_none() || city_code == "001" {
                home_city = Some((city_code, city_name));
            }
            f(AreaItem::City(CityArea {
                province_code,
                province_name,
                province_name_en,
                city_code,
                city_name,
                city_name_en,
            }));
            let town_count = cur.u16();
            for _ in 0..town_count {
                let town_code = cur.fixed(3);
                let town_name = cur.var();
                f(AreaItem::Town(TownArea {
                    province_code,
                    province_name,
                    province_name_en,
                    city_code,
                    city_name,
                    city_name_en,
                    town_code,
                    town_name,
                }));
            }
        }
        if let Some((home_code, home_name)) = home_city {
            f(AreaItem::Province {
                province_code,
                province_name,
                province_name_en,
                home_city_code: home_code,
                home_city_name: home_name,
            });
        }
    }
}

/// 省数 / Province count
pub fn area_counts() -> (u32, u32, u32) {
    let mut provinces = 0u32;
    let mut cities = 0u32;
    let mut towns = 0u32;
    for_each_area(|item| match item {
        AreaItem::Province { .. } => provinces += 1,
        AreaItem::City(_) => cities += 1,
        AreaItem::Town(_) => towns += 1,
    });
    (provinces, cities, towns)
}

// 从同一份 AREA_DATA 在编译时生成索引。 / Build indexes at compile time from the same AREA_DATA.
const CITY_INDEX: [(usize, usize); 2872] = {
    let mut result = [(0, 0); 2872];
    let mut cursor = Cursor::new(AREA_DATA);
    let provinces = cursor.u16();
    let mut province = 0;
    let mut index = 0;
    while province < provinces {
        let province_offset = cursor.pos;
        cursor.skip(2);
        cursor.skip_name();
        cursor.skip_name();
        let cities = cursor.u16();
        let mut city = 0;
        while city < cities {
            result[index] = (province_offset, cursor.pos);
            index += 1;
            cursor.skip(3);
            cursor.skip_name();
            cursor.skip_name();
            let towns = cursor.u16();
            let mut town = 0;
            while town < towns {
                cursor.skip(3);
                cursor.skip_name();
                town += 1;
            }
            city += 1;
        }
        province += 1;
    }
    assert!(index == result.len() && cursor.pos == AREA_DATA.len(), "area index mismatch");
    result
};

fn city_offsets(r5: &[u8]) -> Option<(usize, usize)> {
    if r5.len() != 5 { return None; }
    CITY_INDEX.iter().copied().find(|&(province, city)|
        AREA_DATA[province..province + 2] == r5[..2] && AREA_DATA[city..city + 3] == r5[2..])
}

/// 只遍历指定省的市级代码。 / Visit the city codes of one province.
pub fn for_province_cities(province: &[u8; 2], mut visit: impl FnMut([u8; 3])) -> bool {
    let mut found = false;
    for &(p, city) in &CITY_INDEX {
        if AREA_DATA[p..p + 2] != province[..] {
            if found { break; }
            continue;
        }
        found = true;
        visit([AREA_DATA[city], AREA_DATA[city + 1], AREA_DATA[city + 2]]);
    }
    found
}

/// 只遍历指定市的镇级代码。空辖区和不存在的市分别返回 true 和 false。
pub fn for_city_towns(r5: &[u8], mut visit: impl FnMut([u8; 3])) -> bool {
    let Some((_, city)) = city_offsets(r5) else { return false; };
    let mut cursor = Cursor { data: AREA_DATA, pos: city };
    cursor.skip(3);
    cursor.skip_name();
    cursor.skip_name();
    let count = cursor.u16();
    for _ in 0..count {
        let code = cursor.fixed(3).as_bytes();
        visit([code[0], code[1], code[2]]);
        cursor.skip_name();
    }
    true
}

pub fn town_belongs_to_city(r5: &[u8], town_code: &[u8]) -> bool {
    if town_code.len() != 3 { return false; }
    let Some((_, city)) = city_offsets(r5) else { return false; };
    let mut cursor = Cursor { data: AREA_DATA, pos: city };
    cursor.skip(3);
    cursor.skip_name();
    cursor.skip_name();
    let count = cursor.u16();
    for _ in 0..count {
        if cursor.fixed(3).as_bytes() == town_code { return true; }
        cursor.skip_name();
    }
    false
}

/// 按 R5 查找并解析命中的省市记录。 / Locate and decode the matching province and city by R5.
pub fn city_area(r5: &[u8]) -> Option<CityArea<'static>> {
    let (province, city) = city_offsets(r5)?;
    let mut province = Cursor { data: AREA_DATA, pos: province };
    let mut city = Cursor { data: AREA_DATA, pos: city };
    Some(CityArea {
        province_code: province.fixed(2), province_name: province.var(), province_name_en: province.var(),
        city_code: city.fixed(3), city_name: city.var(), city_name_en: city.var(),
    })
}
