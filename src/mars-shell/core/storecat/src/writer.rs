use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::time::SystemTime;

use thiserror::Error;

use crate::app::App;
use crate::app::AppIndex;
use crate::app::Details;
use crate::app::Kind;
use crate::app::VariantFix;
use crate::category::Category;
use crate::category::is_subcategory;
use crate::layout;
use crate::layout::APP_COLD_AT;
use crate::layout::APP_COLD_LEN;
use crate::layout::APP_LEN;
use crate::layout::AUR_BUILD_SHIFT;
use crate::layout::AUR_PAD_LEN;
use crate::layout::FLAG_BRAND;
use crate::layout::FLAG_BRAND_DARK;
use crate::layout::FLAG_FULL_PAGE;
use crate::layout::FLAG_OUT_OF_DATE;
use crate::layout::FLAG_RICH;
use crate::layout::FORMAT;
use crate::layout::HEADER_LEN;
use crate::layout::LIST_ITEM_LEN;
use crate::layout::ListRef;
use crate::layout::MAGIC;
use crate::layout::NO_APP;
use crate::layout::POPULARITY_LEN;
use crate::layout::SECTION_ENTRY_LEN;
use crate::layout::Section;
use crate::layout::StrRef;
use crate::layout::VARIANT_ALONE;
use crate::layout::VARIANT_JOINS;
use crate::package::AurPackage;
use crate::package::PackagePopularity;
use crate::plain_words::sentence_case;
use crate::today::Today;

const MIN_CHIP_APPS: usize = 3;
const MIN_CHIPS: usize = 2;

pub struct Contents<'a> {
    pub built: SystemTime,
    pub apps: Vec<AppEntry<'a>>,
    pub today: Today<'a>,
    pub aur: Vec<AurPackage<'a>>,
    pub popularity: Vec<PackagePopularity<'a>>,
}

pub struct AppEntry<'a> {
    pub app: App<'a>,
    pub search: &'a str,
    pub details: Details<'a>,
}

#[derive(Debug, Error)]
pub enum WriteError {
    #[error("the {0} are not sorted by name, or a name repeats")]
    NotSorted(&'static str),
    #[error("app index {0} is past the apps")]
    UnknownApp(u32),
    #[error("a date is out of range")]
    DateOutOfRange,
    #[error("the catalog has outgrown its 32-bit offsets")]
    TooLarge,
}

pub fn write(contents: &Contents<'_>) -> Result<Vec<u8>, WriteError> {
    check_sorted("apps", contents.apps.iter().map(|entry| entry.app.id))?;
    check_sorted(
        "AUR packages",
        contents.aur.iter().map(|package| package.name),
    )?;
    check_sorted(
        "popularity rows",
        contents.popularity.iter().map(|row| row.name),
    )?;
    let mut pools = Pools::new(contents.apps.len())?;
    let search = encode_search(&mut pools, &contents.apps)?;
    let mut apps = encode_apps(&mut pools, &contents.apps)?;
    let categories = encode_categories(&mut pools, &contents.apps)?;
    let subcategories = encode_subcategories(&mut pools, &contents.apps)?;
    let today = encode_today(&mut pools, &contents.today)?;
    let aur = encode_aur(&mut pools, &contents.aur)?;
    let popularity = encode_popularity(&mut pools, &contents.popularity)?;
    let cold = encode_cold(&mut pools, &contents.apps, &mut apps)?;
    let bodies = [
        (Section::Apps, apps),
        (Section::Search, search),
        (Section::Categories, categories),
        (Section::Subcategories, subcategories),
        (Section::Today, today),
        (Section::Lists, pools.lists),
        (Section::Aur, aur),
        (Section::Popularity, popularity),
        (Section::Strings, pools.strings),
        (Section::Cold, cold),
    ];
    assemble(contents, &bodies)
}

fn check_sorted<'k>(
    list: &'static str,
    names: impl Iterator<Item = &'k str>,
) -> Result<(), WriteError> {
    if names.is_sorted_by(|earlier, later| earlier < later) {
        Ok(())
    } else {
        Err(WriteError::NotSorted(list))
    }
}

