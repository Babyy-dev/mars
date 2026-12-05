mod choices;
mod commands;
mod mime_apps_list;
mod opening;
mod roles;
mod search_path;
mod terminals;
#[cfg(test)]
mod tests;
mod uri_opener;

use serde_json::{Value, json};

use super::files::mime::MimeDb;
use super::spawn;
use crate::args;
use crate::hub::Hub;
use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, Module};
use crate::util::desktop;
use commands::Read;
use opening::{Launch, NO_APP, OpenRequest};
use search_path::SearchPath;
pub(super) use terminals::ChosenTerminal;
pub(super) use uri_opener::{AppOpening, Opening, no_app_or_file_manager};

pub(super) struct Handlers;

impl Module for Handlers {
    fn id(&self) -> &'static str {
        "handlers"
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            loop {
                let cmd = ctx.cmd().await;
                start_answering(&ctx, cmd);
            }
        })
    }
}

#[derive(Clone, Copy)]
enum Verb {
    List,
    All,
    Open,
    NewWindow,
    SetDefault,
    Roles,
    SetRole,
}

impl Verb {
    fn of(verb: &str) -> Option<Verb> {
        match verb {
            "handlers.list" => Some(Verb::List),
            "handlers.all" => Some(Verb::All),
            "handlers.open" => Some(Verb::Open),
            "handlers.new_window" => Some(Verb::NewWindow),
            "handlers.set_default" => Some(Verb::SetDefault),
            "handlers.roles" => Some(Verb::Roles),
            "handlers.set_role" => Some(Verb::SetRole),
            _ => None,
        }
    }

    fn acts(self) -> bool {
        matches!(
            self,
            Verb::Open | Verb::NewWindow | Verb::SetDefault | Verb::SetRole
        )
    }
}

fn start_answering(ctx: &Ctx, cmd: Cmd) {
    let Some(verb) = Verb::of(&cmd.verb) else {
        let error = CmdError::unknown(format!("no command {}", cmd.verb));
        return cmd.reply.err(error);
    };
    if verb.acts()
        && let Err(error) = ctx.acting()
    {
        return cmd.reply.err(error);
    }
    let Cmd { args, reply, .. } = cmd;
    let hub = ctx.hub.clone();
    ctx.spawn(async move {
        let answer = tokio::task::spawn_blocking(move || answer(verb, &args))
            .await
            .unwrap_or_else(|error| Err(CmdError::new("failed", error.to_string())));
        let finished = match answer {
            Ok(Answer::Done(value)) => Ok(value),
            Ok(Answer::Opening { launches, token }) => {
                start(&hub, &launches, token.as_deref()).await
            }
            Ok(Answer::NewWindow { app, action, token }) => {
                spawn::start_app_action(&hub, &app, action.as_deref(), token.as_deref())
                    .await
                    .map(|()| json!({"app": app}))
            }
            Err(error) => Err(error),
        };
        reply.send(finished);
    });
}

enum Answer {
    Done(Value),
    Opening {
        launches: Vec<Launch>,
        token: Option<String>,
    },
    NewWindow {
        app: String,
        action: Option<String>,
        token: Option<String>,
    },
}

fn read_now() -> Result<Read, CmdError> {
    Read::now(
        SearchPath::from_env(),
        desktop::installed_apps(),
        MimeDb::load(),
    )
    .map_err(|error| CmdError::new("failed", error.to_string()))
}

#[must_use]
pub(super) fn chosen_terminal() -> Option<(String, Option<String>)> {
    terminals::chosen_entry()
}

pub(super) fn default_opening(uri: &str) -> Result<Opening, CmdError> {
    uri_opener::default_opening(&read_now()?, uri)
}

fn answer(verb: Verb, request: &Value) -> Result<Answer, CmdError> {
    let read = read_now()?;
    match verb {
        Verb::List => Ok(Answer::Done(read.list(args::filled_text(request, "mime")?))),
        Verb::All => Ok(Answer::Done(read.all())),
        Verb::Open => Ok(Answer::Opening {
            token: args::optional_text(request, "token")?.map(String::from),
            launches: opening::launches(&read, OpenRequest::parse(request)?)?,
        }),
        Verb::NewWindow => {
            let mime = args::filled_text(request, "mime")?;
            let (_, choices) = read.opening_choices(mime);
            let app = choices
                .default
                .ok_or_else(|| CmdError::new(NO_APP, format!("no app opens {mime}")))?;
            let entry = read
                .apps
                .entry(&app)
                .ok_or_else(|| CmdError::not_found(format!("no app {app}")))?;
            Ok(Answer::NewWindow {
                action: spawn::new_window_action(entry).map(String::from),
                token: args::optional_text(request, "token")?
                    .filter(|token| !token.is_empty())
                    .map(String::from),
                app,
            })
        }
        Verb::SetDefault => {
            let mime = args::filled_text(request, "mime")?;
            read.set_default(mime, args::filled_text(request, "app")?)?;
            Ok(Answer::Done(json!({})))
        }
        Verb::Roles => Ok(Answer::Done(read.roles())),
        Verb::SetRole => {
            let role = args::filled_text(request, "role")?;
            read.set_role(role, args::filled_text(request, "app")?)?;
            Ok(Answer::Done(json!({})))
        }
    }
}

async fn start(hub: &Hub, launches: &[Launch], token: Option<&str>) -> Result<Value, CmdError> {
    let mut launched = Vec::new();
    for launch in launches {
        spawn::start_app_with_files(hub, &launch.app, &launch.paths, token).await?;
        launched.push(json!({"app": launch.app, "count": launch.paths.len()}));
    }
    Ok(json!({"launched": launched}))
}
