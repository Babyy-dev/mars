const WRAPPER: &str = "mars-game";
const COMMAND: &str = "%command%";
const QUOTING: [char; 3] = ['"', '\'', '\\'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wrapper {
    Added,
    Removed,
}

impl Wrapper {
    #[must_use]
    pub(super) fn wanted(on: bool) -> Wrapper {
        if on { Wrapper::Added } else { Wrapper::Removed }
    }

    #[must_use]
    pub(super) fn applied_to(self, options: &str) -> String {
        match self {
            Wrapper::Added => added_to(options),
            Wrapper::Removed => removed_from(options),
        }
    }
}

#[must_use]
pub(super) fn runs_mars_game(options: &str) -> bool {
    options
        .split(|c: char| c.is_whitespace() || QUOTING.contains(&c))
        .any(|word| word == WRAPPER)
}

fn added_to(options: &str) -> String {
    if runs_mars_game(options) {
        return options.to_string();
    }
    if let Some(at) = options.find(COMMAND) {
        return format!("{}{WRAPPER} {}", &options[..at], &options[at..]);
    }
    if options.trim().is_empty() {
        return format!("{WRAPPER} {COMMAND}");
    }
    format!("{WRAPPER} {COMMAND} {options}")
}

fn removed_from(options: &str) -> String {
    let unwrapped = options.replace(&format!("{WRAPPER} {COMMAND}"), COMMAND);
    if unwrapped.trim() == COMMAND {
        return String::new();
    }
    unwrapped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mars_game_goes_in_front_of_the_command() {
        for (before, after) in [
            ("", "mars-game %command%"),
            ("%command%", "mars-game %command%"),
            (
                "PROTON_LOG=1 %command% -novid",
                "PROTON_LOG=1 mars-game %command% -novid",
            ),
            ("-novid -console", "mars-game %command% -novid -console"),
            ("mars-game %command%", "mars-game %command%"),
            (
                "gamemoderun mars-game %command%",
                "gamemoderun mars-game %command%",
            ),
        ] {
            assert_eq!(Wrapper::Added.applied_to(before), after, "{before}");
        }
    }

    #[test]
    fn taking_mars_game_out_leaves_what_was_around_it() {
        for (before, after) in [
            ("mars-game %command%", ""),
            (
                "PROTON_LOG=1 mars-game %command% -novid",
                "PROTON_LOG=1 %command% -novid",
            ),
            ("mars-game %command% -novid", "%command% -novid"),
            ("%command% -novid", "%command% -novid"),
            ("", ""),
        ] {
            assert_eq!(Wrapper::Removed.applied_to(before), after, "{before}");
        }
    }

    #[test]
    fn only_the_whole_word_counts_as_running_mars_game() {
        assert!(runs_mars_game("FOO=1 mars-game %command%"));
        assert!(!runs_mars_game("mars-games %command%"));
        assert!(!runs_mars_game(""));
        assert!(runs_mars_game("-console \\\"mars-game %command%\\\""));
    }
}
