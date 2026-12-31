//! Bounded Csound manual page reader for `https:` and local `file:` roots.
//!
//! Fetches only the single opcode page derived from a validated root URL and
//! page identifier. Sends no cookies, credentials, or project content.

mod html;

use std::{
    fmt,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const MAX_MANUAL_PAGE_BYTES: u64 = 512 * 1024;
pub const MAX_REDUCED_BYTES: usize = 64 * 1024;
const MAX_REDIRECTS: usize = 5;
pub const DEFAULT_FETCH_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualPage {
    pub markdown: String,
    pub summary: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManualError {
    InvalidAddress,
    InvalidPage,
    Network,
    RedirectBlocked,
    TooLarge,
    InvalidContent,
    MissingArticle,
    PathEscape,
    NotFound,
}

impl fmt::Display for ManualError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidAddress => "Invalid manual address.",
            Self::InvalidPage => "Invalid manual page name.",
            Self::Network => "Could not read the manual page.",
            Self::RedirectBlocked => "Manual redirect was blocked.",
            Self::TooLarge => "Manual page exceeded the size limit.",
            Self::InvalidContent => "Manual response was not valid UTF-8 HTML.",
            Self::MissingArticle => "Manual page did not contain readable article content.",
            Self::PathEscape => "Manual page path escaped the manual directory.",
            Self::NotFound => "Manual page was not found.",
        };
        f.write_str(message)
    }
}

impl std::error::Error for ManualError {}

/// A manual opcode page name is non-empty and contains only ASCII alphanumerics or `_`.
pub fn validate_page_name(page: &str) -> bool {
    !page.is_empty() && page.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Fetch and reduce one manual opcode page using the default timeout.
/// Accepts strictly `https://` or `file://` root addresses.
pub fn fetch_page(root: &str, page: &str) -> Result<ManualPage, ManualError> {
    fetch_page_with_timeout(root, page, DEFAULT_FETCH_TIMEOUT)
}

/// Fetch and reduce one manual opcode page with an overall timeout.
/// Accepts strictly `https://` or `file://` root addresses.
pub fn fetch_page_with_timeout(
    root: &str,
    page: &str,
    timeout: Duration,
) -> Result<ManualPage, ManualError> {
    fetch_page_inner(root, page, timeout, false)
}

#[cfg(test)]
fn fetch_page_for_test(
    root: &str,
    page: &str,
    timeout: Duration,
) -> Result<ManualPage, ManualError> {
    fetch_page_inner(root, page, timeout, true)
}

fn fetch_page_inner(
    root: &str,
    page: &str,
    timeout: Duration,
    allow_loopback_http: bool,
) -> Result<ManualPage, ManualError> {
    if !validate_page_name(page) {
        return Err(ManualError::InvalidPage);
    }
    let root = root.trim();
    if root.is_empty()
        || root
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'\\')
    {
        return Err(ManualError::InvalidAddress);
    }
    let scheme_end = root.find("://").ok_or(ManualError::InvalidAddress)?;
    let scheme = root[..scheme_end].to_ascii_lowercase();
    match scheme.as_str() {
        "file" => fetch_file_page(root, page),
        "https" => {
            let parsed = parse_http_url(root, false)?;
            let target = parsed.join_opcode_page(page);
            fetch_http_page(target, timeout)
        }
        "http" if allow_loopback_http => {
            let parsed = parse_http_url(root, true)?;
            let target = parsed.join_opcode_page(page);
            fetch_http_page(target, timeout)
        }
        _ => Err(ManualError::InvalidAddress),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedUrl {
    scheme: &'static str,
    host: String,
    port: u16,
    explicit_port: Option<u16>,
    path: String,
}

impl ParsedUrl {
    fn origin_key(&self) -> (&'static str, &str, u16) {
        (self.scheme, self.host.as_str(), self.port)
    }

    fn format(&self) -> String {
        let authority = match self.explicit_port {
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        };
        format!("{}://{}{}", self.scheme, authority, self.path)
    }

    fn join_opcode_page(&self, page: &str) -> Self {
        let base = self.path.trim_end_matches('/');
        let path = if base.is_empty() {
            format!("/opcodes/{page}/")
        } else {
            format!("{base}/opcodes/{page}/")
        };
        Self {
            scheme: self.scheme,
            host: self.host.clone(),
            port: self.port,
            explicit_port: self.explicit_port,
            path,
        }
    }
}

fn parse_http_url(raw: &str, allow_loopback_http: bool) -> Result<ParsedUrl, ManualError> {
    if raw.is_empty()
        || raw
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'\\')
    {
        return Err(ManualError::InvalidAddress);
    }
    let scheme_end = raw.find("://").ok_or(ManualError::InvalidAddress)?;
    let scheme_raw = raw[..scheme_end].to_ascii_lowercase();
    let (scheme, default_port): (&'static str, u16) = match scheme_raw.as_str() {
        "https" => ("https", 443),
        "http" if allow_loopback_http => ("http", 80),
        _ => return Err(ManualError::InvalidAddress),
    };
    let rest = &raw[scheme_end + 3..];
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.contains('@') || path.contains(['?', '#']) || authority.contains(['?', '#']) {
        return Err(ManualError::InvalidAddress);
    }
    let (host, explicit_port) = parse_authority(authority)?;
    let port = explicit_port.unwrap_or(default_port);
    if scheme == "http" && (host != "127.0.0.1" || explicit_port.is_none()) {
        return Err(ManualError::InvalidAddress);
    }
    decode_percent_utf8(path).ok_or(ManualError::InvalidAddress)?;
    Ok(ParsedUrl {
        scheme,
        host,
        port,
        explicit_port,
        path: path.to_owned(),
    })
}

fn parse_authority(authority: &str) -> Result<(String, Option<u16>), ManualError> {
    if authority.is_empty() || authority.contains('@') {
        return Err(ManualError::InvalidAddress);
    }
    let (host_raw, port_raw) = if let Some(after_open) = authority.strip_prefix('[') {
        let close = after_open.find(']').ok_or(ManualError::InvalidAddress)?;
        let inner = &after_open[..close];
        if inner.is_empty() || !inner.bytes().all(|b| b.is_ascii_hexdigit() || b == b':') {
            return Err(ManualError::InvalidAddress);
        }
        let rest = &after_open[close + 1..];
        let port = if rest.is_empty() {
            None
        } else {
            Some(rest.strip_prefix(':').ok_or(ManualError::InvalidAddress)?)
        };
        (format!("[{}]", inner.to_ascii_lowercase()), port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_ascii_lowercase(), Some(p)),
            None => (authority.to_ascii_lowercase(), None),
        }
    };
    if host_raw.is_empty() {
        return Err(ManualError::InvalidAddress);
    }
    if !host_raw.starts_with('[')
        && !host_raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
    {
        return Err(ManualError::InvalidAddress);
    }
    let explicit_port = match port_raw {
        None => None,
        Some(p) => {
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return Err(ManualError::InvalidAddress);
            }
            let parsed = p.parse::<u16>().map_err(|_| ManualError::InvalidAddress)?;
            if parsed == 0 {
                return Err(ManualError::InvalidAddress);
            }
            Some(parsed)
        }
    };
    Ok((host_raw, explicit_port))
}

