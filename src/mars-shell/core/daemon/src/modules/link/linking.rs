use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;
use tokio::time;

use super::devices::{self, Device};
use super::group::GroupState;
use super::look::{LOOK_LIMIT, LookNumber, Looks};
use super::pairing::{Asking, Ending, Pairing};
use super::reach::{self, Reach};
use super::service::{Heard, Said, Service};
use super::setup::{Setup, SetupStatus};
use super::sound::{self, Sound};
use super::switches::on;
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::module::Ctx;
use crate::util::bus_call::CallError;
use crate::util::{qr, send_if_listening};

pub(super) const TOPIC: &str = "link";
pub(super) const SOUND_TOPIC: &str = "link.sound";
pub(super) const NOT_RUNNING: &str = "mars-link isn't running";
const NO_ANSWER: &str = "mars-link didn't answer";
const NO_QR: &str = "Couldn't make the QR code";
const NOTHING_WAITS: &str = "No device is waiting to pair";
const UNKNOWN_DEVICE: &str = "No paired device has that key";

pub(super) enum Came {
    Devices {
        asked: u64,
        rows: Result<Vec<devices::Row>, CallError>,
    },
    Opened {
        generation: u64,
        code: Result<ShownCode, CmdError>,
        reply: Reply,
    },
    Answered {
        accept: bool,
        answer: Result<bool, CallError>,
        reply: Reply,
    },
    DevicesAnswered {
        answer: Result<Vec<devices::Row>, CmdError>,
        reply: Reply,
    },
    Recoded {
        generation: u64,
        code: Option<ShownCode>,
    },
    SetupOpened {
        generation: u64,
        code: Result<ShownCode, CmdError>,
        reply: Reply,
    },
    SetupRead(Result<SetupStatus, CallError>),
    Group(Result<GroupState, CallError>),
    Sound {
        asked: u64,
        sound: Result<Sound, CallError>,
    },
    Together {
        answer: Result<Sound, CmdError>,
        reply: Reply,
    },
    SetupQr {
        text: String,
        rows: Option<Vec<String>>,
    },
    Looked(LookAnswer),
    LookRanOut {
        key: String,
        number: LookNumber,
    },
}

pub(super) struct LookAnswer {
    key: String,
    number: LookNumber,
    answer: Result<(), CallError>,
    reply: Reply,
}

pub(super) struct ShownCode {
    rows: Vec<String>,
    closes_at: u64,
}

pub(super) struct Linking {
    ctx: Ctx,
    service: Service,
    came: UnboundedSender<Came>,
    owner: Option<String>,
    devices: Vec<Device>,
    looks: Looks,
    pairing: Pairing,
    closing_after_pairing: Option<JoinHandle<()>>,
    setup: Option<Setup>,
    setup_owned: bool,
    group: GroupState,
    generation: u64,
    devices_asked: u64,
    devices_shown: u64,
    sound: Sound,
    sound_asked: u64,
    sound_shown: u64,
    reach: Reach,
}

impl Linking {
    pub(super) fn new(
        ctx: Ctx,
        service: Service,
        came: UnboundedSender<Came>,
        reach_came: UnboundedSender<reach::Came>,
        owner: Option<String>,
    ) -> Linking {
        let reach = Reach::new(ctx.clone(), service.clone(), reach_came);
        let mut linking = Linking {
            ctx,
            service,
            came,
            reach,
            owner: None,
            devices: Vec::new(),
            looks: Looks::default(),
            pairing: Pairing::Closed,
            closing_after_pairing: None,
            setup: None,
            setup_owned: false,
            group: GroupState::default(),
            generation: 0,
            devices_asked: 0,
            devices_shown: 0,
            sound: Sound::default(),
            sound_asked: 0,
            sound_shown: 0,
        };
        linking.owner_changed(owner);
        linking
    }

    fn publish(&self) {
        let devices: Vec<Value> = self.devices.iter().map(Device::json).collect();
        self.ctx.state(
            TOPIC,
            json!({
                "present": self.owner.is_some(),
                "devices": devices,
                "pairing": self.pairing.json(),
                "setup": self.setup.as_ref().map(Setup::json),
                "group": self.group.json(),
            }),
        );
    }

    fn publish_sound(&mut self) {
        let mut shown = self.sound.json();
        shown["present"] = Value::Bool(self.owner.is_some());
        self.ctx.state(SOUND_TOPIC, shown);
        self.reach.sound_changed(self.sound.speakers_on());
    }

