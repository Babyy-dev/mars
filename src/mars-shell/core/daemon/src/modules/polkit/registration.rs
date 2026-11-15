use std::collections::HashMap;
use std::env;
use std::process;
use std::time::Duration;

use thiserror::Error;
use tokio::time;
use zbus::Connection;
use zbus::zvariant::{OwnedObjectPath, Value as ZValue};

use super::agent::AGENT_PATH;
use crate::util::objmgr;

pub(super) const POLKITD: &str = "org.freedesktop.PolicyKit1";
const AUTHORITY_PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AUTHORITY: &str = "org.freedesktop.PolicyKit1.Authority";
const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
const LOGIND_SESSION: &str = "org.freedesktop.login1.Session";
const LOGIND_USER: &str = "org.freedesktop.login1.User";
const ANSWER_WITHIN: Duration = Duration::from_secs(25);
const FALLBACK_LOCALE: &str = "C";

#[derive(Debug, Error)]
pub(super) enum RegisterError {
    #[error("no login session for this user: {0}")]
    NoSession(zbus::Error),
    #[error("{0}")]
    Refused(zbus::Error),
    #[error("polkitd didn't answer within {} s", ANSWER_WITHIN.as_secs())]
    TimedOut,
}

pub(super) async fn register(conn: &Connection) -> Result<(), RegisterError> {
    let session = time::timeout(ANSWER_WITHIN, session_id(conn))
        .await
        .map_err(|_| RegisterError::TimedOut)?
        .map_err(RegisterError::NoSession)?;
    let subject_details = HashMap::from([("session-id", ZValue::from(session.as_str()))]);
    let subject = ("unix-session", subject_details);
    let authority = objmgr::plain(conn, POLKITD, AUTHORITY_PATH, AUTHORITY)
        .await
        .map_err(RegisterError::Refused)?;
    let body = (subject, locale(), AGENT_PATH);
    let registering = authority.call::<_, _, ()>("RegisterAuthenticationAgent", &body);
    time::timeout(ANSWER_WITHIN, registering)
        .await
        .map_err(|_| RegisterError::TimedOut)?
        .map_err(RegisterError::Refused)
}

fn locale() -> String {
    ["LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_else(|| FALLBACK_LOCALE.into())
}

async fn session_id(conn: &Connection) -> zbus::Result<String> {
    let manager = objmgr::plain(conn, LOGIND, LOGIND_PATH, LOGIND_MANAGER).await?;
    let own_session: zbus::Result<OwnedObjectPath> =
        manager.call("GetSessionByPID", &(process::id(),)).await;
    if let Ok(path) = own_session {
        let session = objmgr::plain(conn, LOGIND, &path, LOGIND_SESSION).await?;
        return session.get_property::<String>("Id").await;
    }
    let uid = rustix::process::getuid().as_raw();
    let user_path: OwnedObjectPath = manager.call("GetUser", &(uid,)).await?;
    let user = objmgr::plain(conn, LOGIND, &user_path, LOGIND_USER).await?;
    let (display_session, _): (String, OwnedObjectPath) = user.get_property("Display").await?;
    if display_session.is_empty() {
        return Err(zbus::Error::Failure("no graphical session".into()));
    }
    Ok(display_session)
}
