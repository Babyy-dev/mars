use std::path::Path;

use jiff::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::task;
use tokio::task::{JoinError, JoinSet};
use zbus::Connection;

use super::locales::{self, LocaleFailure, SystemLocale, WantedLocale};
use super::time_date::{self, NetworkTime, TimeDate, TimeSettings, Zone};
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::module::Ctx;
use crate::modules::theme::settings_file::{CLOCK, CLOCK_HOURS24, Entry};
use crate::modules::theme::trial::{Mode, SettingsFiles};
use crate::util::root_socket::RootFailure;

pub(super) const TOPIC: &str = "region";
const FAILED: &str = "failed";
const INTERNAL: &str = "internal";
const BUSY: &str = "busy";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    time_zone: Option<String>,
    ntp: Option<bool>,
    hours24: Option<bool>,
    language: Option<String>,
    formats: Option<String>,
}

pub(super) struct Current {
    files: SettingsFiles,
    hours24: bool,
    locale: SystemLocale,
    time_zone: String,
    network_time: Option<NetworkTime>,
    time_date: Option<TimeDate>,
    pub(super) region_setting: JoinSet<RegionSet>,
}

struct GatedChange {
    time_zone: Option<String>,
    ntp: Option<bool>,
    locale: Option<WantedLocale>,
}

impl GatedChange {
    fn is_empty(&self) -> bool {
        self.time_zone.is_none() && self.ntp.is_none() && self.locale.is_none()
    }
}

#[derive(Default)]
struct Applied {
    time_zone: Option<String>,
    time_settings: Option<TimeSettings>,
    locale: Option<SystemLocale>,
}

impl Applied {
    async fn apply(&mut self, time_date: &TimeDate, change: GatedChange) -> Result<(), CmdError> {
        if let Some(zone) = change.time_zone {
            time_date
                .set_time_zone(&zone)
                .await
                .map_err(|error| CmdError::from(&error))?;
            self.time_zone = Some(zone);
        }
        if let Some(on) = change.ntp {
            time_date
                .set_network_time(on)
                .await
                .map_err(|error| CmdError::from(&error))?;
            self.time_settings = Some(time_settings_of(time_date).await?);
        }
        if let Some(wanted) = change.locale {
            self.locale = Some(locale_set(time_date.bus(), wanted).await?);
        }
        Ok(())
    }
}

struct PendingSet {
    time_date: TimeDate,
    change: GatedChange,
    hours24: Option<bool>,
}

impl PendingSet {
    async fn run(self, reply: Reply) -> RegionSet {
        let mut applied = Applied::default();
        let outcome = applied.apply(&self.time_date, self.change).await;
        RegionSet {
            reply,
            hours24: self.hours24,
            applied,
            outcome,
        }
    }
}

pub(super) struct RegionSet {
    reply: Reply,
    hours24: Option<bool>,
    applied: Applied,
    outcome: Result<(), CmdError>,
}

fn internal(error: &JoinError) -> CmdError {
    CmdError::new(INTERNAL, error.to_string())
}

fn locale_refusal(error: &LocaleFailure) -> CmdError {
    match error {
        LocaleFailure::NotListed(_) => CmdError::not_found(error.to_string()),
        LocaleFailure::Root(RootFailure::Io(_)) => CmdError::unavailable(error.to_string()),
        LocaleFailure::Root(RootFailure::Refused(_) | RootFailure::Unanswered) => {
            CmdError::new(FAILED, error.to_string())
        }
    }
}

async fn time_settings_of(time_date: &TimeDate) -> Result<TimeSettings, CmdError> {
    time_date
        .settings()
        .await
        .map_err(|error| CmdError::unavailable(format!("timedate1: {error}")))
}

async fn locale_set(bus: Connection, wanted: WantedLocale) -> Result<SystemLocale, CmdError> {
    let wanted = task::spawn_blocking(move || {
        locales::made_by_root(Path::new(locales::ROOT_SOCKET), &wanted).map(|()| wanted)
    })
    .await
    .map_err(|error| internal(&error))?
    .map_err(|error| locale_refusal(&error))?;
    locales::set_through_localed(&bus, &wanted)
        .await
        .map_err(|error| CmdError::from(&error))?;
    task::spawn_blocking(locales::system_locale)
        .await
        .map_err(|error| internal(&error))
}

impl Current {
    pub(super) async fn start(ctx: &Ctx) -> Result<Current, JoinError> {
        let files = SettingsFiles::of(&ctx.opts.dir);
        let read = files.clone();
        let (hours24, locale) = task::spawn_blocking(move || {
            (
                read.in_effect_or_default().clock.hours24,
                locales::system_locale_ids(),
            )
        })
        .await?;
        let current = Current {
            files,
            hours24,
            locale,
            time_zone: time_date::local_time_zone().await.unwrap_or_default(),
            network_time: None,
            time_date: None,
            region_setting: JoinSet::new(),
        };
        current.publish(ctx);
        Ok(current)
    }

    fn publish(&self, ctx: &Ctx) {
        let zone = Zone::at(&self.time_zone, Timestamp::now());
        let network_time = self.network_time.unwrap_or_default();
        ctx.state(
            TOPIC,
            json!({
                "time_zone": self.time_zone,
                "time_zone_city": zone.as_ref().map(|zone| zone.city.as_str()),
                "time_zone_offset": zone.as_ref().map(|zone| zone.offset.as_str()),
                "ntp": network_time.on,
                "ntp_available": network_time.available,
                "hours24": self.hours24,
                "language": self.locale.language.id,
                "language_name": self.locale.language.name,
                "formats": self.locale.formats.id,
                "formats_name": self.locale.formats.name,
            }),
        );
    }

