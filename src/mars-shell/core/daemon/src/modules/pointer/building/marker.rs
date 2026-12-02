use std::borrow::Cow;

const MARKER_ID: &str = r#"id="hotspot""#;

#[must_use]
pub(in crate::modules::pointer) fn without_hotspot_marker(svg: &str) -> Cow<'_, str> {
    let Some(span) = marker_span(svg) else {
        return Cow::Borrowed(svg);
    };
    let mut kept = String::with_capacity(svg.len() - span.len());
    kept.push_str(&svg[..span.start]);
    kept.push_str(&svg[span.end..]);
    Cow::Owned(kept)
}

fn marker_span(svg: &str) -> Option<std::ops::Range<usize>> {
    let id_at = svg.find(MARKER_ID)?;
    let start = svg[..id_at].rfind('<')?;
    let name = tag_name(&svg[start + 1..]);
    let opening_end = start + svg[start..].find('>')? + 1;
    if svg[..opening_end].ends_with("/>") {
        return Some(start..opening_end);
    }
    let mut depth = 1;
    let mut at = opening_end;
    while depth > 0 {
        let tag = at + svg[at..].find('<')?;
        let tag_end = tag + svg[tag..].find('>')? + 1;
        let inside = &svg[tag + 1..tag_end - 1];
        if inside.strip_prefix('/').map(tag_name) == Some(name) {
            depth -= 1;
        } else if tag_name(inside) == name && !inside.ends_with('/') {
            depth += 1;
        }
        at = tag_end;
    }
    Some(start..at)
}

fn tag_name(from: &str) -> &str {
    let end = from
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(from.len());
    &from[..end]
}
