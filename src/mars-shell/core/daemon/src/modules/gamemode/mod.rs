mod choices;
mod focus;
mod key_values;
mod launch_option_files;
mod launch_options;
mod local_config;
mod playing;
mod processes;
mod steam_games;
mod steam_play;

use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::Value;

use crate::mailbox::CmdError;
use crate::module::BoxFuture;
use crate::module::Ctx;
use crate::module::DEFAULT_COMMAND_TIMEOUT;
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

    fn timeout(&self, verb: &str) -> Option<Duration> {
        Some(match verb {
            "gamemode.launch_options" => steam_games::REWRITE_TIMEOUT,
            _ => DEFAULT_COMMAND_TIMEOUT,
        })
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
                    Some(ended) = playing.rewriting_ended() => {
                        playing.launch_options_rewritten(&ctx, ended).await?;
                    }
                    cmd = ctx.cmd() => match cmd.verb.as_str() {
                        "gamemode.set" => playing.set(&ctx, cmd).await,
                        "gamemode.launch_options" => playing.rewrite_launch_options(&ctx, cmd).await,
                        "gamemode.recount" => playing.recount(&ctx, cmd).await?,
                        verb => cmd
                            .reply
                            .err(CmdError::unknown(format!("no command {verb}"))),
                    }
                }
            }
        })
    }
}
