use std::{
    io::{self, Read},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};

const PROFILE_PATHS: u8 = 1;
const MISSING_SQLITE: u8 = 2;
const OVERSIZED_RECEIPT: u8 = 4;
const OTHER: u8 = 8;

pub(super) struct Diagnostics {
    flags: Arc<AtomicU8>,
    finished: Receiver<()>,
}

impl Diagnostics {
    pub(super) fn spawn(reader: impl Read + Send + 'static) -> io::Result<Self> {
        let (done, finished) = mpsc::channel();
        let flags = Arc::new(AtomicU8::new(0));
        let published = flags.clone();
        thread::Builder::new()
            .name("blue-library-stderr".into())
            .spawn(move || {
                drain(reader, &published);
                let _ = done.send(());
            })?;
        Ok(Self { flags, finished })
    }

    pub(super) fn append_summary(&self, message: &mut String, wait: Duration) {
        // Drain the final bytes after process exit, without relying on EOF
        // if a descendant inherited stderr.
        let _ = self.finished.recv_timeout(wait);
        let flags = self.flags.load(Ordering::Acquire);
        for (flag, detail) in [
            (PROFILE_PATHS, "Library profile paths overlap"),
            (MISSING_SQLITE, "Node's SQLite module is unavailable"),
            (
                OVERSIZED_RECEIPT,
                "A completed library write had an oversized reply",
            ),
            (OTHER, "Other stderr output withheld"),
        ] {
            if flags & flag != 0 {
                message.push_str(". ");
                message.push_str(detail);
            }
        }
    }
}

fn drain(mut reader: impl Read, published: &AtomicU8) {
    // The helper can emit credentials, user XML, stack traces or arbitrary
    // input on stderr. Read continuously with fixed storage and retain only
    // classifications of exact known messages. Never return the logged bytes.
    let mut block = [0; 4096];
    let mut line = [0; 256];
    let mut length = 0;
    let mut overflow = false;
    loop {
        let n = match reader.read(&mut block) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let mut flags = 0;
        for part in block[..n].split_inclusive(|byte| *byte == b'\n') {
            let finished = part.ends_with(b"\n");
            let contents = part.strip_suffix(b"\n").unwrap_or(part);
            if length + contents.len() <= line.len() && !overflow {
                line[length..length + contents.len()].copy_from_slice(contents);
                length += contents.len();
            } else {
                overflow = true;
                flags |= OTHER;
            }
            if finished {
                if !overflow {
                    flags |= classify(&line[..length]);
                }
                length = 0;
                overflow = false;
            }
        }
        published.fetch_or(flags, Ordering::Release);
    }
    if !overflow {
        published.fetch_or(classify(&line[..length]), Ordering::Release);
    }
}

fn classify(raw: &[u8]) -> u8 {
    match raw.strip_suffix(b"\r").unwrap_or(raw) {
        b"" => 0,
        b"Library profile paths must not overlap their companion files." => PROFILE_PATHS,
        b"Error [ERR_UNKNOWN_BUILTIN_MODULE]: No such built-in module: node:sqlite" => {
            MISSING_SQLITE
        }
        b"A library write completed but its reply exceeds the 16 MiB limit." => OVERSIZED_RECEIPT,
        _ => OTHER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_keep_only_fixed_categories_across_chunks() {
        let flags = AtomicU8::new(0);
        let input = [
            vec![b'x'; 4093],
            b"\nLibrary profile paths must not overlap their companion files.\r\n".to_vec(),
            b"prefix A library write completed but its reply exceeds the 16 MiB limit.\n".to_vec(),
            b"Error [ERR_UNKNOWN_BUILTIN_MODULE]: No such built-in module: node:sqlite".to_vec(),
        ]
        .concat();
        drain(input.as_slice(), &flags);
        assert_eq!(
            flags.load(Ordering::Relaxed),
            OTHER | PROFILE_PATHS | MISSING_SQLITE
        );
    }
}
