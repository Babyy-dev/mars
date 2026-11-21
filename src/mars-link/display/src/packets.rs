pub const START: &str = "mars.display.start";
pub const STOP: &str = "mars.display.stop";
pub const READY: &str = "mars.display.ready";
pub const ACK: &str = "mars.display.ack";
pub const ENDED: &str = "mars.display.ended";
pub const INPUT: &str = "mars.display.input";
pub const FROM_THE_DEVICE: [&str; 4] = [READY, ACK, ENDED, INPUT];
pub const TO_THE_DEVICE: [&str; 2] = [START, STOP];