    async fn time_date(&mut self) -> Result<&TimeDate, CmdError> {
        let time_date = match self.time_date.take() {
            Some(connected) => connected,
            None => TimeDate::connect()
                .await
                .map_err(|error| CmdError::unavailable(format!("the system bus: {error}")))?,
        };
        Ok(self.time_date.insert(time_date))
    }

    pub(super) async fn answer(&mut self, ctx: &Ctx, cmd: Cmd) {
        match cmd.verb.as_str() {
            "region.read" => self.read(ctx, cmd).await,
            "region.set" => self.set(ctx, cmd).await,
            "region.zones" => self.zones(cmd).await,
            "region.locales" => Current::locales(cmd).await,
            verb => cmd
                .reply
                .err(CmdError::unknown(format!("no command {verb}"))),
        }
    }

    async fn read(&mut self, ctx: &Ctx, cmd: Cmd) {
        let read = self.read_time_settings().await;
        let ids = self.locale.clone();
        if let Ok(named) = task::spawn_blocking(move || ids.named()).await {
            self.locale = named;
        }
        self.publish(ctx);
        cmd.reply.send(read.map(|()| json!({})));
    }

    async fn read_time_settings(&mut self) -> Result<(), CmdError> {
        let settings = time_settings_of(self.time_date().await?).await?;
        self.time_zone = settings.time_zone;
        self.network_time = Some(settings.network_time);
        Ok(())
    }

    async fn set(&mut self, ctx: &Ctx, cmd: Cmd) {
        match self.pending_set(ctx, &cmd.args).await {
            Ok(Some(pending)) => {
                self.region_setting.spawn(pending.run(cmd.reply));
            }
            Ok(None) => {
                self.publish(ctx);
                cmd.reply.ok(json!({}));
            }
            Err(error) => cmd.reply.err(error),
        }
    }

    async fn pending_set(
        &mut self,
        ctx: &Ctx,
        args: &Value,
    ) -> Result<Option<PendingSet>, CmdError> {
        ctx.acting()?;
        let change: Change = serde_json::from_value(args.clone())
            .map_err(|error| CmdError::bad_request(error.to_string()))?;
        let gated = GatedChange {
            time_zone: change.time_zone,
            ntp: change.ntp,
            locale: WantedLocale::chosen(&self.locale, change.language, change.formats),
        };
        if gated.is_empty() {
            self.saved_hours24(change.hours24).await?;
            return Ok(None);
        }
        if !self.region_setting.is_empty() {
            return Err(CmdError::new(BUSY, "the region is still being set".into()));
        }
        Ok(Some(PendingSet {
            time_date: self.time_date().await?.clone(),
            change: gated,
            hours24: change.hours24,
        }))
    }

    pub(super) async fn region_settled(&mut self, ctx: &Ctx, done: Result<RegionSet, JoinError>) {
        let set = match done {
            Ok(set) => set,
            Err(error) => {
                log::warn!("region: setting the region stopped: {error}");
                return;
            }
        };
        self.take_applied(set.applied);
        let settled = match set.outcome {
            Ok(()) => self.saved_hours24(set.hours24).await,
            Err(error) => Err(error),
        };
        self.publish(ctx);
        set.reply.send(settled.map(|()| json!({})));
    }

    fn take_applied(&mut self, applied: Applied) {
        if let Some(zone) = applied.time_zone {
            self.time_zone = zone;
        }
        if let Some(settings) = applied.time_settings {
            self.time_zone = settings.time_zone;
            self.network_time = Some(settings.network_time);
        }
        if let Some(locale) = applied.locale {
            self.locale = locale;
        }
    }

    async fn saved_hours24(&mut self, hours24: Option<bool>) -> Result<(), CmdError> {
        let Some(hours24) = hours24 else {
            return Ok(());
        };
        let files = self.files.clone();
        let settings = task::spawn_blocking(move || {
            files.written(Mode::Save, CLOCK, &[(CLOCK_HOURS24, Entry::Flag(hours24))])
        })
        .await
        .map_err(|error| internal(&error))?
        .map_err(|error| CmdError::new(FAILED, error.to_string()))?;
        self.hours24 = settings.clock.hours24;
        Ok(())
    }

    async fn zones(&mut self, cmd: Cmd) {
        let zones = self.zone_rows().await;
        cmd.reply.send(zones.map(|zones| json!({ "zones": zones })));
    }

    async fn zone_rows(&mut self) -> Result<Vec<Value>, CmdError> {
        let names = self
            .time_date()
            .await?
            .zone_names()
            .await
            .map_err(|error| CmdError::unavailable(format!("timedate1: {error}")))?;
        task::spawn_blocking(move || time_date::zone_rows(&names, Timestamp::now()))
            .await
            .map_err(|error| internal(&error))
    }

    async fn locales(cmd: Cmd) {
        let catalog = task::spawn_blocking(locales::catalog)
            .await
            .map(|locales| json!({ "locales": locales }))
            .map_err(|error| internal(&error));
        cmd.reply.send(catalog);
    }
}
