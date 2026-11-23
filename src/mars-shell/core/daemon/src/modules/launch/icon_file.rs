use std::fs;
use std::path::{Path, PathBuf};

use super::theme_cache::{self, CachedImage};
use crate::util::desktop;
use crate::util::xdg;

const WANTED_PIXELS: u32 = 128;
const SMALLEST_USABLE_PNG_PIXELS: u32 = 64;
const DEFAULT_THEME: &str = "Adwaita";
const FALLBACK_THEME: &str = "hicolor";
const THEME_SETTING: &str = "gtk-icon-theme-name";
const SCALABLE: &str = "scalable";
const SCALE_MARK: char = '@';
const SIZE_SEPARATOR: char = 'x';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Png,
    Svg,
}

#[derive(Debug)]
struct Candidate {
    path: PathBuf,
    format: Format,
    pixels: u32,
}

pub(super) struct IconFolders {
    theme: String,
    icon_dirs: Vec<PathBuf>,
    pixmap_dirs: Vec<PathBuf>,
    use_caches: bool,
}

impl IconFolders {
    #[must_use]
    pub(super) fn of_user() -> IconFolders {
        let mut icon_dirs = vec![xdg::home().join(".icons"), xdg::data().join("icons")];
        icon_dirs.extend(
            desktop::data_dirs()
                .into_iter()
                .map(|dir| dir.join("icons")),
        );
        let pixmap_dirs = desktop::data_dirs()
            .into_iter()
            .map(|dir| dir.join("pixmaps"))
            .collect();
        IconFolders {
            theme: configured_theme(),
            icon_dirs,
            pixmap_dirs,
            use_caches: true,
        }
    }

    #[must_use]
    pub(super) fn file_for(&self, icon: &str) -> Option<PathBuf> {
        if icon.starts_with('/') {
            return Path::new(icon).is_file().then(|| PathBuf::from(icon));
        }
        for theme in self.theme_chain() {
            if let Some(best) = best_of(self.candidates_in_theme(&theme, icon)) {
                return Some(best);
            }
        }
        let pixmaps = self
            .pixmap_dirs
            .iter()
            .flat_map(|dir| flat_candidates(dir, icon))
            .collect();
        best_of(pixmaps)
    }

    fn theme_chain(&self) -> Vec<String> {
        let mut chain = Vec::new();
        let mut waiting = vec![self.theme.clone()];
        while let Some(theme) = waiting.pop() {
            if chain.contains(&theme) {
                continue;
            }
            waiting.extend(self.inherited_by(&theme).into_iter().rev());
            chain.push(theme);
        }
        if !chain.iter().any(|theme| theme == FALLBACK_THEME) {
            chain.push(FALLBACK_THEME.to_string());
        }
        chain
    }

