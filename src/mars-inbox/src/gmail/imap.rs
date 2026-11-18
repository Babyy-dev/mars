//! Gmail over IMAP: a signed-in connection to All Mail, and the commands the daemon uses.
//!
//! Gmail's own extensions do the work: X-GM-THRID (the thread a mail is in), X-GM-LABELS
//! (\Inbox while it's in the inbox), X-GM-RAW (a search written as in Gmail's search box,
//! "category:primary"). async-imap parses X-GM-THRID but has no accessor for it, so a fetch
//! here reads the responses itself.

use std::collections::HashSet;
use std::fmt;
use std::future::Future;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use async_imap::error::Error as ImapError;
use async_imap::imap_proto::{AttributeValue, Response, Status};
use async_imap::types::NameAttribute;
use futures_util::TryStreamExt;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

pub type Session = async_imap::Session<TlsStream<TcpStream>>;

const HOST: &str = "imap.gmail.com";
const PORT: u16 = 993;
/// The longest one exchange with Gmail may take: past it the connection is taken for dead
/// (a laptop woken from sleep keeps a socket nothing answers on).
pub const LONGEST: Duration = Duration::from_secs(60);
/// What a fetch asks of every mail it looks at: enough to place it, not its body.
pub const OUTLINE: &str = "UID X-GM-THRID X-GM-MSGID FLAGS X-GM-LABELS BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)]";
/// The same, and the whole mail.
pub const WHOLE: &str = "UID X-GM-THRID X-GM-MSGID FLAGS X-GM-LABELS BODY.PEEK[]";
/// Which threads a change touched (each row comes with its MODSEQ).
pub const THREADS: &str = "UID X-GM-THRID";

static TLS: LazyLock<TlsConnector> = LazyLock::new(|| {
    let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    TlsConnector::from(Arc::new(ClientConfig::builder().with_root_certificates(roots).with_no_client_auth()))
});

/// Google said no to the address and password (not the network, not a busy server): what
/// to tell the person, who must change something before trying again.
#[derive(Debug)]
pub struct Refused(pub &'static str);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Refused {}

/// Which of Gmail's NOs to LOGIN mean the login itself is wrong. The rest ("Temporary System
/// Error", too many connections, "log in via your web browser") pass, and are tried again.
fn refusal(said: &str) -> Option<Refused> {
    if said.contains("not enabled for IMAP") {
        Some(Refused("IMAP is off for this account: turn it on in Gmail's settings, under Forwarding and POP/IMAP."))
    } else if said.contains("Application-specific password required") {
        Some(Refused("Google wants an app password here, not the account's own password."))
    } else if said.contains("[AUTHENTICATIONFAILED]") {
        Some(Refused("Google didn't accept that address and app password."))
    } else {
        None
    }
}

/// `exchange`, given up on after LONGEST.
pub async fn bounded<T>(exchange: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(LONGEST, exchange).await.map_err(|_| ImapError::ConnectionLost)?
}

/// The connection can't be used any more (as opposed to Gmail saying no to one command).
pub fn broken(e: &anyhow::Error) -> bool {
    e.chain().any(|cause| {
        cause.is::<std::io::Error>()
            || matches!(
                cause.downcast_ref::<ImapError>(),
                Some(ImapError::Io(_) | ImapError::ConnectionLost | ImapError::Parse(_))
            )
    })
}

/// Signs in and opens All Mail (with CONDSTORE, so changes can be asked for since a point).
pub async fn connect(address: &str, password: &str) -> Result<(Session, Folders)> {
    bounded(async {
        let tcp = TcpStream::connect((HOST, PORT)).await.context("reaching Gmail")?;
        tcp.set_nodelay(true)?;
        let tls = TLS.connect(ServerName::try_from(HOST)?, tcp).await.context("Gmail's certificate")?;
        let mut client = async_imap::Client::new(tls);
        client.read_response().await?.ok_or(ImapError::ConnectionLost)?;
        let mut session = match client.login(address, password).await {
            Ok(session) => session,
            Err((ImapError::No(said), _)) => match refusal(&said) {
                Some(refused) => return Err(refused.into()),
                None => bail!("Gmail can't sign in now: {said}"),
            },
            Err((e, _)) => return Err(e.into()),
        };
        let folders = Folders::find(&mut session).await?;
        let opened = session.select_condstore(&folders.all).await?;
        let folders =
            Folders { validity: opened.uid_validity.unwrap_or(0), modseq: opened.highest_modseq.unwrap_or(0), ..folders };
        Ok((session, folders))
    })
    .await
}

/// The folders Gmail names in the account's language, found by what they are for, and
/// where All Mail stood when it was opened.
#[derive(Clone, Default)]
pub struct Folders {
    pub all: String,
    pub trash: String,
    pub validity: u32,
    pub modseq: u64,
}

impl Folders {
    async fn find(session: &mut Session) -> Result<Self> {
        let names: Vec<_> = session.list(None, Some("*")).await?.try_collect().await?;
        let named = |what: NameAttribute<'static>| {
            names.iter().find(|name| name.attributes().contains(&what)).map(|name| name.name().to_string())
        };
        Ok(Self {
            all: named(NameAttribute::All).ok_or_else(|| anyhow!("this account has no All Mail folder"))?,
            trash: named(NameAttribute::Trash).unwrap_or_default(),
            ..Self::default()
        })
    }
}

/// One mail as a fetch saw it.
#[derive(Debug, Default, Clone)]
pub struct Row {
    pub uid: u32,
    pub thread: u64,
    /// Gmail's own id for the mail, the same in every folder.
    pub gmail_id: u64,
    pub modseq: u64,
    pub seen: bool,
    pub flagged: bool,
    pub labels: Vec<String>,
    /// The header or the whole mail, as asked.
    pub data: Vec<u8>,
}

