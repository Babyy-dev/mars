use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use mars_link_display::session::GRACE;
use mars_link_display::session::Kit;
use mars_link_display::session::OPEN_LIMIT;
use mars_link_display::session::Running;
use mars_link_display::session::ScreenError;
use mars_link_display::session::ScreenPlan;
use mars_link_display::session::Screens;
use mars_link_display::session::Session;
use mars_link_display::session::State;
use mars_link_display::session::Streams;
use mars_link_display::session::Tell;
use mars_link_display::stream::Command;
use mars_link_display::stream::Ended;
use mars_link_display::stream::StreamConfig;
use mars_link_display::stream::StreamError;
use mars_link_display::touch::Input;
use mars_link_pointer::Display;
use mars_link_pointer::Rect;

const TABLET: &str = "tabKEY123";
const LAPTOP: Rect = Rect {
    x: 0,
    y: 0,
    width: 1800,
    height: 1125,
};

#[derive(Default)]
struct FakeScreens {
    shown: Mutex<Vec<ScreenPlan>>,
    changed: Mutex<Vec<ScreenPlan>>,
    hidden: Mutex<Vec<String>>,
    refuse: bool,
}

impl Screens for FakeScreens {
    async fn show(&self, plan: &ScreenPlan) -> Result<(), ScreenError> {
        if self.refuse {
            return Err(ScreenError::new("no headless backend".to_owned()));
        }
        self.shown.lock().expect("shown").push(plan.clone());
        Ok(())
    }

    async fn change(&self, plan: &ScreenPlan) -> Result<(), ScreenError> {
        self.changed.lock().expect("changed").push(plan.clone());
        Ok(())
    }

    async fn hide(&self, name: &str) -> Result<(), ScreenError> {
        self.hidden.lock().expect("hidden").push(name.to_owned());
        Ok(())
    }

    async fn others(&self, _: &str) -> Result<Vec<Rect>, ScreenError> {
        Ok(vec![LAPTOP])
    }
}

type Told = Arc<Mutex<Vec<(u32, Command)>>>;

#[derive(Default)]
struct FakeStreams {
    opened: Mutex<Vec<StreamConfig>>,
    told: Told,
    alive: Arc<Mutex<Vec<u32>>>,
}

struct FakeStream {
    stream: u32,
    told: Told,
    alive: Arc<Mutex<Vec<u32>>>,
}

impl Running for FakeStream {
    fn tell(&self, command: Command) {
        self.told.lock().expect("told").push((self.stream, command));
    }
}

impl Drop for FakeStream {
    fn drop(&mut self) {
        self.alive
            .lock()
            .expect("alive")
            .retain(|&stream| stream != self.stream);
    }
}

impl Streams for FakeStreams {
    fn open(&self, device: &str, config: StreamConfig) -> Result<Box<dyn Running>, StreamError> {
        assert_eq!(device, TABLET);
        let stream = config.stream;
        self.opened.lock().expect("opened").push(config);
        self.alive.lock().expect("alive").push(stream);
        Ok(Box::new(FakeStream {
            stream,
            told: Arc::clone(&self.told),
            alive: Arc::clone(&self.alive),
        }))
    }
}

fn tablet(width: u32, height: u32, rotation: u32) -> Display {
    Display::new(width, height, rotation, 320).expect("valid")
}

fn beside_the_laptop() -> Rect {
    Rect {
        x: 1800,
        y: 100,
        width: 1200,
        height: 750,
    }
}

struct Rig {
    screens: FakeScreens,
    streams: FakeStreams,
    session: Session,
    now: Instant,
}

impl Rig {
    fn new() -> Self {
        let now = Instant::now();
        Rig {
            screens: FakeScreens::default(),
            streams: FakeStreams::default(),
            session: Session::new(
                TABLET,
                tablet(2800, 1752, 0),
                Some(beside_the_laptop()),
                now,
            ),
            now,
        }
    }

    fn alive(&self) -> Vec<u32> {
        self.streams.alive.lock().expect("alive").clone()
    }
}

macro_rules! kit {
    ($rig:expr) => {
        &Kit {
            screens: &$rig.screens,
            streams: &$rig.streams,
        }
    };
}

