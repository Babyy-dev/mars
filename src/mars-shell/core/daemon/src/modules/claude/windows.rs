use std::time::Duration;

use tokio::io::AsyncBufReadExt;
use tokio::io::BufReader;
use tokio::sync::mpsc::UnboundedSender;

use crate::modules::hypr::socket;
use crate::util::send_if_listening;

const RECONNECT_AFTER: Duration = Duration::from_secs(2);
const EVENT_SEPARATOR: &str = ">>";
const OPEN_WINDOW_CLASS_FIELD: usize = 2;
const OPEN_WINDOW_FIELDS: usize = 4;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum WindowEvent {
    Connected,
    Opened { class: String },
    Retitled { address: String, title: String },
    Closed { address: String },
}

fn event_of(line: &str) -> Option<WindowEvent> {
    let (name, data) = line.split_once(EVENT_SEPARATOR)?;
    match name {
        "openwindow" => {
            let fields: Vec<&str> = data.splitn(OPEN_WINDOW_FIELDS, ',').collect();
            Some(WindowEvent::Opened {
                class: (*fields.get(OPEN_WINDOW_CLASS_FIELD)?).to_string(),
            })
        }
        "windowtitlev2" => {
            let (address, title) = data.split_once(',').unwrap_or((data, ""));
            Some(WindowEvent::Retitled {
                address: address.to_string(),
                title: title.to_string(),
            })
        }
        "closewindow" => Some(WindowEvent::Closed {
            address: data.to_string(),
        }),
        _ => None,
    }
}

pub(super) async fn watch_windows(events: UnboundedSender<WindowEvent>) {
    loop {
        if let Ok(stream) = socket::events().await {
            send_if_listening(&events, WindowEvent::Connected);
            let mut lines = BufReader::new(stream).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(event) = event_of(&line) {
                    send_if_listening(&events, event);
                }
            }
        }
        tokio::time::sleep(RECONNECT_AFTER).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_window_events_are_kept() {
        assert_eq!(
            event_of("openwindow>>55d4,1,Code,proj · x"),
            Some(WindowEvent::Opened {
                class: "Code".into()
            })
        );
        assert_eq!(
            event_of("windowtitlev2>>55d4,a, b"),
            Some(WindowEvent::Retitled {
                address: "55d4".into(),
                title: "a, b".into()
            })
        );
        assert_eq!(
            event_of("closewindow>>55d4"),
            Some(WindowEvent::Closed {
                address: "55d4".into()
            })
        );
        assert_eq!(event_of("workspace>>1"), None);
        assert_eq!(event_of("openwindow>>55d4,1"), None);
    }
}