fn resolve_redirect(current: &ParsedUrl, location: &str) -> Result<ParsedUrl, ManualError> {
    let loc = location.trim();
    if loc.is_empty()
        || loc
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'\\')
    {
        return Err(ManualError::RedirectBlocked);
    }
    let loc = loc.split('#').next().unwrap_or(loc);
    if loc.is_empty() || loc.contains('?') {
        return Err(ManualError::RedirectBlocked);
    }
    let candidate = if loc.contains("://") {
        let allow_loopback = current.scheme == "http";
        parse_http_url(loc, allow_loopback).map_err(|_| ManualError::RedirectBlocked)?
    } else if let Some(rest) = loc.strip_prefix("//") {
        let (authority, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        let (host, explicit_port) =
            parse_authority(authority).map_err(|_| ManualError::RedirectBlocked)?;
        let default_port = if current.scheme == "https" { 443 } else { 80 };
        decode_percent_utf8(path).ok_or(ManualError::RedirectBlocked)?;
        ParsedUrl {
            scheme: current.scheme,
            host,
            port: explicit_port.unwrap_or(default_port),
            explicit_port,
            path: path.to_owned(),
        }
    } else if loc.starts_with('/') {
        decode_percent_utf8(loc).ok_or(ManualError::RedirectBlocked)?;
        ParsedUrl {
            scheme: current.scheme,
            host: current.host.clone(),
            port: current.port,
            explicit_port: current.explicit_port,
            path: normalize_path(loc),
        }
    } else {
        // Reject scheme-relative forms such as `javascript:` or `data:`.
        if let Some(colon) = loc.find(':') {
            let before_slash = loc.find('/').unwrap_or(loc.len());
            if colon < before_slash {
                return Err(ManualError::RedirectBlocked);
            }
        }
        let parent = match current.path.rfind('/') {
            Some(idx) => &current.path[..=idx],
            None => "/",
        };
        let joined = format!("{parent}{loc}");
        decode_percent_utf8(&joined).ok_or(ManualError::RedirectBlocked)?;
        ParsedUrl {
            scheme: current.scheme,
            host: current.host.clone(),
            port: current.port,
            explicit_port: current.explicit_port,
            path: normalize_path(&joined),
        }
    };

    if candidate.origin_key() != current.origin_key() {
        return Err(ManualError::RedirectBlocked);
    }
    Ok(candidate)
}

