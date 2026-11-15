mod agent;
mod helper;
mod registration;
mod requests;
mod serving;

use mars_core_proto::Kind;
use serde_json::json;

use crate::module::{BoxFuture, Ctx, Module};
use crate::options::Profile;
use helper::HelperPlace;
use serving::{Serving, TOPIC};

pub(super) struct Polkit;

impl Module for Polkit {
    fn id(&self) -> &'static str {
        "polkit"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![(TOPIC.into(), Kind::State)]
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            if !ctx.opts.may_act(ctx.id) {
                return observe(ctx).await;
            }
            let helper = match HelperPlace::stand_in() {
                Some(stand_in) => stand_in,
                None if ctx.opts.profile == Profile::Test => {
                    anyhow::bail!("a test core never runs PAM: give it MARS_POLKIT_HELPER")
                }
                None => HelperPlace::system(),
            };
            Serving::start(ctx, helper).await?.run().await
        })
    }
}

async fn observe(ctx: Ctx) -> anyhow::Result<()> {
    ctx.state(TOPIC, json!({"agent": "observing", "why": null}));
    loop {
        let cmd = ctx.cmd().await;
        let refusal = ctx
            .acting()
            .expect_err("an observing core refuses every command");
        cmd.reply.err(refusal);
    }
}
