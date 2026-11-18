mod choices;
mod focus;
mod idle_inhibitor;
mod playing;

use mars_core_proto::Kind;
use serde_json::Value;

use crate::mailbox::CmdError;
use crate::module::BoxFuture;
use crate::module::Ctx;
use crate::module::Module;
use playing::Playing;

pub(super) struct GameMode;

impl Module for GameMode {
    fn id(&self) -> &'static str {
        "gamemode"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![(playing::TOPIC.into(), Kind::State)]
    }

    fn latest_key(&self, _verb: &str, _args: &Value) -> Option<String> {
        None
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            let mut active_window = ctx.hub.follow(&[playing::ACTIVE_WINDOW]);
            let mut playing = Playing::start(&ctx).await?;
            loop {
                tokio::select! {
                    _ = active_window.changed_topics() => playing.follow_focus(&ctx).await?,
                    cmd = ctx.cmd() => match cmd.verb.as_str() {
                        "gamemode.set" => playing.set(&ctx, cmd).await,
                        verb => cmd
                            .reply
                            .err(CmdError::unknown(format!("no command {verb}"))),
                    }
                }
            }
        })
    }
}
