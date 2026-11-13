//! Voice calls, one at a time: ringing, answering, placing, hanging up. The call itself
//! (signalling, the relay, the codec) is the library's; this holds where the one call
//! stands, feeds it the microphone and the speakers, and tells the shell.
//!
//! Group calls and video are left to the phone: a group call is announced, not answered
//! here, and a video call is answered with sound only.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use log::{info, warn};
use whatsapp_rust::Client;
use whatsapp_rust::prelude::*;
use whatsapp_rust::types::call::{CallAction, IncomingCall};
use whatsapp_rust::voip::{CallEvent, CallHandle};
use whatsapp_rust::wacore::voip_control::CallPhase;

use super::{APP, Wa, media, now_secs};
use crate::audio::{self, Ring};
use crate::bus::Call;
use crate::notify::{self, Notification};
use crate::store::{Message, status};

const ANSWER: &str = "answer";
const DECLINE: &str = "decline";
/// An offer older than this when it reaches us has rung out on the phone already.
const STALE: Duration = Duration::from_secs(45);
/// Nobody rings longer than this; the caller's own hang-up normally comes well before.
const RING_FOR: Duration = Duration::from_secs(60);

struct Live {
    info: Call,
    /// The offer, while it's still ours to answer.
    offer: Option<IncomingCall>,
    handle: Option<CallHandle>,
    ring: Option<Ring>,
    note: u32,
    /// When sound first went both ways (s); 0 before.
    connected: i64,
}

#[derive(Default)]
pub struct Calls {
    live: Mutex<Option<Live>>,
}

/// How a call came to its end, for the line it leaves in the chat.
enum End {
    Missed,
    Declined,
    Over,
}

impl Calls {
    pub fn info(&self) -> Call {
        self.live.lock().unwrap().as_ref().map(|live| live.info.clone()).unwrap_or_default()
    }

    fn is(&self, id: &str) -> bool {
        self.live.lock().unwrap().as_ref().is_some_and(|live| live.info.id == id)
    }

    fn set_state(&self, id: &str, state: &str) -> bool {
        let mut live = self.live.lock().unwrap();
        match live.as_mut() {
            Some(live) if live.info.id == id && live.info.state != state => {
                live.info.state = state.to_string();
                if state == "active" && live.connected == 0 {
                    live.connected = now_secs();
                    live.info.since = live.connected;
                }
                true
            }
            _ => false,
        }
    }

    /// The notification's button, if `note` is the call's.
    pub fn button(&self, note: u32, key: &str) -> Option<&'static str> {
        let live = self.live.lock().unwrap();
        let live = live.as_ref().filter(|live| live.note == note && note != 0)?;
        match key {
            ANSWER | "default" if live.info.state == "ringing" => Some(ANSWER),
            DECLINE => Some(DECLINE),
            _ => None,
        }
    }
}

async fn changed(wa: &Wa) {
    if let Some(bus) = wa.bus() {
        bus.call_changed().await;
    }
}

/// Do Not Disturb is the shell's (its notifications' state file): no ringing then.
fn do_not_disturb() -> bool {
    let Ok(root) = crate::state_root() else { return false };
    std::fs::read_to_string(root.join("notifications.json")).is_ok_and(|text| text.contains("\"dnd\": true"))
}

