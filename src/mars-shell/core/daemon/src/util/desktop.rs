use std::collections::{HashMap, HashSet};
use std::env;
use std::fmt::Write;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub(crate) const VSCODE_DESKTOP_IDS: [&str; 4] = [
    "com.microsoft.VSCode.desktop",
    "code.desktop",
    "code-oss.desktop",
    "visual-studio-code.desktop",
];

const DEFAULT_DATA_DIRS: &str = "/usr/local/share:/usr/share";
const MOST_DASHES_TRIED: usize = 4;
const ANY_EXECUTE_BIT: u32 = 0o111;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct App {
    pub display_name: String,
    pub icon: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Entry {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub generic_name: String,
    pub keywords: Vec<String>,
    pub executable: String,
    pub exec: String,
    pub icon: Option<String>,
    pub wm_class: Option<String>,
    pub terminal: bool,
    pub no_display: bool,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
    pub actions: Vec<(String, String)>,
}

impl Entry {
    #[must_use]
    pub(crate) fn should_show(&self, desktops: &[String]) -> bool {
        if self.no_display {
            return false;
        }
        if !self.only_show_in.is_empty() {
            return desktops
                .iter()
                .any(|desktop| self.only_show_in.contains(desktop));
        }
        !desktops
            .iter()
            .any(|desktop| self.not_show_in.contains(desktop))
    }
}

#[must_use]
pub(crate) fn current_desktops() -> Vec<String> {
    env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .filter(|desktop| !desktop.is_empty())
        .map(String::from)
        .collect()
}

#[must_use]
pub(crate) fn all(dirs: &[PathBuf], langs: &[String], path: &[PathBuf]) -> Vec<Entry> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for dir in dirs {
        let apps = dir.join("applications");
        let mut files = Vec::new();
        walk(&apps, &apps, &mut files);
        files.sort();
        for (id, file) in files {
            if !seen.insert(id.clone()) {
                continue;
            }
            if let Some(found) = fs::read_to_string(&file)
                .ok()
                .and_then(|text| entry(&id, &text, langs, path))
            {
                out.push(found);
            }
        }
    }
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(listing) = fs::read_dir(dir) else {
        return;
    };
    for dir_entry in listing.flatten() {
        let path = dir_entry.path();
        if dir_entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            walk(root, &path, out);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "desktop")
            && let Ok(relative) = path.strip_prefix(root)
        {
            out.push((relative.to_string_lossy().replace('/', "-"), path));
        }
    }
}

#[must_use]
fn entry(id: &str, text: &str, langs: &[String], path: &[PathBuf]) -> Option<Entry> {
    let fields = group(text, "Desktop Entry");
    let field = |key: &str| fields.get(key).map(String::as_str);
    if field("Type") != Some("Application") || field("Hidden") == Some("true") {
        return None;
    }
    if let Some(try_exec) = field("TryExec").filter(|program| !program.is_empty())
        && !installed(try_exec, path)
    {
        return None;
    }
    if let Some(exec) = field("Exec").filter(|exec| !exec.is_empty()) {
        let program = first_word(exec)?;
        if !installed(&program, path) {
            return None;
        }
    }
    let translated = |key: &str| localized(&fields, key, langs);
    let name = translated("Name").unwrap_or_default();
    Some(Entry {
        id: id.to_string(),
        display_name: translated("X-GNOME-FullName").unwrap_or_else(|| name.clone()),
        name,
        generic_name: translated("GenericName").unwrap_or_default(),
        keywords: semicolon_list(translated("Keywords").as_deref()),
        executable: field("Exec").map(executable_word).unwrap_or_default(),
        exec: field("Exec").unwrap_or_default().to_string(),
        icon: translated("Icon")
            .filter(|icon| !icon.is_empty())
            .map(|icon| icon_string(&icon)),
        wm_class: field("StartupWMClass")
            .filter(|class| !class.is_empty())
            .map(String::from),
        terminal: field("Terminal") == Some("true"),
        no_display: field("NoDisplay") == Some("true"),
        only_show_in: semicolon_list(field("OnlyShowIn")),
        not_show_in: semicolon_list(field("NotShowIn")),
        actions: actions(text, field("Actions"), langs),
    })
}

fn actions(text: &str, listed: Option<&str>, langs: &[String]) -> Vec<(String, String)> {
    semicolon_list(listed)
        .into_iter()
        .map(|action| {
            let fields = group(text, &format!("Desktop Action {action}"));
            let label = localized(&fields, "Name", langs).unwrap_or_default();
            (action, label)
        })
        .collect()
}

