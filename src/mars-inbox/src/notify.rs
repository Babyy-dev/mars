//! Desktop notifications, straight to the notification daemon on the session bus.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use futures_util::StreamExt;
use tokio::sync::OnceCell;
use zbus::Connection;
use zbus::zvariant::Value;

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;

    fn close_notification(&self, id: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    fn action_invoked(&self, id: u32, action_key: String) -> zbus::Result<()>;

    #[zbus(signal)]
    fn notification_closed(&self, id: u32, reason: u32) -> zbus::Result<()>;
}

static PROXY: OnceCell<NotificationsProxy<'static>> = OnceCell::const_new();

async fn proxy() -> Result<&'static NotificationsProxy<'static>> {
    Ok(PROXY
        .get_or_try_init(|| async {
            let bus = Connection::session().await?;
            NotificationsProxy::new(&bus).await
        })
        .await?)
}

#[derive(Default)]
pub struct Notification<'a> {
    /// The service, shown as the app: "WhatsApp".
    pub app: &'a str,
    pub icon: &'a str,
    pub title: &'a str,
    /// Plain text; escaped here, since the daemon reads the body as markup.
    pub body: &'a str,
    /// The sender's picture, when we have one.
    pub image: Option<&'a Path>,
    /// (key, label) pairs; the key "default" is what a click on it does.
    pub actions: &'a [(&'a str, &'a str)],
    /// The notification this one takes the place of (0 for none).
    pub replaces: u32,
    /// Needs you now and stays until dismissed (a call, being signed out).
    pub critical: bool,
    /// "im.received", "call.incoming", ...
    pub category: &'a str,
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Shows it and returns the id the daemon gave it.
pub async fn send(n: Notification<'_>) -> Result<u32> {
    let mut hints: HashMap<&str, Value> = HashMap::new();
    if !n.category.is_empty() {
        hints.insert("category", Value::from(n.category));
    }
    if n.critical {
        hints.insert("urgency", Value::from(2u8));
    }
    if let Some(path) = n.image.and_then(Path::to_str) {
        hints.insert("image-path", Value::from(path));
    }
    let actions: Vec<&str> = n.actions.iter().flat_map(|(key, label)| [*key, *label]).collect();
    let id = proxy()
        .await?
        .notify(n.app, n.replaces, n.icon, n.title, &escape(n.body), &actions, hints, -1)
        .await?;
    Ok(id)
}

/// Takes one back (it was read elsewhere).
pub async fn close(id: u32) {
    if let Ok(proxy) = proxy().await {
        let _ = proxy.close_notification(id).await;
    }
}

pub enum Outcome {
    Action(u32, String),
    Closed(u32),
}

/// Runs until the bus goes away, handing each button press and each close to `on`.
pub async fn watch<F, Fut>(on: F) -> Result<()>
where
    F: Fn(Outcome) -> Fut,
    Fut: Future<Output = ()>,
{
    let proxy = proxy().await?;
    let mut actions = proxy.receive_action_invoked().await?;
    let mut closes = proxy.receive_notification_closed().await?;
    loop {
        tokio::select! {
            Some(signal) = actions.next() => {
                if let Ok(args) = signal.args() {
                    on(Outcome::Action(args.id, args.action_key)).await;
                }
            }
            Some(signal) = closes.next() => {
                if let Ok(args) = signal.args() {
                    on(Outcome::Closed(args.id)).await;
                }
            }
            else => return Ok(()),
        }
    }
}
