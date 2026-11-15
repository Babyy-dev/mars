use serde_json::{Map, Value};

pub fn apply(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let fields = target.as_object_mut().expect("made an object above");
    for (key, value) in patch {
        if value.is_null() {
            fields.remove(key);
        } else {
            apply(fields.entry(key.clone()).or_insert(Value::Null), value);
        }
    }
}

pub fn diff(old: &Value, new: &Value) -> Option<Value> {
    match (old, new) {
        (Value::Object(old_fields), Value::Object(new_fields)) => {
            let mut out = Map::new();
            for (key, was) in old_fields {
                if !was.is_null() && new_fields.get(key).is_none_or(Value::is_null) {
                    out.insert(key.clone(), Value::Null);
                }
            }
            for (key, now) in new_fields {
                if now.is_null() {
                    continue;
                }
                match old_fields.get(key) {
                    Some(was) if !was.is_null() => {
                        if let Some(field_patch) = diff(was, now) {
                            out.insert(key.clone(), field_patch);
                        }
                    }
                    _ => {
                        out.insert(key.clone(), now.clone());
                    }
                }
            }
            (!out.is_empty()).then_some(Value::Object(out))
        }
        _ => (old != new).then(|| new.clone()),
    }
}

pub fn normalize(value: &mut Value) {
    if let Value::Object(fields) = value {
        fields.retain(|_, field| !field.is_null());
        for field in fields.values_mut() {
            normalize(field);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rfc7396_examples() {
        let cases = [
            (json!({"a":"b"}), json!({"a":"c"}), json!({"a":"c"})),
            (json!({"a":"b"}), json!({"b":"c"}), json!({"a":"b","b":"c"})),
            (json!({"a":"b"}), json!({"a":null}), json!({})),
            (
                json!({"a":"b","b":"c"}),
                json!({"a":null}),
                json!({"b":"c"}),
            ),
            (json!({"a":["b"]}), json!({"a":"c"}), json!({"a":"c"})),
            (json!({"a":"c"}), json!({"a":["b"]}), json!({"a":["b"]})),
            (
                json!({"a":{"b":"c"}}),
                json!({"a":{"b":"d","c":null}}),
                json!({"a":{"b":"d"}}),
            ),
            (json!({"a":[{"b":"c"}]}), json!({"a":[1]}), json!({"a":[1]})),
            (json!(["a", "b"]), json!(["c", "d"]), json!(["c", "d"])),
            (json!({"a":"b"}), json!(["c"]), json!(["c"])),
            (json!({"a":"foo"}), json!(null), json!(null)),
            (json!({"a":"foo"}), json!("bar"), json!("bar")),
            (json!({"e":null}), json!({"a":1}), json!({"e":null,"a":1})),
            (json!([1, 2]), json!({"a":"b","c":null}), json!({"a":"b"})),
            (
                json!({}),
                json!({"a":{"bb":{"ccc":null}}}),
                json!({"a":{"bb":{}}}),
            ),
        ];
        for (target, patch, want) in cases {
            let mut t = target.clone();
            apply(&mut t, &patch);
            assert_eq!(t, want, "{target} + {patch}");
        }
    }

    #[test]
    fn diff_then_apply_gives_the_new_value() {
        let pairs = [
            (json!({}), json!({"a":1})),
            (
                json!({"a":1,"b":{"c":[1,2],"d":"x"}}),
                json!({"b":{"c":[1,2,3]}}),
            ),
            (json!({"a":{"b":{"c":1}}}), json!({"a":{"b":{"c":1,"d":2}}})),
            (json!({"a":1}), json!({"a":{"x":1}})),
            (json!({"a":{"x":1}}), json!({"a":5})),
            (json!({"ready":false}), json!({"ready":true,"n":2})),
        ];
        for (old, new) in pairs {
            let p = diff(&old, &new).expect("they differ");
            let mut t = old.clone();
            apply(&mut t, &p);
            assert_eq!(t, new, "{old} -> {new} via {p}");
        }
        assert_eq!(diff(&json!({"a":[1]}), &json!({"a":[1]})), None);
        assert_eq!(diff(&json!({"a":null}), &json!({})), None);
    }

    #[test]
    fn normalize_keeps_array_insides() {
        let mut v = json!({"a":null,"b":{"c":null,"d":1},"e":[{"f":null}]});
        normalize(&mut v);
        assert_eq!(v, json!({"b":{"d":1},"e":[{"f":null}]}));
    }
}
