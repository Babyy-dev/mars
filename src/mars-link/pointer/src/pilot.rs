use std::time::Duration;
use std::time::Instant;

use crate::crossing::Act;
use crate::crossing::Crossing;
use crate::crossing::Event;
use crate::crossing::Why;
use crate::report::Report;
use crate::stall::StallGuard;

pub trait HidSink {
    fn send(&mut self, device: &str, report: Report) -> bool;
}

pub trait CaptureControl {
    fn release(&mut self, cursor: Option<(f64, f64)>);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Visited {
    Arrived(String),
    Left(String, Why),
}

pub struct Pilot<S, C> {
    crossing: Crossing,
    sink: S,
    capture: C,
    guard: Option<StallGuard>,
}

impl<S: HidSink, C: CaptureControl> Pilot<S, C> {
    pub fn new(sink: S, capture: C, guard: Option<StallGuard>) -> Self {
        Pilot {
            crossing: Crossing::new(),
            sink,
            capture,
            guard,
        }
    }

    pub fn set_visit_limit(&mut self, limit: Option<Duration>) {
        self.crossing.set_visit_limit(limit);
    }

    pub fn set_reachable(
        &mut self,
        now: Instant,
        devices: impl IntoIterator<Item = String>,
    ) -> Vec<Visited> {
        let acts = self.crossing.set_reachable(devices);
        self.run(now, acts)
    }

    #[must_use]
    pub fn crossing(&self) -> &Crossing {
        &self.crossing
    }

    pub fn handle(&mut self, now: Instant, event: Event) -> Vec<Visited> {
        let acts = self.crossing.handle(now, event);
        self.run(now, acts)
    }

    fn run(&mut self, now: Instant, mut acts: Vec<Act>) -> Vec<Visited> {
        let mut visited = Vec::new();
        while !acts.is_empty() {
            let mut failed = false;
            for act in acts {
                match act {
                    Act::Send { device, report } => {
                        failed = failed || !self.sink.send(&device, report);
                    }
                    Act::Release { cursor } => self.capture.release(cursor),
                    Act::Arrived { device } => visited.push(Visited::Arrived(device)),
                    Act::Left { device, why } => visited.push(Visited::Left(device, why)),
                }
            }
            acts = if failed {
                self.crossing.handle(now, Event::SendFailed)
            } else {
                Vec::new()
            };
        }
        self.keep_guard();
        visited
    }

    fn keep_guard(&self) {
        let Some(guard) = &self.guard else {
            return;
        };
        if self.crossing.visiting().is_some() {
            guard.feed();
        } else {
            guard.disarm();
        }
    }

    pub fn sink(&mut self) -> &mut S {
        &mut self.sink
    }

    pub fn capture(&mut self) -> &mut C {
        &mut self.capture
    }
}
