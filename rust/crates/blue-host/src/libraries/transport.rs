use super::{Error, wire::MAX_FRAME};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(20);

#[derive(Clone)]
pub(super) struct Budget {
    deadline: Instant,
    cancelled: Arc<AtomicBool>,
}

impl Budget {
    pub(super) fn new(timeout: Duration, cancelled: &Arc<AtomicBool>) -> Result<Self, Error> {
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or_else(|| Error::Configuration("Library helper timeout is out of range".into()))?;
        Ok(Self {
            deadline,
            cancelled: cancelled.clone(),
        })
    }

    pub(super) fn check(&self) -> Result<(), Error> {
        self.remaining().map(|_| ())
    }

    fn remaining(&self) -> Result<Duration, Error> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        self.deadline
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())
            .ok_or(Error::Timeout)
    }
}

pub(super) struct Transport {
    child: Child,
    requests: Option<Sender<(Vec<u8>, Budget)>>,
    replies: Receiver<Result<Vec<u8>, Error>>,
}

impl Transport {
    pub(super) fn spawn(mut command: Command) -> Result<Self, Error> {
        let child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(Error::Launch)?;
        let (requests, batch) = mpsc::channel::<(Vec<u8>, Budget)>();
        let (replies, responses) = mpsc::channel();
        // Own the child before any fallible setup so failed startup also reaps it.
        let mut transport = Self {
            child,
            requests: Some(requests),
            replies: responses,
        };
        let mut writer = transport.child.stdin.take().ok_or(Error::Closed)?;
        let mut reader = BufReader::new(transport.child.stdout.take().ok_or(Error::Closed)?);
        thread::Builder::new()
            .name("blue-library-pipe".into())
            .spawn(move || {
                for (frame, budget) in batch {
                    let reply = budget.check().and_then(|()| {
                        writer.write_all(&frame).map_err(Error::Io)?;
                        read_frame(&mut reader)
                    });
                    let failed = reply.is_err();
                    if replies.send(reply).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(Error::Io)?;
        Ok(transport)
    }

    pub(super) fn send(&self, frame: Vec<u8>, budget: Budget) -> Result<(), Error> {
        self.requests
            .as_ref()
            .ok_or(Error::Closed)?
            .send((frame, budget))
            .map_err(|_| Error::Closed)
    }

    pub(super) fn receive(&self, budget: &Budget) -> Result<Vec<u8>, Error> {
        loop {
            let received = self.replies.recv_timeout(POLL.min(budget.remaining()?));
            budget.check()?;
            match received {
                Ok(reply) => return reply,
                Err(RecvTimeoutError::Disconnected) => return Err(Error::Closed),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    pub(super) fn wait(&mut self, budget: &Budget) -> Result<(), Error> {
        self.requests.take();
        loop {
            let remaining = budget.remaining()?;
            if let Some(status) = self.child.try_wait().map_err(Error::Io)? {
                if status.success() {
                    return Ok(());
                }
                return Err(Error::Protocol(format!("helper exited with {status}")));
            }
            thread::sleep(POLL.min(remaining));
        }
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        // Retire the request queue, kill the child to unblock I/O, and reap it.
        // The pipe worker owns only this child's handles. Do not join it if
        // another process inherited one of those handles.
        self.requests.take();
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn read_frame(reader: &mut impl BufRead) -> Result<Vec<u8>, Error> {
    let mut frame = Vec::new();
    reader
        .take((MAX_FRAME + 1) as u64)
        .read_until(b'\n', &mut frame)
        .map_err(Error::Io)?;
    if frame.len() == MAX_FRAME + 1 && frame.last() != Some(&b'\n') {
        return Err(Error::Protocol("reply exceeds 16 MiB".into()));
    }
    if frame.pop() != Some(b'\n') {
        return Err(Error::Protocol("missing or truncated reply".into()));
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_bounds_frames_and_keeps_following_replies() {
        let mut stream = &b"{}\n[]\n"[..];
        assert_eq!(read_frame(&mut stream).unwrap(), b"{}");
        assert_eq!(read_frame(&mut stream).unwrap(), b"[]");
        assert!(matches!(read_frame(&mut stream), Err(Error::Protocol(_))));

        let mut frame = vec![b'x'; MAX_FRAME];
        frame.push(b'\n');
        assert_eq!(read_frame(&mut frame.as_slice()).unwrap().len(), MAX_FRAME);
        frame.insert(MAX_FRAME, b'x');
        assert!(matches!(
            read_frame(&mut frame.as_slice()),
            Err(Error::Protocol(_))
        ));
    }
}
