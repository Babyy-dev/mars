use serde_json::{Map, Value};

use crate::util::py;

pub(super) const MAIL: &str = "mail";

pub(in super::super) type Msg = Map<String, Value>;

pub(super) fn kind(m: &Msg) -> &str {
    m.get("kind").and_then(Value::as_str).unwrap_or("text")
}

pub(super) fn drawn_map(m: &Msg) -> Option<(f64, f64)> {
    let coordinate = |key: &str| m.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    let (latitude, longitude) = (coordinate("latitude"), coordinate("longitude"));
    let somewhere = latitude != 0.0 || longitude != 0.0;
    (kind(m) == "location" && !py::truthy_opt(m.get("thumb")) && somewhere)
        .then_some((latitude, longitude))
}