fn normalize_path(path: &str) -> String {
    let trailing_slash = path.ends_with('/');
    let mut parts = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        "/".to_owned()
    } else {
        let mut out = format!("/{}", parts.join("/"));
        if trailing_slash {
            out.push('/');
        }
        out
    }
}

fn fetch_http_page(initial: ParsedUrl, timeout: Duration) -> Result<ManualPage, ManualError> {
    let deadline = Instant::now() + timeout;
    let mut current = initial;

    for redirects in 0..=MAX_REDIRECTS {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or(ManualError::Network)?;

        let config = ureq::Agent::config_builder()
            .https_only(current.scheme == "https")
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .max_idle_connections(0)
            .max_idle_connections_per_host(0)
            .accept_encoding(ureq::config::AutoHeaderValue::None)
            .timeout_global(Some(remaining))
            .build();
        let agent: ureq::Agent = config.into();

        let mut response = agent
            .get(&current.format())
            .header("Accept", "text/html")
            .header("Accept-Encoding", "identity")
            .header("Connection", "close")
            .call()
            .map_err(|_| ManualError::Network)?;

        let status = response.status().as_u16();
        match status {
            301 | 302 | 303 | 307 | 308 => {
                if redirects == MAX_REDIRECTS {
                    return Err(ManualError::RedirectBlocked);
                }
                let location = response
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or(ManualError::RedirectBlocked)?;
                current = resolve_redirect(&current, location)?;
                continue;
            }
            404 | 410 => return Err(ManualError::NotFound),
            200 => {
                if let Some(content_type) = response
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                {
                    let media = content_type
                        .split(';')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                    if !matches!(media.as_str(), "text/html" | "application/xhtml+xml") {
                        return Err(ManualError::InvalidContent);
                    }
                }
                if let Some(length) = response
                    .headers()
                    .get("content-length")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    && length > MAX_MANUAL_PAGE_BYTES
                {
                    return Err(ManualError::TooLarge);
                }
                let body = read_bounded(response.body_mut().as_reader())?;
                return html::reduce_article(&body);
            }
            _ => return Err(ManualError::Network),
        }
    }

    Err(ManualError::RedirectBlocked)
}

fn fetch_file_page(root: &str, page: &str) -> Result<ManualPage, ManualError> {
    let root_path = parse_file_root(root)?;
    let canonical_root = root_path
        .canonicalize()
        .map_err(|_| ManualError::NotFound)?;
    if !canonical_root.is_dir() {
        return Err(ManualError::InvalidAddress);
    }
    let candidate = canonical_root.join("opcodes").join(page).join("index.html");
    let canonical_candidate = match candidate.canonicalize() {
        Ok(path) => path,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(ManualError::NotFound);
        }
        Err(_) => return Err(ManualError::Network),
    };
    if !canonical_candidate.starts_with(&canonical_root) {
        return Err(ManualError::PathEscape);
    }
    // Check metadata before opening so Unix FIFOs / device nodes never block `open()`.
    let pre_meta = std::fs::metadata(&canonical_candidate).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            ManualError::NotFound
        } else {
            ManualError::Network
        }
    })?;
    if !pre_meta.is_file() {
        return Err(ManualError::InvalidContent);
    }
    if pre_meta.len() > MAX_MANUAL_PAGE_BYTES {
        return Err(ManualError::TooLarge);
    }
    let file = File::open(&canonical_candidate).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            ManualError::NotFound
        } else {
            ManualError::Network
        }
    })?;
    let meta = file.metadata().map_err(|_| ManualError::Network)?;
    if !meta.is_file() {
        return Err(ManualError::InvalidContent);
    }
    if meta.len() > MAX_MANUAL_PAGE_BYTES {
        return Err(ManualError::TooLarge);
    }
    let body = read_bounded(file)?;
    html::reduce_article(&body)
}

