//! Dedicated, bounded command channel for one explicitly granted JS console.
use super::{
    Budget, Interpreter, MAX_OUTPUT, OUTPUT_LIMIT, bounded_string, check_grant, check_source,
    coerce_text, diagnostic, eval,
};
use crate::{ConsoleBindings, ConsoleEvaluation, Options};
use rquickjs::{Ctx, Exception, Function, Object, Value, function::Rest};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
};

type Evaluation = Result<ConsoleEvaluation, String>;

enum Command {
    Evaluate(String, Option<ConsoleBindings>, SyncSender<Evaluation>),
    Reset(SyncSender<Result<(), String>>),
}

/// A persistent interpreter owned by a dedicated thread. The host must grant
/// JavaScript for the current trusted project before starting this console.
pub struct JavaScriptConsole {
    commands: SyncSender<Command>,
    budget: Budget,
}

impl JavaScriptConsole {
    pub fn start(options: &Options) -> Result<Self, String> {
        check_grant(options)?;
        let mut budget = Budget::new(options);
        budget.retired = Some(Arc::default());
        let ticket = budget.clone();
        let (commands, queue) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("blue-javascript-console".into())
            .spawn(move || {
                let mut session = None;
                for command in queue {
                    match command {
                        Command::Evaluate(code, bindings, reply) => {
                            let result = evaluate(&mut session, &code, bindings.as_ref(), &ticket);
                            if result.is_err() {
                                session = None;
                            }
                            let _ = reply.send(result);
                        }
                        Command::Reset(reply) => {
                            session = None;
                            let _ = reply.send(if ticket.cancelled() {
                                Err("JavaScript cancelled".into())
                            } else {
                                Ok(())
                            });
                        }
                    }
                }
            })
            .map_err(|error| format!("Cannot start JavaScript console worker: {error}"))?;
        Ok(Self { commands, budget })
    }

    /// Queue one evaluation without blocking the caller. An interpreter error
    /// can include captured output and leaves definitions available.
    pub fn submit(
        &self,
        code: String,
        bindings: Option<ConsoleBindings>,
    ) -> Result<Receiver<Evaluation>, String> {
        check_source(&code)?;
        self.send(|reply| Command::Evaluate(code, bindings, reply))
    }

    /// Queue a reset after earlier commands. Drop the console to cancel the
    /// current command and retire the worker instead of waiting for a reset.
    pub fn reset(&self) -> Result<Receiver<Result<(), String>>, String> {
        self.send(Command::Reset)
    }

    fn send<T>(
        &self,
        command: impl FnOnce(SyncSender<T>) -> Command,
    ) -> Result<Receiver<T>, String> {
        if self.budget.cancelled() {
            return Err("JavaScript cancelled".into());
        }
        let (reply, response) = mpsc::sync_channel(1);
        self.commands
            .try_send(command(reply))
            .map_err(|_| "The JavaScript console worker cannot accept a command".to_string())?;
        Ok(response)
    }
}

impl Drop for JavaScriptConsole {
    fn drop(&mut self) {
        if let Some(retired) = &self.budget.retired {
            retired.store(true, Ordering::Release);
        }
        // Closing the bounded sender wakes an idle worker. Its QuickJS
        // resources are destroyed only by that worker.
    }
}

fn evaluate(
    session: &mut Option<Interpreter>,
    code: &str,
    bindings: Option<&ConsoleBindings>,
    budget: &Budget,
) -> Evaluation {
    if budget.cancelled() {
        return Err("JavaScript cancelled".into());
    }
    let interpreter = match session {
        Some(interpreter) => interpreter,
        slot @ None => slot.insert(Interpreter::new()?),
    };
    let capture = Rc::new(RefCell::new(Some(Output::default())));
    let result = interpreter.with_budget(budget, |ctx| {
        let result = (|| {
            install_console(&ctx, &capture)?;
            if let Some(bindings) = bindings {
                install_bindings(&ctx, bindings)?;
            }
            let value = eval(&ctx, code)?;
            let remaining = capture.borrow().as_ref().map_or(0, Output::remaining);
            let rendered = format_value(&ctx, value, remaining)?;
            // A conversion may run a getter that logs while producing its result.
            let remaining = capture.borrow().as_ref().map_or(0, Output::remaining);
            if rendered.len() > remaining {
                return Err(Exception::throw_range(&ctx, OUTPUT_LIMIT));
            }
            Ok(rendered)
        })();
        result.map_err(|error| diagnostic(&ctx, error))
    });
    // Guest code can retain an old logging function. Release its captured
    // buffers and deactivate that writer after each response.
    let output = capture.borrow_mut().take().unwrap_or_default();
    let result = result?;
    if interpreter.runtime.is_job_pending() {
        return Err(
            "Asynchronous JavaScript console jobs are unavailable; the interpreter was reset"
                .into(),
        );
    }
    Ok(ConsoleEvaluation {
        result,
        stdout: output.stdout.text,
        stderr: output.stderr.text,
    })
}

