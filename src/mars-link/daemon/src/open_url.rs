use mars_link_proto::PublicKey;
use serde_json::Value;
use serde_json::json;

use crate::packet::Packet;
use crate::packet::URL_OPEN;

const LONGEST_URL: usize = 8 * 1024;
const SCHEMES: [&str; 2] = ["http://", "https://"];
const OPENER: &str = "xdg-open";

pub(crate) fn url_packet(url: &str) -> Result<Vec<u8>, String> {
    checked(url)?;
    Ok(Packet::new(URL_OPEN, json!({ "url": url })).to_bytes())
}

pub(crate) fn open_from_device(peer: PublicKey, body: &Value) {
    let Some(url) = body.get("url").and_then(Value::as_str) else {
        log::debug!("{peer} sent {URL_OPEN} without a url");
        return;
    };
    if let Err(reason) = checked(url) {
        log::info!("{peer} sent a link that isn't opened: {reason}");
        return;
    }
    let url = url.to_owned();
    tokio::spawn(async move {
        let opened = tokio::process::Command::new(OPENER)
            .arg(&url)
            .kill_on_drop(false)
            .status()
            .await;
        if let Err(error) = opened {
            log::warn!("couldn't open a link from {peer}: {error}");
        }
    });
}

fn checked(url: &str) -> Result<(), String> {
    if url.len() > LONGEST_URL {
        return Err(format!("a link over {LONGEST_URL} characters isn't sent"));
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("a link can't have spaces or control characters".to_owned());
    }
    let rest = SCHEMES
        .iter()
        .find_map(|scheme| {
            url.get(..scheme.len())
                .filter(|head| head.eq_ignore_ascii_case(scheme))
                .map(|_| &url[scheme.len()..])
        })
        .ok_or_else(|| "only http and https links open on a device".to_owned())?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    if host.is_empty() || host.starts_with(':') {
        return Err("the link has no host".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_links_pass() {
        for url in [
            "https://example.com",
            "http://example.com:8080/a?b=c#d",
            "HTTPS://Example.com/path",
            "https://user@example.com/",
        ] {
            assert_eq!(checked(url), Ok(()), "{url}");
        }
    }

    #[test]
    fn other_links_are_refused() {
        for url in [
            "",
            "file:///etc/passwd",
            "intent://scan#Intent;end",
            "javascript:alert(1)",
            "https://",
            "https:///path",
            "https://:443/",
            "https://user@/",
            "https://exa mple.com",
            "https://example.com/\n",
            "ftp://example.com",
        ] {
            assert!(checked(url).is_err(), "{url}");
        }
    }

    #[test]
    fn long_links_are_refused() {
        let url = format!("https://example.com/{}", "a".repeat(LONGEST_URL));
        assert!(checked(&url).is_err());
        let url = format!("https://example.com/{}", "a".repeat(LONGEST_URL - 20));
        assert_eq!(checked(&url), Ok(()));
    }

    #[test]
    fn the_packet_carries_the_link() {
        let bytes = url_packet("https://example.com/x").unwrap();
        let packet: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(packet["type"], "mars.url.open");
        assert_eq!(packet["body"]["url"], "https://example.com/x");
    }
}