impl Row {
    pub fn in_inbox(&self) -> bool {
        self.labels.iter().any(|label| label == "\\Inbox")
    }

    fn of(attributes: &[AttributeValue]) -> Self {
        let mut row = Row::default();
        for attribute in attributes {
            match attribute {
                AttributeValue::Uid(uid) => row.uid = *uid,
                AttributeValue::GmailThrId(thread) => row.thread = *thread,
                AttributeValue::GmailMsgId(id) => row.gmail_id = *id,
                AttributeValue::ModSeq(modseq) => row.modseq = *modseq,
                AttributeValue::Flags(flags) => {
                    row.seen = flags.iter().any(|flag| flag == "\\Seen");
                    row.flagged = flags.iter().any(|flag| flag == "\\Flagged");
                }
                AttributeValue::GmailLabels(labels) => row.labels = labels.iter().map(|label| unquoted(label)).collect(),
                AttributeValue::BodySection { data: Some(data), .. } => row.data = data.to_vec(),
                _ => {}
            }
        }
        row
    }
}

/// A label as Gmail meant it: it sends system labels quoted ("\\Inbox"), and the parser
/// leaves a quoted string's escapes in.
fn unquoted(label: &str) -> String {
    label.replace("\\\\", "\\").replace("\\\"", "\"")
}

/// `items` (OUTLINE, WHOLE, THREADS) of the mails `uids` names ("4,9,12", "1:*"), and
/// `modifier` after them ("(CHANGEDSINCE 812)", or nothing).
pub async fn fetch(session: &mut Session, uids: &str, items: &str, modifier: &str) -> Result<Vec<Row>> {
    if uids.is_empty() {
        return Ok(Vec::new());
    }
    let command = match modifier {
        "" => format!("UID FETCH {uids} ({items})"),
        _ => format!("UID FETCH {uids} ({items}) {modifier}"),
    };
    let asked = session.run_command(command).await?;
    let mut rows = Vec::new();
    loop {
        let response = session.read_response().await?.ok_or(ImapError::ConnectionLost)?;
        match response.parsed() {
            Response::Fetch(_, attributes) => {
                let row = Row::of(attributes);
                // (Gmail also tells of changes made elsewhere unasked, as a FETCH without
                // the thread every fetch here asks for)
                if row.thread != 0 {
                    rows.push(row);
                }
            }
            Response::Done { tag, status, outcome } if *tag == asked => {
                if *status != Status::Ok {
                    bail!("fetching: {}", outcome.information.as_deref().unwrap_or("refused"));
                }
                return Ok(rows);
            }
            _ => {}
        }
    }
}

/// Text as one IMAP quoted string.
pub fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A search as typed in Gmail's search box, as an IMAP argument.
pub fn gmail_search(query: &str) -> String {
    format!("X-GM-RAW {}", quoted(query))
}

/// The mails `criteria` finds (IMAP SEARCH criteria), the oldest first.
pub async fn search(session: &mut Session, criteria: &str) -> Result<Vec<u32>> {
    let found: HashSet<u32> = session.uid_search(criteria).await?;
    let mut uids: Vec<u32> = found.into_iter().collect();
    uids.sort_unstable();
    Ok(uids)
}

pub fn uid_set(uids: &[u32]) -> String {
    uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

/// Adds (`+`) or takes away (`-`) flags or labels: `change` "+FLAGS.SILENT (\Seen)",
/// "-X-GM-LABELS (\Inbox)".
pub async fn store(session: &mut Session, uids: &[u32], change: &str) -> Result<()> {
    if uids.is_empty() {
        return Ok(());
    }
    let _: Vec<_> = session.uid_store(uid_set(uids), change).await?.try_collect().await?;
    Ok(())
}

pub async fn move_to(session: &mut Session, uids: &[u32], folder: &str) -> Result<()> {
    if uids.is_empty() {
        return Ok(());
    }
    session.uid_mv(uid_set(uids), folder).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Refused, gmail_search, refusal, unquoted, uid_set};

    #[test]
    fn a_search_is_quoted_as_one_argument() {
        assert_eq!(gmail_search(r#"from:"Asha" in:inbox"#), r#"X-GM-RAW "from:\"Asha\" in:inbox""#);
    }

    #[test]
    fn uids_go_as_a_list() {
        assert_eq!(uid_set(&[4, 9, 12]), "4,9,12");
    }

    #[test]
    fn a_quoted_system_label_reads_as_gmail_means_it() {
        assert_eq!(unquoted(r"\\Inbox"), r"\Inbox");
        assert_eq!(unquoted(r#"Muy \"Importante\""#), r#"Muy "Importante""#);
    }

    #[test]
    fn only_a_wrong_login_is_refused_and_says_what_to_change() {
        let Some(Refused(said)) = refusal("[ALERT] Your account is not enabled for IMAP use.") else { panic!() };
        assert!(said.starts_with("IMAP is off"));
        let Some(Refused(said)) = refusal("[ALERT] Application-specific password required: https://support.google.com/")
        else {
            panic!()
        };
        assert!(said.contains("app password"));
        let Some(Refused(said)) = refusal("[AUTHENTICATIONFAILED] Invalid credentials (Failure)") else { panic!() };
        assert!(said.starts_with("Google didn't accept"));
        assert!(refusal("[UNAVAILABLE] Temporary System Error").is_none());
        assert!(refusal("[ALERT] Too many simultaneous connections. (Failure)").is_none());
    }
}
