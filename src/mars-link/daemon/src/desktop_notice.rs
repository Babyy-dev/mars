use std::collections::HashMap;

use zbus::Connection;
use zbus::Message;
use zbus::message::Flags;
use zbus::zvariant::Value;

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
pub(crate) const APP_NAME: &str = "Phones and tablets";
pub(crate) const ICON: &str = "phone-symbolic";
const NEW_NOTIFICATION: u32 = 0;
const SERVER_TIMEOUT: i32 = -1;

pub(crate) async fn show(bus: &Connection, summary: &str, body: &str) -> zbus::Result<()> {
    let actions: &[&str] = &[];
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let notify = Message::method_call(NOTIFICATIONS_PATH, "Notify")?
        .destination(NOTIFICATIONS)?
        .interface(NOTIFICATIONS)?
        .with_flags(Flags::NoAutoStart)?
        .with_flags(Flags::NoReplyExpected)?
        .build(&(
            APP_NAME,
            NEW_NOTIFICATION,
            ICON,
            summary,
            body,
            actions,
            hints,
            SERVER_TIMEOUT,
        ))?;
    bus.send(&notify).await
}
