//! Isolated synchronous QuickJS execution. The project compiler lazily starts
//! one runtime per compile and shares it only among that compile's phases.
mod console;

pub use console::JavaScriptConsole;

use crate::{MAX_TIME, Options};
use blue_data::project::{HostReply, HostRequest, ProjectDocument};
use rquickjs::{
    Coerced, Context, Ctx, Error, Exception, FromJs, Runtime, String as JsString, Value,
    context::EvalOptions,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const MAX_INPUT: usize = 1024 * 1024;
const MAX_OUTPUT: usize = 1024 * 1024;
// The compiler may retain many individual instrument bodies simultaneously.
const MAX_COMPILE_OUTPUT: usize = 16 * MAX_OUTPUT;
const MAX_DIAGNOSTIC: usize = 4096;
const MAX_HEAP: usize = 64 * 1024 * 1024;
const MAX_STACK: usize = 256 * 1024;
const OUTPUT_LIMIT: &str = "JavaScript output exceeds the 1 MiB limit";

fn check_grant(options: &Options) -> Result<(), String> {
    if !options.javascript {
        return Err("JavaScript disabled".into());
    }
    options.check()
}

fn check_source(code: &str) -> Result<(), String> {
    if code.len() > MAX_INPUT {
        return Err("JavaScript source exceeds the 1 MiB limit".into());
    }
    Ok(())
}

fn eval<'js>(ctx: &Ctx<'js>, source: &str) -> rquickjs::Result<Value<'js>> {
    let mut options = EvalOptions::default();
    options.strict = false;
    ctx.eval_with_options(source.as_bytes(), options)
}

fn bounded_string<'js>(
    ctx: &Ctx<'js>,
    value: JsString<'js>,
    limit: usize,
) -> rquickjs::Result<String> {
    let bytes = value.to_cstring()?;
    if bytes.len() > limit {
        return Err(Exception::throw_range(ctx, OUTPUT_LIMIT));
    }
    Ok(bytes.validate()?.as_str().to_owned())
}

fn coerce_text<'js>(ctx: &Ctx<'js>, value: Value<'js>, limit: usize) -> rquickjs::Result<String> {
    bounded_string(ctx, Coerced::<JsString>::from_js(ctx, value)?.0, limit)
}

fn diagnostic(ctx: &Ctx<'_>, error: Error) -> String {
    if !matches!(error, Error::Exception) {
        return error.to_string();
    }
    let thrown = ctx.catch();
    let message = if thrown.as_object().is_some_and(|object| object.is_error()) {
        thrown
            .as_object()
            .and_then(|object| object.get::<_, JsString>("message").ok())
            .map(|message| bounded_string(ctx, message, MAX_DIAGNOSTIC))
    } else {
        Some(coerce_text(ctx, thrown, MAX_DIAGNOSTIC))
    };
    match message {
        Some(Ok(message)) if !message.is_empty() => message,
        _ => {
            // Error message conversion can itself throw. Discard that value
            // rather than recursively coercing an exception supplied by guest code.
            let _ = ctx.catch();
            "JavaScript execution failed".into()
        }
    }
}

#[derive(Clone)]
struct Budget {
    timeout: Duration,
    cancelled: Arc<AtomicBool>,
    retired: Option<Arc<AtomicBool>>,
}

impl Budget {
    fn new(options: &Options) -> Self {
        Self {
            timeout: options.timeout.min(MAX_TIME),
            cancelled: options.cancelled.clone(),
            retired: None,
        }
    }

    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
            || self
                .retired
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Acquire))
    }
}

struct Interpreter {
    context: Context,
    runtime: Runtime,
}

impl Interpreter {
    fn new() -> Result<Self, String> {
        let runtime = Runtime::new().map_err(|error| error.to_string())?;
        runtime.set_memory_limit(MAX_HEAP);
        runtime.set_max_stack_size(MAX_STACK);
        // Standard language intrinsics only. In particular, do not register a
        // module loader or expose filesystem, process, network or timer APIs.
        let context = Context::full(&runtime).map_err(|error| error.to_string())?;
        Ok(Self { context, runtime })
    }

