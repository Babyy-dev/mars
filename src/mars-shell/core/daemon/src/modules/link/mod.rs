mod devices;
mod linking;
mod pairing;
mod service;
mod setup;
mod sound;

use anyhow::Context;
use mars_core_proto::Kind;
use serde_json::Value;
use tokio::sync::mpsc;

use crate::module::{BoxFuture, Ctx, Module};
use linking::{Linking, SOUND_TOPIC, TOPIC};
use service::{Service, Signals};

pub(super) struct Link;

impl Module for Link {
    fn id(&self) -> &'static str {
        "link"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            (TOPIC.into(), Kind::State),
            (SOUND_TOPIC.into(), Kind::State),
        ]
    }

    fn latest_key(&self, _verb: &str, _args: &Value) -> Option<String> {
        None
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            let connection = zbus::Connection::session().await?;
            let mut signals = Signals::listen(&connection).await?;
            let service = Service::new(&connection).await?;
            let (came_tx, mut came) = mpsc::unbounded_channel();
            let owner = service::owner(&connection).await;
            let mut linking = Linking::new(ctx.clone(), service, came_tx, owner);
            loop {
                tokio::select! {
                    heard = signals.next() => linking.heard(heard.context("link: the session bus went away")?),
                    Some(came) = came.recv() => linking.came(came),
                    cmd = ctx.cmd() => linking.command(cmd),
                }
            }
        })
    }
}
