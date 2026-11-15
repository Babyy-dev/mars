use serde_json::json;

use super::act::Act;
use super::act::OPEN_PANEL;
use crate::mailbox::CmdError;
use crate::module::Ctx;

pub(super) fn run_act(ctx: &Ctx, act: &Act) {
    let mut steps = act.steps.clone();
    if let Some(open) = steps.iter().position(|s| s.verb == OPEN_PANEL) {
        let step = steps.remove(open);
        ctx.event("ui", OPEN_PANEL, step.args);
    }
    let Some(last) = steps.len().checked_sub(1) else {
        return;
    };
    let hub = ctx.hub.clone();
    let on_fail = act.on_fail.clone();
    ctx.spawn(async move {
        for (i, step) in steps.into_iter().enumerate() {
            let answer = hub
                .ask(&step.verb, step.args)
                .await
                .unwrap_or_else(|_| Err(CmdError::new("internal", "no answer".into())));
            let Err(e) = answer else { continue };
            log::warn!("launcher: {}: {} {}", step.verb, e.code, e.msg);
            if let (true, Some(notice)) = (i == last, &on_fail) {
                hub.tell(
                    "notify",
                    "notify.post",
                    json!({"app": notice.app, "summary": notice.summary, "body": e.msg}),
                );
            }
            return;
        }
    });
}
