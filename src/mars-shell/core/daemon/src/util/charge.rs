use serde_json::{Value, json};

pub(crate) const LOW_AT: i64 = 20;
pub(crate) const CRITICAL_AT: i64 = 10;
pub(crate) const HOT_AT_CELSIUS: f64 = 40.0;

#[must_use]
pub(crate) fn is_low(level: i64) -> bool {
    level <= LOW_AT
}

#[must_use]
pub(crate) fn is_critical(level: i64) -> bool {
    level <= CRITICAL_AT
}

#[must_use]
pub(crate) fn is_hot(celsius: f64) -> bool {
    celsius >= HOT_AT_CELSIUS
}

#[must_use]
pub(crate) fn shown(level: Option<i64>, charging: bool, seconds: Option<i64>) -> Value {
    let on_battery = |test: fn(i64) -> bool| !charging && level.is_some_and(test);
    json!({
        "battery": level,
        "charging": charging,
        "low": on_battery(is_low),
        "critical": on_battery(is_critical),
        "seconds": seconds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds_are_inclusive_and_charging_clears_them() {
        assert!(is_low(20) && !is_low(21));
        assert!(is_critical(10) && !is_critical(11));
        let v = shown(Some(15), false, Some(3600));
        assert_eq!(
            (v["low"].clone(), v["critical"].clone()),
            (true.into(), false.into())
        );
        assert_eq!(shown(Some(5), true, None)["low"], false);
        assert_eq!(shown(None, false, None)["low"], false);
    }

    #[test]
    fn a_battery_is_hot_from_forty_degrees() {
        assert!(is_hot(40.0) && is_hot(43.1));
        assert!(!is_hot(39.9));
    }
}