    pub(super) fn reach(&mut self) -> &mut Reach {
        &mut self.reach
    }

    fn ask_sound(&mut self) {
        self.sound_asked += 1;
        let (service, came, asked) = (self.service.clone(), self.came.clone(), self.sound_asked);
        self.ctx.spawn(async move {
            let sound = sound::read(&service).await;
            send_if_listening(&came, Came::Sound { asked, sound });
        });
    }

    fn ask_devices(&mut self) {
        self.devices_asked += 1;
        let (service, came, asked) = (self.service.clone(), self.came.clone(), self.devices_asked);
        self.ctx.spawn(async move {
            let rows = service.devices().await;
            send_if_listening(&came, Came::Devices { asked, rows });
        });
    }

    fn close_pairing(&mut self) {
        self.generation += 1;
        self.pairing = Pairing::Closed;
    }

    fn owner_changed(&mut self, owner: Option<String>) {
        self.close_pairing();
        self.devices.clear();
        self.looks.clear();
        self.sound = Sound::default();
        self.sound_shown = self.sound_asked;
        self.setup = None;
        self.setup_owned = false;
        self.group = GroupState::default();
        self.owner = owner;
        self.reach.owner_changed(self.owner.is_some());
        self.reach.devices_changed(&self.devices);
        if self.owner.is_some() {
            self.ask_devices();
            self.ask_setup();
            self.ask_group();
            self.ask_sound();
        }
        self.publish();
        self.publish_sound();
    }

    pub(super) fn heard(&mut self, heard: Heard) {
        let said = match heard {
            Heard::Owner(owner) => return self.owner_changed(owner),
            Heard::Said { sender, said } if self.owner.as_ref() == Some(&sender) => said,
            Heard::Said { .. } => return,
        };
        match said {
            Said::DevicesChanged => self.ask_devices(),
            Said::SoundChanged => self.ask_sound(),
            Said::TransferChanged(row) => self.reach.transfer_changed(row),
            Said::DeviceInfoChanged => self.reach.info_changed(),
            Said::CamerasChanged => self.reach.cameras_changed(),
            Said::PairingRequest {
                name,
                model,
                screen,
            } => {
                if let Pairing::Open { asking, .. } = &mut self.pairing {
                    *asking = Some(Asking::new(name, model, screen));
                    self.publish();
                }
            }
            Said::PairingEnded => self.service_ended_pairing(),
            Said::PairingCodeChanged { code } => self.recode(code),
            Said::SetupChanged(status) => self.setup_changed(status),
            Said::GroupStateChanged => self.ask_group(),
            Said::PointersChanged => self.reach.pointers_changed(),
            Said::DisplaysChanged | Said::FacesChanged | Said::Other => {}
        }
    }

    pub(super) fn command(&mut self, cmd: Cmd) {
        if Reach::takes(&cmd.verb, &cmd.args) {
            return self.reach.command(cmd);
        }
        if cmd.verb == "link.cancel" {
            return self.call_off(cmd.reply);
        }
        if cmd.verb == "link.setup_stop" {
            return self.stop_setup(cmd.reply);
        }
        if let Err(denied) = self.ctx.acting() {
            return cmd.reply.err(denied);
        }
        if self.owner.is_none() {
            return cmd.reply.err(CmdError::unavailable(NOT_RUNNING.into()));
        }
        match cmd.verb.as_str() {
            "link.pair" => self.pair(cmd.reply),
            "link.setup" => self.start_setup(cmd.reply),
            "link.answer" => match cmd.args.get("accept").and_then(Value::as_bool) {
                Some(_) if !self.someone_asks() => {
                    cmd.reply.err(CmdError::not_found(NOTHING_WAITS.into()));
                }
                Some(accept) => self.answer(accept, cmd.reply),
                None => cmd
                    .reply
                    .err(CmdError::bad_request("accept: true or false".into())),
            },
            "link.together" => match sound::picked(&cmd.args) {
                Ok((sinks, description)) => self.set_together(sinks, description, cmd.reply),
                Err(error) => cmd.reply.err(error),
            },
            "link.forget" => match self.device_named_in(&cmd.args) {
                Ok(device) => self.forget(device.key, cmd.reply),
                Err(error) => cmd.reply.err(error),
            },
            "link.open_links" => match (self.device_named_in(&cmd.args), on(&cmd.args)) {
                (Ok(device), Ok(opens)) => self.set_opens_links(device.key, opens, cmd.reply),
                (Err(error), _) | (_, Err(error)) => cmd.reply.err(error),
            },
            "link.ping" => match self.device_named_in(&cmd.args) {
                Ok(device) => self.ping(device, cmd.reply),
                Err(error) => cmd.reply.err(error),
            },
            "link.look" => match self.device_named_in(&cmd.args) {
                Ok(device) => self.look(device.key, cmd.reply),
                Err(error) => cmd.reply.err(error),
            },
            verb => cmd
                .reply
                .err(CmdError::unknown(format!("no command {verb}"))),
        }
    }