fn parse_file_root(raw: &str) -> Result<PathBuf, ManualError> {
    let rest = raw
        .get(7..)
        .filter(|_| raw[..7].eq_ignore_ascii_case("file://"))
        .ok_or(ManualError::InvalidAddress)?;
    if rest.contains(['?', '#']) {
        return Err(ManualError::InvalidAddress);
    }
    let (host, raw_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => return Err(ManualError::InvalidAddress),
    };
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        return Err(ManualError::InvalidAddress);
    }
    let decoded = decode_percent_utf8(raw_path).ok_or(ManualError::InvalidAddress)?;
    validate_file_path(&decoded, cfg!(windows))
}

fn validate_file_path(decoded: &str, windows: bool) -> Result<PathBuf, ManualError> {
    if decoded.is_empty()
        || decoded.contains('\0')
        || decoded.contains('\\')
        || decoded.starts_with("//")
    {
        return Err(ManualError::InvalidAddress);
    }
    if windows {
        let stripped = decoded.strip_prefix('/').unwrap_or(decoded);
        let bytes = stripped.as_bytes();
        if bytes.len() < 3
            || !bytes[0].is_ascii_alphabetic()
            || bytes[1] != b':'
            || bytes[2] != b'/'
        {
            return Err(ManualError::InvalidAddress);
        }
        return Ok(PathBuf::from(stripped));
    }
    Ok(Path::new(decoded).to_path_buf())
}

