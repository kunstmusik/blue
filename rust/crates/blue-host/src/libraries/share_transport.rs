//! Strict native HTTP/TLS transport for Blue Share.
//!
//! Uses `ureq` with `rustls` and a manual host-only `CookieSession` matching
//! Electron's cookie isolation, redirect refusal, size cap, and error allowlist.

use super::ShareError;
use super::share::ShareOutcome;
use serde_json::{Map, Value};
use std::{
    collections::HashMap,
    io::Read,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) const DEFAULT_BLUESHARE_ORIGIN: &str = "https://blue.kunstmusik.com";
const BLUESHARE_API_BASE: &str = "/api/blueshare/v1";
pub(super) const MAX_RESPONSE_BYTES: u64 = 16 * 1024 * 1024;
pub(super) const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_COOKIE_HEADER_BYTES: usize = 4096;
const MAX_COOKIES: usize = 64;
const MAX_RETRY_AFTER_SECONDS: u32 = 86_400;

#[derive(Clone, Debug)]
struct StoredCookie {
    pair: String,
    path: String,
    secure: bool,
    expires_ms: Option<i64>,
}

#[derive(Default)]
pub(super) struct CookieSession {
    cookies: HashMap<String, StoredCookie>,
}

impl CookieSession {
    pub(super) fn clear(&mut self) {
        self.cookies.clear();
    }

    pub(super) fn header(&mut self, url_path: &str, is_https: bool) -> String {
        let now = now_ms();
        self.cookies
            .retain(|_, cookie| cookie.expires_ms.is_none_or(|exp| exp > now));
        let mut matches: Vec<&StoredCookie> = self
            .cookies
            .values()
            .filter(|cookie| {
                if cookie.secure && !is_https {
                    return false;
                }
                if url_path == cookie.path {
                    return true;
                }
                if cookie.path.ends_with('/') {
                    url_path.starts_with(&cookie.path)
                } else {
                    url_path
                        .strip_prefix(&cookie.path)
                        .is_some_and(|rest| rest.starts_with('/'))
                }
            })
            .collect();
        matches.sort_by(|a, b| b.path.len().cmp(&a.path.len()));
        matches
            .into_iter()
            .map(|c| c.pair.as_str())
            .collect::<Vec<_>>()
            .join("; ")
    }

    pub(super) fn update(&mut self, url_path: &str, is_https: bool, values: &[String]) {
        let now = now_ms();
        for header in values {
            if header.len() > MAX_COOKIE_HEADER_BYTES {
                continue;
            }
            let mut parts = header.split(';').map(str::trim);
            let Some(pair) = parts.next() else {
                continue;
            };
            let Some((name, value)) = parse_cookie_pair(pair) else {
                continue;
            };
            let mut secure = false;
            let mut has_domain = false;
            let mut candidate_path: Option<&str> = None;
            let mut max_age: Option<&str> = None;
            let mut expires_attr: Option<&str> = None;
            for part in parts {
                if part.is_empty() {
                    continue;
                }
                let (key, val) = match part.split_once('=') {
                    Some((k, v)) => (k.trim().to_ascii_lowercase(), Some(v.trim())),
                    None => (part.to_ascii_lowercase(), None),
                };
                match key.as_str() {
                    "secure" => secure = true,
                    "domain" => has_domain = true,
                    "path" => candidate_path = val,
                    "max-age" => max_age = val,
                    "expires" => expires_attr = val,
                    _ => {}
                }
            }
            // Only the first-party host can own session proof. Reject Domain= and
            // reject Secure cookies on HTTP loopback fixtures.
            if has_domain || (secure && !is_https) {
                continue;
            }
            let path = match candidate_path {
                Some(p) if p.starts_with('/') => p.to_owned(),
                _ => default_cookie_path(url_path),
            };
            if name.starts_with("__Secure-") && !secure {
                continue;
            }
            if name.starts_with("__Host-") && (!secure || candidate_path != Some("/")) {
                continue;
            }
            let expires_ms = if let Some(raw_max_age) = max_age {
                parse_max_age_ms(raw_max_age, now)
            } else {
                expires_attr.and_then(parse_http_date_ms)
            };
            let key = format!("{name};{path}");
            if value.is_empty() || expires_ms.is_some_and(|exp| exp <= now) {
                self.cookies.remove(&key);
            } else if self.cookies.contains_key(&key) || self.cookies.len() < MAX_COOKIES {
                self.cookies.insert(
                    key,
                    StoredCookie {
                        pair: pair.to_owned(),
                        path,
                        secure,
                        expires_ms,
                    },
                );
            }
        }
    }
}