    pub(super) fn drop_left_over_pairing(&mut self) {
        self.call_off(Reply::none());
    }

    fn call_off(&mut self, reply: Reply) {
        self.stop_owned_setup();
        self.cancel(reply);
    }

    fn device_named_in(&self, args: &Value) -> Result<Device, CmdError> {
        let Some(key) = args.get("key").and_then(Value::as_str) else {
            return Err(CmdError::bad_request("key: a device's key".into()));
        };
        self.devices
            .iter()
            .find(|device| device.key == key)
            .cloned()
            .ok_or_else(|| CmdError::not_found(UNKNOWN_DEVICE.into()))
    }

    fn someone_asks(&self) -> bool {
        matches!(&self.pairing, Pairing::Open { asking: Some(asking), .. } if asking.answer.is_none())
    }

    fn service_ended_pairing(&mut self) {
        let Pairing::Open { asking, .. } = &self.pairing else {
            return;
        };
        let why = match asking {
            None => Ending::Expired,
            Some(asking) if asking.answer.is_none() => Ending::Failed,
            Some(_) => return,
        };
        self.pairing.end(why);
        self.publish();
    }

    fn pair(&mut self, reply: Reply) {
        if !self.pairing.is_closed_or_ended() {
            return reply.send(Ok(json!({})));
        }
        self.generation += 1;
        let generation = self.generation;
        self.pairing = Pairing::Opening { generation };
        self.publish();
        let (service, came) = (self.service.clone(), self.came.clone());
        let earlier_close = self.closing_after_pairing.take();
        self.ctx.spawn(async move {
            earlier_close_finished(earlier_close).await;
            let code = opened(&service).await;
            send_if_listening(
                &came,
                Came::Opened {
                    generation,
                    code,
                    reply,
                },
            );
        });
    }

    fn cancel(&mut self, reply: Reply) {
        let service_may_hold_it = self.pairing.service_may_hold_it();
        if matches!(self.pairing, Pairing::Closed) {
            return reply.send(Ok(json!({})));
        }
        self.close_pairing();
        self.publish();
        if !service_may_hold_it {
            return reply.send(Ok(json!({})));
        }
        let service = self.service.clone();
        self.ctx.spawn(async move {
            reply.send(
                service
                    .cancel_pairing()
                    .await
                    .map(|()| json!({}))
                    .map_err(|e| refused(&e)),
            );
        });
    }

    fn answer(&mut self, accept: bool, reply: Reply) {
        if let Pairing::Open {
            asking: Some(asking),
            ..
        } = &mut self.pairing
        {
            asking.answer = Some(accept);
        }
        self.publish();
        let (service, came) = (self.service.clone(), self.came.clone());
        self.ctx.spawn(async move {
            let answer = service.answer_pairing(accept).await;
            send_if_listening(
                &came,
                Came::Answered {
                    accept,
                    answer,
                    reply,
                },
            );
        });
    }

    fn forget(&self, key: String, reply: Reply) {
        let (service, came) = (self.service.clone(), self.came.clone());
        self.ctx.spawn(async move {
            let answer = forgotten(&service, &key).await;
            send_if_listening(&came, Came::DevicesAnswered { answer, reply });
        });
    }

    fn set_opens_links(&self, key: String, on: bool, reply: Reply) {
        let (service, came) = (self.service.clone(), self.came.clone());
        self.ctx.spawn(async move {
            let answer = opens_links_set(&service, &key, on).await;
            send_if_listening(&came, Came::DevicesAnswered { answer, reply });
        });
    }

    fn set_together(&self, sinks: Vec<String>, description: String, reply: Reply) {
        let (service, came) = (self.service.clone(), self.came.clone());
        self.ctx.spawn(async move {
            let answer = sound::set_together(&service, &sinks, &description)
                .await
                .map_err(|e| refused(&e));
            send_if_listening(&came, Came::Together { answer, reply });
        });
    }

