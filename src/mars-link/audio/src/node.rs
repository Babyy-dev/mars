use std::ffi::CString;
use std::ffi::c_char;
use std::ffi::c_int;
use std::io;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::process::Stdio;

use rustix::io::Errno;
use rustix::net::AddressFamily;
use rustix::net::RecvFlags;
use rustix::net::SendFlags;
use rustix::net::SocketFlags;
use rustix::net::SocketType;
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::process::Child;
use tokio::process::Command;

use crate::wire::Heard;
use crate::wire::Told;

pub const COMMAND: &str = "audio-node";
const MOST_MESSAGE_BYTES: usize = 2048;
const PIPEWIRE_DIR: &str = "PIPEWIRE_RUNTIME_DIR";
const PIPEWIRE_REMOTE: &str = "PIPEWIRE_REMOTE";

unsafe extern "C" {
    fn mars_link_audio_node(argc: c_int, argv: *mut *mut c_char) -> c_int;
}

#[must_use]
pub fn run(arguments: impl IntoIterator<Item = String>) -> i32 {
    let owned: Vec<CString> = arguments
        .into_iter()
        .filter_map(|argument| CString::new(argument).ok())
        .collect();
    let mut pointers: Vec<*mut c_char> = owned
        .iter()
        .map(|argument| argument.as_ptr().cast_mut())
        .collect();
    pointers.push(std::ptr::null_mut());
    let count = c_int::try_from(owned.len()).unwrap_or(c_int::MAX);
    // SAFETY: `pointers` holds `count` NUL-terminated strings owned by `owned`, then a null
    // pointer, as C's argv; both outlive the call and the node only reads them.
    unsafe { mars_link_audio_node(count, pointers.as_mut_ptr()) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeKind {
    Speaker,
    Microphone,
}

impl NodeKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            NodeKind::Speaker => "speaker",
            NodeKind::Microphone => "microphone",
        }
    }
}

const SHORT_KEY_LEN: usize = 8;

#[must_use]
pub fn node_name(kind: NodeKind, device: &str) -> String {
    let short: String = device
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(SHORT_KEY_LEN)
        .collect();
    format!("mars-link.{}.{short}", kind.as_str())
}

pub struct NodeSpec<'a> {
    pub kind: NodeKind,
    pub name: &'a str,
    pub description: &'a str,
    pub device: &'a str,
}

pub struct NodeLink {
    socket: AsyncFd<OwnedFd>,
}

impl NodeLink {
    pub async fn heard(&self) -> io::Result<Option<Heard>> {
        let mut buffer = [0; MOST_MESSAGE_BYTES];
        loop {
            let length = self
                .socket
                .async_io(Interest::READABLE, |socket| {
                    rustix::net::recv(socket, &mut buffer, RecvFlags::DONTWAIT)
                        .map(|(length, _)| length)
                        .map_err(io::Error::from)
                })
                .await?;
            if length == 0 {
                return Ok(None);
            }
            if let Some(heard) = Heard::read(&buffer[..length]) {
                return Ok(Some(heard));
            }
        }
    }

    pub fn tell(&self, told: &Told<'_>) {
        let sent = rustix::net::send(
            self.socket.get_ref(),
            &told.message(),
            SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
        );
        match sent {
            Ok(_) | Err(Errno::AGAIN) => {}
            Err(error) => log::debug!("the audio node didn't take a message: {error}"),
        }
    }
}

pub fn spawn(
    program: &Path,
    spec: &NodeSpec<'_>,
    pipewire_dir: Option<&Path>,
) -> io::Result<(Child, NodeLink)> {
    let (ours, theirs) = rustix::net::socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )?;
    let mut command = Command::new(program);
    command
        .args([
            COMMAND,
            spec.kind.as_str(),
            spec.name,
            spec.description,
            spec.device,
        ])
        .stdin(Stdio::from(theirs))
        .stdout(Stdio::null())
        .kill_on_drop(true);
    if let Some(dir) = pipewire_dir {
        command.env(PIPEWIRE_DIR, dir).env_remove(PIPEWIRE_REMOTE);
    }
    let child = command.spawn()?;
    // SAFETY: the AsyncFd owns the socket, so the descriptor stays open and the same for its
    // whole life.
    let socket = unsafe { AsyncFd::register(ours) }.map_err(|refused| refused.into_parts().1)?;
    Ok((child, NodeLink { socket }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_names_carry_the_kind_and_the_key_start() {
        assert_eq!(
            node_name(NodeKind::Speaker, "a+b/cdEFgh12345"),
            "mars-link.speaker.abcdEFgh"
        );
        assert_eq!(
            node_name(NodeKind::Microphone, "xyz"),
            "mars-link.microphone.xyz"
        );
    }
}
