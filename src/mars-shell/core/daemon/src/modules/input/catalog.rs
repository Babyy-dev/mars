use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;

use super::keyboard::Layout;

pub(super) const RULES_LIST: &str = "/usr/share/X11/xkb/rules/base.lst";
const LAYOUT_SECTION: &str = "! layout";
const VARIANT_SECTION: &str = "! variant";
const VARIANT_NAME_AFTER: &str = ": ";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct NamedLayout {
    pub layout: String,
    pub variant: String,
    pub name: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Layouts,
    Variants,
    Other,
}

struct Listed<'list> {
    layout: &'list str,
    variant: &'list str,
    name: &'list str,
}

impl Listed<'_> {
    fn is(&self, wanted: &Layout) -> bool {
        self.layout == wanted.layout && self.variant == wanted.variant
    }
}

pub(super) fn catalog(path: &Path) -> io::Result<Vec<NamedLayout>> {
    Ok(catalog_in(&fs::read_to_string(path)?))
}

pub(super) fn names(path: &Path, layouts: &[Layout]) -> io::Result<Vec<NamedLayout>> {
    Ok(names_in(&fs::read_to_string(path)?, layouts))
}

#[must_use]
pub(super) fn unnamed(layouts: &[Layout]) -> Vec<NamedLayout> {
    names_in("", layouts)
}

pub(super) fn first_unlisted(path: &Path, layouts: &[Layout]) -> io::Result<Option<Layout>> {
    Ok(first_unlisted_in(&fs::read_to_string(path)?, layouts).cloned())
}

fn listed_in(rules_list: &str) -> impl Iterator<Item = Listed<'_>> {
    let mut section = Section::Other;
    rules_list.lines().filter_map(move |line| {
        if line.starts_with('!') {
            section = match line.trim() {
                LAYOUT_SECTION => Section::Layouts,
                VARIANT_SECTION => Section::Variants,
                _ => Section::Other,
            };
            return None;
        }
        let (key, description) = line.trim().split_once(char::is_whitespace)?;
        let description = description.trim();
        match section {
            Section::Layouts => Some(Listed {
                layout: key,
                variant: "",
                name: description,
            }),
            Section::Variants => {
                description
                    .split_once(VARIANT_NAME_AFTER)
                    .map(|(layout, name)| Listed {
                        layout,
                        variant: key,
                        name,
                    })
            }
            Section::Other => None,
        }
    })
}

fn catalog_in(rules_list: &str) -> Vec<NamedLayout> {
    let mut layouts: Vec<NamedLayout> = listed_in(rules_list)
        .map(|entry| NamedLayout {
            layout: entry.layout.to_string(),
            variant: entry.variant.to_string(),
            name: entry.name.to_string(),
        })
        .collect();
    layouts.sort_by_cached_key(|entry| entry.name.to_lowercase());
    layouts
}

fn names_in(rules_list: &str, layouts: &[Layout]) -> Vec<NamedLayout> {
    let mut exact: Vec<Option<&str>> = vec![None; layouts.len()];
    let mut bare: Vec<Option<&str>> = vec![None; layouts.len()];
    for entry in listed_in(rules_list) {
        for (index, wanted) in layouts.iter().enumerate() {
            if entry.is(wanted) {
                exact[index] = exact[index].or(Some(entry.name));
            }
            if entry.layout == wanted.layout && entry.variant.is_empty() {
                bare[index] = bare[index].or(Some(entry.name));
            }
        }
    }
    layouts
        .iter()
        .zip(exact.into_iter().zip(bare))
        .map(|(layout, (exact, bare))| NamedLayout {
            layout: layout.layout.clone(),
            variant: layout.variant.clone(),
            name: exact
                .or(bare)
                .map_or_else(|| layout.layout.to_uppercase(), str::to_string),
        })
        .collect()
}

fn first_unlisted_in<'wanted>(
    rules_list: &str,
    layouts: &'wanted [Layout],
) -> Option<&'wanted Layout> {
    let mut found = vec![false; layouts.len()];
    for entry in listed_in(rules_list) {
        for (index, wanted) in layouts.iter().enumerate() {
            found[index] |= entry.is(wanted);
        }
    }
    layouts
        .iter()
        .zip(found)
        .find_map(|(layout, found)| (!found).then_some(layout))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "! model\n  pc105           Generic 105-key PC\n\n! layout\n  us              \
                         English (US)\n  de              German\n\n! variant\n  nodeadkeys      de: \
                         German (no dead keys)\n  intl            us: English (US, intl., with dead \
                         keys)\n\n! option\n  grp                  Switching to another layout\n";

    fn layout(layout: &str, variant: &str) -> Layout {
        Layout {
            layout: layout.to_string(),
            variant: variant.to_string(),
        }
    }

    #[test]
    fn layouts_and_variants_are_listed_by_name_and_nothing_else_is() {
        let names: Vec<String> = catalog_in(RULES)
            .into_iter()
            .map(|entry| entry.name)
            .collect();
        assert_eq!(
            names,
            [
                "English (US)",
                "English (US, intl., with dead keys)",
                "German",
                "German (no dead keys)"
            ]
        );
        let wanted = [layout("de", "nodeadkeys"), layout("us", "")];
        assert_eq!(first_unlisted_in(RULES, &wanted), None);
        let wrong_variant = [layout("de", ""), layout("us", "nodeadkeys")];
        assert_eq!(
            first_unlisted_in(RULES, &wrong_variant),
            Some(&wrong_variant[1])
        );
        assert_eq!(
            first_unlisted_in(RULES, &[layout("pc105", "")]),
            Some(&layout("pc105", ""))
        );
    }

    #[test]
    fn a_layout_missing_from_the_list_is_named_by_its_variant_free_self_or_its_code() {
        let names: Vec<String> = names_in(
            RULES,
            &[
                layout("de", "nodeadkeys"),
                layout("de", "gone"),
                layout("xx", ""),
            ],
        )
        .into_iter()
        .map(|entry| entry.name)
        .collect();
        assert_eq!(names, ["German (no dead keys)", "German", "XX"]);
    }
}
