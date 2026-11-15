use std::io;
use std::sync::Arc;

use mars_core_proto::msg::UnknownRole;
use mars_core_proto::{FromCore, PROTO, Role, ToCore};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::OwnedWriteHalf;

use crate::hub::{self, ClientId, Hub, Outbox};
use crate::stall;
use crate::util::lines::read_line;

const READ_BUFFER_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum After {
    Continue,
    Bye,
}

pub(super) async fn serve(hub: Hub, stream: UnixStream) {
    if let Err(error) = serve_client(hub, stream).await {
        log::debug!("connection: {error}");
    }
}

async fn serve_client(hub: Hub, stream: UnixStream) -> io::Result<()> {
    let uid = stream.peer_cred()?.uid();
    if uid != rustix::process::getuid().as_raw() {
        log::warn!("refused a connection from uid {uid}");
        return Ok(());
    }
    let (reader, mut writer) = stream.into_split();
    let mut reader = BufReader::with_capacity(READ_BUFFER_BYTES, reader);
    let mut line = Vec::new();
    if !read_line(&mut reader, &mut line).await? {
        return Ok(());
    }
    let Some(role) = hello_role(&line, &mut writer).await? else {
        return Ok(());
    };
    line.clear();
    let (id, out) = hub.add_client(role);
    let writing = stall::spawn(
        "clients",
        hub::write_loop(Arc::clone(&out), hub.clone(), writer),
    );
    loop {
        tokio::select! {
            read = read_line(&mut reader, &mut line) => match read {
                Ok(true) => {
                    if handle(&hub, id, &out, &line) == After::Bye {
                        break;
                    }
                    line.clear();
                }
                Ok(false) => break,
                Err(error) => {
                    log::debug!("client {id}: {error}");
                    break;
                }
            },
            () = out.closed() => break,
        }
    }
    hub.drop_client(id);
    out.close("");
    if let Err(error) = writing.await {
        log::warn!("client {id}'s writer: {error}");
    }
    Ok(())
}

async fn hello_role(line: &[u8], writer: &mut OwnedWriteHalf) -> io::Result<Option<Role>> {
    let refusal = match serde_json::from_slice::<ToCore>(line) {
        Ok(ToCore::Hello { proto, .. }) if proto != PROTO => bye("proto", Some(PROTO)),
        Ok(ToCore::Hello {
            role, build, pid, ..
        }) => match role.parse::<Role>() {
            Ok(parsed) => {
                if let Some(build) = build.filter(|build| build != hub::build_id()) {
                    log::info!(
                        "{role} (pid {}) was built as {build}; core is {}",
                        pid.unwrap_or(0),
                        hub::build_id()
                    );
                }
                return Ok(Some(parsed));
            }
            Err(UnknownRole) => bye("role", None),
        },
        _ => bye("hello", None),
    };
    writer.write_all(&refusal).await?;
    Ok(None)
}

fn bye(why: &str, proto: Option<u32>) -> Vec<u8> {
    FromCore::Bye {
        why: why.into(),
        proto,
    }
    .to_line()
}

fn handle(hub: &Hub, id: ClientId, out: &Outbox, line: &[u8]) -> After {
    let msg = match serde_json::from_slice::<ToCore>(line) {
        Ok(msg) => msg,
        Err(error) => {
            out.push(hub::line(&FromCore::Err {
                id: None,
                code: "bad_request".into(),
                msg: format!("not a message: {error}").into(),
                detail: None,
            }));
            return After::Continue;
        }
    };
    match msg {
        ToCore::Sub { id: cmd_id, topics } => hub.subscribe(id, cmd_id, &topics),
        ToCore::Unsub { id: cmd_id, topics } => hub.unsubscribe(id, cmd_id, &topics),
        ToCore::Resync { topic } => hub.resync(id, &topic),
        ToCore::Cmd {
            id: cmd_id,
            verb,
            args,
        } => hub.route(id, cmd_id, verb, args),
        ToCore::Hello { .. } => out.push(hub::line(&FromCore::Err {
            id: None,
            code: "bad_request".into(),
            msg: "hello was already said".into(),
            detail: None,
        })),
        ToCore::Bye { .. } => return After::Bye,
    }
    After::Continue
}