#[tokio::test]
async fn turning_on_makes_the_screen_and_streams_once_the_device_shows_it() {
    let mut rig = Rig::new();
    let told = rig
        .session
        .start(kit!(rig), 95, rig.now)
        .await
        .expect("started");
    assert_eq!(told, vec![Tell::Start]);
    assert_eq!(rig.session.state(), State::Starting);
    let shown = rig.screens.shown.lock().expect("shown").clone();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].name, "MARSLINK-tabKEY12");
    assert_eq!(shown[0].workspace, 95);
    assert_eq!(shown[0].position, (1800, 100));
    assert_eq!(shown[0].mode.mode_text(), "2800x1752@60");
    assert!(rig.streams.opened.lock().expect("opened").is_empty());

    let told = rig.session.ready(kit!(rig), rig.now).await;
    assert!(told.is_empty());
    assert_eq!(rig.session.state(), State::On);
    let opened = rig.streams.opened.lock().expect("opened").clone();
    assert_eq!(opened.len(), 1);
    assert!(opened[0].shown);

    rig.session.ready(kit!(rig), rig.now).await;
    rig.session.acked(1, 4);
    rig.session.input(Input::default());
    let told = rig.streams.told.lock().expect("told").clone();
    assert_eq!(
        told,
        vec![
            (1, Command::Ready),
            (
                1,
                Command::Ack {
                    stream: 1,
                    frame: 4
                }
            ),
            (1, Command::Input(Input::default()))
        ]
    );
    assert_eq!(rig.streams.opened.lock().expect("opened").len(), 1);

    let told = rig.session.stop(kit!(rig), rig.now).await;
    assert_eq!(told, vec![Tell::Stop]);
    assert_eq!(rig.session.state(), State::Off);
    assert_eq!(rig.session.detail(), "");
    assert!(rig.alive().is_empty());
    assert_eq!(
        rig.screens.hidden.lock().expect("hidden").clone(),
        vec!["MARSLINK-tabKEY12".to_owned()]
    );
}

#[tokio::test]
async fn a_screen_larger_than_the_encoder_takes_is_never_made() {
    let mut rig = Rig::new();
    rig.session = Session::new(
        TABLET,
        tablet(8000, 4500, 0),
        Some(beside_the_laptop()),
        rig.now,
    );
    let refused = rig.session.start(kit!(rig), 95, rig.now).await;
    assert!(refused.is_err());
    assert_eq!(rig.session.state(), State::Off);
    assert!(rig.session.detail().contains("larger than the encoder"));
    assert!(rig.screens.shown.lock().expect("shown").is_empty());
    assert!(rig.streams.opened.lock().expect("opened").is_empty());
}

#[tokio::test]
async fn a_screen_hyprland_refuses_leaves_it_off_with_the_reason() {
    let mut rig = Rig::new();
    rig.screens.refuse = true;
    let refused = rig.session.start(kit!(rig), 95, rig.now).await;
    assert!(refused.is_err());
    assert_eq!(rig.session.state(), State::Off);
    assert!(rig.session.detail().contains("no headless backend"));
    assert_eq!(rig.screens.hidden.lock().expect("hidden").len(), 1);
}

#[tokio::test]
async fn a_lost_link_pauses_then_turns_off_after_the_grace() {
    let mut rig = Rig::new();
    rig.session
        .start(kit!(rig), 95, rig.now)
        .await
        .expect("started");
    rig.session.ready(kit!(rig), rig.now).await;
    rig.session.link_lost(rig.now);
    assert_eq!(rig.session.state(), State::Paused);
    assert!(
        rig.alive().is_empty(),
        "the stream stops while the link is down"
    );
    assert!(rig.screens.hidden.lock().expect("hidden").is_empty());

    let later = rig.now + GRACE / 2;
    assert!(rig.session.tick(kit!(rig), later).await.is_empty());
    assert_eq!(rig.session.state(), State::Paused);
    let told = rig.session.tick(kit!(rig), rig.now + GRACE).await;
    assert!(told.is_empty());
    assert_eq!(rig.session.state(), State::Off);
    assert!(!rig.session.detail().is_empty());
    assert_eq!(rig.screens.hidden.lock().expect("hidden").len(), 1);
}

