use std::str::FromStr;

use toml_edit::ArrayOfTables;
use toml_edit::DocumentMut;
use toml_edit::Item;
use toml_edit::Table;
use toml_edit::TomlError;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CuratedTable {
    Link,
    List,
    Variant,
}

impl CuratedTable {
    pub(crate) fn key(self) -> &'static str {
        match self {
            CuratedTable::Link => "link",
            CuratedTable::List => "list",
            CuratedTable::Variant => "variant",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct CuratedLink {
    pub(crate) app: String,
    pub(crate) package: String,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct CuratedList {
    pub(crate) title: String,
    pub(crate) apps: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum VariantPlace {
    Joins(String),
    Alone,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct CuratedVariant {
    pub(crate) package: String,
    pub(crate) place: VariantPlace,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Curated {
    pub(crate) links: Vec<CuratedLink>,
    pub(crate) lists: Vec<CuratedList>,
    pub(crate) variants: Vec<CuratedVariant>,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum CuratedError {
    #[error("the curated file is not TOML: {0}")]
    Toml(#[from] TomlError),
    #[error("`{0}` must be written as [[{0}]] entries")]
    NotEntries(&'static str),
    #[error("[[{table}]] entry {position} needs `{field}`")]
    Missing {
        table: &'static str,
        position: usize,
        field: &'static str,
    },
    #[error("[[variant]] entry {0} needs `app` or `alone = true`, not both")]
    VariantPlace(usize),
}

impl FromStr for Curated {
    type Err = CuratedError;

    fn from_str(text: &str) -> Result<Curated, CuratedError> {
        let document: DocumentMut = text.parse()?;
        let links = entries(&document, CuratedTable::Link)?
            .map(|(position, entry)| link(entry, position))
            .collect::<Result<_, CuratedError>>()?;
        let lists = entries(&document, CuratedTable::List)?
            .map(|(position, entry)| list(entry, position))
            .collect::<Result<_, CuratedError>>()?;
        let variants = entries(&document, CuratedTable::Variant)?
            .map(|(position, entry)| variant(entry, position))
            .collect::<Result<_, CuratedError>>()?;
        Ok(Curated {
            links,
            lists,
            variants,
        })
    }
}

fn entries(
    document: &DocumentMut,
    table: CuratedTable,
) -> Result<impl Iterator<Item = (usize, &Table)>, CuratedError> {
    let found = match document.get(table.key()) {
        None => None,
        Some(item) => Some(
            item.as_array_of_tables()
                .ok_or(CuratedError::NotEntries(table.key()))?,
        ),
    };
    Ok(found.into_iter().flat_map(ArrayOfTables::iter).enumerate())
}

fn text_field(
    entry: &Table,
    table: CuratedTable,
    position: usize,
    field: &'static str,
) -> Result<String, CuratedError> {
    entry
        .get(field)
        .and_then(Item::as_str)
        .map(str::to_owned)
        .ok_or(CuratedError::Missing {
            table: table.key(),
            position,
            field,
        })
}

fn link(entry: &Table, position: usize) -> Result<CuratedLink, CuratedError> {
    Ok(CuratedLink {
        app: text_field(entry, CuratedTable::Link, position, "app")?,
        package: text_field(entry, CuratedTable::Link, position, "package")?,
    })
}

fn list(entry: &Table, position: usize) -> Result<CuratedList, CuratedError> {
    let apps = entry
        .get("apps")
        .and_then(Item::as_array)
        .and_then(|apps| {
            apps.iter()
                .map(|app| app.as_str().map(str::to_owned))
                .collect()
        })
        .ok_or(CuratedError::Missing {
            table: CuratedTable::List.key(),
            position,
            field: "apps",
        })?;
    Ok(CuratedList {
        title: text_field(entry, CuratedTable::List, position, "title")?,
        apps,
    })
}

fn variant(entry: &Table, position: usize) -> Result<CuratedVariant, CuratedError> {
    let app = entry.get("app").and_then(Item::as_str);
    let alone = entry.get("alone").and_then(Item::as_bool) == Some(true);
    let place = match (app, alone) {
        (Some(app), false) => VariantPlace::Joins(app.to_owned()),
        (None, true) => VariantPlace::Alone,
        _ => return Err(CuratedError::VariantPlace(position)),
    };
    Ok(CuratedVariant {
        package: text_field(entry, CuratedTable::Variant, position, "package")?,
        place,
    })
}
