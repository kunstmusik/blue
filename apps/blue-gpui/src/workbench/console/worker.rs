use blue_host::{ConsoleBindings, ConsoleEvaluation, ConsoleLanguage, JavaConfig, JavaConsole};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
};

pub(super) type Evaluation = Result<ConsoleEvaluation, String>;
struct Request {
    code: String,
    bindings: ConsoleBindings,
    reply: SyncSender<Evaluation>,
}

/// One worker and helper per open, explicitly used console. Only this thread
/// can own the helper, including idle interpreter state and teardown.
pub(super) struct Worker {
    requests: SyncSender<Request>,
    pub(super) cancel: Arc<AtomicBool>,
}

impl Worker {
    pub(super) fn new(language: ConsoleLanguage, config: JavaConfig) -> Result<Self, String> {
        let (requests, queue) = mpsc::sync_channel::<Request>(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let ticket = cancel.clone();
        thread::Builder::new()
            .name("blue-console".into())
            .spawn(move || {
                let mut session = None;
                for Request {
                    code,
                    bindings,
                    reply,
                } in queue
                {
                    if ticket.load(Ordering::Acquire) {
                        break;
                    }
                    let result =
                        evaluate(&mut session, language, &config, &ticket, &code, &bindings);
                    let failed = result.is_err();
                    if failed {
                        // Reap a failed transport before reporting it and
                        // allowing the user to start a new interpreter.
                        drop(session.take());
                    }
                    if reply.send(result).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(|error| format!("Cannot start console worker: {error}"))?;
        Ok(Self { requests, cancel })
    }

    pub(super) fn submit(
        &self,
        code: String,
        bindings: ConsoleBindings,
    ) -> Result<Receiver<Evaluation>, String> {
        let (reply, response) = mpsc::sync_channel(1);
        self.requests
            .try_send(Request {
                code,
                bindings,
                reply,
            })
            .map_err(|_| "The console worker cannot accept a command".to_owned())?;
        Ok(response)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Closing the sender also wakes an idle worker.
        self.cancel.store(true, Ordering::Release);
    }
}

fn evaluate(
    session: &mut Option<JavaConsole>,
    language: ConsoleLanguage,
    config: &JavaConfig,
    ticket: &Arc<AtomicBool>,
    code: &str,
    bindings: &ConsoleBindings,
) -> Evaluation {
    let session = match session {
        Some(session) => session,
        None => session.insert(JavaConsole::start(language, config, ticket.clone())?),
    };
    session.evaluate(code, Some(bindings))
}