/// Parsed as JSON, so project text stays data. Each evaluation gets a new copy.
fn install_bindings<'js>(ctx: &Ctx<'js>, bindings: &ConsoleBindings) -> rquickjs::Result<()> {
    let globals = ctx.globals();
    globals.set("blueProjectDir", bindings.directory.as_str())?;
    globals.set("blueData", ctx.json_parse(bindings.data.get())?)?;
    globals.set("blueProject", ctx.json_parse(bindings.project.get())?)
}

#[derive(Default)]
struct Output {
    stdout: Stream,
    stderr: Stream,
}

#[derive(Default)]
struct Stream {
    text: String,
    has_line: bool,
}

impl Output {
    fn remaining(&self) -> usize {
        MAX_OUTPUT - self.stdout.text.len() - self.stderr.text.len()
    }
}

fn format_value<'js>(ctx: &Ctx<'js>, value: Value<'js>, limit: usize) -> rquickjs::Result<String> {
    if value.is_object() && !value.is_function() {
        match ctx.json_stringify_replacer_space(value.clone(), (), 2) {
            Ok(Some(text)) => return bounded_string(ctx, text, limit),
            Ok(None) => {}
            Err(rquickjs::Error::Exception) => {
                // Cyclic objects use the same string-coercion fallback as the reference console.
                let _ = ctx.catch();
            }
            Err(error) => return Err(error),
        }
    }
    coerce_text(ctx, value, limit)
}

fn write<'js>(
    ctx: &Ctx<'js>,
    values: Vec<Value<'js>>,
    capture: &RefCell<Option<Output>>,
    stderr: bool,
) -> rquickjs::Result<()> {
    let Some(remaining) = capture.borrow().as_ref().map(Output::remaining) else {
        return Ok(());
    };
    // Reserve one byte for a possible newline. There is no active Rust
    // borrow of the capture while guest coercion runs or recursively logs.
    let limit = remaining.saturating_sub(1);
    let mut line = String::new();
    for (i, value) in values.into_iter().enumerate() {
        if i != 0 {
            if line.len() >= limit {
                return Err(Exception::throw_range(ctx, OUTPUT_LIMIT));
            }
            line.push(' ');
        }
        line.push_str(&format_value(ctx, value, limit - line.len())?);
    }
    let mut state = capture.borrow_mut();
    if let Some(output) = state.as_mut() {
        if line.len() >= output.remaining() {
            return Err(Exception::throw_range(ctx, OUTPUT_LIMIT));
        }
        let target = if stderr {
            &mut output.stderr
        } else {
            &mut output.stdout
        };
        if target.has_line {
            target.text.push('\n');
        }
        target.text.push_str(&line);
        target.has_line = true;
    }
    Ok(())
}

fn install_console<'js>(
    ctx: &Ctx<'js>,
    capture: &Rc<RefCell<Option<Output>>>,
) -> rquickjs::Result<()> {
    let logger = |stderr| {
        let capture = capture.clone();
        Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>, Rest(values): Rest<Value<'js>>| {
                write(&ctx, values, &capture, stderr)
            },
        )
    };
    let console = Object::new(ctx.clone())?;
    for (name, stderr) in [
        ("log", false),
        ("info", false),
        ("warn", true),
        ("error", true),
    ] {
        console.set(name, logger(stderr)?)?;
    }
    let globals = ctx.globals();
    globals.set("console", console)?;
    globals.set("print", logger(false)?)
}