    fn ping(&self, device: Device, reply: Reply) {
        let service = self.service.clone();
        self.ctx.spawn(async move {
            let answer = match service.ping(&device.key).await {
                Ok(true) => Ok(json!({})),
                Ok(false) => Err(CmdError::new(
                    "failed",
                    format!("{} isn't connected", device.name),
                )),
                Err(error) => Err(refused(&error)),
            };
            reply.send(answer);
        });
    }

    fn look(&mut self, key: String, reply: Reply) {
        let number = self.looks.start(&key);
        self.show_looks();
        let (service, came) = (self.service.clone(), self.came.clone());
        self.ctx.spawn(async move {
            let answer = service.look_now().await;
            let looked = LookAnswer {
                key,
                number,
                answer,
                reply,
            };
            send_if_listening(&came, Came::Looked(looked));
        });
    }

    fn looked(&mut self, looked: LookAnswer) {
        let LookAnswer {
            key,
            number,
            answer,
            reply,
        } = looked;
        if let Err(error) = answer {
            if self.looks.failed(&key, number) {
                self.show_looks();
            }
            return reply.err(refused(&error));
        }
        let came = self.came.clone();
        self.ctx.spawn(async move {
            time::sleep(LOOK_LIMIT).await;
            send_if_listening(&came, Came::LookRanOut { key, number });
        });
        reply.send(Ok(json!({})));
    }

    fn look_ran_out(&mut self, key: &str, number: LookNumber) {
        if self.looks.ran_out(key, number) {
            self.show_looks();
        }
    }

    pub(super) fn came(&mut self, came: Came) {
        match came {
            Came::Devices { asked, rows } => self.devices_came(asked, rows),
            Came::Opened {
                generation,
                code,
                reply,
            } => self.pairing_opened(generation, code, reply),
            Came::Answered {
                accept,
                answer,
                reply,
            } => self.answered(accept, answer, reply),
            Came::Recoded { generation, code } => self.recoded(generation, code),
            Came::SetupOpened {
                generation,
                code,
                reply,
            } => self.setup_opened(generation, code, reply),
            Came::SetupRead(status) => match status {
                Ok(status) => self.setup_changed(status),
                Err(error) => log::info!("link: reading the setup network: {error}"),
            },
            Came::Group(group) => match group {
                Ok(group) if group != self.group => {
                    self.group = group;
                    self.publish();
                }
                Ok(_) => {}
                Err(error) => log::info!("link: reading the direct group's state: {error}"),
            },
            Came::SetupQr { text, rows } => {
                if let (Some(setup), Some(rows)) = (&mut self.setup, rows) {
                    setup.qr_made(&text, rows);
                    self.publish();
                }
            }
            Came::Sound { asked, sound } => self.sound_came(asked, sound),
            Came::Looked(looked) => self.looked(looked),
            Came::LookRanOut { key, number } => self.look_ran_out(&key, number),
            Came::Together { answer, reply } => match answer {
                Ok(sound) => {
                    self.sound_asked += 1;
                    self.sound_shown = self.sound_asked;
                    self.sound = sound;
                    self.publish_sound();
                    reply.send(Ok(json!({})));
                }
                Err(error) => reply.err(error),
            },
            Came::DevicesAnswered { answer, reply } => match answer {
                Ok(rows) => {
                    self.show_devices(rows);
                    reply.send(Ok(json!({})));
                }
                Err(error) => reply.err(error),
            },
        }
    }

    fn devices_came(&mut self, asked: u64, rows: Result<Vec<devices::Row>, CallError>) {
        if asked <= self.devices_shown || self.owner.is_none() {
            return;
        }
        match rows {
            Ok(rows) => {
                self.devices_shown = asked;
                self.show_devices(rows);
            }
            Err(error) => log::info!("link: reading the paired devices: {error}"),
        }
    }

    fn sound_came(&mut self, asked: u64, sound: Result<Sound, CallError>) {
        if asked <= self.sound_shown || self.owner.is_none() {
            return;
        }
        match sound {
            Ok(sound) => {
                self.sound_shown = asked;
                self.sound = sound;
                self.publish_sound();
            }
            Err(error) => log::info!("link: reading the sound outputs: {error}"),
        }
    }

    fn show_devices(&mut self, rows: Vec<devices::Row>) {
        self.devices = devices::listed(rows);
        self.show_looks();
    }

    fn show_looks(&mut self) {
        self.looks.show_on(&mut self.devices);
        self.reach.devices_changed(&self.devices);
        self.publish();
    }