    fn with_budget<T>(&self, budget: &Budget, run: impl FnOnce(Ctx<'_>) -> T) -> Result<T, String> {
        if budget.cancelled() {
            return Err("JavaScript cancelled".into());
        }
        let deadline = Instant::now() + budget.timeout;
        let ticket = budget.clone();
        self.runtime.set_interrupt_handler(Some(Box::new(move || {
            ticket.cancelled() || Instant::now() >= deadline
        })));
        // Include setup, result conversion and exception messages. Each can
        // execute a getter or other function supplied by guest code.
        let result = self.context.with(run);
        self.runtime.set_interrupt_handler(None);
        if budget.cancelled() {
            return Err("JavaScript cancelled".into());
        }
        if Instant::now() >= deadline {
            return Err("JavaScript timed out".into());
        }
        Ok(result)
    }

    fn run(
        &self,
        phase: &str,
        code: &str,
        duration: f64,
        budget: &Budget,
    ) -> Result<String, String> {
        check_source(code)?;
        let text = self.with_budget(budget, |ctx| {
            let (name, setup) = if phase == "instrument" {
                ("instrument", "var instrument = '';".to_owned())
            } else {
                (
                    "score",
                    format!("var blueDuration = {duration}; var score = '';"),
                )
            };
            let result = (|| {
                eval(&ctx, &setup)?;
                eval(&ctx, code)?;
                let value: Option<Coerced<JsString>> = ctx.globals().get(name)?;
                value.map_or_else(
                    || Ok(String::new()),
                    |value| bounded_string(&ctx, value.0, MAX_OUTPUT),
                )
            })();
            result.map_err(|error| diagnostic(&ctx, error))
        })??;
        if self.runtime.is_job_pending() {
            return Err("Asynchronous JavaScript jobs are unsupported during generation".into());
        }
        Ok(text)
    }
}

#[derive(Default)]
pub(super) struct Session {
    interpreter: Option<Interpreter>,
    output_bytes: usize,
}

impl Session {
    pub(super) fn resolve(
        &mut self,
        request: HostRequest,
        options: &Options,
    ) -> Result<HostReply, String> {
        check_grant(options)?;
        let HostRequest::Script {
            language,
            phase,
            code,
            duration,
            ..
        } = request
        else {
            return Err("JavaScript Test supports only JavaScript script requests".into());
        };
        if language != "javascript" {
            return Err(format!("JavaScript Test cannot execute {language}"));
        }
        check_source(&code)?;
        let session = match &mut self.interpreter {
            Some(session) => session,
            slot @ None => slot.insert(Interpreter::new()?),
        };
        let text = session.run(&phase, &code, duration, &Budget::new(options))?;
        if text.len() > MAX_COMPILE_OUTPUT - self.output_bytes {
            return Err("Combined JavaScript output exceeds 16 MiB for this compilation".into());
        }
        self.output_bytes += text.len();
        Ok(HostReply::Text { text })
    }
}

/// Generate one instrument body in a fresh runtime without evaluating project
/// initializers or running Csound. The caller owns the permission and cancellation.
pub fn test_javascript_instrument(code: String, options: &Options) -> Result<String, String> {
    check_grant(options)?;
    check_source(&code)?;
    Interpreter::new()?.run("instrument", &code, 0., &Budget::new(options))
}

/// Generate note text for one selected JavaScript sound object. The test may
/// run that object's marked On Load code and shares no compile or console state.
pub fn test_javascript_score_object(
    doc: &ProjectDocument,
    target: &str,
    options: &Options,
) -> Result<String, String> {
    check_grant(options)?;
    let mut session = Session::default();
    let result = doc.test_javascript_score_object_with_host(target, &mut |request| {
        session.resolve(request, options)
    });
    options.check()?;
    result.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests;
