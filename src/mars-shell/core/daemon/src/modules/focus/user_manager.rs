use zbus::zvariant::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Boost {
    On,
    Off,
}

impl Boost {
    pub(super) const CPU_WEIGHT: u64 = 500;
    pub(super) const KEPT_IN_MEMORY: u64 = 2 << 30;
    const WEIGHT_NOT_SET: u64 = u64::MAX;
    const NOTHING_KEPT: u64 = 0;

    pub(super) fn properties(self) -> Vec<(&'static str, Value<'static>)> {
        let (weight, kept) = match self {
            Boost::On => (Boost::CPU_WEIGHT, Boost::KEPT_IN_MEMORY),
            Boost::Off => (Boost::WEIGHT_NOT_SET, Boost::NOTHING_KEPT),
        };
        vec![
            ("CPUWeight", Value::from(weight)),
            ("MemoryLow", Value::from(kept)),
        ]
    }
}