#[tokio::test]
async fn the_link_coming_back_in_time_asks_the_device_again() {
    let mut rig = Rig::new();
    rig.session
        .start(kit!(rig), 95, rig.now)
        .await
        .expect("started");
    rig.session.ready(kit!(rig), rig.now).await;
    rig.session.link_lost(rig.now);
    assert_eq!(
        rig.session.linked(rig.now + Duration::from_secs(3)),
        vec![Tell::Start]
    );
    assert_eq!(rig.session.state(), State::Starting);
    rig.session.ready(kit!(rig), rig.now).await;
    let opened = rig.streams.opened.lock().expect("opened").clone();
    assert_eq!(
        opened
            .iter()
            .map(|config| config.stream)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(rig.alive(), vec![2]);
    assert!(rig.screens.hidden.lock().expect("hidden").is_empty());
}

#[tokio::test]
async fn a_device_that_never_shows_it_is_given_up_on() {
    let mut rig = Rig::new();
    rig.session
        .start(kit!(rig), 95, rig.now)
        .await
        .expect("started");
    let told = rig.session.tick(kit!(rig), rig.now + OPEN_LIMIT).await;
    assert_eq!(told, vec![Tell::Stop]);
    assert_eq!(rig.session.state(), State::Off);
}

#[tokio::test]
async fn turning_the_device_re_modes_the_screen_and_restarts_the_picture() {
    let mut rig = Rig::new();
    rig.session
        .start(kit!(rig), 95, rig.now)
        .await
        .expect("started");
    rig.session.ready(kit!(rig), rig.now).await;
    rig.session
        .display_changed(kit!(rig), tablet(2800, 1752, 0), rig.now)
        .await;
    assert!(rig.screens.changed.lock().expect("changed").is_empty());
    rig.session
        .display_changed(kit!(rig), tablet(1752, 2800, 90), rig.now)
        .await;
    let changed = rig.screens.changed.lock().expect("changed").clone();
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].mode.mode_text(), "1752x2800@60");
    let opened = rig.streams.opened.lock().expect("opened").clone();
    assert_eq!(opened.len(), 2);
    assert!(
        opened[1].shown,
        "the new stream starts with a full picture at once"
    );
    assert_eq!(rig.alive(), vec![2]);
    assert_eq!(rig.session.state(), State::On);
}

#[tokio::test]
async fn moving_the_device_in_settings_moves_the_screen() {
    let mut rig = Rig::new();
    rig.session
        .start(kit!(rig), 95, rig.now)
        .await
        .expect("started");
    let left = Some(Rect {
        x: -1200,
        y: 0,
        width: 1200,
        height: 750,
    });
    rig.session
        .placed(kit!(rig), left, Vec::new(), rig.now)
        .await;
    let changed = rig.screens.changed.lock().expect("changed").clone();
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].position, (-1400, 0));
    assert!(rig.streams.opened.lock().expect("opened").is_empty());
}

#[tokio::test]
async fn the_device_closing_it_or_the_stream_failing_turns_it_off_with_words() {
    let mut rig = Rig::new();
    rig.session
        .start(kit!(rig), 95, rig.now)
        .await
        .expect("started");
    rig.session.ready(kit!(rig), rig.now).await;
    rig.session.ended_on_the_device(kit!(rig), rig.now).await;
    assert_eq!(rig.session.state(), State::Off);
    assert_eq!(rig.session.detail(), "Closed on the device");

    rig.session
        .start(kit!(rig), 95, rig.now)
        .await
        .expect("started");
    rig.session.ready(kit!(rig), rig.now).await;
    let old = rig
        .session
        .stream_ended(kit!(rig), 1, Ended::Failed("old".to_owned()), rig.now)
        .await;
    assert!(old.is_empty(), "an old stream's end changes nothing");
    assert_eq!(rig.session.state(), State::On);
    let resized = rig
        .session
        .stream_ended(
            kit!(rig),
            2,
            Ended::Failed(StreamError::Resized.to_string()),
            rig.now,
        )
        .await;
    assert!(resized.is_empty());
    assert_eq!(rig.alive(), vec![3]);
    let told = rig
        .session
        .stream_ended(
            kit!(rig),
            3,
            Ended::Failed("encoder broke".to_owned()),
            rig.now,
        )
        .await;
    assert_eq!(told, vec![Tell::Stop]);
    assert_eq!(rig.session.state(), State::Off);
    assert!(rig.session.detail().contains("encoder broke"));
}