    fn pairing_opened(&mut self, generation: u64, code: Result<ShownCode, CmdError>, reply: Reply) {
        let still_wanted =
            matches!(self.pairing, Pairing::Opening { generation: wanted } if wanted == generation);
        if !still_wanted {
            if code.is_ok() {
                self.cancel_pairing_in_background("a pairing opened after it was called off");
            }
            return reply.send(Ok(json!({})));
        }
        match code {
            Ok(ShownCode { rows, closes_at }) => {
                self.pairing = Pairing::Open {
                    rows,
                    closes_at,
                    asking: None,
                };
                self.publish();
                reply.send(Ok(json!({})));
            }
            Err(error) => {
                self.close_pairing();
                self.publish();
                reply.err(error);
            }
        }
    }

    fn cancel_pairing_in_background(&self, what: &'static str) {
        let service = self.service.clone();
        self.ctx
            .spawn(async move { pairing_cancelled(&service, what).await });
    }

    fn answered(&mut self, accept: bool, answer: Result<bool, CallError>, reply: Reply) {
        if !matches!(self.pairing, Pairing::Open { .. }) {
            return reply.send(answer.map(|_| json!({})).map_err(|e| refused(&e)));
        }
        let why = match (accept, &answer) {
            (false, _) => Ending::Declined,
            (true, Ok(true)) => Ending::Paired,
            (true, _) => Ending::Failed,
        };
        self.pairing.end(why);
        self.publish();
        reply.send(answer.map(|_| json!({})).map_err(|e| refused(&e)));
        if why == Ending::Paired {
            self.close_after_pairing();
        }
    }

    fn close_after_pairing(&mut self) {
        self.stop_owned_setup();
        let service = self.service.clone();
        self.closing_after_pairing = Some(self.ctx.spawn(async move {
            pairing_cancelled(&service, "the pairing window after a device paired").await;
        }));
    }

    fn ask_setup(&self) {
        let (service, came) = (self.service.clone(), self.came.clone());
        self.ctx.spawn(async move {
            send_if_listening(&came, Came::SetupRead(service.setup().await));
        });
    }

    fn ask_group(&self) {
        let (service, came) = (self.service.clone(), self.came.clone());
        self.ctx.spawn(async move {
            send_if_listening(&came, Came::Group(service.group_state().await));
        });
    }

    fn setup_changed(&mut self, status: SetupStatus) {
        if status.is_off() {
            self.setup_owned = false;
        }
        if let Some(text) = self.setup.get_or_insert_default().update(status) {
            let came = self.came.clone();
            self.ctx.spawn(async move {
                let rows = qr::rows(&text).await;
                send_if_listening(&came, Came::SetupQr { text, rows });
            });
        }
        self.publish();
    }

    fn recode(&self, code: String) {
        if !matches!(self.pairing, Pairing::Open { .. }) {
            return;
        }
        let (service, came, generation) =
            (self.service.clone(), self.came.clone(), self.generation);
        self.ctx.spawn(async move {
            let code = shown_code(&service, &code).await;
            send_if_listening(&came, Came::Recoded { generation, code });
        });
    }

    fn recoded(&mut self, generation: u64, code: Option<ShownCode>) {
        let Pairing::Open {
            rows: shown,
            closes_at: shown_closes_at,
            ..
        } = &mut self.pairing
        else {
            return;
        };
        if let Some(code) = code.filter(|_| generation == self.generation) {
            *shown = code.rows;
            *shown_closes_at = code.closes_at;
            self.publish();
        }
    }

    fn start_setup(&mut self, reply: Reply) {
        self.setup_owned = true;
        if self.pairing.is_closed_or_ended() {
            self.generation += 1;
            self.pairing = Pairing::Opening {
                generation: self.generation,
            };
            self.publish();
        }
        let (service, came, generation) =
            (self.service.clone(), self.came.clone(), self.generation);
        let earlier_close = self.closing_after_pairing.take();
        self.ctx.spawn(async move {
            earlier_close_finished(earlier_close).await;
            let code = set_up(&service).await;
            send_if_listening(
                &came,
                Came::SetupOpened {
                    generation,
                    code,
                    reply,
                },
            );
        });
    }

