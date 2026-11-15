use std::fmt::Write;

use serde_json::Map;
use serde_json::Value;

use super::session::Session;
use super::session::Status;
use crate::util::py;

const MINUTE_S: f64 = 60.0;
const HOUR_S: f64 = 3600.0;
const DAY_S: f64 = 86400.0;
const JUST_NOW: &str = "just now";

const BASH_DESCRIPTION_CHARS: usize = 70;
const BASH_COMMAND_CHARS: usize = 40;
const SEARCH_PATTERN_CHARS: usize = 30;
const WEB_QUERY_CHARS: usize = 40;
const AGENT_DESCRIPTION_CHARS: usize = 50;
const QUESTION_CHARS: usize = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Elapsed {
    Shown,
    Hidden,
}

fn arg(input: &Value, key: &str) -> String {
    match input.get(key) {
        Some(v) if py::truthy(v) => py::stringify(v),
        _ => String::new(),
    }
}

#[must_use]
pub(super) fn first_line(text: &str, most: usize) -> String {
    let first = text.split('\n').next().unwrap_or("");
    let line = py::split(first).join(" ");
    if line.chars().count() <= most {
        return line;
    }
    let cut: String = line.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end_matches(py::space))
}

fn file_name(input: &Value, key: &str) -> String {
    let path = arg(input, key);
    let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    if name.is_empty() {
        "a file".to_string()
    } else {
        name.to_string()
    }
}

fn describe_bash(input: &Value) -> String {
    let description = first_line(&arg(input, "description"), BASH_DESCRIPTION_CHARS);
    if description.is_empty() {
        format!(
            "Run {}",
            first_line(&arg(input, "command"), BASH_COMMAND_CHARS)
        )
    } else {
        description
    }
}

fn describe_web_fetch(input: &Value) -> String {
    let url = arg(input, "url");
    let host = without_scheme(&url).split('/').next().unwrap_or("");
    if host.is_empty() {
        "Read a page".into()
    } else {
        format!("Read {host}")
    }
}

fn describe_question(input: &Value) -> String {
    let question = match input.get("questions") {
        Some(Value::Array(questions)) => match questions.first() {
            Some(Value::Object(first)) => first.get("question").cloned().unwrap_or(Value::Null),
            _ => Value::String(String::new()),
        },
        _ => Value::String(String::new()),
    };
    let question = if py::truthy(&question) {
        py::stringify(&question)
    } else {
        "a question".into()
    };
    first_line(&question, QUESTION_CHARS)
}

fn describe_mcp(tool: &str) -> String {
    let parts: Vec<&str> = tool.split("__").collect();
    let mut said = format!("Use {}", parts[1].replace('_', " "));
    if let Some(action) = parts.get(2) {
        write!(said, ": {}", action.replace('_', " ")).expect("writing to a String");
    }
    said
}

#[must_use]
pub(super) fn describe(tool: &str, input: &Value) -> String {
    let no_input = Value::Object(Map::new());
    let input = if input.is_object() { input } else { &no_input };
    let text = |key: &str, most: usize| first_line(&arg(input, key), most);
    match tool {
        "Bash" => describe_bash(input),
        "Edit" | "MultiEdit" => format!("Edit {}", file_name(input, "file_path")),
        "NotebookEdit" => format!("Edit {}", file_name(input, "notebook_path")),
        "Write" => format!("Write {}", file_name(input, "file_path")),
        "Read" => format!("Read {}", file_name(input, "file_path")),
        "Grep" | "Glob" => format!("Search for {}", text("pattern", SEARCH_PATTERN_CHARS)),
        "WebFetch" => describe_web_fetch(input),
        "WebSearch" => format!("Search the web for {}", text("query", WEB_QUERY_CHARS)),
        "Agent" | "Task" => {
            let description = text("description", AGENT_DESCRIPTION_CHARS);
            if description.is_empty() {
                "Agent: working".into()
            } else {
                format!("Agent: {description}")
            }
        }
        "AskUserQuestion" => describe_question(input),
        "ExitPlanMode" => "approve its plan".into(),
        "TodoWrite" | "TaskCreate" | "TaskUpdate" => "Plan the next steps".into(),
        "Skill" => match input.get("skill") {
            Some(v) if py::truthy(v) => format!("Use the {} skill", py::stringify(v)),
            _ => "Use a skill".into(),
        },
        mcp if mcp.starts_with("mcp__") => describe_mcp(mcp),
        "" => String::new(),
        other => format!("Use {other}"),
    }
}

fn without_scheme(url: &str) -> &str {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    match rest {
        Some(rest) => rest.strip_prefix("www.").unwrap_or(rest),
        None => url,
    }
}

#[must_use]
pub(super) fn last_step(line: &[u8]) -> Option<String> {
    let entry: Value = serde_json::from_slice(line).ok()?;
    let message = entry.get("message").filter(|m| py::truthy(m))?;
    let Value::Array(parts) = message.get("content")? else {
        return None;
    };
    let tool_use = parts
        .iter()
        .rev()
        .find(|part| part.get("type").and_then(Value::as_str) == Some("tool_use"))?;
    let name = tool_use
        .get("name")
        .filter(|v| py::truthy(v))
        .map(py::stringify)
        .unwrap_or_default();
    let no_input = Value::Object(Map::new());
    let input = tool_use
        .get("input")
        .filter(|v| py::truthy(v))
        .unwrap_or(&no_input);
    Some(describe(&name, input))
}

#[must_use]
pub(super) fn ago(since: f64, now: f64) -> String {
    let seconds = (now - since).max(0.0);
    if seconds < MINUTE_S {
        JUST_NOW.into()
    } else if seconds < HOUR_S {
        format!("{} min", (seconds / MINUTE_S).floor())
    } else if seconds < DAY_S {
        format!("{} h", (seconds / HOUR_S).floor())
    } else {
        let days = (seconds / DAY_S).floor();
        let plural = if days > 1.0 { "s" } else { "" };
        format!("{days} day{plural}")
    }
}

fn waiting_text(session: &Session, doing: &str) -> String {
    match (session.wants_permission(), doing.is_empty()) {
        (true, true) => "wants permission".to_string(),
        (true, false) => format!("wants to {}", lower_first(doing)),
        (false, true) => "has a question".to_string(),
        (false, false) => format!("asks: {doing}"),
    }
}

fn idle_text(state: &str, how_long: &str) -> String {
    if how_long == JUST_NOW {
        format!("{state} {JUST_NOW}")
    } else {
        format!("{state} {how_long} ago")
    }
}

#[must_use]
pub(super) fn state_text(session: &Session, now: f64, doing: &str, elapsed: Elapsed) -> String {
    let how_long = ago(session.since, now);
    match session.status {
        Status::Waiting => {
            let what = waiting_text(session, doing);
            match elapsed {
                Elapsed::Shown => format!("{what} · {how_long}"),
                Elapsed::Hidden => what,
            }
        }
        Status::Busy if doing.is_empty() => format!("thinking · {how_long}"),
        Status::Busy => format!("{doing} · {how_long}"),
        Status::Idle if session.fresh() && how_long == JUST_NOW => "new".into(),
        Status::Idle if session.fresh() => idle_text("opened", &how_long),
        Status::Idle if session.unseen => idle_text("finished", &how_long),
        Status::Idle => idle_text("done", &how_long),
    }
}

fn lower_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}