fn decode_percent_utf8(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_digit(bytes[i + 1])?;
            let lo = hex_digit(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn read_bounded(reader: impl Read) -> Result<String, ManualError> {
    let mut buf = Vec::new();
    reader
        .take(MAX_MANUAL_PAGE_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|_| ManualError::Network)?;
    if buf.len() as u64 > MAX_MANUAL_PAGE_BYTES {
        return Err(ManualError::TooLarge);
    }
    String::from_utf8(buf).map_err(|_| ManualError::InvalidContent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };

    fn spawn_server(
        routes: impl Fn(&str) -> (u16, Vec<(&'static str, String)>, Vec<u8>) + Send + 'static,
        delay: Duration,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                let _ = reader.read_line(&mut request_line);
                // Drain headers.
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                }
                let path = request_line.split_whitespace().nth(1).unwrap_or("/");
                if !delay.is_zero() {
                    thread::sleep(delay);
                }
                let (status, headers, body) = routes(path);
                let mut head = format!("HTTP/1.1 {status} OK\r\n");
                for (k, v) in headers {
                    head.push_str(&format!("{k}: {v}\r\n"));
                }
                head.push_str(&format!(
                    "Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                ));
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        (format!("http://127.0.0.1:{}", addr.port()), handle)
    }

    fn spawn_multi_server(
        max_reqs: usize,
        routes: impl Fn(&str) -> (u16, Vec<(&'static str, String)>, Vec<u8>) + Send + 'static,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for _ in 0..max_reqs {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                let _ = reader.read_line(&mut request_line);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                }
                let path = request_line.split_whitespace().nth(1).unwrap_or("/");
                let (status, headers, body) = routes(path);
                let mut head = format!("HTTP/1.1 {status} OK\r\n");
                for (k, v) in headers {
                    head.push_str(&format!("{k}: {v}\r\n"));
                }
                head.push_str(&format!(
                    "Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                ));
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        (format!("http://127.0.0.1:{}", addr.port()), handle)
    }

    fn invented_page(inner: &str) -> Vec<u8> {
        format!("<!doctype html><html><head><title>Test</title></head><body><nav>Nav</nav><article>{inner}</article><footer>Foot</footer></body></html>").into_bytes()
    }

    #[test]
    fn production_fetch_rejects_plain_http_and_invalid_page_names() {
        assert_eq!(
            fetch_page("http://127.0.0.1:8080", "demo_op"),
            Err(ManualError::InvalidAddress)
        );
        for bad in ["", "..", "../x", "a/b", "%2e%2e", "op-1", "op.html"] {
            assert_eq!(
                fetch_page("https://example.invalid/manual", bad),
                Err(ManualError::InvalidPage),
                "{bad}"
            );
        }
    }

    #[test]
    fn local_http_server_fetches_and_reduces_invented_article() {
        let html = invented_page(
            r##"
            <h1>demo_op<a class="headerlink" href="#demo_op">¶</a></h1>
            <p>Generates a synthetic <em>test</em> signal &amp; [not](https://evil.example) a link.</p>
            <h2>Syntax</h2>
            <pre><code>aOut demo_op kFreq
```
still inside pre</code></pre>
            <ul><li>First</li><li>Second</li></ul>
            <table><tr><th>Col|A</th><th>Col B</th></tr><tr><td>1</td><td>2</td></tr></table>
            <script>var x = "</article>";</script>
            <style>.x { color: red; }</style>
            <iframe src="https://evil.example"></iframe>
            <img src="x" onerror="alert(1)">
            <form action="/steal"><input value="secret"><button>Go</button></form>
            <a href="javascript:alert(1)">Click label</a>
            "##,
        );
        let (origin, handle) = spawn_server(
            move |path| {
                assert_eq!(path, "/opcodes/demo_op/");
                (
                    200,
                    vec![("Content-Type", "text/html; charset=utf-8".into())],
                    html.clone(),
                )
            },
            Duration::ZERO,
        );
        let page = fetch_page_for_test(&origin, "demo_op", Duration::from_secs(2)).unwrap();
        handle.join().unwrap();

        assert_eq!(
            page.summary.as_deref(),
            Some("Generates a synthetic test signal & [not](https://evil.example) a link.")
        );
        assert!(page.markdown.contains("### demo\\_op"));
        assert!(!page.markdown.contains('¶'));
        assert!(page.markdown.contains(r"\[not\]\(https\://evil\.example\)"));
        assert!(
            page.markdown
                .contains("````\naOut demo_op kFreq\n```\nstill inside pre\n````")
        );
        assert!(page.markdown.contains("- First\n- Second"));
        assert!(page.markdown.contains(r"| Col\|A | Col B |"));
        assert!(page.markdown.contains("Click label"));
        for banned in [
            "javascript:",
            "onerror",
            "secret",
            "evil.example)",
            "color: red",
            "var x",
            "<iframe",
            "<script",
            "<form",
            "Nav",
            "Foot",
        ] {
            assert!(
                !page.markdown.contains(banned),
                "{banned} in:\n{}",
                page.markdown
            );
        }
    }

    #[test]
    fn redirects_same_origin_succeed_and_cross_origin_or_port_change_block() {
        let html = invented_page("<p>Redirected body.</p>");
        let (origin, handle) = spawn_multi_server(2, move |path| {
            if path == "/opcodes/demo_op/" {
                (
                    302,
                    vec![("Location", "/manual/opcodes/demo_op/".into())],
                    Vec::new(),
                )
            } else {
                (
                    200,
                    vec![("Content-Type", "text/html".into())],
                    html.clone(),
                )
            }
        });
        let page = fetch_page_for_test(&origin, "demo_op", Duration::from_secs(2)).unwrap();
        handle.join().unwrap();
        assert_eq!(page.summary.as_deref(), Some("Redirected body."));

        let (origin, handle) = spawn_server(
            |_| {
                (
                    302,
                    vec![("Location", "https://other.example/opcodes/demo_op/".into())],
                    Vec::new(),
                )
            },
            Duration::ZERO,
        );
        assert_eq!(
            fetch_page_for_test(&origin, "demo_op", Duration::from_secs(2)),
            Err(ManualError::RedirectBlocked)
        );
        handle.join().unwrap();

        let (origin, handle) = spawn_server(
            |_| {
                (
                    302,
                    vec![("Location", "http://127.0.0.1:9999/opcodes/demo_op/".into())],
                    Vec::new(),
                )
            },
            Duration::ZERO,
        );
        assert_eq!(
            fetch_page_for_test(&origin, "demo_op", Duration::from_secs(2)),
            Err(ManualError::RedirectBlocked)
        );
        handle.join().unwrap();
    }

    #[test]
    fn timeout_size_limit_content_type_and_missing_article() {
        let (origin, handle) = spawn_server(
            |_| {
                (
                    200,
                    vec![("Content-Type", "text/html".into())],
                    invented_page("<p>Slow</p>"),
                )
            },
            Duration::from_millis(250),
        );
        assert_eq!(
            fetch_page_for_test(&origin, "demo_op", Duration::from_millis(50)),
            Err(ManualError::Network)
        );
        handle.join().unwrap();

        let oversized = vec![b'a'; (MAX_MANUAL_PAGE_BYTES as usize) + 1];
        let (origin, handle) = spawn_server(
            move |_| {
                (
                    200,
                    vec![("Content-Type", "text/html".into())],
                    oversized.clone(),
                )
            },
            Duration::ZERO,
        );
        assert_eq!(
            fetch_page_for_test(&origin, "demo_op", Duration::from_secs(2)),
            Err(ManualError::TooLarge)
        );
        handle.join().unwrap();

        // Streaming size limit without trusting Content-Length header.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
            }
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n",
            );
            let chunk = vec![b'x'; 64 * 1024];
            for _ in 0..10 {
                if stream.write_all(&chunk).is_err() {
                    break;
                }
            }
        });
        assert_eq!(
            fetch_page_for_test(
                &format!("http://127.0.0.1:{port}"),
                "demo_op",
                Duration::from_secs(2)
            ),
            Err(ManualError::TooLarge)
        );
        handle.join().unwrap();

        let (origin, handle) = spawn_server(
            |_| {
                (
                    200,
                    vec![("Content-Type", "application/json".into())],
                    b"{}".to_vec(),
                )
            },
            Duration::ZERO,
        );
        assert_eq!(
            fetch_page_for_test(&origin, "demo_op", Duration::from_secs(2)),
            Err(ManualError::InvalidContent)
        );
        handle.join().unwrap();

        let (origin, handle) = spawn_server(
            |_| {
                (
                    200,
                    vec![("Content-Type", "text/html".into())],
                    b"<html><body><p>No article</p></body></html>".to_vec(),
                )
            },
            Duration::ZERO,
        );
        assert_eq!(
            fetch_page_for_test(&origin, "demo_op", Duration::from_secs(2)),
            Err(ManualError::MissingArticle)
        );
        handle.join().unwrap();
    }

    #[test]
    fn deeply_nested_tags_and_script_closing_article_are_safe() {
        let deep = format!("{}Deep text{}", "<div>".repeat(400), "</div>".repeat(400));
        let html = format!(
            r#"<html><body><script>"<article>fake</article>"</script><article><p>{deep}</p></article></body></html>"#
        );
        let page = html::reduce_article(&html).unwrap();
        assert_eq!(page.summary.as_deref(), Some("Deep text"));
        assert!(!page.markdown.contains("fake"));
    }

    #[test]
    fn file_root_reads_valid_page_and_blocks_missing_escape_and_oversized() {
        let dir = std::env::temp_dir().join(format!(
            "blue-manual-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = dir.join("manual");
        let opcode_dir = root.join("opcodes").join("demo_op");
        let big_dir = root.join("opcodes").join("big_op");
        fs::create_dir_all(&opcode_dir).unwrap();
        fs::create_dir_all(&big_dir).unwrap();
        fs::write(
            opcode_dir.join("index.html"),
            invented_page("<p>Local invented summary.</p>"),
        )
        .unwrap();
        fs::write(
            big_dir.join("index.html"),
            vec![b'z'; (MAX_MANUAL_PAGE_BYTES as usize) + 1],
        )
        .unwrap();

        let root_url = format!("file://{}", root.to_str().unwrap().replace('\\', "/"));
        let page = fetch_page(&root_url, "demo_op").unwrap();
        assert_eq!(page.summary.as_deref(), Some("Local invented summary."));
        assert_eq!(
            fetch_page(&root_url, "missing_op"),
            Err(ManualError::NotFound)
        );
        assert_eq!(fetch_page(&root_url, "big_op"), Err(ManualError::TooLarge));
        assert_eq!(fetch_page(&root_url, ".."), Err(ManualError::InvalidPage));

        #[cfg(unix)]
        {
            let outside = dir.join("secret.html");
            fs::write(&outside, invented_page("<p>Secret outside.</p>")).unwrap();
            let escape_dir = root.join("opcodes").join("escape_op");
            fs::create_dir_all(&escape_dir).unwrap();
            std::os::unix::fs::symlink(&outside, escape_dir.join("index.html")).unwrap();
            assert_eq!(
                fetch_page(&root_url, "escape_op"),
                Err(ManualError::PathEscape)
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gfm_autolinks_math_setext_and_nested_entities_are_escaped() {
        let html = invented_page(
            "<p>Visit https://evil.example or http://evil.example or www.evil.example</p>\
             <p>Math $a+b$ and heading<br>=== and &amp;lt;script&amp;gt;</p>",
        );
        let text = String::from_utf8(html).unwrap();
        let page = html::reduce_article(&text).unwrap();
        assert!(!page.markdown.contains("https://"));
        assert!(!page.markdown.contains("http://"));
        assert!(!page.markdown.contains("www."));
        assert!(page.markdown.contains(r"https\://evil\.example"));
        assert!(page.markdown.contains(r"http\://evil\.example"));
        assert!(page.markdown.contains(r"www\.evil\.example"));
        assert!(page.markdown.contains(r"\$a\+b\$"));
        assert!(page.markdown.contains(r"\=\=\="));
        assert!(page.markdown.contains(r"\&lt;script\&gt;"));
        assert!(!page.markdown.contains("<script"));
    }

    #[test]
    fn pre_truncation_closes_fence_and_self_closing_or_unclosed_tags_unwind() {
        let big_code = "line\n".repeat(MAX_REDUCED_BYTES / 3);
        let truncated =
            html::reduce_article(&format!("<article><pre>{big_code}</pre></article>")).unwrap();
        assert!(truncated.markdown.len() <= MAX_REDUCED_BYTES);
        assert!(truncated.markdown.starts_with("```\n"));
        assert!(truncated.markdown.ends_with("```"));
        assert_eq!(truncated.markdown.matches("```").count(), 2);

        let self_closing = html::reduce_article(
            "<article><pre/><p/><table/><code/><p>Visible after self-closing.</p></article>",
        )
        .unwrap();
        assert_eq!(
            self_closing.summary.as_deref(),
            Some("Visible after self-closing.")
        );
        assert!(
            self_closing
                .markdown
                .contains("Visible after self\\-closing\\.")
        );

        let unclosed = html::reduce_article(
            "<article><div><p>first</div><div><pre>code inside unclosed</div><p>second</p></article>",
        )
        .unwrap();
        assert_eq!(unclosed.summary.as_deref(), Some("first"));
        assert!(unclosed.markdown.contains("```\ncode inside unclosed\n```"));
        assert!(unclosed.markdown.contains("second"));
    }

    #[test]
    fn hostile_512k_entity_and_malformed_tag_inputs_finish_linearly() {
        let start = Instant::now();
        let amps = "&".repeat(MAX_MANUAL_PAGE_BYTES as usize);
        let _ = html::reduce_article(&format!("<article><p>{amps}</p></article>"));

        let unclosed_tags = "<a ".repeat((MAX_MANUAL_PAGE_BYTES as usize) / 3);
        let _ = html::reduce_article(&format!("<article>{unclosed_tags}</article>"));

        let unclosed_quotes = "<a x=\"".repeat((MAX_MANUAL_PAGE_BYTES as usize) / 6);
        let _ = html::reduce_article(&format!("<article>{unclosed_quotes}</article>"));
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn file_path_validation_blocks_unc_backslashes_and_unix_fifo() {
        // Backslashes / UNC / device prefixes rejected on both platforms.
        for bad in [
            "",
            "//server/share/manual",
            "/opt\\manual",
            r"\\server\share",
            r"\\?\C:\manual",
        ] {
            assert_eq!(
                validate_file_path(bad, false),
                Err(ManualError::InvalidAddress),
                "unix: {bad}"
            );
            assert_eq!(
                validate_file_path(bad, true),
                Err(ManualError::InvalidAddress),
                "windows: {bad}"
            );
        }
        assert_eq!(
            validate_file_path("/C:", true),
            Err(ManualError::InvalidAddress)
        );
        assert_eq!(
            validate_file_path("/C:/manual", true),
            Ok(PathBuf::from("C:/manual"))
        );
        assert_eq!(
            validate_file_path("/server/share", true),
            Err(ManualError::InvalidAddress)
        );
        assert_eq!(
            fetch_page("file:///opt%5cmanual", "demo_op"),
            Err(ManualError::InvalidAddress)
        );

        #[cfg(unix)]
        {
            let dir = std::env::temp_dir().join(format!(
                "blue-manual-fifo-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            let op_dir = dir.join("opcodes").join("fifo_op");
            fs::create_dir_all(&op_dir).unwrap();
            let fifo = op_dir.join("index.html");
            let status = std::process::Command::new("mkfifo").arg(&fifo).status();
            if status.is_ok_and(|s| s.success()) {
                let root_url = format!("file://{}", dir.to_str().unwrap());
                assert_eq!(
                    fetch_page(&root_url, "fifo_op"),
                    Err(ManualError::InvalidContent)
                );
            }
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn redirect_limits_protocol_relative_and_javascript_schemes_are_blocked() {
        let (origin, handle) = spawn_multi_server(MAX_REDIRECTS + 1, |_| {
            (
                302,
                vec![("Location", "/opcodes/demo_op/".into())],
                Vec::new(),
            )
        });
        assert_eq!(
            fetch_page_for_test(&origin, "demo_op", Duration::from_secs(2)),
            Err(ManualError::RedirectBlocked)
        );
        handle.join().unwrap();

        let (origin, handle) = spawn_server(
            |_| {
                (
                    302,
                    vec![("Location", "//other.example/opcodes/demo_op/".into())],
                    Vec::new(),
                )
            },
            Duration::ZERO,
        );
        assert_eq!(
            fetch_page_for_test(&origin, "demo_op", Duration::from_secs(2)),
            Err(ManualError::RedirectBlocked)
        );
        handle.join().unwrap();

        let (origin, handle) = spawn_server(
            |_| {
                (
                    302,
                    vec![("Location", "javascript:alert(1)".into())],
                    Vec::new(),
                )
            },
            Duration::ZERO,
        );
        assert_eq!(
            fetch_page_for_test(&origin, "demo_op", Duration::from_secs(2)),
            Err(ManualError::RedirectBlocked)
        );
        handle.join().unwrap();

        // Explicit default port normalization on https URLs.
        let implicit = parse_http_url("https://example.invalid/manual", false).unwrap();
        let explicit = parse_http_url("https://example.invalid:443/manual", false).unwrap();
        assert_eq!(implicit.origin_key(), explicit.origin_key());
        assert!(resolve_redirect(&implicit, "https://example.invalid:443/other").is_ok());
    }

    #[test]
    fn inline_code_collapses_blank_lines_and_closes_on_truncation() {
        let blank_lines = html::reduce_article(
            "<article><p><code>a\n\n[Click](https://evil.example)\n\nb</code></p></article>",
        )
        .unwrap();
        assert!(!blank_lines.markdown.contains('\n'));
        assert!(blank_lines.markdown.starts_with('`'));
        assert!(blank_lines.markdown.ends_with('`'));
        assert_eq!(blank_lines.markdown.matches('`').count(), 2);

        let oversized = format!(
            "<article><p><code>[Click](https://evil.example) {}</code></p></article>",
            "a".repeat(MAX_REDUCED_BYTES)
        );
        let truncated = html::reduce_article(&oversized).unwrap();
        assert!(truncated.markdown.len() <= MAX_REDUCED_BYTES);
        assert!(truncated.markdown.starts_with('`'));
        assert!(truncated.markdown.ends_with('`'));
        assert_eq!(truncated.markdown.matches('`').count(), 2);

        // Trailing backticks after truncation still produce a balanced longer fence.
        let prefix = "x".repeat(MAX_REDUCED_BYTES - 8);
        let tricky = format!("<article><p><code>{prefix}`````z</code></p></article>");
        let tricky_out = html::reduce_article(&tricky).unwrap();
        assert!(tricky_out.markdown.len() <= MAX_REDUCED_BYTES);
        let open_ticks = tricky_out
            .markdown
            .bytes()
            .take_while(|&b| b == b'`')
            .count();
        let close_ticks = tricky_out
            .markdown
            .bytes()
            .rev()
            .take_while(|&b| b == b'`')
            .count();
        assert_eq!(open_ticks, close_ticks);
        assert!(open_ticks >= 1);
    }

    #[test]
    fn lists_inside_table_cells_do_not_corrupt_outer_list() {
        let html = invented_page(
            "<ol><li>One</li><li><table><tr><th>Col</th></tr><tr><td><ul><li>item</li></ul></td></tr></table></li><li>Two</li></ol>",
        );
        let page = html::reduce_article(&String::from_utf8(html).unwrap()).unwrap();
        assert!(page.markdown.contains("1. One"), "{}", page.markdown);
        assert!(page.markdown.contains("2. "), "{}", page.markdown);
        assert!(page.markdown.contains("3. Two"), "{}", page.markdown);
        assert!(page.markdown.contains("| Col |"), "{}", page.markdown);
        assert!(page.markdown.contains("| item |"), "{}", page.markdown);
    }

    #[test]
    fn oversized_table_row_with_inline_code_is_dropped_whole() {
        let big = "a".repeat(MAX_REDUCED_BYTES);
        let only_table = format!(
            "<article><table><tr><td><code>[Click](https://evil.example) {big}</code></td></tr></table></article>"
        );
        assert_eq!(
            html::reduce_article(&only_table),
            Err(ManualError::MissingArticle)
        );

        let with_intro = format!(
            "<article><p>Header</p><table><tr><th>H</th></tr><tr><td><code>[Click](https://evil.example) {big}</code></td></tr></table></article>"
        );
        let page = html::reduce_article(&with_intro).unwrap();
        assert!(page.markdown.len() <= MAX_REDUCED_BYTES);
        assert!(page.markdown.contains("Header"));
        assert!(!page.markdown.contains("[Click](https://evil.example)"));
        assert_eq!(page.markdown.matches('`').count() % 2, 0);
    }
}
