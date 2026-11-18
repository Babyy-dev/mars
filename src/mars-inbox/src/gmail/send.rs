//! Answers, sent through Gmail's SMTP with the same app password. Gmail files its own
//! copy in Sent; ours is kept at once under the same Message-ID, so the copy finds it there.

use anyhow::{Context, Result, anyhow, bail};
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use super::Gm;
use super::mail::{GMAIL_ID, Mail, Person};
use super::sync::keep;

const SMTP: &str = "smtp.gmail.com";
/// What Gmail takes as one mail's attachments.
const MAX_BYTES: u64 = 25 * 1024 * 1024;

/// The mail to answer: the one asked for, else the newest from someone else, else the newest.
fn answered(gm: &Gm, chat: &str, message: &str) -> Result<Mail> {
    if !message.is_empty() {
        return gm.kept(chat, message);
    }
    let kept = gm.store.messages(chat, 0, u32::MAX)?;
    let newest = kept.iter().rev().find(|shown| !shown.me).or(kept.last()).ok_or_else(|| anyhow!("no mail to answer"))?;
    gm.kept(chat, &newest.id)
}

/// To whom an answer goes: the sender (or whom they asked answers to go to), and with
/// `everyone` also the rest it went to, never you.
fn recipients(answered: &Mail, me: &str, everyone: bool) -> (Vec<Person>, Vec<Person>) {
    let mine = answered.from.is(me);
    let mut to = if mine {
        answered.to.clone()
    } else if answered.reply_to.is_empty() {
        vec![answered.from.clone()]
    } else {
        answered.reply_to.clone()
    };
    let mut cc = Vec::new();
    if everyone {
        let rest = answered.to.iter().chain(&answered.cc).filter(|person| !person.is(me));
        for person in rest {
            if !to.iter().chain(&cc).any(|kept| kept.is(&person.address)) {
                cc.push(person.clone());
            }
        }
    }
    to.retain(|person| !person.is(me));
    (to, cc)
}

fn subject_of(answered: &Mail) -> String {
    if answered.subject.to_ascii_lowercase().starts_with("re:") {
        answered.subject.clone()
    } else {
        format!("Re: {}", answered.subject)
    }
}

/// The words typed, then the answered mail quoted below them as Gmail quotes it.
fn body_of(text: &str, answered: &Mail) -> String {
    let when = chrono::DateTime::from_timestamp(answered.ts, 0)
        .map(|at| at.with_timezone(&chrono::Local).format("%a, %-d %b %Y at %H:%M").to_string())
        .unwrap_or_default();
    let quoted: String = answered.text.lines().map(|line| format!("\n> {line}")).collect();
    format!("{text}\n\nOn {when}, {} wrote:{quoted}\n", answered.from.line())
}

fn mailbox(person: &Person) -> Result<Mailbox> {
    let name = (!person.name.is_empty()).then(|| person.name.clone());
    Ok(Mailbox::new(name, person.address.parse().with_context(|| format!("{}: not an address", person.address))?))
}

/// The files to attach, read: (name, type, bytes), within what Gmail takes in one mail.
async fn attachments(files: &[String]) -> Result<Vec<(String, String, Vec<u8>)>> {
    let mut read = Vec::new();
    let mut total = 0;
    for path in files {
        let bytes = tokio::fs::read(path).await.with_context(|| format!("reading {path}"))?;
        total += bytes.len() as u64;
        if total > MAX_BYTES {
            bail!("too big for one mail: Gmail takes {} MB at most", MAX_BYTES / (1024 * 1024));
        }
        let name = std::path::Path::new(path).file_name().map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
        let mime = crate::mime::mime_of(&name, &bytes).to_string();
        read.push((name, mime, bytes));
    }
    Ok(read)
}