    fn setup_opened(&mut self, generation: u64, code: Result<ShownCode, CmdError>, reply: Reply) {
        let current = generation == self.generation;
        match (code, &mut self.pairing) {
            (Err(error), _) => {
                self.setup_owned = false;
                if current && matches!(self.pairing, Pairing::Opening { .. }) {
                    self.close_pairing();
                    self.publish();
                }
                reply.err(error);
            }
            (Ok(ShownCode { rows, closes_at }), Pairing::Opening { .. }) if current => {
                self.pairing = Pairing::Open {
                    rows,
                    closes_at,
                    asking: None,
                };
                self.publish();
                reply.send(Ok(json!({})));
            }
            (
                Ok(code),
                Pairing::Open {
                    rows: shown,
                    closes_at,
                    ..
                },
            ) if current => {
                *shown = code.rows;
                *closes_at = code.closes_at;
                self.publish();
                reply.send(Ok(json!({})));
            }
            (Ok(_), _) => {
                self.stop_late_setup();
                reply.send(Ok(json!({})));
            }
        }
    }

    fn stop_late_setup(&self) {
        let service = self.service.clone();
        self.ctx.spawn(async move {
            let stopped = service.stop_setup().await;
            let cancelled = service.cancel_pairing().await;
            if let Err(error) = stopped.and(cancelled) {
                log::info!("link: closing a setup network opened after it was called off: {error}");
            }
        });
    }

    fn stop_owned_setup(&mut self) {
        if !std::mem::take(&mut self.setup_owned) {
            return;
        }
        let service = self.service.clone();
        self.ctx.spawn(async move {
            if let Err(error) = service.stop_setup().await {
                log::info!("link: closing the setup network: {error}");
            }
        });
    }

    fn stop_setup(&mut self, reply: Reply) {
        self.setup_owned = false;
        if self.owner.is_none() {
            return reply.send(Ok(json!({})));
        }
        let service = self.service.clone();
        self.ctx.spawn(async move {
            reply.send(
                service
                    .stop_setup()
                    .await
                    .map(|()| json!({}))
                    .map_err(|e| refused(&e)),
            );
        });
    }
}

async fn shown_code(service: &Service, code: &str) -> Option<ShownCode> {
    let rows = qr::rows(code).await?;
    let closes_at = service.pairing_closes_at().await;
    Some(ShownCode { rows, closes_at })
}

async fn set_up(service: &Service) -> Result<ShownCode, CmdError> {
    let code = service.start_setup().await.map_err(|e| refused(&e))?;
    if let Some(shown) = shown_code(service, &code).await {
        return Ok(shown);
    }
    if let Err(error) = service.stop_setup().await {
        log::info!("link: closing a setup network with no QR code: {error}");
    }
    Err(CmdError::new("failed", NO_QR.into()))
}

async fn opened(service: &Service) -> Result<ShownCode, CmdError> {
    let code = service.start_pairing().await.map_err(|e| refused(&e))?;
    if let Some(shown) = shown_code(service, &code).await {
        return Ok(shown);
    }
    pairing_cancelled(service, "a pairing with no QR code").await;
    Err(CmdError::new("failed", NO_QR.into()))
}

async fn earlier_close_finished(earlier_close: Option<JoinHandle<()>>) {
    let Some(close) = earlier_close else {
        return;
    };
    if let Err(error) = close.await {
        log::warn!("link: closing the pairing window after a device paired: {error}");
    }
}

async fn pairing_cancelled(service: &Service, what: &str) {
    if let Err(error) = service.cancel_pairing().await {
        log::info!("link: closing {what}: {error}");
    }
}

async fn forgotten(service: &Service, key: &str) -> Result<Vec<devices::Row>, CmdError> {
    if !service.forget(key).await.map_err(|e| refused(&e))? {
        return Err(CmdError::not_found(UNKNOWN_DEVICE.into()));
    }
    service.devices().await.map_err(|e| refused(&e))
}

async fn opens_links_set(
    service: &Service,
    key: &str,
    on: bool,
) -> Result<Vec<devices::Row>, CmdError> {
    if !service
        .set_opens_links(key, on)
        .await
        .map_err(|e| refused(&e))?
    {
        return Err(CmdError::not_found(UNKNOWN_DEVICE.into()));
    }
    service.devices().await.map_err(|e| refused(&e))
}

pub(super) fn refused(error: &CallError) -> CmdError {
    match error {
        CallError::Remote { .. }
            if ["ServiceUnknown", "NameHasNoOwner"].contains(&error.short_name()) =>
        {
            CmdError::unavailable(NOT_RUNNING.into())
        }
        CallError::TimedOut(_) => CmdError::new("failed", NO_ANSWER.into()),
        CallError::Remote { .. } | CallError::Bus(_) => CmdError::new("failed", error.to_string()),
    }
}
