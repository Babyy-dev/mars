use std::time::Duration;

use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::Instant;
use zbus::Connection;
use zbus::fdo::NameOwnerChangedStream;

use super::agent::{AGENT_PATH, Agent, AgentCall};
use super::helper::HelperPlace;
use super::registration::{self, POLKITD};
use super::requests::{Offered, Requests};
use crate::hub::Follower;
use crate::mailbox::{Cmd, CmdError};
use crate::module::Ctx;
use crate::util::{objmgr, sleep_until};

pub(super) const TOPIC: &str = "polkit";
const UI_TOPIC: &str = "ui.shown";
const SESSION_TOPIC: &str = "session";
const LOCK_SURFACES: [&str; 2] = ["lock", "unlock"];
const RETRY_REGISTER: Duration = Duration::from_secs(30);

pub(super) struct Serving {
    ctx: Ctx,
    conn: Connection,
    calls: mpsc::UnboundedReceiver<AgentCall>,
    polkitd_owners: NameOwnerChangedStream,
    ui: Follower,
    offered: mpsc::UnboundedReceiver<Offered>,
    requests: Requests,
    retry_at: Option<Instant>,
    said_waiting: bool,
}

impl Serving {
    pub(super) async fn start(ctx: Ctx, helper: HelperPlace) -> anyhow::Result<Serving> {
        let conn = objmgr::system_bus().await?;
        let (calls_tx, calls) = mpsc::unbounded_channel();
        conn.object_server()
            .at(AGENT_PATH, Agent { calls: calls_tx })
            .await?;
        let polkitd_owners = zbus::fdo::DBusProxy::new(&conn)
            .await?
            .receive_name_owner_changed_with_args(&[(0, POLKITD)])
            .await?;
        let ui = ctx.hub.follow(&[UI_TOPIC, SESSION_TOPIC]);
        let (offered_tx, offered) = mpsc::unbounded_channel();
        let requests = Requests::new(
            ctx.hub.clone(),
            ctx.id,
            helper,
            UiView::of(&ctx),
            offered_tx,
        );
        Ok(Serving {
            ctx,
            conn,
            calls,
            polkitd_owners,
            ui,
            offered,
            requests,
            retry_at: None,
            said_waiting: false,
        })
    }

    pub(super) async fn run(mut self) -> anyhow::Result<()> {
        self.register().await;
        loop {
            let give_up_at = self.requests.give_up_at();
            let wake_at = self.requests.wake_at();
            tokio::select! {
                Some(call) = self.calls.recv() => match call {
                    AgentCall::Begin(begin) => self.requests.begin(begin).await,
                    AgentCall::Cancel { cookie } => self.requests.cancel_cookie(&cookie).await,
                },
                said = self.requests.next_said() => {
                    if let Some(said) = said {
                        self.requests.said(said).await;
                    }
                }
                Some(offered) = self.offered.recv() => self.requests.offered(offered).await,
                cmd = self.ctx.cmd() => self.answer(cmd).await,
                _ = self.ui.changed_topics() => {
                    self.requests.ui_changed(UiView::of(&self.ctx)).await;
                }
                () = sleep_until(give_up_at) => self.requests.give_up(),
                () = sleep_until(wake_at) => self.requests.go_on().await,
                () = sleep_until(self.retry_at) => self.register().await,
                changed = self.polkitd_owners.next() => {
                    let Some(changed) = changed else { anyhow::bail!("the system bus went away") };
                    if changed.args()?.new_owner().is_some() {
                        log::info!("polkit: polkitd started again");
                        self.register().await;
                    }
                }
            }
        }
    }

    async fn register(&mut self) {
        self.retry_at = None;
        match registration::register(&self.conn).await {
            Ok(()) => {
                log::info!("polkit: registered");
                self.said_waiting = false;
                self.publish("registered", None);
            }
            Err(error) => {
                if !self.said_waiting {
                    log::warn!(
                        "polkit: not the agent yet ({error}); trying every {} s",
                        RETRY_REGISTER.as_secs()
                    );
                    self.said_waiting = true;
                }
                self.retry_at = Some(Instant::now() + RETRY_REGISTER);
                self.publish("waiting", Some(&error.to_string()));
            }
        }
    }

    fn publish(&self, agent: &str, why: Option<&str>) {
        self.ctx.state(TOPIC, json!({"agent": agent, "why": why}));
    }

    async fn answer(&mut self, cmd: Cmd) {
        match cmd.verb.as_str() {
            "prompt.answer" => self.requests.answer(cmd).await,
            "prompt.cancel" => self.requests.cancel_prompt(cmd).await,
            "prompt.password" => self.requests.use_password(cmd).await,
            verb => cmd
                .reply
                .err(CmdError::unknown(format!("no command {verb}"))),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct UiView {
    pub(super) here: bool,
    pub(super) locked: bool,
}

impl UiView {
    fn of(ctx: &Ctx) -> UiView {
        let shown = ctx.hub.get(UI_TOPIC).unwrap_or_default();
        let session = ctx.hub.get(SESSION_TOPIC).unwrap_or_default();
        let flag = |state: &Value, key: &str| state[key].as_bool().unwrap_or_default();
        let lock_shown = shown["surfaces"].as_array().is_some_and(|surfaces| {
            surfaces
                .iter()
                .filter_map(Value::as_str)
                .any(|surface| LOCK_SURFACES.contains(&surface))
        });
        UiView {
            here: flag(&shown, "ui"),
            locked: lock_shown || flag(&session, "locked") || flag(&session, "sleeping"),
        }
    }
}