fn default_cookie_path(url_path: &str) -> String {
    match url_path.rfind('/') {
        Some(0) | None => "/".to_owned(),
        Some(idx) => url_path[..idx].to_owned(),
    }
}

fn is_cookie_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

fn is_cookie_octet(b: u8) -> bool {
    b == 0x21
        || (0x23..=0x2B).contains(&b)
        || (0x2D..=0x3A).contains(&b)
        || (0x3C..=0x5B).contains(&b)
        || (0x5D..=0x7E).contains(&b)
}

fn parse_cookie_pair(pair: &str) -> Option<(&str, &str)> {
    let (name, value) = pair.split_once('=')?;
    if name.is_empty() || !name.bytes().all(is_cookie_name_char) {
        return None;
    }
    let inner = if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        &value[1..value.len() - 1]
    } else {
        value
    };
    if !inner.bytes().all(is_cookie_octet) {
        return None;
    }
    Some((name, value))
}

fn parse_max_age_ms(raw: &str, now: i64) -> Option<i64> {
    let digits = raw.strip_prefix('-').unwrap_or(raw);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let secs = raw.parse::<i64>().ok()?;
    Some(now.saturating_add(secs.saturating_mul(1000)))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Parse HTTP-date (IMF-fixdate, RFC 850, or asctime) into epoch milliseconds.
fn parse_http_date_ms(input: &str) -> Option<i64> {
    parse_http_date_tokens(input.trim())
}

fn parse_http_date_tokens(s: &str) -> Option<i64> {
    let (day, month, year, hms) = if let Some((_, after)) = s.split_once(',') {
        let tokens: Vec<&str> = after.split_whitespace().collect();
        if tokens.len() == 5 && tokens[4].eq_ignore_ascii_case("GMT") {
            let d = tokens[0].parse::<u32>().ok()?;
            let m = parse_month(tokens[1])?;
            let y = tokens[2].parse::<i64>().ok()?;
            (d, m, y, tokens[3])
        } else if tokens.len() == 3 && tokens[2].eq_ignore_ascii_case("GMT") {
            let mut dp = tokens[0].split('-');
            let d = dp.next()?.parse::<u32>().ok()?;
            let m = parse_month(dp.next()?)?;
            let y_raw = dp.next()?.parse::<i64>().ok()?;
            let y = if y_raw < 70 {
                2000 + y_raw
            } else if y_raw < 100 {
                1900 + y_raw
            } else {
                y_raw
            };
            (d, m, y, tokens[1])
        } else {
            return None;
        }
    } else {
        let tokens: Vec<&str> = s.split_whitespace().collect();
        if tokens.len() != 5 {
            return None;
        }
        let m = parse_month(tokens[1])?;
        let d = tokens[2].parse::<u32>().ok()?;
        let y = tokens[4].parse::<i64>().ok()?;
        (d, m, y, tokens[3])
    };
    let mut hp = hms.split(':');
    let hour = hp.next()?.parse::<i64>().ok()?;
    let minute = hp.next()?.parse::<i64>().ok()?;
    let second = hp.next()?.parse::<i64>().ok()?;
    if hp.next().is_some()
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let secs = days
        .checked_mul(86_400)?
        .checked_add(hour * 3_600 + minute * 60 + second.min(59))?;
    secs.checked_mul(1000)
}

fn parse_month(s: &str) -> Option<u32> {
    match s.to_ascii_lowercase().as_str() {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

/// Howard Hinnant's days since Unix epoch (1970-01-01).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Validate a test-only loopback override: strictly `http://127.0.0.1:<port>`.
pub(super) fn validate_loopback_origin(origin: &str) -> Result<String, super::Error> {
    let Some(port_str) = origin.strip_prefix("http://127.0.0.1:") else {
        return Err(super::Error::Configuration(
            "Loopback Blue Share origin must match http://127.0.0.1:<port>".into(),
        ));
    };
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(super::Error::Configuration(
            "Loopback Blue Share origin has an invalid port".into(),
        ));
    }
    let port: u16 = port_str.parse().map_err(|_| {
        super::Error::Configuration("Loopback Blue Share origin has an invalid port".into())
    })?;
    if port == 0 {
        return Err(super::Error::Configuration(
            "Loopback Blue Share origin port must be non-zero".into(),
        ));
    }
    Ok(format!("http://127.0.0.1:{port}"))
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Method {
    Get,
    Post,
    Delete,
}

pub(super) struct TransportResponse {
    pub status: u16,
    pub retry_after_seconds: Option<u32>,
    pub body: String,
}

pub(super) struct ShareTransport {
    origin: String,
    is_https: bool,
    cookies: CookieSession,
    detached: Option<CookieSession>,
}

impl ShareTransport {
    pub(super) fn new() -> Self {
        Self {
            origin: DEFAULT_BLUESHARE_ORIGIN.to_owned(),
            is_https: true,
            cookies: CookieSession::default(),
            detached: None,
        }
    }

    pub(super) fn set_loopback_origin(&mut self, origin: &str) -> Result<(), super::Error> {
        let validated = validate_loopback_origin(origin)?;
        self.origin = validated;
        self.is_https = false;
        self.cookies.clear();
        self.detached = None;
        Ok(())
    }

    pub(super) fn rotate_session(&mut self) {
        self.cookies.clear();
        self.detached = None;
    }

    pub(super) fn detach_session(&mut self) {
        self.detached = Some(std::mem::take(&mut self.cookies));
    }

    pub(super) fn clear_detached(&mut self) {
        self.detached = None;
    }

    pub(super) fn send(
        &mut self,
        method: Method,
        route_path: &str,
        query: &[(&str, String)],
        json_body: Option<&str>,
        use_detached: bool,
    ) -> Result<TransportResponse, ShareError> {
        self.send_with_timeout(
            method,
            route_path,
            query,
            json_body,
            use_detached,
            DEFAULT_TIMEOUT,
        )
    }

    pub(super) fn send_with_timeout(
        &mut self,
        method: Method,
        route_path: &str,
        query: &[(&str, String)],
        json_body: Option<&str>,
        use_detached: bool,
        timeout: Duration,
    ) -> Result<TransportResponse, ShareError> {
        if !route_path.starts_with('/')
            || route_path.starts_with("//")
            || route_path.contains("://")
        {
            return Err(ShareError {
                code: "invalid_route".into(),
                message: "Invalid Blue Share route path.".into(),
                outcome: Some(ShareOutcome::Rejected),
                status: None,
                retry_after_seconds: None,
            });
        }
        let path = format!("{BLUESHARE_API_BASE}{route_path}");
        let mut url = format!("{}{path}", self.origin);
        if !query.is_empty() {
            url.push('?');
            for (idx, (k, v)) in query.iter().enumerate() {
                if idx > 0 {
                    url.push('&');
                }
                url.push_str(k);
                url.push('=');
                url.push_str(v);
            }
        }
        let is_https = self.is_https;
        let cookie_header = if use_detached {
            self.detached
                .as_mut()
                .map(|c| c.header(&path, is_https))
                .unwrap_or_default()
        } else {
            self.cookies.header(&path, is_https)
        };

        let mut builder = ureq::Agent::config_builder();
        // The only HTTP origin is the validated loopback test override.
        // Keep synthetic account requests local even with a system proxy.
        if !is_https {
            builder = builder.proxy(None);
        }
        let config = builder
            .https_only(is_https)
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .max_idle_connections(0)
            .max_idle_connections_per_host(0)
            .accept_encoding(ureq::config::AutoHeaderValue::None)
            .timeout_global(Some(timeout))
            .build();
        let agent: ureq::Agent = config.into();

        let outcome = if matches!(method, Method::Get) {
            ShareOutcome::Rejected
        } else {
            ShareOutcome::Unknown
        };

        let result = match method {
            Method::Get => {
                let mut req = agent
                    .get(&url)
                    .header("Accept", "application/json")
                    .header("Cache-Control", "no-store")
                    .header("Accept-Encoding", "identity")
                    .header("Connection", "close");
                if !cookie_header.is_empty() {
                    req = req.header("Cookie", &cookie_header);
                }
                req.call()
            }
            Method::Post => {
                let mut req = agent
                    .post(&url)
                    .header("Accept", "application/json")
                    .header("Cache-Control", "no-store")
                    .header("Accept-Encoding", "identity")
                    .header("Connection", "close")
                    .header("Origin", &self.origin);
                if !cookie_header.is_empty() {
                    req = req.header("Cookie", &cookie_header);
                }
                if let Some(body) = json_body {
                    req.header("Content-Type", "application/json").send(body)
                } else {
                    req.send_empty()
                }
            }
            Method::Delete => {
                let mut req = agent
                    .delete(&url)
                    .header("Accept", "application/json")
                    .header("Cache-Control", "no-store")
                    .header("Accept-Encoding", "identity")
                    .header("Connection", "close")
                    .header("Origin", &self.origin);
                if !cookie_header.is_empty() {
                    req = req.header("Cookie", &cookie_header);
                }
                req.call()
            }
        };

        let mut response = result.map_err(|_| ShareError {
            code: "network_error".into(),
            message: "The Blue Share service could not be reached. Try again.".into(),
            outcome: Some(outcome),
            status: None,
            retry_after_seconds: None,
        })?;

        let status = response.status().as_u16();
        if (300..400).contains(&status) {
            return Err(ShareError {
                code: "redirect_rejected".into(),
                message: "Redirect rejected: redirects not permitted".into(),
                outcome: Some(ShareOutcome::Rejected),
                status: Some(status),
                retry_after_seconds: None,
            });
        }

        let retry_after_seconds = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_retry_after);

        let set_cookies: Vec<String> = response
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok().map(str::to_owned))
            .collect();

        let mut buf = Vec::new();
        let mut reader = response.body_mut().as_reader().take(MAX_RESPONSE_BYTES + 1);
        reader.read_to_end(&mut buf).map_err(|_| ShareError {
            code: "network_error".into(),
            message: "The Blue Share service could not be reached. Try again.".into(),
            outcome: Some(outcome),
            status: Some(status),
            retry_after_seconds,
        })?;
        if buf.len() as u64 > MAX_RESPONSE_BYTES {
            return Err(ShareError {
                code: "network_error".into(),
                message: format!("Response exceeded maximum size of {MAX_RESPONSE_BYTES} bytes"),
                outcome: Some(outcome),
                status: Some(status),
                retry_after_seconds,
            });
        }
        let body = String::from_utf8(buf).map_err(|_| ShareError {
            code: "network_error".into(),
            message: "The Blue Share service returned invalid UTF-8.".into(),
            outcome: Some(outcome),
            status: Some(status),
            retry_after_seconds,
        })?;

        if !use_detached && (200..300).contains(&status) && !set_cookies.is_empty() {
            self.cookies.update(&path, is_https, &set_cookies);
        }

        Ok(TransportResponse {
            status,
            retry_after_seconds,
            body,
        })
    }
}

fn parse_retry_after(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 5 || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let val: u32 = trimmed.parse().ok()?;
    (val <= MAX_RETRY_AFTER_SECONDS).then_some(val)
}

pub(super) fn parse_json_response(
    response: &TransportResponse,
    expected_status: Option<u16>,
) -> Result<Value, ShareError> {
    if let Some(expected) = expected_status
        && (200..300).contains(&response.status)
        && response.status != expected
    {
        return Err(ShareError {
            code: "unexpected_status".into(),
            message: format!("Expected HTTP {expected} for this operation"),
            outcome: Some(ShareOutcome::Rejected),
            status: Some(response.status),
            retry_after_seconds: response.retry_after_seconds,
        });
    }
    let parsed: Value = serde_json::from_str(&response.body).map_err(|_| {
        let is_ambiguous = (200..300).contains(&response.status)
            || response.status >= 500
            || response.status == 408;
        ShareError {
            code: "invalid_json".into(),
            message: format!(
                "Malformed non-JSON response from server (status {})",
                response.status
            ),
            outcome: Some(if is_ambiguous {
                ShareOutcome::Unknown
            } else {
                ShareOutcome::Rejected
            }),
            status: Some(response.status),
            retry_after_seconds: response.retry_after_seconds,
        }
    })?;

    if (200..300).contains(&response.status) {
        return Ok(parsed);
    }

    Err(project_remote_error(
        response.status,
        response.retry_after_seconds,
        &parsed,
    ))
}

const ALLOWED_REMOTE_CODES: &[&str] = &[
    "RESOURCE_UNAVAILABLE",
    "UNAUTHORIZED",
    "NOT_FOUND",
    "SESSION_EXPIRED",
    "INVALID_ORIGIN",
    "UNAUTHENTICATED",
    "INVALID_CREDENTIALS",
    "SERVICE_UNAVAILABLE",
    "METHOD_NOT_ALLOWED",
    "ENDPOINT_NOT_FOUND",
    "SERVICE_TIMEOUT",
    "CATEGORY_TREE_UNAVAILABLE",
    "CATEGORY_NOT_FOUND",
    "RESOURCE_NOT_FOUND",
    "RESOURCE_REMOVED",
    "RESOURCE_CONTENT_UNAVAILABLE",
    "FORBIDDEN",
    "TERMS_NOT_ACCEPTED",
    "INVALID_INPUT",
    "PAYLOAD_TOO_LARGE",
    "UNSUPPORTED_MEDIA_TYPE",
    "REQUEST_TIMEOUT",
    "RATE_LIMITED",
];

fn project_remote_error(
    status: u16,
    retry_after_seconds: Option<u32>,
    parsed: &Value,
) -> ShareError {
    let err_obj: Option<&Map<String, Value>> = parsed
        .as_object()
        .and_then(|obj| obj.get("error").and_then(Value::as_object).or(Some(obj)));
    let raw_code = err_obj
        .and_then(|obj| obj.get("code"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let normalized = raw_code.to_ascii_uppercase();
    let is_terms_not_accepted = status == 403 && normalized == "TERMS_NOT_ACCEPTED";
    let code = if is_terms_not_accepted {
        "TERMS_NOT_ACCEPTED".to_owned()
    } else if ALLOWED_REMOTE_CODES.contains(&normalized.as_str()) {
        raw_code.to_owned()
    } else {
        format!("http_{status}")
    };
    let message = if is_terms_not_accepted {
        "Accept the BlueShare Terms of Use and Content Licensing on the website before publishing."
    } else {
        match status {
            400 => "Check the indicated submission fields.",
            401 => "Sign-in failed or the session expired. Sign in again or recover your account.",
            403 => "The service denied this operation. Check ownership and service configuration.",
            404 => "The requested resource or category does not exist. Refresh the list.",
            409 => "Complete resource XML is unavailable. Choose another resource.",
            410 => "This resource has been removed. Refresh the list.",
            413 => "The submission exceeds service size limits.",
            415 => "The service rejected the submission format.",
            429 => "Too many requests. Wait before trying again.",
            _ => {
                "The BlueShare service could not complete this request. Refresh before retrying a write."
            }
        }
    };
    let outcome = if status >= 500 || status == 408 {
        ShareOutcome::Unknown
    } else {
        ShareOutcome::Rejected
    };
    ShareError {
        code,
        message: message.to_owned(),
        outcome: Some(outcome),
        status: Some(status),
        retry_after_seconds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_session_enforces_host_only_secure_prefixes_path_order_and_limits() {
        let mut session = CookieSession::default();
        session.update(
            "/api/blueshare/v1/session",
            false,
            &[
                "sid=abc; Path=/; HttpOnly".into(),
                "domain_cookie=bad; Domain=example.com; Path=/".into(),
                "sec_http=bad; Path=/; Secure".into(),
                "__Secure-tok=bad; Path=/".into(),
                "__Host-tok=bad; Path=/sub; Secure".into(),
                "deep=1; Path=/api/blueshare/v1".into(),
            ],
        );
        let hdr = session.header("/api/blueshare/v1/instrument/resources", false);
        assert_eq!(hdr, "deep=1; sid=abc");

        session.update(
            "/api/blueshare/v1/session",
            true,
            &[
                "__Host-tok=good; Path=/; Secure; HttpOnly".into(),
                "__Secure-tok=ok; Path=/; Secure".into(),
                "sid=; Path=/".into(),
            ],
        );
        let hdr_https = session.header("/api/blueshare/v1/instrument/resources", true);
        assert!(hdr_https.contains("deep=1"));
        assert!(hdr_https.contains("__Host-tok=good"));
        assert!(hdr_https.contains("__Secure-tok=ok"));
        assert!(!hdr_https.contains("sid="));
    }

    #[test]
    fn loopback_origin_validation_is_strict() {
        assert_eq!(
            validate_loopback_origin("http://127.0.0.1:8080").unwrap(),
            "http://127.0.0.1:8080"
        );
        for bad in [
            "https://127.0.0.1:8080",
            "http://localhost:8080",
            "http://127.0.0.1:8080/",
            "http://127.0.0.1:8080/path",
            "http://127.0.0.1:0",
            "http://127.0.0.1:99999",
            "http://example.com:80",
            "http://127.0.0.1",
        ] {
            assert!(validate_loopback_origin(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn http_date_parser_handles_imf_rfc850_and_asctime() {
        let imf = parse_http_date_tokens("Sun, 06 Nov 1994 08:49:37 GMT").unwrap();
        let rfc = parse_http_date_tokens("Sunday, 06-Nov-94 08:49:37 GMT").unwrap();
        let asc = parse_http_date_tokens("Sun Nov  6 08:49:37 1994").unwrap();
        assert_eq!(imf, 784_111_777_000);
        assert_eq!(imf, rfc);
        assert_eq!(imf, asc);
    }
}
