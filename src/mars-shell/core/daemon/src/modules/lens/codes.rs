use std::path::Path;
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use tokio::process::Command;

use super::paragraphs::Bounds;
use crate::util::base64;

const GIVE_UP_AFTER: Duration = Duration::from_secs(10);

static SYMBOL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<symbol\b.*?</symbol>").expect("the symbol pattern is valid")
});
static POINTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<polygon points=['"]([^'"]*)['"]"#).expect("the polygon pattern is valid")
});
static DATA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<data(\s+format='base64')?[^>]*>(?:<!\[CDATA\[(.*?)\]\]>|([^<]*))</data>")
        .expect("the data pattern is valid")
});

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Code {
    pub text: String,
    pub bounds: Bounds,
}

fn bounds_of(points: &str) -> Option<Bounds> {
    let corners: Vec<(f64, f64)> = points
        .split_whitespace()
        .filter_map(|point| {
            let (x, y) = point.split_once(',')?;
            Some((x.parse().ok()?, y.parse().ok()?))
        })
        .collect();
    let first = corners.first()?;
    Some(corners.iter().fold(
        Bounds {
            left: first.0,
            top: first.1,
            right: first.0,
            bottom: first.1,
        },
        |b, (x, y)| Bounds {
            left: b.left.min(*x),
            top: b.top.min(*y),
            right: b.right.max(*x),
            bottom: b.bottom.max(*y),
        },
    ))
}

fn unescaped(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn code_of(symbol: &str) -> Option<Code> {
    let data = DATA.captures(symbol)?;
    let raw = data
        .get(2)
        .map(|m| m.as_str().to_string())
        .or_else(|| data.get(3).map(|m| unescaped(m.as_str())))?;
    let text = if data.get(1).is_some() {
        String::from_utf8_lossy(&base64::decode(&raw)?).into_owned()
    } else {
        raw
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return None;
    }
    let bounds = bounds_of(POINTS.captures(symbol)?.get(1)?.as_str())?;
    Some(Code { text, bounds })
}

#[must_use]
pub(super) fn codes_of_xml(xml: &str) -> Vec<Code> {
    SYMBOL
        .find_iter(xml)
        .filter_map(|symbol| code_of(symbol.as_str()))
        .collect()
}

pub(super) async fn scan(picture_file: &Path) -> Vec<Code> {
    let run = Command::new("zbarimg")
        .args(["-q", "--xml"])
        .arg(picture_file)
        .env_remove("LD_PRELOAD")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(GIVE_UP_AFTER, run).await {
        Ok(Ok(output)) => codes_of_xml(&String::from_utf8_lossy(&output.stdout)),
        Ok(Err(e)) => {
            log::info!("lens: zbarimg: {e}");
            Vec::new()
        }
        Err(_) => Vec::new(),
    }
}

#[must_use]
pub(super) fn distinct_texts(codes: Vec<Code>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for code in codes {
        if !out.contains(&code.text) {
            out.push(code.text);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<barcodes xmlns='http://zbar.sourceforge.net/2008/barcode'>
<source href='a.ppm'><index num='0'>
<symbol type='QR-Code' quality='1' orientation='UP'><polygon points='+1217,+637 +1217,+834 +1415,+835 +1414,+637'/><data><![CDATA[lens test code]]></data></symbol>
<symbol type='QR-Code' quality='1'><polygon points='+1,+2 +11,+2 +11,+12 +1,+12'/><data format='base64' length='3'><![CDATA[aGk=]]></data></symbol>
</index></source></barcodes>";

    #[test]
    fn reads_codes_and_their_corners() {
        let codes = codes_of_xml(XML);
        assert_eq!(codes.len(), 2);
        assert_eq!(codes[0].text, "lens test code");
        assert!((codes[0].bounds.left - 1217.0).abs() < 1e-9);
        assert!((codes[0].bounds.bottom - 835.0).abs() < 1e-9);
        assert_eq!(codes[1].text, "hi");
    }
}
