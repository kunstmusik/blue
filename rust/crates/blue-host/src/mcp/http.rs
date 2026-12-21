use super::{POLL_INTERVAL, rpc};
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;
use subtle::ConstantTimeEq;

const HEADER_LIMIT: usize = 8 * 1024;
const BODY_LIMIT: usize = 32 * 1024;

pub(super) struct Response {
    status: &'static str,
    extra_header: &'static str,
    body: Vec<u8>,
}

impl Response {
    pub(super) const fn empty(status: &'static str) -> Self {
        Self {
            status,
            extra_header: "",
            body: Vec::new(),
        }
    }

    pub(super) fn json(status: &'static str, body: Vec<u8>) -> Self {
        Self {
            status,
            extra_header: "Content-Type: application/json\r\n",
            body,
        }
    }

    const fn with_header(mut self, header: &'static str) -> Self {
        self.extra_header = header;
        self
    }
}

const BAD_REQUEST: Response = Response::empty("400 Bad Request");
const FORBIDDEN: Response = Response::empty("403 Forbidden");
const UNAUTHORIZED: Response =
    Response::empty("401 Unauthorized").with_header("WWW-Authenticate: Bearer\r\n");
const TOO_LARGE: Response = Response::empty("413 Content Too Large");

pub(super) struct Connection<'a> {
    pub(super) socket: &'a mut TcpStream,
    pub(super) deadline: Instant,
    pub(super) stop: &'a AtomicBool,
}

impl Connection<'_> {
    pub(super) fn read_request(
        &mut self,
        port: u16,
        credential: &str,
    ) -> Result<Vec<u8>, Response> {
        let mut headers = [0; HEADER_LIMIT];
        let mut filled: usize = 0;
        let head = loop {
            let start = filled.saturating_sub(3);
            filled += self.read(&mut headers[filled..])?;
            if headers[start..filled]
                .windows(4)
                .any(|bytes| bytes == b"\r\n\r\n")
            {
                break parse_head(&headers[..filled], port, credential)?;
            }
            if filled == headers.len() {
                return Err(Response::empty("431 Request Header Fields Too Large"));
            }
        };
        let prefix = &headers[head.end..filled];
        let mut body = vec![0; head.length];
        let buffered = prefix.len().min(body.len());
        body[..buffered].copy_from_slice(&prefix[..buffered]);
        let mut filled = buffered;
        while filled < body.len() {
            filled += self.read(&mut body[filled..])?;
        }
        Ok(body)
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Response> {
        match self.transfer(|socket| socket.read(buffer)) {
            Ok(0) => Err(BAD_REQUEST),
            Ok(length) => Ok(length),
            Err(_) => Err(BAD_REQUEST),
        }
    }

    pub(super) fn write_response(&mut self, response: Response) {
        let header = format!(
            "HTTP/1.1 {}\r\n{}Content-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
            response.status,
            response.extra_header,
            response.body.len(),
        );
        for mut bytes in [header.as_bytes(), response.body.as_slice()] {
            while !bytes.is_empty() {
                match self.transfer(|socket| socket.write(bytes)) {
                    Ok(0) | Err(_) => return,
                    Ok(written) => bytes = &bytes[written..],
                }
            }
        }
    }

    fn transfer(
        &mut self,
        mut operation: impl FnMut(&mut TcpStream) -> io::Result<usize>,
    ) -> io::Result<usize> {
        while !self.stop.load(Ordering::Acquire) && Instant::now() < self.deadline {
            match operation(self.socket) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    thread::park_timeout(POLL_INTERVAL);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                result => return result,
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }
}

struct Head {
    end: usize,
    length: usize,
}

fn parse_head(bytes: &[u8], port: u16, credential: &str) -> Result<Head, Response> {
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut request = httparse::Request::new(&mut headers);
    let end = match request.parse(bytes) {
        Ok(httparse::Status::Complete(end)) if request.version == Some(1) => end,
        Err(httparse::Error::TooManyHeaders) => {
            return Err(Response::empty("431 Request Header Fields Too Large"));
        }
        _ => return Err(BAD_REQUEST),
    };
    let header = |name: &str| unique_header(request.headers, name);

    let ip_host = format!("127.0.0.1:{port}");
    let local_host = format!("localhost:{port}");
    let Some(host) = header("host")? else {
        return Err(FORBIDDEN);
    };
    if ![ip_host.as_bytes(), local_host.as_bytes()]
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        return Err(FORBIDDEN);
    }
    if let Some(origin) = header("origin")? {
        let expected = [b"http://", host].concat();
        if !origin.eq_ignore_ascii_case(&expected) {
            return Err(FORBIDDEN);
        }
    }
    let token = header("authorization")?
        .and_then(|authorization| authorization.split_at_checked(7))
        .filter(|(prefix, _)| prefix.eq_ignore_ascii_case(b"bearer "))
        .map(|(_, token)| token.trim_ascii_start());
    if !token.is_some_and(|token| bool::from(token.ct_eq(credential.as_bytes()))) {
        return Err(UNAUTHORIZED);
    }
    if request.path != Some("/mcp") {
        return Err(Response::empty("404 Not Found"));
    }
    if request.method != Some("POST") {
        return Err(Response::empty("405 Method Not Allowed").with_header("Allow: POST\r\n"));
    }
    if let Some(version) = header("mcp-protocol-version")?
        && !rpc::supports_version(version)
    {
        return Err(BAD_REQUEST);
    }

    // Use one bounded Content-Length frame per connection. Chunked, compressed,
    // ambiguous and expectation-based framing are outside this endpoint.
    if ["transfer-encoding", "content-encoding", "expect"]
        .iter()
        .any(|name| {
            request
                .headers
                .iter()
                .any(|item| item.name.eq_ignore_ascii_case(name))
        })
    {
        return Err(BAD_REQUEST);
    }
    let content_type =
        header("content-type")?.and_then(|bytes| bytes.split(|byte| *byte == b';').next());
    if !content_type
        .is_some_and(|value| value.trim_ascii().eq_ignore_ascii_case(b"application/json"))
    {
        return Err(Response::empty("415 Unsupported Media Type"));
    }
    let declared = header("content-length")?.ok_or(Response::empty("411 Length Required"))?;
    if declared.is_empty() || !declared.iter().all(u8::is_ascii_digit) {
        return Err(BAD_REQUEST);
    }
    let length = std::str::from_utf8(declared)
        .ok()
        .and_then(|digits| digits.parse::<usize>().ok())
        .filter(|length| *length <= BODY_LIMIT)
        .ok_or(TOO_LARGE)?;
    Ok(Head { end, length })
}

fn unique_header<'a>(
    headers: &[httparse::Header<'a>],
    name: &str,
) -> Result<Option<&'a [u8]>, Response> {
    let mut matching = headers
        .iter()
        .filter(|header| header.name.eq_ignore_ascii_case(name));
    let value = matching.next().map(|header| header.value);
    if matching.next().is_some() {
        return Err(BAD_REQUEST);
    }
    Ok(value)
}