    fn inherited_by(&self, theme: &str) -> Vec<String> {
        self.icon_dirs
            .iter()
            .find_map(|dir| fs::read_to_string(dir.join(theme).join("index.theme")).ok())
            .and_then(|text| {
                text.lines()
                    .find_map(|line| line.strip_prefix("Inherits=").map(String::from))
            })
            .map(|list| {
                list.split(',')
                    .map(|name| name.trim().to_string())
                    .filter(|name| !name.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn candidates_in_theme(&self, theme: &str, icon: &str) -> Vec<Candidate> {
        let mut found = Vec::new();
        for dir in &self.icon_dirs {
            let theme_dir = dir.join(theme);
            let cache = self
                .use_caches
                .then(|| theme_cache::fresh_cache_of(&theme_dir))
                .flatten();
            let candidates = match cache {
                Some(cache) => cached_candidates(&theme_dir, &cache.images_of(icon), icon),
                None => walked_candidates(&theme_dir, icon),
            };
            found.extend(candidates);
        }
        found
    }
}

fn walked_candidates(theme_dir: &Path, icon: &str) -> Vec<Candidate> {
    let mut found = Vec::new();
    for first in subfolders(theme_dir) {
        match size_of(&first) {
            Some(size) => {
                for context in subfolders(&first) {
                    found.extend(file_candidates(&context, icon, size));
                }
            }
            None => {
                for second in subfolders(&first) {
                    if let Some(size) = size_of(&second) {
                        found.extend(file_candidates(&second, icon, size));
                    }
                }
            }
        }
    }
    found
}

fn cached_candidates(theme_dir: &Path, images: &[CachedImage], icon: &str) -> Vec<Candidate> {
    let mut found = Vec::new();
    for image in images {
        let mut parts = image.directory.split('/');
        let (Some(first), Some(second), None) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let ((Some(size), _) | (None, Some(size))) = (folder_size(first), folder_size(second))
        else {
            continue;
        };
        let folder = theme_dir.join(image.directory);
        found.extend(listed_candidates(&folder, icon, size, image));
    }
    found
}

fn listed_candidates(
    folder: &Path,
    icon: &str,
    size: FolderSize,
    image: &CachedImage,
) -> Vec<Candidate> {
    let mut found = Vec::new();
    if let (FolderSize::Pixels(pixels), true) = (size, image.png) {
        found.push(Candidate {
            path: folder.join(format!("{icon}.png")),
            format: Format::Png,
            pixels,
        });
    }
    if image.svg {
        found.push(Candidate {
            path: folder.join(format!("{icon}.svg")),
            format: Format::Svg,
            pixels: pixels_of_vector(size),
        });
    }
    found
}

fn configured_theme() -> String {
    let settings = xdg::config().join("gtk-4.0").join("settings.ini");
    fs::read_to_string(settings)
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let (key, value) = line.split_once('=')?;
                (key.trim() == THEME_SETTING).then(|| value.trim().to_string())
            })
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_THEME.to_string())
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}

#[derive(Clone, Copy)]
enum FolderSize {
    Pixels(u32),
    Scalable,
}

fn size_of(folder: &Path) -> Option<FolderSize> {
    folder_size(folder.file_name()?.to_str()?)
}

fn folder_size(name: &str) -> Option<FolderSize> {
    if name == SCALABLE {
        return Some(FolderSize::Scalable);
    }
    let (size, scale) = match name.split_once(SCALE_MARK) {
        Some((size, scale)) => (size, scale.parse::<u32>().ok()?),
        None => (name, 1),
    };
    let side = size.split(SIZE_SEPARATOR).next()?.parse::<u32>().ok()?;
    Some(FolderSize::Pixels(side * scale))
}

fn file_candidates(folder: &Path, icon: &str, size: FolderSize) -> Vec<Candidate> {
    let mut found = Vec::new();
    let png = folder.join(format!("{icon}.png"));
    if let (FolderSize::Pixels(pixels), true) = (size, png.is_file()) {
        found.push(Candidate {
            path: png,
            format: Format::Png,
            pixels,
        });
    }
    let svg = folder.join(format!("{icon}.svg"));
    if svg.is_file() {
        found.push(Candidate {
            path: svg,
            format: Format::Svg,
            pixels: pixels_of_vector(size),
        });
    }
    found
}

fn pixels_of_vector(size: FolderSize) -> u32 {
    match size {
        FolderSize::Pixels(pixels) => pixels,
        FolderSize::Scalable => u32::MAX,
    }
}

fn flat_candidates(folder: &Path, icon: &str) -> Vec<Candidate> {
    let mut found = Vec::new();
    for (extension, format) in [("png", Format::Png), ("svg", Format::Svg)] {
        let path = folder.join(format!("{icon}.{extension}"));
        if path.is_file() {
            found.push(Candidate {
                path,
                format,
                pixels: WANTED_PIXELS,
            });
        }
    }
    found
}

fn best_of(candidates: Vec<Candidate>) -> Option<PathBuf> {
    let (pngs, svgs): (Vec<Candidate>, Vec<Candidate>) = candidates
        .into_iter()
        .partition(|candidate| candidate.format == Format::Png);
    let closest_png = pngs.into_iter().min_by_key(|png| {
        if png.pixels >= WANTED_PIXELS {
            (0, png.pixels)
        } else {
            (1, WANTED_PIXELS - png.pixels)
        }
    });
    let any_svg = svgs.into_iter().next();
    match (closest_png, any_svg) {
        (Some(png), _) if png.pixels >= SMALLEST_USABLE_PNG_PIXELS => Some(png.path),
        (_, Some(svg)) => Some(svg.path),
        (Some(png), None) => Some(png.path),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::hint;
    use std::process;
    use std::time::{Duration, Instant, SystemTime};

    use super::*;

    struct Folders {
        root: PathBuf,
    }

    impl Folders {
        fn new(name: &str) -> Folders {
            let root = env::temp_dir().join(format!("mars-launch-icons-{}-{name}", process::id()));
            if root.exists() {
                fs::remove_dir_all(&root).unwrap();
            }
            fs::create_dir_all(&root).unwrap();
            Folders { root }
        }

        fn touch(&self, relative: &str) {
            let path = self.root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }

        fn search(&self, theme: &str) -> IconFolders {
            IconFolders {
                theme: theme.into(),
                icon_dirs: vec![self.root.join("icons")],
                pixmap_dirs: vec![self.root.join("pixmaps")],
                use_caches: true,
            }
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).ok();
        }
    }

    #[test]
    fn the_smallest_png_of_at_least_128_pixels_wins() {
        let folders = Folders::new("sizes");
        for size in ["16x16", "64x64", "128x128", "256x256"] {
            folders.touch(&format!("icons/hicolor/{size}/apps/app.png"));
        }
        folders.touch("icons/hicolor/scalable/apps/app.svg");
        let found = folders.search("hicolor").file_for("app").unwrap();
        assert!(found.ends_with("128x128/apps/app.png"), "{found:?}");
    }

    #[test]
    fn a_doubled_folder_counts_its_real_pixels() {
        let folders = Folders::new("scaled");
        folders.touch("icons/hicolor/32x32@2/apps/app.png");
        folders.touch("icons/hicolor/128x128@2/apps/app.png");
        let found = folders.search("hicolor").file_for("app").unwrap();
        assert!(found.ends_with("128x128@2/apps/app.png"), "{found:?}");
    }

    #[test]
    fn a_vector_beats_only_tiny_pngs_and_a_big_png_beats_a_vector() {
        let folders = Folders::new("tiny");
        folders.touch("icons/hicolor/16x16/apps/app.png");
        folders.touch("icons/hicolor/scalable/apps/app.svg");
        let found = folders.search("hicolor").file_for("app").unwrap();
        assert!(found.ends_with("scalable/apps/app.svg"), "{found:?}");
        folders.touch("icons/hicolor/64x64/apps/app.png");
        let found = folders.search("hicolor").file_for("app").unwrap();
        assert!(found.ends_with("64x64/apps/app.png"), "{found:?}");
    }

    #[test]
    fn the_context_may_come_before_the_size() {
        let folders = Folders::new("layout");
        folders.touch("icons/hicolor/apps/128/app.png");
        let found = folders.search("hicolor").file_for("app").unwrap();
        assert!(found.ends_with("apps/128/app.png"), "{found:?}");
    }

    #[test]
    fn the_chosen_theme_comes_first_then_what_it_inherits_then_hicolor() {
        let folders = Folders::new("chain");
        folders.touch("icons/Chosen/index.theme");
        fs::write(
            folders.root.join("icons/Chosen/index.theme"),
            "[Icon Theme]\nInherits=Parent\n",
        )
        .unwrap();
        folders.touch("icons/Parent/128x128/apps/inherited.png");
        folders.touch("icons/hicolor/128x128/apps/inherited.png");
        folders.touch("icons/hicolor/128x128/apps/plain.png");
        let search = folders.search("Chosen");
        assert_eq!(search.theme_chain(), ["Chosen", "Parent", "hicolor"]);
        let found = search.file_for("inherited").unwrap();
        assert!(
            found.starts_with(folders.root.join("icons/Parent")),
            "{found:?}"
        );
        let found = search.file_for("plain").unwrap();
        assert!(
            found.starts_with(folders.root.join("icons/hicolor")),
            "{found:?}"
        );
    }

    #[test]
    fn pixmaps_come_last_and_absolute_paths_are_taken_as_they_are() {
        let folders = Folders::new("pixmaps");
        folders.touch("pixmaps/old.png");
        folders.touch("elsewhere/pic.svg");
        let search = folders.search("hicolor");
        assert!(search.file_for("old").unwrap().ends_with("pixmaps/old.png"));
        let absolute = folders.root.join("elsewhere/pic.svg");
        assert_eq!(
            search.file_for(absolute.to_str().unwrap()),
            Some(absolute.clone())
        );
        assert_eq!(search.file_for("missing"), None);
        assert_eq!(search.file_for("/no/such/file.png"), None);
    }

    fn build_cache(folders: &Folders, theme: &str) -> bool {
        process::Command::new("gtk-update-icon-cache")
            .args(["--force", "--ignore-theme-index"])
            .arg(folders.root.join("icons").join(theme))
            .status()
            .is_ok_and(|status| status.success())
    }

    fn forget_cache(folders: &Folders, theme: &str) {
        fs::remove_file(
            folders
                .root
                .join("icons")
                .join(theme)
                .join("icon-theme.cache"),
        )
        .unwrap();
    }

    fn mixed_theme(name: &str) -> Folders {
        let folders = Folders::new(name);
        for size in ["16x16", "48x48", "64x64", "128x128", "256x256", "32x32@2"] {
            folders.touch(&format!("icons/hicolor/{size}/apps/sized.png"));
        }
        for path in [
            "scalable/apps/vector.svg",
            "16x16/apps/tiny.png",
            "scalable/apps/tiny.svg",
            "48x48/apps/small.png",
            "apps/128/context-first.png",
            "apps/scalable/context-first.svg",
            "64x64/apps/both.png",
            "64x64/apps/both.svg",
            "scalable/apps/odd.name-1.svg",
            "512x512/apps/huge.png",
            "256x256/places/elsewhere.png",
            "deep/64x64/apps/too-deep.png",
        ] {
            folders.touch(&format!("icons/hicolor/{path}"));
        }
        folders
    }

    const MIXED_ICONS: [&str; 10] = [
        "sized",
        "vector",
        "tiny",
        "small",
        "context-first",
        "both",
        "odd.name-1",
        "huge",
        "elsewhere",
        "too-deep",
    ];

    #[test]
    fn a_cache_gives_the_same_files_as_walking_the_folders() {
        let folders = mixed_theme("cache-equal");
        if !build_cache(&folders, "hicolor") {
            return;
        }
        let search = folders.search("hicolor");
        let cached: Vec<_> = MIXED_ICONS
            .iter()
            .chain(&["missing"])
            .map(|icon| search.file_for(icon))
            .collect();
        forget_cache(&folders, "hicolor");
        let walked: Vec<_> = MIXED_ICONS
            .iter()
            .chain(&["missing"])
            .map(|icon| search.file_for(icon))
            .collect();
        assert_eq!(cached, walked);
        assert!(
            cached[0]
                .as_ref()
                .unwrap()
                .ends_with("128x128/apps/sized.png")
        );
        assert_eq!(cached[10], None);
    }

    #[test]
    fn the_cache_is_really_read_when_it_is_fresh() {
        let folders = Folders::new("cache-read");
        folders.touch("icons/hicolor/128x128/apps/app.png");
        if !build_cache(&folders, "hicolor") {
            return;
        }
        let theme = folders.root.join("icons/hicolor");
        fs::remove_file(theme.join("128x128/apps/app.png")).unwrap();
        let cache_file = fs::File::open(theme.join("icon-theme.cache")).unwrap();
        let after_folder = SystemTime::now() + Duration::from_secs(5);
        cache_file.set_modified(after_folder).unwrap();
        let found = folders.search("hicolor").file_for("app");
        assert!(found.unwrap().ends_with("128x128/apps/app.png"));
    }

    #[test]
    fn a_cache_older_than_its_folder_is_ignored() {
        let folders = Folders::new("cache-stale");
        folders.touch("icons/hicolor/64x64/apps/old.png");
        if !build_cache(&folders, "hicolor") {
            return;
        }
        folders.touch("icons/hicolor/64x64/apps/new.png");
        let theme = fs::File::open(folders.root.join("icons/hicolor")).unwrap();
        theme
            .set_modified(SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        let found = folders.search("hicolor").file_for("new");
        assert!(found.unwrap().ends_with("64x64/apps/new.png"));
    }

    #[test]
    fn a_rebuilt_cache_replaces_the_one_kept() {
        let folders = Folders::new("cache-rebuilt");
        folders.touch("icons/hicolor/64x64/apps/first.png");
        if !build_cache(&folders, "hicolor") {
            return;
        }
        let search = folders.search("hicolor");
        assert!(search.file_for("first").is_some());
        assert_eq!(search.file_for("second"), None);
        folders.touch("icons/hicolor/64x64/apps/second.png");
        assert!(build_cache(&folders, "hicolor"));
        assert!(search.file_for("second").is_some());
    }

    #[test]
    fn a_broken_cache_falls_back_to_walking() {
        let folders = Folders::new("cache-broken");
        folders.touch("icons/hicolor/128x128/apps/app.png");
        let cache = folders.root.join("icons/hicolor/icon-theme.cache");
        fs::write(&cache, [0, 1, 0, 0, 0, 0, 0, 12, 0xff, 0xff, 0xff, 0xff]).unwrap();
        let found = folders.search("hicolor").file_for("app");
        assert!(found.unwrap().ends_with("128x128/apps/app.png"));
    }

    #[test]
    #[ignore = "reads the icon themes and desktop entries installed on this machine"]
    fn on_this_machine_the_cache_and_the_walk_choose_the_same_file_for_every_entry() {
        let cached = IconFolders::of_user();
        let mut walked = IconFolders::of_user();
        walked.use_caches = false;
        let apps = desktop::installed_apps();
        let icons: Vec<&str> = apps
            .entries()
            .iter()
            .filter_map(|entry| entry.icon.as_deref())
            .collect();
        let mut differing = Vec::new();
        let mut found = 0;
        for icon in &icons {
            let (with_cache, without) = (cached.file_for(icon), walked.file_for(icon));
            found += usize::from(with_cache.is_some());
            if with_cache != without {
                differing.push(format!("{icon}: cache {with_cache:?}, walk {without:?}"));
            }
        }
        let time_of = |folders: &IconFolders| {
            let start = Instant::now();
            for icon in &icons {
                hint::black_box(folders.file_for(icon));
            }
            start.elapsed() / u32::try_from(icons.len()).unwrap()
        };
        println!(
            "{} icons, {found} found, {} differ; per icon: cache {:?}, walk {:?}",
            icons.len(),
            differing.len(),
            time_of(&cached),
            time_of(&walked)
        );
        assert!(differing.is_empty(), "{differing:#?}");
    }
}