fn semicolon_list(value: Option<&str>) -> Vec<String> {
    value
        .map(|value| {
            value
                .split(';')
                .filter(|item| !item.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn executable_word(exec: &str) -> String {
    exec.trim_start_matches(' ')
        .split(' ')
        .next()
        .unwrap_or("")
        .to_string()
}

fn localized(fields: &HashMap<String, String>, key: &str, langs: &[String]) -> Option<String> {
    langs
        .iter()
        .find_map(|lang| fields.get(&format!("{key}[{lang}]")))
        .or_else(|| fields.get(key))
        .cloned()
}

fn icon_string(icon: &str) -> String {
    if icon.starts_with('/') {
        return icon.to_string();
    }
    match icon.rsplit_once('.') {
        Some((stem, "png" | "xpm" | "svg")) => stem.to_string(),
        _ => icon.to_string(),
    }
}

#[must_use]
pub(crate) fn data_dirs() -> Vec<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let mut dirs = vec![
        env::var_os("XDG_DATA_HOME")
            .filter(|value| !value.is_empty())
            .map_or_else(|| home.join(".local/share"), PathBuf::from),
    ];
    let data = env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_DATA_DIRS.into());
    dirs.extend(
        data.split(':')
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from),
    );
    dirs
}

#[must_use]
pub(crate) fn languages() -> Vec<String> {
    let get = |name: &str| env::var(name).ok().filter(|value| !value.is_empty());
    let value = get("LANGUAGE")
        .or_else(|| get("LC_ALL"))
        .or_else(|| get("LC_MESSAGES"))
        .or_else(|| get("LANG"));
    let mut out = Vec::new();
    for locale in value
        .unwrap_or_default()
        .split(':')
        .filter(|locale| !locale.is_empty())
    {
        for variant in variants(locale) {
            if !out.contains(&variant) {
                out.push(variant);
            }
        }
    }
    if !out.iter().any(|lang| lang == "C") {
        out.push("C".into());
    }
    out
}

fn variants(locale: &str) -> Vec<String> {
    let (rest, modifier) = match locale.split_once('@') {
        Some((rest, modifier)) => (rest, Some(modifier)),
        None => (locale, None),
    };
    let (rest, codeset) = match rest.split_once('.') {
        Some((rest, codeset)) => (rest, Some(codeset)),
        None => (rest, None),
    };
    let (lang, territory) = match rest.split_once('_') {
        Some((lang, territory)) => (lang, Some(territory)),
        None => (rest, None),
    };
    let modifiers = if modifier.is_some() {
        vec![modifier, None]
    } else {
        vec![None]
    };
    let mut out = Vec::new();
    for modifier in modifiers {
        for territory in [territory, None] {
            for codeset in [codeset, None] {
                let mut variant = lang.to_string();
                if let Some(territory) = territory {
                    write!(variant, "_{territory}").expect("writing to a String never fails");
                }
                if let Some(codeset) = codeset {
                    write!(variant, ".{codeset}").expect("writing to a String never fails");
                }
                if let Some(modifier) = modifier {
                    write!(variant, "@{modifier}").expect("writing to a String never fails");
                }
                if !out.contains(&variant) {
                    out.push(variant);
                }
            }
        }
    }
    out
}

#[must_use]
pub(crate) fn find(ids: &[String], dirs: &[PathBuf], langs: &[String]) -> Option<App> {
    let path = path_dirs();
    ids.iter().find_map(|id| lookup(id, dirs, langs, &path))
}

fn lookup(id: &str, dirs: &[PathBuf], langs: &[String], path: &[PathBuf]) -> Option<App> {
    if !id.ends_with(".desktop") || id.contains('/') {
        return None;
    }
    for dir in dirs {
        let apps = dir.join("applications");
        for relative in candidates(id) {
            if let Ok(text) = fs::read_to_string(apps.join(&relative)) {
                return load(&text, langs, path);
            }
        }
    }
    None
}

fn candidates(id: &str) -> Vec<String> {
    let mut out = vec![id.to_string()];
    let dashes: Vec<usize> = id
        .match_indices('-')
        .map(|(at, _)| at)
        .take(MOST_DASHES_TRIED)
        .collect();
    for mask in 1_u32..(1 << dashes.len()) {
        let mut candidate = id.to_string().into_bytes();
        for (bit, &at) in dashes.iter().enumerate() {
            if mask & (1 << bit) != 0 {
                candidate[at] = b'/';
            }
        }
        out.push(String::from_utf8(candidate).expect("an ASCII dash replaced by a slash"));
    }
    out
}

fn load(text: &str, langs: &[String], path: &[PathBuf]) -> Option<App> {
    let found = entry("", text, langs, path)?;
    Some(App {
        display_name: found.display_name,
        icon: found.icon,
    })
}

fn group(text: &str, name: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == format!("[{name}]");
        } else if inside
            && !line.starts_with('#')
            && let Some((key, value)) = line.split_once('=')
        {
            out.insert(key.trim().to_string(), unescape(value.trim()));
        }
    }
    out
}

fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') | None => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}

#[must_use]
pub(crate) fn path_dirs() -> Vec<PathBuf> {
    env::var_os("PATH")
        .map(|path| env::split_paths(&path).collect())
        .unwrap_or_default()
}

fn installed(program: &str, path: &[PathBuf]) -> bool {
    if program.contains('/') {
        return is_executable(Path::new(program));
    }
    path.iter().any(|dir| is_executable(&dir.join(program)))
}

fn is_executable(path: &Path) -> bool {
    path.metadata().is_ok_and(|metadata| {
        metadata.is_file() && metadata.permissions().mode() & ANY_EXECUTE_BIT != 0
    })
}

fn first_word(exec: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = exec
        .trim_start_matches([' ', '\t', '\n'])
        .chars()
        .peekable();
    let mut started = false;
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' if started => break,
            '\'' => {
                started = true;
                loop {
                    match chars.next()? {
                        '\'' => break,
                        x => out.push(x),
                    }
                }
            }
            '"' => {
                started = true;
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            x @ ('"' | '\\' | '$' | '`') => out.push(x),
                            '\n' => {}
                            x => {
                                out.push('\\');
                                out.push(x);
                            }
                        },
                        x => out.push(x),
                    }
                }
            }
            '\\' => {
                started = true;
                match chars.next() {
                    Some('\n') | None => {}
                    Some(x) => out.push(x),
                }
            }
            x => {
                started = true;
                out.push(x);
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_variants_as_glib_makes_them() {
        assert_eq!(
            variants("de_DE.UTF-8"),
            ["de_DE.UTF-8", "de_DE", "de.UTF-8", "de"]
        );
        assert_eq!(variants("C"), ["C"]);
    }
}