fn assemble(contents: &Contents<'_>, bodies: &[(Section, Vec<u8>)]) -> Result<Vec<u8>, WriteError> {
    use sha2::Digest;
    let mut file = Vec::new();
    file.extend_from_slice(&MAGIC);
    put_u32(&mut file, FORMAT);
    put_count(&mut file, bodies.len())?;
    put_date(&mut file, contents.built)?;
    put_count(&mut file, contents.apps.len())?;
    put_count(&mut file, contents.aur.len())?;
    put_count(&mut file, contents.popularity.len())?;
    file.resize(HEADER_LEN, 0);
    let mut offset = HEADER_LEN + bodies.len() * SECTION_ENTRY_LEN;
    for (section, body) in bodies {
        put_u32(&mut file, section.kind());
        put_count(&mut file, offset)?;
        put_count(&mut file, body.len())?;
        offset += body.len();
    }
    for (_, body) in bodies {
        file.extend_from_slice(body);
    }
    let checksum = sha2::Sha256::digest(&file);
    file.extend_from_slice(&checksum);
    Ok(file)
}

struct Pools {
    strings: Vec<u8>,
    interned: HashMap<String, StrRef>,
    lists: Vec<u8>,
    app_count: u32,
}

impl Pools {
    fn new(app_count: usize) -> Result<Pools, WriteError> {
        Ok(Pools {
            strings: Vec::new(),
            interned: HashMap::new(),
            lists: Vec::new(),
            app_count: stored_u32(app_count)?,
        })
    }

    fn text(&mut self, text: &str) -> Result<StrRef, WriteError> {
        if text.is_empty() {
            return Ok(StrRef::default());
        }
        if let Some(stored) = self.interned.get(text) {
            return Ok(*stored);
        }
        let stored = StrRef {
            offset: stored_u32(self.strings.len())?,
            len: stored_u32(text.len())?,
        };
        self.strings.extend_from_slice(text.as_bytes());
        self.interned.insert(text.to_owned(), stored);
        Ok(stored)
    }

    fn app_index(&self, app: AppIndex) -> Result<u32, WriteError> {
        if app.0 < self.app_count {
            Ok(app.0)
        } else {
            Err(WriteError::UnknownApp(app.0))
        }
    }

    fn app_list(&mut self, apps: &[AppIndex]) -> Result<ListRef, WriteError> {
        let start = stored_u32(self.lists.len() / LIST_ITEM_LEN)?;
        for app in apps {
            let stored = self.app_index(*app)?;
            put_u32(&mut self.lists, stored);
        }
        Ok(ListRef {
            start,
            count: stored_u32(apps.len())?,
        })
    }
}

