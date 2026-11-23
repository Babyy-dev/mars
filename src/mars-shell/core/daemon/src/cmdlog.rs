use serde_json::Value;

use crate::mailbox::Cmd;

const HIDDEN: &str = "<redacted>";

struct SecretArgs {
    verb: &'static str,
    args: &'static [&'static str],
}

const SECRETS: &[SecretArgs] = &[
    SecretArgs {
        verb: "prompt.answer",
        args: &["text"],
    },
    SecretArgs {
        verb: "wifi.join_hidden",
        args: &["password"],
    },
    SecretArgs {
        verb: "hotspot.set",
        args: &["password"],
    },
    SecretArgs {
        verb: "vpn.import",
        args: &["password"],
    },
    SecretArgs {
        verb: "inbox.account_password",
        args: &["password"],
    },
    SecretArgs {
        verb: "inbox.account_sign_in",
        args: &["password"],
    },
    SecretArgs {
        verb: "drives.connect",
        args: &["password"],
    },
];
const SECRET_METHODS: [&str; 2] = ["Password", "SignIn"];

pub(super) fn log(cmd: &Cmd) {
    if !log::log_enabled!(target: "mars_core::cmd", log::Level::Debug) {
        return;
    }
    let who = match cmd.from.role {
        Some(role) => format!("{} {}", role.as_str(), cmd.from.client),
        None => "front door".into(),
    };
    log::debug!(target: "mars_core::cmd", "{who}: {} {}", cmd.verb, redact(&cmd.verb, &cmd.args));
}

#[must_use]
fn redact(verb: &str, args: &Value) -> Value {
    let mut out = args.clone();
    if let Some(secrets) = SECRETS.iter().find(|secrets| secrets.verb == verb)
        && let Value::Object(fields) = &mut out
    {
        for name in secrets.args {
            if let Some(value) = fields.get_mut(*name) {
                *value = Value::String(HIDDEN.into());
            }
        }
    }
    if verb == "inbox.call_method"
        && args
            .get("method")
            .and_then(Value::as_str)
            .is_some_and(|method| SECRET_METHODS.iter().any(|secret| method.contains(secret)))
        && let Some(passed_through) = out.get_mut("args")
    {
        *passed_through = Value::String(HIDDEN.into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn secrets_never_reach_the_log() {
        let r = redact("prompt.answer", &json!({"id":"p7","text":"hunter2"}));
        assert_eq!(r, json!({"id":"p7","text":"<redacted>"}));
        let r = redact("wifi.join_hidden", &json!({"name":"Home","password":"pw"}));
        assert_eq!(r, json!({"name":"Home","password":"<redacted>"}));
        let r = redact("hotspot.set", &json!({"name":"Mars"}));
        assert_eq!(r, json!({"name":"Mars"}));
        let r = redact(
            "inbox.call_method",
            &json!({"service":"telegram","method":"CheckPassword","args":["pw"]}),
        );
        assert_eq!(r["args"], json!("<redacted>"));
        let r = redact(
            "inbox.call_method",
            &json!({"service":"Gmail","method":"SignIn","args":["a@b.c","pw"]}),
        );
        assert_eq!(r["args"], json!("<redacted>"));
        let r = redact(
            "inbox.account_sign_in",
            &json!({"service":"Gmail","address":"a@b.c","password":"pw"}),
        );
        assert_eq!(
            r,
            json!({"service":"Gmail","address":"a@b.c","password":"<redacted>"})
        );
        let r = redact(
            "drives.connect",
            &json!({"uri":"smb://nas/photos","user":"me","password":"pw"}),
        );
        assert_eq!(
            r,
            json!({"uri":"smb://nas/photos","user":"me","password":"<redacted>"})
        );
        let r = redact("audio.set", &json!({"volume":0.5}));
        assert_eq!(r, json!({"volume":0.5}));
    }
}
