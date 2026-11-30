use std::cmp::Ordering;
use std::fs::File;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::str;
use std::time::SystemTime;

use thiserror::Error;

use crate::app::App;
use crate::app::AppIndex;
use crate::app::Brand;
use crate::app::Details;
use crate::app::IconHash;
use crate::app::Kind;
use crate::app::Link;
use crate::app::Popularity;
use crate::app::Release;
use crate::app::Screenshot;
use crate::app::Source;
use crate::app::VariantFix;
use crate::category::Categories;
use crate::category::Category;
use crate::category::Chip;
use crate::cursor::Cursor;
use crate::layout;
use crate::layout::APP_COLD_AT;
use crate::layout::APP_COLD_LEN;
use crate::layout::APP_LEN;
use crate::layout::AUR_BUILD_SHIFT;
use crate::layout::AUR_LEN;
use crate::layout::AUR_PAD_LEN;
use crate::layout::FLAG_BRAND;
use crate::layout::FLAG_BRAND_DARK;
use crate::layout::FLAG_FULL_PAGE;
use crate::layout::FLAG_OUT_OF_DATE;
use crate::layout::FLAG_RICH;
use crate::layout::FORMAT;
use crate::layout::HEADER_LEN;
use crate::layout::LIST_ITEM_LEN;
use crate::layout::LIST_REF_LEN;
use crate::layout::ListRef;
use crate::layout::MAGIC;
use crate::layout::NO_APP;
use crate::layout::POPULARITY_LEN;
use crate::layout::SECTION_ENTRY_LEN;
use crate::layout::STR_REF_LEN;
use crate::layout::SUBCATEGORY_LEN;
use crate::layout::Section;
use crate::layout::StrRef;
use crate::layout::TRAILER_LEN;
use crate::layout::VARIANT_ALONE;
use crate::layout::VARIANT_JOINS;
use crate::layout::widen;
use crate::mapping::Mapping;
use crate::package::AurBuild;
use crate::package::AurPackage;
use crate::today::Recent;
use crate::today::Today;
use crate::today::TodayList;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("reading {}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("not a catalog file")]
    NotACatalog,
    #[error("catalog format {0} is not one this Store reads")]
    UnknownFormat(u32),
    #[error("the catalog is damaged: {0}")]
    Damaged(&'static str),
    #[error("the catalog's checksum doesn't match its contents")]
    ChecksumMismatch,
}

pub fn verify(file: &[u8]) -> Result<(), CatalogError> {
    use sha2::Digest;
    let body_len = file
        .len()
        .checked_sub(TRAILER_LEN)
        .ok_or(CatalogError::NotACatalog)?;
    let (body, trailer) = file.split_at(body_len);
    if sha2::Sha256::digest(body).as_slice() == trailer {
        Ok(())
    } else {
        Err(CatalogError::ChecksumMismatch)
    }
}

#[derive(Clone, Copy)]
struct Span {
    start: usize,
    len: usize,
}

struct Sections {
    strings: Span,
    apps: Span,
    search: Span,
    categories: Span,
    subcategories: Span,
    today: Span,
    aur: Span,
    popularity: Span,
    cold: Span,
    lists: Span,
}

struct Counts {
    apps: u32,
    aur: u32,
    popularity: u32,
}

pub struct Catalog {
    file: Mapping,
    built: SystemTime,
    counts: Counts,
    sections: Sections,
}

impl Catalog {
    pub fn open(path: &Path) -> Result<Catalog, CatalogError> {
        let failed = |source| CatalogError::Io {
            path: path.to_path_buf(),
            source,
        };
        let file = File::open(path).map_err(failed)?;
        let len = file.metadata().map_err(failed)?.len();
        let len = usize::try_from(len).map_err(|_| CatalogError::NotACatalog)?;
        if len < HEADER_LEN + TRAILER_LEN {
            return Err(CatalogError::NotACatalog);
        }
        let mapping = Mapping::of_file(&file, len).map_err(failed)?;
        Catalog::from_mapping(mapping)
    }

    fn from_mapping(file: Mapping) -> Result<Catalog, CatalogError> {
        let mut header = Cursor::new(&file);
        let magic: [u8; MAGIC.len()] = header.array()?;
        if magic != MAGIC {
            return Err(CatalogError::NotACatalog);
        }
        let format = header.u32()?;
        if format != FORMAT {
            return Err(CatalogError::UnknownFormat(format));
        }
        let section_count = header.u32()?;
        let built = layout::from_unix_seconds(header.i64()?)
            .ok_or(CatalogError::Damaged("the build time is out of range"))?;
        let counts = Counts {
            apps: header.u32()?,
            aur: header.u32()?,
            popularity: header.u32()?,
        };
        let sections = Sections::read(&file, section_count)?;
        sections.check_sizes(&counts)?;
        Ok(Catalog {
            file,
            built,
            counts,
            sections,
        })
    }

    #[must_use]
    pub fn built(&self) -> SystemTime {
        self.built
    }

    #[must_use]
    pub fn app_count(&self) -> usize {
        widen(self.counts.apps)
    }

    pub fn app_indexes(&self) -> impl Iterator<Item = AppIndex> + use<> {
        (0..self.counts.apps).map(AppIndex)
    }

    pub fn app(&self, index: AppIndex) -> Result<App<'_>, CatalogError> {
        let mut fields = Cursor::new(self.record(self.sections.apps, APP_LEN, index.0)?);
        let id = self.text(fields.str_ref()?)?;
        let name = self.text(fields.str_ref()?)?;
        let summary = self.text(fields.str_ref()?)?;
        let package = self.text(fields.str_ref()?)?;
        let icon = IconHash::from_stored(fields.array()?);
        fields.skip(APP_COLD_LEN)?;
        let popularity = Popularity(fields.u16()?);
        let categories = Categories(fields.u8()?);
        let source = Source::from_code(fields.u8()?)
            .ok_or(CatalogError::Damaged("an app has an unknown source"))?;
        let link = Link::from_code(fields.u8()?)
            .ok_or(CatalogError::Damaged("an app has an unknown link"))?;
        let flags = fields.u8()?;
        let light = fields.array()?;
        let dark = fields.array()?;
        let brand = Brand {
            light,
            dark: if flags & FLAG_BRAND_DARK == 0 {
                light
            } else {
                dark
            },
        };
        Ok(App {
            id,
            name,
            summary,
            package,
            icon,
            popularity,
            categories,
            source,
            link,
            kind: if flags & FLAG_RICH == 0 {
                Kind::Bare
            } else {
                Kind::Rich
            },
            full_page: flags & FLAG_FULL_PAGE != 0,
            brand: (flags & FLAG_BRAND != 0).then_some(brand),
        })
    }

    pub fn find_app(&self, id: &str) -> Result<Option<AppIndex>, CatalogError> {
        let found = self.find_sorted(self.sections.apps, APP_LEN, self.counts.apps, id)?;
        Ok(found.map(AppIndex))
    }

    pub fn search_text(&self, index: AppIndex) -> Result<&str, CatalogError> {
        let record = self.record(self.sections.search, STR_REF_LEN, index.0)?;
        self.text(Cursor::new(record).str_ref()?)
    }

    pub fn category(&self, category: Category) -> Result<Vec<AppIndex>, CatalogError> {
        let lists = self.section(self.sections.categories);
        let at = category.position() * LIST_REF_LEN;
        self.app_list(Cursor::starting_at(lists, at).list_ref()?)
    }

    pub fn chips(&self, category: Category) -> Result<Vec<Chip<'_>>, CatalogError> {
        let records = self.section(self.sections.subcategories);
        let mut chips = Vec::new();
        for record in records.chunks_exact(SUBCATEGORY_LEN) {
            let mut fields = Cursor::new(record);
            if widen(fields.u32()?) != category.position() {
                continue;
            }
            let id = self.text(fields.str_ref()?)?;
            let name = self.text(fields.str_ref()?)?;
            let apps = self.app_list(fields.list_ref()?)?;
            chips.push(Chip { id, name, apps });
        }
        Ok(chips)
    }

    pub fn today(&self) -> Result<Today<'_>, CatalogError> {
        let mut fields = Cursor::new(self.section(self.sections.today));
        let day = match fields.u32()? {
            NO_APP => None,
            day => Some(self.app_index(day)?),
        };
        let week = self.app_list(fields.list_ref()?)?;
        let mut lists = Vec::new();
        for _ in 0..fields.u32()? {
            let title = self.text(fields.str_ref()?)?;
            lists.push(TodayList {
                title,
                apps: self.app_list(fields.list_ref()?)?,
            });
        }
        let mut recent = Vec::new();
        for _ in 0..fields.u32()? {
            recent.push(Recent {
                app: self.app_index(fields.u32()?)?,
                version: self.text(fields.str_ref()?)?,
                date: date(fields.i64()?)?,
            });
        }
        Ok(Today {
            day,
            week,
            lists,
            recent,
        })
    }

    pub fn details(&self, index: AppIndex) -> Result<Details<'_>, CatalogError> {
        let record = self.record(self.sections.apps, APP_LEN, index.0)?;
        let cold_at = widen(Cursor::starting_at(record, APP_COLD_AT).u32()?);
        let mut fields = Cursor::starting_at(self.section(self.sections.cold), cold_at);
        let mut description = Vec::new();
        for _ in 0..fields.u32()? {
            description.push(self.text(fields.str_ref()?)?);
        }
        let developer = self.optional_text(fields.str_ref()?)?;
        let licence = self.optional_text(fields.str_ref()?)?;
        let homepage = self.optional_text(fields.str_ref()?)?;
        let desktop_id = self.optional_text(fields.str_ref()?)?;
        let flathub_id = self.optional_text(fields.str_ref()?)?;
        let mut categories = Vec::new();
        for _ in 0..fields.u32()? {
            categories.push(self.text(fields.str_ref()?)?);
        }
        Ok(Details {
            description,
            developer,
            licence,
            homepage,
            desktop_id,
            flathub_id,
            categories,
            screenshots: self.screenshots(&mut fields)?,
            releases: self.releases(&mut fields)?,
            variant_fixes: self.variant_fixes(&mut fields)?,
        })
    }

    pub fn aur_packages(&self) -> impl Iterator<Item = Result<AurPackage<'_>, CatalogError>> {
        (0..self.counts.aur).map(|position| self.aur_package(position))
    }

    pub fn find_aur(&self, name: &str) -> Result<Option<AurPackage<'_>>, CatalogError> {
        self.find_sorted(self.sections.aur, AUR_LEN, self.counts.aur, name)?
            .map(|position| self.aur_package(position))
            .transpose()
    }

    pub fn popularity(&self, package: &str) -> Result<Option<Popularity>, CatalogError> {
        let section = self.sections.popularity;
        let found = self.find_sorted(section, POPULARITY_LEN, self.counts.popularity, package)?;
        let Some(position) = found else {
            return Ok(None);
        };
        let record = self.record(section, POPULARITY_LEN, position)?;
        Ok(Some(Popularity(
            Cursor::starting_at(record, STR_REF_LEN).u16()?,
        )))
    }

    fn aur_package(&self, position: u32) -> Result<AurPackage<'_>, CatalogError> {
        let mut fields = Cursor::new(self.record(self.sections.aur, AUR_LEN, position)?);
        let name = self.text(fields.str_ref()?)?;
        let summary = self.text(fields.str_ref()?)?;
        let popularity = Popularity(fields.u16()?);
        let flags = fields.u8()?;
        fields.skip(AUR_PAD_LEN)?;
        let build = AurBuild::from_code(flags >> AUR_BUILD_SHIFT)
            .ok_or(CatalogError::Damaged("an AUR package has an unknown build"))?;
        Ok(AurPackage {
            name,
            summary,
            popularity,
            votes: fields.u32()?,
            out_of_date: flags & FLAG_OUT_OF_DATE != 0,
            build,
        })
    }

    fn screenshots(&self, fields: &mut Cursor<'_>) -> Result<Vec<Screenshot<'_>>, CatalogError> {
        let mut screenshots = Vec::new();
        for _ in 0..fields.u32()? {
            screenshots.push(Screenshot {
                url: self.text(fields.str_ref()?)?,
                width: fields.u32()?,
                height: fields.u32()?,
                blurhash: self.text(fields.str_ref()?)?,
            });
        }
        Ok(screenshots)
    }

    fn releases(&self, fields: &mut Cursor<'_>) -> Result<Vec<Release<'_>>, CatalogError> {
        let mut releases = Vec::new();
        for _ in 0..fields.u32()? {
            releases.push(Release {
                version: self.text(fields.str_ref()?)?,
                date: date(fields.i64()?)?,
                text: self.text(fields.str_ref()?)?,
            });
        }
        Ok(releases)
    }

    fn variant_fixes(&self, fields: &mut Cursor<'_>) -> Result<Vec<VariantFix<'_>>, CatalogError> {
        let mut fixes = Vec::new();
        for _ in 0..fields.u32()? {
            let kind = fields.u32()?;
            let package = self.text(fields.str_ref()?)?;
            fixes.push(match kind {
                VARIANT_JOINS => VariantFix::Joins(package),
                VARIANT_ALONE => VariantFix::Alone(package),
                _ => return Err(CatalogError::Damaged("a variant fix has an unknown kind")),
            });
        }
        Ok(fixes)
    }

    fn find_sorted(
        &self,
        section: Span,
        record_len: usize,
        count: u32,
        wanted: &str,
    ) -> Result<Option<u32>, CatalogError> {
        let (mut low, mut high) = (0, count);
        while low < high {
            let middle = low + (high - low) / 2;
            let key = Cursor::new(self.record(section, record_len, middle)?).str_ref()?;
            match self.text(key)?.cmp(wanted) {
                Ordering::Less => low = middle + 1,
                Ordering::Greater => high = middle,
                Ordering::Equal => return Ok(Some(middle)),
            }
        }
        Ok(None)
    }

    fn section(&self, span: Span) -> &[u8] {
        &self.file[span.start..span.start + span.len]
    }

    fn record(&self, span: Span, record_len: usize, position: u32) -> Result<&[u8], CatalogError> {
        let start = widen(position) * record_len;
        self.section(span)
            .get(start..start + record_len)
            .ok_or(CatalogError::Damaged("a record is past its section"))
    }

    fn text(&self, at: StrRef) -> Result<&str, CatalogError> {
        let start = widen(at.offset);
        let bytes = start
            .checked_add(widen(at.len))
            .and_then(|end| self.section(self.sections.strings).get(start..end))
            .ok_or(CatalogError::Damaged("a text runs past the strings"))?;
        str::from_utf8(bytes).map_err(|_| CatalogError::Damaged("a text isn't UTF-8"))
    }

    fn optional_text(&self, at: StrRef) -> Result<Option<&str>, CatalogError> {
        if at.len == 0 {
            Ok(None)
        } else {
            self.text(at).map(Some)
        }
    }

    fn app_index(&self, stored: u32) -> Result<AppIndex, CatalogError> {
        if stored < self.counts.apps {
            Ok(AppIndex(stored))
        } else {
            Err(CatalogError::Damaged("an app index is past the apps"))
        }
    }

    fn app_list(&self, list: ListRef) -> Result<Vec<AppIndex>, CatalogError> {
        let start = widen(list.start) * LIST_ITEM_LEN;
        let mut items = Cursor::starting_at(self.section(self.sections.lists), start);
        (0..list.count)
            .map(|_| self.app_index(items.u32()?))
            .collect()
    }
}

impl Sections {
    fn read(file: &[u8], section_count: u32) -> Result<Sections, CatalogError> {
        let body_end = file.len() - TRAILER_LEN;
        let table_end = widen(section_count)
            .checked_mul(SECTION_ENTRY_LEN)
            .and_then(|table_len| table_len.checked_add(HEADER_LEN))
            .filter(|table_end| *table_end <= body_end)
            .ok_or(CatalogError::Damaged(
                "the section table runs past the file",
            ))?;
        let mut found: [Option<Span>; Section::ALL.len()] = [None; Section::ALL.len()];
        let mut table = Cursor::starting_at(&file[..table_end], HEADER_LEN);
        for _ in 0..section_count {
            let kind = table.u32()?;
            let start = widen(table.u32()?);
            let len = widen(table.u32()?);
            let fits =
                start >= table_end && start.checked_add(len).is_some_and(|end| end <= body_end);
            if !fits {
                return Err(CatalogError::Damaged("a section runs past the file"));
            }
            let Some(section) = Section::of_kind(kind) else {
                continue;
            };
            let slot = &mut found[section_slot(section)];
            if slot.replace(Span { start, len }).is_some() {
                return Err(CatalogError::Damaged("a section appears twice"));
            }
        }
        let span = |section: Section| {
            found[section_slot(section)].ok_or(CatalogError::Damaged("a section is missing"))
        };
        Ok(Sections {
            strings: span(Section::Strings)?,
            apps: span(Section::Apps)?,
            search: span(Section::Search)?,
            categories: span(Section::Categories)?,
            subcategories: span(Section::Subcategories)?,
            today: span(Section::Today)?,
            aur: span(Section::Aur)?,
            popularity: span(Section::Popularity)?,
            cold: span(Section::Cold)?,
            lists: span(Section::Lists)?,
        })
    }

    fn check_sizes(&self, counts: &Counts) -> Result<(), CatalogError> {
        let exact = [
            (self.apps, widen(counts.apps) * APP_LEN),
            (self.search, widen(counts.apps) * STR_REF_LEN),
            (self.aur, widen(counts.aur) * AUR_LEN),
            (self.popularity, widen(counts.popularity) * POPULARITY_LEN),
            (self.categories, Category::ALL.len() * LIST_REF_LEN),
        ];
        let sizes_match = exact.iter().all(|(span, len)| span.len == *len)
            && self.subcategories.len.is_multiple_of(SUBCATEGORY_LEN)
            && self.lists.len.is_multiple_of(LIST_ITEM_LEN);
        if sizes_match {
            Ok(())
        } else {
            Err(CatalogError::Damaged(
                "a section's size doesn't match its count",
            ))
        }
    }
}

fn section_slot(section: Section) -> usize {
    Section::ALL
        .iter()
        .position(|listed| *listed == section)
        .expect("every section is in Section::ALL")
}

fn date(seconds: i64) -> Result<SystemTime, CatalogError> {
    layout::from_unix_seconds(seconds).ok_or(CatalogError::Damaged("a date is out of range"))
}