fn encode_search(pools: &mut Pools, apps: &[AppEntry<'_>]) -> Result<Vec<u8>, WriteError> {
    let mut section = Vec::new();
    for entry in apps {
        put_str_ref(&mut section, pools.text(entry.search)?);
    }
    Ok(section)
}

fn encode_apps(pools: &mut Pools, apps: &[AppEntry<'_>]) -> Result<Vec<u8>, WriteError> {
    let mut section = Vec::new();
    for entry in apps {
        let app = &entry.app;
        let record_start = section.len();
        for text in [app.id, app.name, app.summary, app.package] {
            put_str_ref(&mut section, pools.text(text)?);
        }
        section.extend_from_slice(&app.icon.map(|icon| icon.0).unwrap_or_default());
        put_u32(&mut section, 0);
        section.extend_from_slice(&app.popularity.0.to_le_bytes());
        section.push(app.categories.0);
        section.push(app.source.code());
        section.push(app.link.code());
        section.push(app_flags(app));
        let (light, dark) = app
            .brand
            .map_or(([0; 3], [0; 3]), |brand| (brand.light, brand.dark));
        section.extend_from_slice(&light);
        section.extend_from_slice(&dark);
        section.resize(record_start + APP_LEN, 0);
    }
    Ok(section)
}

fn app_flags(app: &App<'_>) -> u8 {
    let mut flags = 0;
    if app.kind == Kind::Rich {
        flags |= FLAG_RICH;
    }
    if app.brand.is_some() {
        flags |= FLAG_BRAND | FLAG_BRAND_DARK;
    }
    if app.full_page {
        flags |= FLAG_FULL_PAGE;
    }
    flags
}

fn encode_categories(pools: &mut Pools, apps: &[AppEntry<'_>]) -> Result<Vec<u8>, WriteError> {
    let mut section = Vec::new();
    for category in Category::ALL {
        let mut members = Vec::new();
        for (position, entry) in apps.iter().enumerate() {
            if entry.app.categories.contains(category) {
                members.push(index_at(position)?);
            }
        }
        sort_by_popularity(apps, &mut members);
        put_list_ref(&mut section, pools.app_list(&members)?);
    }
    Ok(section)
}

fn encode_subcategories(pools: &mut Pools, apps: &[AppEntry<'_>]) -> Result<Vec<u8>, WriteError> {
    let mut section = Vec::new();
    for category in Category::ALL {
        for (id, mut members) in chips_of(apps, category)? {
            sort_by_popularity(apps, &mut members);
            put_count(&mut section, category.position())?;
            put_str_ref(&mut section, pools.text(id)?);
            put_str_ref(&mut section, pools.text(&sentence_case(id))?);
            put_list_ref(&mut section, pools.app_list(&members)?);
        }
    }
    Ok(section)
}

fn chips_of<'a>(
    apps: &[AppEntry<'a>],
    category: Category,
) -> Result<Vec<(&'a str, Vec<AppIndex>)>, WriteError> {
    let mut groups: BTreeMap<&'a str, Vec<AppIndex>> = BTreeMap::new();
    for (position, entry) in apps.iter().enumerate() {
        if !entry.app.categories.contains(category) {
            continue;
        }
        let mut subcategories: Vec<&'a str> = entry
            .details
            .categories
            .iter()
            .copied()
            .filter(|id| is_subcategory(id))
            .collect();
        subcategories.sort_unstable();
        subcategories.dedup();
        for id in subcategories {
            groups.entry(id).or_default().push(index_at(position)?);
        }
    }
    let chips: Vec<(&'a str, Vec<AppIndex>)> = groups
        .into_iter()
        .filter(|(_, members)| members.len() >= MIN_CHIP_APPS)
        .collect();
    Ok(if chips.len() >= MIN_CHIPS {
        chips
    } else {
        Vec::new()
    })
}

fn sort_by_popularity(apps: &[AppEntry<'_>], members: &mut [AppIndex]) {
    members.sort_by_key(|index| Reverse(apps[index.position()].app.popularity));
}

fn encode_today(pools: &mut Pools, today: &Today<'_>) -> Result<Vec<u8>, WriteError> {
    let mut section = Vec::new();
    let day = match today.day {
        Some(day) => pools.app_index(day)?,
        None => NO_APP,
    };
    put_u32(&mut section, day);
    put_list_ref(&mut section, pools.app_list(&today.week)?);
    put_count(&mut section, today.lists.len())?;
    for list in &today.lists {
        put_str_ref(&mut section, pools.text(list.title)?);
        put_list_ref(&mut section, pools.app_list(&list.apps)?);
    }
    put_count(&mut section, today.recent.len())?;
    for recent in &today.recent {
        put_u32(&mut section, pools.app_index(recent.app)?);
        put_str_ref(&mut section, pools.text(recent.version)?);
        put_date(&mut section, recent.date)?;
    }
    Ok(section)
}

fn encode_aur(pools: &mut Pools, packages: &[AurPackage<'_>]) -> Result<Vec<u8>, WriteError> {
    let mut section = Vec::new();
    for package in packages {
        put_str_ref(&mut section, pools.text(package.name)?);
        put_str_ref(&mut section, pools.text(package.summary)?);
        section.extend_from_slice(&package.popularity.0.to_le_bytes());
        let out_of_date = if package.out_of_date {
            FLAG_OUT_OF_DATE
        } else {
            0
        };
        section.push(out_of_date | (package.build.code() << AUR_BUILD_SHIFT));
        section.resize(section.len() + AUR_PAD_LEN, 0);
        put_u32(&mut section, package.votes);
    }
    Ok(section)
}

fn encode_popularity(
    pools: &mut Pools,
    rows: &[PackagePopularity<'_>],
) -> Result<Vec<u8>, WriteError> {
    let mut section = Vec::new();
    for row in rows {
        let record_start = section.len();
        put_str_ref(&mut section, pools.text(row.name)?);
        section.extend_from_slice(&row.popularity.0.to_le_bytes());
        section.resize(record_start + POPULARITY_LEN, 0);
    }
    Ok(section)
}

fn encode_cold(
    pools: &mut Pools,
    apps: &[AppEntry<'_>],
    app_records: &mut [u8],
) -> Result<Vec<u8>, WriteError> {
    let mut cold = Vec::new();
    for (entry, record) in apps.iter().zip(app_records.chunks_exact_mut(APP_LEN)) {
        let cold_at = stored_u32(cold.len())?.to_le_bytes();
        record[APP_COLD_AT..APP_COLD_AT + APP_COLD_LEN].copy_from_slice(&cold_at);
        encode_details(pools, &entry.details, &mut cold)?;
    }
    Ok(cold)
}

fn encode_details(
    pools: &mut Pools,
    details: &Details<'_>,
    cold: &mut Vec<u8>,
) -> Result<(), WriteError> {
    put_count(cold, details.description.len())?;
    for paragraph in &details.description {
        put_str_ref(cold, pools.text(paragraph)?);
    }
    let single = [
        details.developer,
        details.licence,
        details.homepage,
        details.desktop_id,
        details.flathub_id,
    ];
    for text in single {
        put_str_ref(cold, pools.text(text.unwrap_or_default())?);
    }
    put_count(cold, details.categories.len())?;
    for id in &details.categories {
        put_str_ref(cold, pools.text(id)?);
    }
    put_count(cold, details.screenshots.len())?;
    for screenshot in &details.screenshots {
        put_str_ref(cold, pools.text(screenshot.url)?);
        put_u32(cold, screenshot.width);
        put_u32(cold, screenshot.height);
        put_str_ref(cold, pools.text(screenshot.blurhash)?);
    }
    put_count(cold, details.releases.len())?;
    for release in &details.releases {
        put_str_ref(cold, pools.text(release.version)?);
        put_date(cold, release.date)?;
        put_str_ref(cold, pools.text(release.text)?);
    }
    put_count(cold, details.variant_fixes.len())?;
    for fix in &details.variant_fixes {
        let (kind, package) = match *fix {
            VariantFix::Joins(package) => (VARIANT_JOINS, package),
            VariantFix::Alone(package) => (VARIANT_ALONE, package),
        };
        put_u32(cold, kind);
        put_str_ref(cold, pools.text(package)?);
    }
    Ok(())
}

fn index_at(position: usize) -> Result<AppIndex, WriteError> {
    AppIndex::try_from(position).map_err(|_| WriteError::TooLarge)
}

fn stored_u32(value: usize) -> Result<u32, WriteError> {
    u32::try_from(value).map_err(|_| WriteError::TooLarge)
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_count(out: &mut Vec<u8>, count: usize) -> Result<(), WriteError> {
    put_u32(out, stored_u32(count)?);
    Ok(())
}

fn put_date(out: &mut Vec<u8>, date: SystemTime) -> Result<(), WriteError> {
    let seconds = layout::unix_seconds(date).ok_or(WriteError::DateOutOfRange)?;
    out.extend_from_slice(&seconds.to_le_bytes());
    Ok(())
}

fn put_str_ref(out: &mut Vec<u8>, text: StrRef) {
    put_u32(out, text.offset);
    put_u32(out, text.len);
}

fn put_list_ref(out: &mut Vec<u8>, list: ListRef) {
    put_u32(out, list.start);
    put_u32(out, list.count);
}
