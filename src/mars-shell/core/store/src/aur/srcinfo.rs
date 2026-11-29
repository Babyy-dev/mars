use std::fmt;
use std::fmt::Display;
use std::fmt::Formatter;

const BASE_KEY: &str = "pkgbase";
const PACKAGE_KEY: &str = "pkgname";
const DEPENDS_KEY: &str = "depends";
const BUILD_TOOL_KEYS: [&str; 2] = ["makedepends", "checkdepends"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SourceInfo {
    pub(crate) version: String,
    pub(crate) depends: Vec<String>,
    pub(crate) build_tools: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Base,
    Wanted,
    Other,
}

#[derive(Default)]
struct Depends {
    any_arch: Option<Vec<String>>,
    this_arch: Option<Vec<String>>,
}

#[derive(Default)]
struct Version {
    epoch: Option<String>,
    pkgver: String,
    pkgrel: String,
}

#[must_use]
pub(crate) fn parsed(text: &str, package: &str, arch: &str) -> SourceInfo {
    let arch_depends = format!("{DEPENDS_KEY}_{arch}");
    let arch_build_tools = BUILD_TOOL_KEYS.map(|key| format!("{key}_{arch}"));
    let mut section = Section::Other;
    let mut base = Depends::default();
    let mut wanted = Depends::default();
    let mut build_tools = Vec::new();
    let mut version = Version::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if key == BASE_KEY || key == PACKAGE_KEY {
            section = section_named(key, value, package);
            continue;
        }
        let depends = match section {
            Section::Base => &mut base,
            Section::Wanted => &mut wanted,
            Section::Other => continue,
        };
        if key == DEPENDS_KEY {
            listed(&mut depends.any_arch, value);
        } else if key == arch_depends {
            listed(&mut depends.this_arch, value);
        } else if section == Section::Base {
            let is_build_tool =
                BUILD_TOOL_KEYS.contains(&key) || arch_build_tools.iter().any(|tool| tool == key);
            if is_build_tool && !value.is_empty() {
                build_tools.push(value.to_string());
            }
            version.read(key, value);
        }
    }
    let mut depends = wanted.any_arch.or(base.any_arch).unwrap_or_default();
    depends.extend(wanted.this_arch.or(base.this_arch).unwrap_or_default());
    SourceInfo {
        version: version.to_string(),
        depends,
        build_tools,
    }
}

fn section_named(key: &str, value: &str, package: &str) -> Section {
    match key {
        BASE_KEY => Section::Base,
        _ if value == package => Section::Wanted,
        _ => Section::Other,
    }
}

fn listed(list: &mut Option<Vec<String>>, value: &str) {
    let list = list.get_or_insert_with(Vec::new);
    if !value.is_empty() {
        list.push(value.to_string());
    }
}

impl Version {
    fn read(&mut self, key: &str, value: &str) {
        match key {
            "epoch" => self.epoch = Some(value.to_string()),
            "pkgver" => self.pkgver = value.to_string(),
            "pkgrel" => self.pkgrel = value.to_string(),
            _ => {}
        }
    }
}

impl Display for Version {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        if let Some(epoch) = &self.epoch {
            write!(out, "{epoch}:")?;
        }
        write!(out, "{}-{}", self.pkgver, self.pkgrel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPLIT: &str = "pkgbase = tool\n\
        \tpkgver = 2.1\n\tpkgrel = 3\n\tepoch = 1\n\
        \tmakedepends = cargo\n\tmakedepends_x86_64 = nasm>=2\n\tcheckdepends = python\n\
        \tdepends = glibc\n\tdepends = gtk4>=4.12\n\tdepends_x86_64 = lib32-thing\n\
        \tdepends_aarch64 = arm-thing\n\n\
        pkgname = tool\n\n\
        pkgname = tool-cli\n\tdepends = glibc\n\n\
        pkgname = tool-docs\n\tdepends = \n\tdepends_x86_64 = \n";

    #[test]
    fn a_package_keeps_the_base_depends_unless_its_own_section_replaces_them() {
        let tool = parsed(SPLIT, "tool", "x86_64");
        assert_eq!(tool.depends, ["glibc", "gtk4>=4.12", "lib32-thing"]);
        assert_eq!(tool.build_tools, ["cargo", "nasm>=2", "python"]);
        assert_eq!(tool.version, "1:2.1-3");
        let cli = parsed(SPLIT, "tool-cli", "x86_64");
        assert_eq!(cli.depends, ["glibc", "lib32-thing"]);
        let docs = parsed(SPLIT, "tool-docs", "x86_64");
        assert!(docs.depends.is_empty());
        assert_eq!(docs.build_tools, tool.build_tools);
    }

    #[test]
    fn depends_for_another_arch_are_left_out() {
        let arm = parsed(SPLIT, "tool", "aarch64");
        assert_eq!(arm.depends, ["glibc", "gtk4>=4.12", "arm-thing"]);
        assert_eq!(arm.build_tools, ["cargo", "python"]);
    }

    #[test]
    fn a_version_without_an_epoch_has_no_colon() {
        let info = parsed(
            "pkgbase = a\n\tpkgver = 1.0\n\tpkgrel = 1\npkgname = a\n",
            "a",
            "x86_64",
        );
        assert_eq!(info.version, "1.0-1");
    }
}
