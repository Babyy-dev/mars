use crate::app::AppIndex;

const MAIN_FREEDESKTOP_IDS: [&str; 13] = [
    "AudioVideo",
    "Audio",
    "Video",
    "Development",
    "Education",
    "Game",
    "Graphics",
    "Network",
    "Office",
    "Science",
    "Settings",
    "System",
    "Utility",
];

const DESKTOP_AND_TOOLKIT_IDS: [&str; 9] = [
    "GNOME",
    "GTK",
    "KDE",
    "Qt",
    "XFCE",
    "DDE",
    "Java",
    "Motif",
    "ConsoleOnly",
];

const VENDOR_PREFIX: &str = "X-";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Category {
    Graphics,
    AudioVideo,
    Games,
    Office,
    Internet,
    Developer,
    Education,
    Utilities,
}

impl Category {
    pub const ALL: [Category; 8] = [
        Category::Graphics,
        Category::AudioVideo,
        Category::Games,
        Category::Office,
        Category::Internet,
        Category::Developer,
        Category::Education,
        Category::Utilities,
    ];

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Category::Graphics => "graphics",
            Category::AudioVideo => "audio-video",
            Category::Games => "games",
            Category::Office => "office",
            Category::Internet => "internet",
            Category::Developer => "developer",
            Category::Education => "education",
            Category::Utilities => "utilities",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Category> {
        Category::ALL
            .into_iter()
            .find(|category| category.id() == id)
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Category::Graphics => "Graphics & Photography",
            Category::AudioVideo => "Audio & Video",
            Category::Games => "Games",
            Category::Office => "Office",
            Category::Internet => "Internet & Chat",
            Category::Developer => "Developer Tools",
            Category::Education => "Education & Science",
            Category::Utilities => "Utilities",
        }
    }

    #[must_use]
    pub fn freedesktop_ids(self) -> &'static [&'static str] {
        match self {
            Category::Graphics => &["Graphics", "Photography"],
            Category::AudioVideo => &["AudioVideo", "Audio", "Video"],
            Category::Games => &["Game"],
            Category::Office => &["Office"],
            Category::Internet => &["Network", "WebBrowser", "Email", "Chat"],
            Category::Developer => &["Development"],
            Category::Education => &["Education", "Science"],
            Category::Utilities => &["Utility", "System"],
        }
    }

    #[must_use]
    pub fn of_freedesktop(id: &str) -> Option<Category> {
        Category::ALL
            .into_iter()
            .find(|category| category.freedesktop_ids().contains(&id))
    }

    #[must_use]
    pub fn first_listed(freedesktop_ids: &[&str]) -> Option<Category> {
        freedesktop_ids
            .iter()
            .find_map(|id| Category::of_freedesktop(id))
    }

    pub(crate) fn position(self) -> usize {
        Category::ALL
            .iter()
            .position(|category| *category == self)
            .expect("every category is in Category::ALL")
    }

    fn bit(self) -> u8 {
        1 << self.position()
    }
}

#[must_use]
pub fn is_subcategory(freedesktop_id: &str) -> bool {
    !MAIN_FREEDESKTOP_IDS.contains(&freedesktop_id)
        && !DESKTOP_AND_TOOLKIT_IDS.contains(&freedesktop_id)
        && !freedesktop_id.starts_with(VENDOR_PREFIX)
        && !freedesktop_id.is_empty()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Categories(pub(crate) u8);

impl Categories {
    #[must_use]
    pub fn of(freedesktop_ids: &[&str]) -> Categories {
        let bits = freedesktop_ids
            .iter()
            .filter_map(|id| Category::of_freedesktop(id))
            .fold(0, |bits, category| bits | category.bit());
        Categories(bits)
    }

    #[must_use]
    pub fn contains(self, category: Category) -> bool {
        self.0 & category.bit() != 0
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Chip<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub apps: Vec<AppIndex>,
}
