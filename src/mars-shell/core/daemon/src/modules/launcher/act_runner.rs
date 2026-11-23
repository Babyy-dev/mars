use serde_json::Value;
use serde_json::json;

use super::act::Act;
use super::act::OPEN_PANEL;
use super::act::Step;
use crate::mailbox::CmdError;
use crate::module::Ctx;

const LAUNCH_VERBS: [&str; 3] = ["spawn.app", "spawn.open", "spawn.cmd"];

pub(super) fn run_act(ctx: &Ctx, act: &Act, token: Option<&str>) {
    let mut steps = act.steps.clone();
    if let Some(token) = token {
        give_token(&mut steps, token);
    }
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

fn give_token(steps: &mut [Step], token: &str) {
    for step in steps
        .iter_mut()
        .filter(|step| LAUNCH_VERBS.contains(&step.verb.as_str()))
    {
        if let Value::Object(args) = &mut step.args {
            args.insert("token".into(), json!(token));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_launching_steps_carry_the_token() {
        let act = Act::command("spawn.app", json!({"desktop_id": "a.desktop"}))
            .then("hypr.focus_window", json!({"address": "0x1"}))
            .then("spawn.cmd", json!({"argv": ["x"]}));
        let mut steps = act.steps;
        give_token(&mut steps, "T");
        let tokens: Vec<Option<&Value>> = steps.iter().map(|step| step.args.get("token")).collect();
        assert_eq!(tokens, [Some(&json!("T")), None, Some(&json!("T"))]);
    }
}
