#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Starting,
    Pairing,
    /// Scanned, and the account asks for its two-step verification password.
    Password,
    /// No account yet, or its password stopped working: an address and password are asked for.
    SignIn,
    Connecting,
    Connected,
    LoggedOut,
}

impl State {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            State::Starting => "starting",
            State::Pairing => "pairing",
            State::Password => "password",
            State::SignIn => "sign-in",
            State::Connecting => "connecting",
            State::Connected => "connected",
            State::LoggedOut => "logged-out",
        }
    }
}

pub(super) struct Said {
    pub(super) state: State,
    pub(super) pairing_code: String,
    pub(super) account: String,
    pub(super) title: String,
    pub(super) picture: String,
}