pub async fn reply(gm: &Gm, chat: &str, message: &str, text: &str, everyone: bool, files: &[String]) -> Result<String> {
    let login = gm.login()?;
    let answered = answered(gm, chat, message)?;
    let (to, cc) = recipients(&answered, &login.address, everyone);
    if to.is_empty() && cc.is_empty() {
        return Err(anyhow!("nobody to answer"));
    }
    let mut references = answered.references.clone();
    references.push(answered.id.clone());
    references.retain(|id| !id.starts_with(GMAIL_ID));
    let mut builder = lettre::Message::builder()
        .from(mailbox(&Person { name: String::new(), address: login.address.clone() })?)
        .subject(subject_of(&answered))
        .references(references.iter().map(|id| format!("<{id}>")).collect::<Vec<_>>().join(" "))
        .message_id(None);
    if !answered.id.starts_with(GMAIL_ID) {
        builder = builder.in_reply_to(format!("<{}>", answered.id));
    }
    for person in &to {
        builder = builder.to(mailbox(person)?);
    }
    for person in &cc {
        builder = builder.cc(mailbox(person)?);
    }
    let words = SinglePart::plain(body_of(text, &answered));
    let files = attachments(files).await?;
    let attached = files.iter().map(|(name, mime, bytes)| (name.clone(), mime.clone(), bytes.len() as u64)).collect();
    let sent = if files.is_empty() {
        builder.singlepart(words)?
    } else {
        let mut parts = MultiPart::mixed().singlepart(words);
        for (name, mime, bytes) in files {
            parts = parts.singlepart(Attachment::new(name).body(bytes, ContentType::parse(&mime)?));
        }
        builder.multipart(parts)?
    };
    let id = sent.headers().get_raw("Message-ID").unwrap_or_default().trim_matches(['<', '>', ' ']).to_string();
    let transport = AsyncSmtpTransport::<Tokio1Executor>::relay(SMTP)?
        .credentials(Credentials::new(login.address.clone(), login.password.clone()))
        .build();
    transport.send(sent).await.map_err(|e| anyhow!("Gmail didn't take the mail: {e}"))?;
    let mail = Mail {
        id: id.clone(),
        subject: subject_of(&answered),
        from: Person { name: String::new(), address: login.address },
        to,
        cc,
        ts: chrono::Utc::now().timestamp(),
        text: text.to_string(),
        attachments: attached,
        references,
        ..Mail::default()
    };
    keep(gm, chat, &mail, true)?;
    gm.announce(chat, &id).await;
    gm.notes.forget(chat).await;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::{Mail, Person, body_of, recipients, subject_of};

    fn person(name: &str, address: &str) -> Person {
        Person { name: name.into(), address: address.into() }
    }

    fn asked() -> Mail {
        Mail {
            subject: "Lunch".into(),
            from: person("Asha", "asha@example.com"),
            to: vec![person("You", "you@example.com"), person("Ravi", "ravi@example.com")],
            cc: vec![person("", "meera@example.com"), person("", "asha@example.com")],
            text: "Friday?\nOr Monday.".into(),
            ..Mail::default()
        }
    }

    #[test]
    fn an_answer_goes_to_the_sender_or_to_everyone_but_you() {
        let (to, cc) = recipients(&asked(), "YOU@example.com", false);
        assert_eq!((to, cc), (vec![person("Asha", "asha@example.com")], vec![]));
        let (to, cc) = recipients(&asked(), "you@example.com", true);
        assert_eq!(to, [person("Asha", "asha@example.com")]);
        assert_eq!(cc, [person("Ravi", "ravi@example.com"), person("", "meera@example.com")]);
    }

    #[test]
    fn an_answer_honours_reply_to_and_your_own_mail_goes_where_it_went() {
        let mut list = asked();
        list.reply_to = vec![person("", "list@example.com")];
        assert_eq!(recipients(&list, "you@example.com", false).0, [person("", "list@example.com")]);
        let mut yours = asked();
        yours.from = person("", "you@example.com");
        assert_eq!(recipients(&yours, "you@example.com", false).0, [person("Ravi", "ravi@example.com")]);
    }

    #[test]
    fn the_answer_quotes_what_it_answers() {
        assert_eq!(subject_of(&asked()), "Re: Lunch");
        let body = body_of("Friday.", &asked());
        assert!(body.starts_with("Friday.\n\nOn "));
        assert!(body.ends_with(" Asha <asha@example.com> wrote:\n> Friday?\n> Or Monday.\n"));
    }
}