fn length(seconds: i64) -> String {
    match (seconds / 60, seconds % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

/// The call is over, however it ended: forget it, and leave a line in its chat.
async fn finish(wa: &Wa, id: &str, end: End) {
    let Some(live) = ({
        let mut slot = wa.calls.live.lock().unwrap();
        if slot.as_ref().is_some_and(|live| live.info.id == id) { slot.take() } else { None }
    }) else {
        return;
    };
    drop(live.ring);
    if live.note != 0 {
        notify::close(live.note).await;
    }
    let kind = if live.info.video { "video" } else { "voice" };
    let incoming = live.info.incoming;
    let text = match end {
        End::Missed if incoming => format!("Missed {kind} call"),
        End::Missed => "No answer".to_string(),
        End::Declined if incoming => format!("Declined {kind} call"),
        End::Declined => "Call declined".to_string(),
        End::Over if live.connected > 0 => format!("Voice call · {}", length(now_secs() - live.connected)),
        End::Over if incoming => format!("Missed {kind} call"),
        End::Over => "No answer".to_string(),
    };
    let missed = incoming && live.connected == 0 && !matches!(end, End::Declined);
    let chat = live.info.chat.as_str();
    let message_id = format!("call-{id}");
    let message = Message {
        chat,
        id: &message_id,
        sender: if incoming { chat } else { "" },
        sender_name: "",
        from_me: !incoming,
        ts: now_secs(),
        kind: "call",
        text: &text,
        quoted: "",
        status: status::SENT,
        raw: None,
    };
    // A missed call waits for you like a message; any other is only history.
    if wa.store.add_message(&message, false, missed).unwrap_or(false)
        && let (Some(bus), Ok(Some(shown))) = (wa.bus(), wa.store.message(chat, &message_id))
    {
        bus.message(chat, shown).await;
    }
    if missed && !wa.store.muted(chat) {
        let picture = media::cached_picture(&wa.pictures, chat);
        let picture = (!picture.is_empty()).then(|| std::path::PathBuf::from(picture));
        wa.notes.show(chat, &live.info.name, text, picture.as_deref()).await;
    }
    info!("call {id} over");
    changed(wa).await;
}

/// Follows a call that has a handle until it ends.
fn watch(wa: Arc<Wa>, handle: CallHandle) {
    tokio::spawn(async move {
        let id = handle.call_id().to_string();
        let mut events = handle.take_events();
        let mut tick = tokio::time::interval(Duration::from_millis(400));
        // A call just placed may not have a phase yet: "none" only means over once it had one.
        let mut begun = false;
        loop {
            tokio::select! {
                () = handle.wait_ended() => break,
                event = async {
                    match events.as_mut() {
                        Some(events) => events.recv().await.ok(),
                        None => std::future::pending().await,
                    }
                } => match event {
                    Some(CallEvent::MediaConnected) => {
                        if wa.calls.set_state(&id, "active") {
                            changed(&wa).await;
                        }
                    }
                    Some(CallEvent::Closed(why)) => {
                        info!("call {id}: media closed ({why:?})");
                        break;
                    }
                    Some(CallEvent::MediaSetupFailed(why)) => warn!("call {id}: {why}"),
                    Some(_) => {}
                    None => events = None,
                },
                _ = tick.tick() => {
                    let phase = handle.phase();
                    begun |= phase.is_some();
                    let state = match phase {
                        Some(CallPhase::Connecting) => "connecting",
                        Some(CallPhase::Active) if handle.media_connected() => "active",
                        Some(CallPhase::Ended) => break,
                        None if begun => break,
                        _ => continue,
                    };
                    if wa.calls.set_state(&id, state) {
                        changed(&wa).await;
                    }
                }
            }
        }
        handle.hangup_local().await;
        finish(&wa, &id, End::Over).await;
    });
}

pub async fn on_event(wa: &Arc<Wa>, client: &Arc<Client>, event: &Event) {
    match event {
        Event::IncomingCall(call) => match &call.action {
            CallAction::Offer { call_id, is_video, group_jid, .. } => {
                on_offer(wa, client, call, call_id, *is_video, group_jid.is_some() || call.group.is_some()).await;
            }
            // Before it was answered this is the caller giving up; after, the end of the call.
            CallAction::Terminate { call_id, .. } => {
                let unanswered = wa.calls.live.lock().unwrap().as_ref().is_some_and(|live| live.handle.is_none());
                if wa.calls.is(call_id) && unanswered {
                    finish(wa, call_id, End::Missed).await;
                }
            }
            CallAction::Reject { call_id, .. } => {
                if wa.calls.is(call_id) {
                    let handle = wa.calls.live.lock().unwrap().as_ref().and_then(|live| live.handle.clone());
                    if let Some(handle) = handle {
                        handle.hangup_local().await;
                    }
                    finish(wa, call_id, End::Declined).await;
                }
            }
            _ => {}
        },
        Event::MissedCall(missed) => {
            if wa.calls.is(&missed.call_id) {
                finish(wa, &missed.call_id, End::Missed).await;
            }
        }
        // Answered or declined on the phone: nothing left to do here, and nothing was missed.
        Event::CallEndedElsewhere(elsewhere) => {
            let ours = {
                let mut slot = wa.calls.live.lock().unwrap();
                if slot.as_ref().is_some_and(|live| live.info.id == elsewhere.call_id && live.handle.is_none()) {
                    slot.take()
                } else {
                    None
                }
            };
            if let Some(live) = ours {
                drop(live.ring);
                if live.note != 0 {
                    notify::close(live.note).await;
                }
                changed(wa).await;
            }
        }
        _ => {}
    }
}

async fn on_offer(wa: &Arc<Wa>, client: &Arc<Client>, call: &IncomingCall, id: &str, video: bool, group: bool) {
    let chat = wa.canon(client, &call.from).await;
    let name = wa.store.name_of(&chat, call.notify.as_deref().unwrap_or(""), false);
    let kind = if video { "video" } else { "voice" };
    let old = call.offline
        || call.timestamp.is_some_and(|at| now_secs() - at.timestamp() > STALE.as_secs() as i64);
    if old {
        return; // it rang on the phone while we were away; the phone has its missed call
    }
    if group {
        let _ = notify::send(Notification {
            app: APP,
            icon: "call-start",
            title: &name,
            body: &format!("Group {kind} call. Answer it on your phone."),
            category: "call.incoming",
            ..Default::default()
        })
        .await;
        return;
    }
    if wa.calls.live.lock().unwrap().is_some() {
        // Already on a call: the second caller gets "busy", as on the phone.
        let _ = client.voip().reject(call).await;
        return;
    }
    let jid: Option<Jid> = chat.parse().ok();
    let picture = match &jid {
        Some(jid) => media::picture(wa, client, jid).await,
        None => None,
    };
    let muted = wa.store.muted(&chat) || do_not_disturb();
    let ring = if muted { None } else { audio::ring().map_err(|e| warn!("can't ring: {e}")).ok() };
    let info = Call {
        id: id.to_string(),
        chat: chat.clone(),
        name: name.clone(),
        picture: picture.as_deref().and_then(|path| path.to_str()).unwrap_or("").to_string(),
        state: "ringing".to_string(),
        incoming: true,
        video,
        muted: false,
        since: now_secs(),
    };
    *wa.calls.live.lock().unwrap() =
        Some(Live { info, offer: Some(call.clone()), handle: None, ring, note: 0, connected: 0 });
    changed(wa).await;
    info!("call {id}: ringing");
    let note = notify::send(Notification {
        app: APP,
        icon: "call-start",
        title: &name,
        body: &format!("Incoming {kind} call"),
        image: picture.as_deref(),
        actions: &[(ANSWER, "Answer"), (DECLINE, "Decline")],
        critical: true,
        category: "call.incoming",
        ..Default::default()
    })
    .await;
    if let (Ok(note), Some(live)) = (note, wa.calls.live.lock().unwrap().as_mut()) {
        live.note = note;
    }
    // Should the caller's hang-up never reach us, it still stops ringing.
    let (wa, id) = (wa.clone(), id.to_string());
    tokio::spawn(async move {
        tokio::time::sleep(RING_FOR).await;
        let ringing = wa.calls.live.lock().unwrap().as_ref().is_some_and(|live| live.info.id == id && live.handle.is_none());
        if ringing {
            finish(&wa, &id, End::Missed).await;
        }
    });
}

pub async fn answer(wa: &Arc<Wa>) -> Result<()> {
    let offer = {
        let mut slot = wa.calls.live.lock().unwrap();
        let live = slot.as_mut().ok_or_else(|| anyhow!("no call is ringing"))?;
        live.ring = None;
        live.offer.take().ok_or_else(|| anyhow!("that call is answered already"))?
    };
    let id = offer.action.call_id().to_string();
    let client = wa.client()?;
    let started = async {
        let (mic, speaker) = (audio::microphone()?, audio::speaker()?);
        client.voip().accept(&offer).audio(mic, speaker).start().await.map_err(|e| anyhow!("{e}"))
    };
    let handle = match started.await {
        Ok(handle) => handle,
        Err(e) => {
            // Couldn't take it (no microphone, say): the caller hears a decline, not endless ringing.
            let _ = client.voip().reject(&offer).await;
            finish(wa, &id, End::Missed).await;
            return Err(e);
        }
    };
    let note = {
        let mut slot = wa.calls.live.lock().unwrap();
        match slot.as_mut().filter(|live| live.info.id == id) {
            Some(live) => {
                live.handle = Some(handle.clone());
                live.info.state = "connecting".to_string();
                std::mem::take(&mut live.note)
            }
            None => 0,
        }
    };
    if note != 0 {
        notify::close(note).await;
    }
    changed(wa).await;
    watch(wa.clone(), handle);
    Ok(())
}

pub async fn start(wa: &Arc<Wa>, chat: &str) -> Result<()> {
    if chat.ends_with("@g.us") {
        bail!("group calls aren't placed from here yet");
    }
    let client = wa.client()?;
    let peer: Jid = chat.parse().map_err(|e| anyhow!("bad chat id {chat}: {e}"))?;
    if wa.calls.live.lock().unwrap().is_some() {
        bail!("already on a call");
    }
    let name = wa.store.name_of(chat, "", false);
    let (mic, speaker) = (audio::microphone()?, audio::speaker()?);
    let handle = client.voip().call(&peer).audio(mic, speaker).start().await.map_err(|e| anyhow!("{e}"))?;
    let info = Call {
        id: handle.call_id().to_string(),
        chat: chat.to_string(),
        name,
        picture: media::cached_picture(&wa.pictures, chat),
        state: "calling".to_string(),
        incoming: false,
        video: false,
        muted: false,
        since: now_secs(),
    };
    info!("call {}: calling", info.id);
    *wa.calls.live.lock().unwrap() =
        Some(Live { info, offer: None, handle: Some(handle.clone()), ring: None, note: 0, connected: 0 });
    changed(wa).await;
    watch(wa.clone(), handle);
    Ok(())
}

/// Ends the call, whatever state it's in: declines one that's ringing, hangs up any other.
pub async fn hang_up(wa: &Arc<Wa>) -> Result<()> {
    let (id, offer, handle) = {
        let mut slot = wa.calls.live.lock().unwrap();
        let live = slot.as_mut().ok_or_else(|| anyhow!("no call"))?;
        live.ring = None;
        (live.info.id.clone(), live.offer.take(), live.handle.clone())
    };
    if let Some(handle) = handle {
        info!("call {id}: hanging up ({:?})", handle.terminate().await);
        finish(wa, &id, End::Over).await;
    } else if let Some(offer) = offer {
        if let Ok(client) = wa.client() {
            let _ = client.voip().reject(&offer).await;
        }
        finish(wa, &id, End::Declined).await;
    }
    Ok(())
}

pub async fn mute(wa: &Arc<Wa>, muted: bool) -> Result<()> {
    let handle = wa.calls.live.lock().unwrap().as_ref().and_then(|live| live.handle.clone());
    let handle = handle.ok_or_else(|| anyhow!("no call"))?;
    handle.set_muted(muted).await.map_err(|e| anyhow!("{e}"))?;
    if let Some(live) = wa.calls.live.lock().unwrap().as_mut() {
        live.info.muted = muted;
    }
    changed(wa).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths() {
        assert_eq!(length(7), "7 s");
        assert_eq!(length(120), "2 min");
        assert_eq!(length(125), "2 min 5 s");
    }
}
