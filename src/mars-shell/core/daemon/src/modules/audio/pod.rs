use std::collections::BTreeMap;

const TYPE_NONE: u32 = 1;
const TYPE_BOOL: u32 = 2;
const TYPE_ID: u32 = 3;
const TYPE_INT: u32 = 4;
const TYPE_LONG: u32 = 5;
const TYPE_FLOAT: u32 = 6;
const TYPE_DOUBLE: u32 = 7;
const TYPE_STRING: u32 = 8;
const TYPE_ARRAY: u32 = 13;
const TYPE_STRUCT: u32 = 14;
const TYPE_OBJECT: u32 = 15;
const TYPE_CHOICE: u32 = 19;

const HEADER_SIZE: usize = 8;
const OBJECT_PROPERTY_HEADER_SIZE: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Pod {
    None,
    Bool(bool),
    Id(u32),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Str(String),
    Array(Vec<Pod>),
    Struct(Vec<Pod>),
    Object {
        ty: u32,
        id: u32,
        props: Vec<(u32, Pod)>,
    },
    Other(u32),
}

fn pad8(n: usize) -> usize {
    (n + 7) & !7
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

fn usize_at(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32_at(bytes, at)?).ok()
}

fn decode_array(bytes: &[u8]) -> Option<Pod> {
    let child_size = usize_at(bytes, 0)?;
    let child_type = u32_at(bytes, 4)?;
    let mut items = Vec::new();
    let mut at = HEADER_SIZE;
    while child_size > 0 && at + child_size <= bytes.len() {
        items.push(decode(child_type, &bytes[at..at + child_size]));
        at += child_size;
    }
    Some(Pod::Array(items))
}

fn decode_object(bytes: &[u8]) -> Option<Pod> {
    let ty = u32_at(bytes, 0)?;
    let id = u32_at(bytes, 4)?;
    let mut props = Vec::new();
    let mut at = HEADER_SIZE;
    while at + OBJECT_PROPERTY_HEADER_SIZE <= bytes.len() {
        let key = u32_at(bytes, at)?;
        let size = usize_at(bytes, at + 8)?;
        let value_type = u32_at(bytes, at + 12)?;
        let value_start = at + OBJECT_PROPERTY_HEADER_SIZE;
        let Some(value) = bytes.get(value_start..value_start + size) else {
            break;
        };
        props.push((key, decode(value_type, value)));
        at = value_start + pad8(size);
    }
    Some(Pod::Object { ty, id, props })
}

fn decode_choice_default(bytes: &[u8]) -> Option<Pod> {
    let child_size = usize_at(bytes, 8)?;
    let child_type = u32_at(bytes, 12)?;
    if child_size == 0 {
        return Some(Pod::None);
    }
    Some(
        bytes
            .get(16..16 + child_size)
            .map_or(Pod::None, |value| decode(child_type, value)),
    )
}

fn decode(ty: u32, bytes: &[u8]) -> Pod {
    let pod = match ty {
        TYPE_NONE => Some(Pod::None),
        TYPE_BOOL => u32_at(bytes, 0).map(|v| Pod::Bool(v != 0)),
        TYPE_ID => u32_at(bytes, 0).map(Pod::Id),
        TYPE_INT => u32_at(bytes, 0).map(|v| Pod::Int(v.cast_signed())),
        TYPE_LONG => u64_at(bytes, 0).map(|v| Pod::Long(v.cast_signed())),
        TYPE_FLOAT => u32_at(bytes, 0).map(|v| Pod::Float(f32::from_bits(v))),
        TYPE_DOUBLE => u64_at(bytes, 0).map(|v| Pod::Double(f64::from_bits(v))),
        TYPE_STRING => {
            let text = bytes.split(|c| *c == 0).next().unwrap_or(bytes);
            Some(Pod::Str(String::from_utf8_lossy(text).into_owned()))
        }
        TYPE_ARRAY => decode_array(bytes),
        TYPE_STRUCT => Some(Pod::Struct(decode_sequence(bytes))),
        TYPE_OBJECT => decode_object(bytes),
        TYPE_CHOICE => decode_choice_default(bytes),
        other => Some(Pod::Other(other)),
    };
    pod.unwrap_or(Pod::Other(ty))
}

