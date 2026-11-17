use std::time::Duration;

use serde_json::Value;
use serde_json::json;

use super::bindings;
use super::overview;
use super::socket;
use super::socket::LuaVerb;
use crate::mailbox::Cmd;
use crate::mailbox::CmdError;
use crate::module::Ctx;

const RUN_BINDING_AFTER: Duration = Duration::from_millis(150);
const DONE: &str = "ok";
const VERBS: [&str; 4] = [
    "hypr.focus_window",
    "hypr.focus_workspace",
    "hypr.move_window",
    "hypr.run_binding",
];

struct Request {
    verb: LuaVerb,
    code: String,
    after: Duration,
}

impl Request {
    fn dispatch(code: String) -> Request {
        Request {
            verb: LuaVerb::Dispatch,
            code,
            after: Duration::ZERO,
        }
    }
}

fn window_address(args: &Value) -> Result<&str, CmdError> {
    let address = args.get("address").and_then(Value::as_str).unwrap_or("");
    let hex = address.strip_prefix("0x").unwrap_or("");
    if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CmdError::bad_request(
            "address: a window's address (0x...)".into(),
        ));
    }
    Ok(address)
}

fn workspace_number(args: &Value) -> Result<i64, CmdError> {
    args.get("num")
        .and_then(Value::as_i64)
        .ok_or_else(|| CmdError::bad_request("num: a workspace's number".into()))
}

fn request_for(verb: &str, args: &Value) -> Result<Request, CmdError> {
    match verb {
        "hypr.focus_window" => {
            let address = window_address(args)?;
            Ok(Request::dispatch(format!(
                "hl.dsp.focus({{ window = 'address:{address}' }})"
            )))
        }
        "hypr.focus_workspace" => {
            let num = workspace_number(args)?;
            Ok(Request::dispatch(format!(
                "hl.dsp.focus({{ workspace = '{num}' }})"
            )))
        }
        "hypr.move_window" => {
            let address = window_address(args)?;
            let num = workspace_number(args)?;
            Ok(Request::dispatch(format!(
                "hl.dsp.window.move({{ window = 'address:{address}', workspace = '{num}', follow = false }})"
            )))
        }
        _ => {
            let keys = args
                .get("keys")
                .and_then(Value::as_str)
                .ok_or_else(|| CmdError::bad_request("keys: a binding's keys".into()))?;
            Ok(Request {
                verb: LuaVerb::Eval,
                code: format!("mars_run_binding({})", Value::from(keys)),
                after: RUN_BINDING_AFTER,
            })
        }
    }
}

async fn send(request: Request) -> Result<Value, CmdError> {
    let answer = socket::lua(request.verb, &request.code)
        .await
        .map_err(|e| CmdError::new("failed", format!("Hyprland: {e}")))?;
    if answer == DONE {
        Ok(json!({}))
    } else {
        Err(CmdError::new("failed", format!("Hyprland: {answer}")))
    }
}

pub(super) fn answer(ctx: &Ctx, cmd: Cmd) {
    if cmd.verb == "hypr.overview" {
        answer_overview(ctx, cmd);
        return;
    }
    if cmd.verb == "hypr.bindings" {
        answer_bindings(ctx, cmd);
        return;
    }
    if !VERBS.contains(&cmd.verb.as_str()) {
        let message = format!("no command {}", cmd.verb);
        cmd.reply.err(CmdError::unknown(message));
        return;
    }
    let request = ctx
        .acting()
        .and_then(|()| request_for(&cmd.verb, &cmd.args));
    let request = match request {
        Ok(request) => request,
        Err(refused) => {
            cmd.reply.err(refused);
            return;
        }
    };
    ctx.spawn(async move {
        tokio::time::sleep(request.after).await;
        cmd.reply.send(send(request).await);
    });
}

fn answer_overview(ctx: &Ctx, cmd: Cmd) {
    let monitor = cmd
        .args
        .get("monitor")
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
        .map(str::to_string);
    ctx.spawn(async move {
        let answer = match overview::read(monitor.as_deref()).await {
            Ok(Some(model)) => Ok(model),
            Ok(None) => Err(CmdError::new(
                "failed",
                "Hyprland has no such monitor".into(),
            )),
            Err(e) => Err(CmdError::new("failed", format!("Hyprland: {e}"))),
        };
        cmd.reply.send(answer);
    });
}

fn answer_bindings(ctx: &Ctx, cmd: Cmd) {
    ctx.spawn(async move {
        let answer = bindings::read()
            .await
            .map(|groups| json!({ "groups": groups }))
            .map_err(|e| CmdError::new("failed", format!("Hyprland: {e}")));
        cmd.reply.send(answer);
    });
}
