//! The address of the Csound manual. The rules follow Electron's
//! `shared/csound-manual.ts`.
use gpui_kit::http_client::Url;

pub(crate) const DEFAULT_MANUAL_URL: &str = "https://csound.com/manual";

/// The address in its saved form, or the reason it is refused.
pub(super) fn normalize(text: &str) -> Result<String, String> {
    Ok(parse(text)?.to_string())
}

/// The manual page under `root`, or nothing when `root` is refused. A local
/// manual has no server to choose the page's index file.
pub(crate) fn page_url(root: &str, page: &str) -> Option<String> {
    let mut url = parse(root).ok()?;
    let index = if url.scheme() == "file" {
        "index.html"
    } else {
        ""
    };
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .extend(["opcodes", page, index]);
    Some(url.into())
}

fn parse(text: &str) -> Result<Url, String> {
    let refuse = |reason: &str| Err(format!("Csound manual URL {reason}."));
    let text = text.trim();
    if text.is_empty() {
        return refuse("cannot be empty");
    }
    let lower = text.to_ascii_lowercase();
    for scheme in ["https:", "file:"] {
        if lower.starts_with(scheme) && !lower[scheme.len()..].starts_with("//") {
            return refuse(&format!("must begin with {scheme}//"));
        }
    }
    if !valid_escapes(text) {
        return refuse("contains invalid percent-encoding");
    }
    let Ok(mut url) = Url::parse(text) else {
        return refuse("must be a valid absolute URL");
    };
    if !matches!(url.scheme(), "https" | "file") {
        return refuse("must use https: or file: protocol");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return refuse("must not contain credentials");
    }
    if url.query().is_some() {
        return refuse("must not contain query parameters");
    }
    if url.fragment().is_some() {
        return refuse("must not contain a fragment");
    }
    let path = url.path().trim_end_matches('/').to_owned();
    url.set_path(&path);
    Ok(url)
}

/// Every `%` starts a two-digit escape and the decoded text is UTF-8.
fn valid_escapes(text: &str) -> bool {
    let mut parts = text.as_bytes().split(|&c| c == b'%');
    let mut decoded = parts.next().unwrap_or_default().to_vec();
    for part in parts {
        let Some(byte) = part
            .get(..2)
            .filter(|hex| hex.iter().all(u8::is_ascii_hexdigit))
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok())
        else {
            return false;
        };
        decoded.push(byte);
        decoded.extend_from_slice(&part[2..]);
    }
    std::str::from_utf8(&decoded).is_ok()
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_MANUAL_URL, normalize, page_url};

    #[test]
    fn accepts_absolute_https_and_file_addresses() {
        for (text, saved) in [
            (DEFAULT_MANUAL_URL, DEFAULT_MANUAL_URL),
            (
                " HTTPS://Example.com/manual// ",
                "https://example.com/manual",
            ),
            ("https://example.com/", "https://example.com/"),
            (
                "file:///opt/csound%20manual/",
                "file:///opt/csound%20manual",
            ),
        ] {
            assert_eq!(normalize(text).as_deref(), Ok(saved), "{text}");
        }
    }

    #[test]
    fn refuses_other_addresses_with_a_reason() {
        for (text, reason) in [
            ("", "empty"),
            ("https:example.com", "https://"),
            ("file:/opt/manual", "file://"),
            ("manual/index.html", "absolute"),
            ("http://csound.com/manual", "https: or file:"),
            ("javascript:alert(1)", "https: or file:"),
            ("https://user@csound.com/manual", "credentials"),
            ("https://user:secret@csound.com/manual", "credentials"),
            ("https://csound.com/manual?", "query"),
            ("https://csound.com/manual?a=1", "query"),
            ("https://csound.com/manual#top", "fragment"),
            ("https://csound.com/%zz", "percent-encoding"),
            ("https://csound.com/%ff", "percent-encoding"),
        ] {
            let error = normalize(text).unwrap_err();
            assert!(error.contains(reason), "{text}: {error}");
        }
    }

    #[test]
    fn page_addresses_stay_under_the_root() {
        for (root, address) in [
            (
                DEFAULT_MANUAL_URL,
                "https://csound.com/manual/opcodes/oscil/",
            ),
            ("https://example.com/", "https://example.com/opcodes/oscil/"),
            (
                "file:///opt/manual/",
                "file:///opt/manual/opcodes/oscil/index.html",
            ),
        ] {
            assert_eq!(page_url(root, "oscil").as_deref(), Some(address));
        }
        assert_eq!(page_url("http://csound.com", "oscil"), None);
    }
}