pub(super) fn decode_sequence(bytes: &[u8]) -> Vec<Pod> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + HEADER_SIZE <= bytes.len() {
        let (Some(size), Some(ty)) = (usize_at(bytes, at), u32_at(bytes, at + 4)) else {
            break;
        };
        let body_start = at + HEADER_SIZE;
        let Some(body) = bytes.get(body_start..body_start + size) else {
            break;
        };
        out.push(decode(ty, body));
        at = body_start + pad8(size);
    }
    out
}

impl Pod {
    pub(super) fn int(&self) -> Option<i32> {
        match self {
            Pod::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub(super) fn str(&self) -> Option<&str> {
        match self {
            Pod::Str(s) => Some(s),
            _ => None,
        }
    }

    pub(super) fn field(&self, key: u32) -> Option<&Pod> {
        match self {
            Pod::Object { props, .. } => props.iter().find(|(k, _)| *k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub(super) fn floats(&self) -> Option<Vec<f64>> {
        let Pod::Array(items) = self else {
            return None;
        };
        let floats = items.iter().filter_map(|item| match item {
            Pod::Float(f) => Some(f64::from(*f)),
            _ => None,
        });
        Some(floats.collect())
    }
}

pub(super) fn dict(pod: Option<&Pod>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(Pod::Struct(fields)) = pod else {
        return out;
    };
    let pairs = fields.get(1..).unwrap_or_default();
    for pair in pairs.chunks_exact(2) {
        if let Pod::Str(key) = &pair[0] {
            out.insert(key.clone(), pair[1].str().unwrap_or("").to_string());
        }
    }
    out
}

pub(super) enum Arg<'a> {
    Int(i32),
    Id(u32),
    Str(&'a str),
    None,
    Dict(&'a [(&'a str, &'a str)]),
}

fn push(out: &mut Vec<u8>, ty: u32, data: &[u8]) {
    let size = u32::try_from(data.len()).expect("a request's POD is far below 4 GiB");
    out.extend(size.to_le_bytes());
    out.extend(ty.to_le_bytes());
    out.extend(data);
    out.resize(out.len() + pad8(data.len()) - data.len(), 0);
}

fn encode_fields(args: &[Arg]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for arg in args {
        match arg {
            Arg::Int(v) => push(&mut bytes, TYPE_INT, &v.to_le_bytes()),
            Arg::Id(v) => push(&mut bytes, TYPE_ID, &v.to_le_bytes()),
            Arg::Str(s) => push(&mut bytes, TYPE_STRING, &[s.as_bytes(), &[0]].concat()),
            Arg::None => push(&mut bytes, TYPE_NONE, &[]),
            Arg::Dict(pairs) => {
                let count = i32::try_from(pairs.len()).expect("a request's dict has few entries");
                let mut items = vec![Arg::Int(count)];
                for (key, value) in *pairs {
                    items.push(Arg::Str(key));
                    items.push(Arg::Str(value));
                }
                push(&mut bytes, TYPE_STRUCT, &encode_fields(&items));
            }
        }
    }
    bytes
}

pub(super) fn encode(args: &[Arg]) -> Vec<u8> {
    let mut out = Vec::new();
    push(&mut out, TYPE_STRUCT, &encode_fields(args));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_truncation() {
        let b = encode(&[
            Arg::Int(-3),
            Arg::Id(7),
            Arg::Str("héllo"),
            Arg::None,
            Arg::Dict(&[("a", "b")]),
        ]);
        let p = decode_sequence(&b);
        let Pod::Struct(f) = &p[0] else {
            panic!("{p:?}")
        };
        assert_eq!(f[0], Pod::Int(-3));
        assert_eq!(f[1], Pod::Id(7));
        assert_eq!(f[2], Pod::Str("héllo".into()));
        assert_eq!(f[3], Pod::None);
        assert_eq!(dict(f.get(4)).get("a").map(String::as_str), Some("b"));
        for n in 0..b.len() {
            let cut = &b[..n];
            assert!(decode_sequence(cut).len() <= 1);
            for ty in [TYPE_OBJECT, TYPE_ARRAY, TYPE_CHOICE] {
                let _decoded_without_panic: Pod = decode(ty, cut);
            }
        }
    }
}
