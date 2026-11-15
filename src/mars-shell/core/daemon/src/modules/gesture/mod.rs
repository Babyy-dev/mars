mod libinput;
mod touchpad;
mod track;
mod vertical;

use std::thread;

use mars_core_proto::Kind;
use serde_json::json;
use tokio::sync::mpsc;

use crate::mailbox::CmdError;
use crate::module::BoxFuture;
use crate::module::Ctx;
use crate::module::Module;
use touchpad::Fingers;
use touchpad::Swipe;
use vertical::Rise;

pub(super) struct Gesture;

impl Module for Gesture {
    fn id(&self) -> &'static str {
        "gesture"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("gesture.swipe".into(), Kind::Stream),
            ("gesture.rise".into(), Kind::Stream),
        ]
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            let (swipes_tx, mut swipes) = mpsc::unbounded_channel();
            thread::Builder::new()
                .name("gesture".into())
                .spawn(move || touchpad::follow_swipes(&swipes_tx))?;
            let mut moving = false;
            let mut reader_alive = true;
            loop {
                tokio::select! {
                    swipe = swipes.recv(), if reader_alive => match swipe {
                        Some(Fingers::Swipe(swipe)) => publish(&ctx, swipe, &mut moving),
                        Some(Fingers::Rise(rise)) => publish_rise(&ctx, rise),
                        None => reader_alive = false,
                    },
                    cmd = ctx.cmd() => {
                        let verb = cmd.verb.clone();
                        cmd.reply.err(CmdError::unknown(format!("no command {verb}")));
                    }
                }
            }
        })
    }
}

fn publish(ctx: &Ctx, swipe: Swipe, moving: &mut bool) {
    let message = match swipe {
        Swipe::Move { from, to, progress } => {
            let phase = if *moving { "update" } else { "begin" };
            *moving = true;
            json!({"phase": phase, "from": from, "to": to, "progress": progress})
        }
        Swipe::End { from, to } => {
            *moving = false;
            json!({"phase": "end", "from": from, "to": to, "progress": null})
        }
    };
    ctx.val("gesture.swipe", message);
}

fn publish_rise(ctx: &Ctx, rise: Rise) {
    let message = match rise {
        Rise::Begin { travel_mm } => json!({"phase": "begin", "travel": travel_mm, "speed": null}),
        Rise::Move { travel_mm } => json!({"phase": "update", "travel": travel_mm, "speed": null}),
        Rise::End {
            travel_mm,
            speed_mm_s,
        } => json!({"phase": "end", "travel": travel_mm, "speed": speed_mm_s}),
    };
    ctx.val("gesture.rise", message);
}
