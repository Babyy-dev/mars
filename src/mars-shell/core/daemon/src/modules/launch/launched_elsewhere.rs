use std::collections::HashMap;

use futures_util::StreamExt;

use super::commands::tell_started;
use crate::hub::Hub;
use crate::util;
use crate::util::app_scope;
use crate::util::desktop;
use crate::util::user_manager;
use crate::util::user_manager::{UnitChange, UserManager};

pub(super) async fn follow(hub: Hub) {
    let manager = match UserManager::shared().await {
        Ok(manager) => manager,
        Err(error) => {
            log::warn!("apps started by other launchers get no placeholder: {error}");
            return;
        }
    };
    let changes = match manager.unit_changes().await {
        Ok(changes) => changes,
        Err(error) => {
            log::warn!("apps started by other launchers get no placeholder: {error}");
            return;
        }
    };
    let mut changes = std::pin::pin!(changes);
    let mut starting: HashMap<String, String> = HashMap::new();
    while let Some(change) = changes.next().await {
        match change {
            UnitChange::New(unit) => {
                if user_manager::forget_unit_made_here(&unit) {
                    continue;
                }
                if let Some(desktop_id) = app_scope::desktop_id_of_unit(&unit) {
                    starting.insert(unit, desktop_id);
                }
            }
            UnitChange::JobEnded { unit, done } => {
                let Some(desktop_id) = starting.remove(&unit) else {
                    continue;
                };
                if done {
                    announce(&hub, manager, unit, desktop_id).await;
                }
            }
            UnitChange::Removed(unit) => {
                starting.remove(&unit);
            }
        }
    }
}

async fn announce(hub: &Hub, manager: &UserManager, unit: String, desktop_id: String) {
    let known_id = desktop_id.clone();
    let installed =
        tokio::task::spawn_blocking(move || desktop::installed_apps().entry(&known_id).is_some())
            .await
            .unwrap_or(false);
    if !installed {
        return;
    }
    let pid = match manager.first_process_of(&unit).await {
        Ok(Some(pid)) => pid,
        Ok(None) => return,
        Err(error) => {
            log::info!("{unit}: no process to follow ({error})");
            return;
        }
    };
    let exit = match util::process_exit(pid) {
        Ok(exit) => exit,
        Err(error) => {
            log::info!("{unit}: process {pid} can't be followed ({error})");
            return;
        }
    };
    log::info!("{desktop_id} started elsewhere in {unit}");
    tell_started(hub, desktop_id, pid, Some(unit), async move {
        let _exited = exit.readable().await;
    });
}
