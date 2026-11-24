use std::env;
use std::io;
use std::io::Write;
use std::time::Duration;
use std::time::Instant;

use mars_link_pointer::Display;
use mars_link_pointer::Edge;
use mars_link_pointer::Event;
use mars_link_pointer::Pilot;
use mars_link_pointer::Rect;
use mars_link_pointer::Side;
use mars_link_pointer::accessory_hid;
use mars_link_pointer::accessory_hid::AccessoryHid;
use mars_link_pointer::pilot::CaptureControl;
use mars_link_pointer::pilot::HidSink;
use mars_link_pointer::report::Report;

const DEVICE: &str = "device";
const ACCESSORY_VENDOR: u16 = 0x18d1;
const ACCESSORY_PRODUCTS: std::ops::RangeInclusive<u16> = 0x2d00..=0x2d05;
const SAMSUNG_VENDOR: u16 = 0x04e8;
const NEW_DEVICE_SETTLE: Duration = Duration::from_millis(1500);
const LOOK_AT_IT: Duration = Duration::from_secs(2);
const REPORT_GAP: Duration = Duration::from_millis(8);
const LAPTOP: Rect = Rect {
    x: 0,
    y: 0,
    width: 1800,
    height: 1125,
};
const ENTRY_Y: f64 = 600.0;
const DEVICE_TOP: i32 = 249;
const SQUARE_STEPS: u32 = 50;
const SQUARE_STEP_PX: f64 = 8.0;
const LEAVING_STEPS: u32 = 300;
const LEAVING_STEP_PX: f64 = -10.0;

#[derive(Default)]
struct Collected(Vec<Report>);

impl HidSink for Collected {
    fn send(&mut self, _device: &str, report: Report) -> bool {
        self.0.push(report);
        true
    }
}

#[derive(Default)]
struct Released(Vec<Option<(f64, f64)>>);

impl CaptureControl for Released {
    fn release(&mut self, cursor: Option<(f64, f64)>) {
        self.0.push(cursor);
    }
}

type Trial = Pilot<Collected, Released>;

fn say(text: &str) {
    writeln!(io::stderr(), "{text}").ok();
}

fn display_from_arguments() -> Option<Display> {
    let mut arguments = env::args().skip(1);
    let size = arguments.next()?;
    let density = arguments.next()?.parse().ok()?;
    let (width, height) = size.split_once('x')?;
    Display::new(width.parse().ok()?, height.parse().ok()?, 0, density).ok()
}

async fn the_one_android_device() -> io::Result<nusb::Device> {
    let candidates: Vec<nusb::DeviceInfo> = nusb::list_devices()
        .await?
        .filter(|info| {
            let accessory = info.vendor_id() == ACCESSORY_VENDOR
                && ACCESSORY_PRODUCTS.contains(&info.product_id());
            accessory || info.vendor_id() == SAMSUNG_VENDOR
        })
        .collect();
    let [only] = candidates.as_slice() else {
        return Err(io::Error::other(format!(
            "want exactly one Android device on USB, found {}",
            candidates.len()
        )));
    };
    Ok(only.open().await?)
}

async fn play(trial: &mut Trial, device: &nusb::Device, event: Event) -> io::Result<()> {
    let visited = trial.handle(Instant::now(), event);
    for visit in visited {
        say(&format!("{visit:?}"));
    }
    let reports: Vec<Report> = trial.sink().0.drain(..).collect();
    for report in reports {
        accessory_hid::send(device, &report).await?;
        tokio::time::sleep(REPORT_GAP).await;
    }
    Ok(())
}

async fn moves(
    trial: &mut Trial,
    device: &nusb::Device,
    steps: u32,
    dx: f64,
    dy: f64,
) -> io::Result<()> {
    for _ in 0..steps {
        play(trial, device, Event::ReaderAlive).await?;
        play(trial, device, Event::Motion { dx, dy }).await?;
        if trial.crossing().visiting().is_none() {
            break;
        }
    }
    Ok(())
}

async fn enter_from_the_right(
    trial: &mut Trial,
    device: &nusb::Device,
    display: Display,
) -> io::Result<()> {
    let (width, height) = display.logical_size();
    let place = Rect {
        x: LAPTOP.width,
        y: DEVICE_TOP,
        width: i32::try_from(width).unwrap_or(i32::MAX),
        height: i32::try_from(height).unwrap_or(i32::MAX),
    };
    let edge = Edge {
        side: Side::Right,
        across: LAPTOP.width,
        from: place.y,
        to: LAPTOP.height - 1,
    };
    for event in [
        Event::Screens {
            screens: vec![LAPTOP],
        },
        Event::Display {
            device: DEVICE.into(),
            display,
        },
        Event::Placed {
            device: DEVICE.into(),
            place: Some(place),
        },
        Event::Listening {
            device: DEVICE.into(),
            listening: true,
        },
        Event::Entered {
            device: DEVICE.into(),
            edge,
            cursor: (f64::from(LAPTOP.width - 1), ENTRY_Y),
        },
    ] {
        play(trial, device, event).await?;
    }
    Ok(())
}

async fn run(display: Display) -> io::Result<()> {
    let device = the_one_android_device().await?;
    accessory_hid::register(&device, AccessoryHid::Mouse).await?;
    say("mouse registered; a pointer should appear on the device");
    tokio::time::sleep(NEW_DEVICE_SETTLE).await;
    let mut trial = Pilot::new(Collected::default(), Released::default(), None);
    enter_from_the_right(&mut trial, &device, display).await?;
    say("homed: the pointer should sit on the device's left edge, level with the entry point");
    tokio::time::sleep(LOOK_AT_IT).await;
    for (dx, dy) in [
        (SQUARE_STEP_PX, 0.0),
        (0.0, SQUARE_STEP_PX),
        (-SQUARE_STEP_PX, 0.0),
        (0.0, -SQUARE_STEP_PX),
    ] {
        moves(&mut trial, &device, SQUARE_STEPS, dx, dy).await?;
    }
    say("square drawn; now pushing back to the left edge until it leaves");
    tokio::time::sleep(LOOK_AT_IT).await;
    moves(&mut trial, &device, LEAVING_STEPS, LEAVING_STEP_PX, 0.0).await?;
    let released = trial.capture().0.clone();
    say(&format!(
        "the laptop pointer would come back at {released:?}"
    ));
    accessory_hid::unregister(&device, AccessoryHid::Mouse).await?;
    say("mouse unregistered");
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let Some(display) = display_from_arguments() else {
        say("usage: accessory_square WIDTHxHEIGHT DENSITY   (pixels as turned now, dpi)");
        return Ok(());
    };
    run(display).await
}
