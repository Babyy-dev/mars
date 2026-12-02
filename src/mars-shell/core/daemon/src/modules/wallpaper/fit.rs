use crate::modules::theme::schemes;
use crate::modules::theme::settings_file::Settings;
use mars_wallpaper_collections::is_inside;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fit {
    MadeForScheme,
    Other,
}

impl Fit {
    #[must_use]
    pub(super) fn of(origin: &str, scheme_collections: &[String]) -> Fit {
        if scheme_collections
            .iter()
            .any(|collection| is_inside(origin, collection))
        {
            Fit::MadeForScheme
        } else {
            Fit::Other
        }
    }

    #[must_use]
    pub(super) fn recoloured(self, in_effect: &Settings) -> bool {
        match self {
            Fit::Other => true,
            Fit::MadeForScheme => {
                in_effect.wallpaper.follow && !schemes::shown_accent(&in_effect.theme).is_empty()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(follow: bool, accent: Option<&str>) -> Settings {
        let mut settings = Settings::default();
        settings.wallpaper.follow = follow;
        settings.theme.accent = accent.map(String::from);
        settings
    }

    #[test]
    fn a_picture_inside_one_of_the_scheme_collections_is_made_for_it() {
        let collections = [
            "dharmx/walls/outrun".to_string(),
            "rose-pine/wallpapers".to_string(),
        ];
        assert_eq!(
            Fit::of("dharmx/walls/outrun/city.png", &collections),
            Fit::MadeForScheme
        );
        assert_eq!(
            Fit::of("rose-pine/wallpapers/a/b.jpg", &collections),
            Fit::MadeForScheme
        );
        assert_eq!(Fit::of("dharmx/walls/nord/x.png", &collections), Fit::Other);
        assert_eq!(Fit::of("file:/home/a/mine.png", &collections), Fit::Other);
        assert_eq!(Fit::of("https://example.org/x.png", &[]), Fit::Other);
    }

    #[test]
    fn a_picture_made_for_the_scheme_is_recoloured_only_to_follow_a_chosen_accent() {
        for (follow, accent) in [
            (true, None),
            (true, Some("accent")),
            (true, Some("")),
            (false, None),
            (false, Some("green")),
        ] {
            assert!(
                !Fit::MadeForScheme.recoloured(&settings(follow, accent)),
                "follow {follow}, accent {accent:?}"
            );
        }
        assert!(Fit::MadeForScheme.recoloured(&settings(true, Some("green"))));
    }

    #[test]
    fn any_other_picture_is_always_recoloured() {
        for (follow, accent) in [(true, None), (false, None), (true, Some("green"))] {
            assert!(Fit::Other.recoloured(&settings(follow, accent)));
        }
    }
}
