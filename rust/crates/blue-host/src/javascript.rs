//! Isolated synchronous QuickJS execution. The project compiler lazily starts
//! one runtime per compile and shares it only among that compile's phases.
mod console;

pub use console::JavaScriptConsole;

use crate::{MAX_TIME, Options};
use blue_data::project::{HostReply, HostRequest, ProjectDocument};
use rquickjs::{
    Coerced, Context, Ctx, Error, Exception, FromJs, Function, Runtime, String as JsString, Value,
    context::EvalOptions,
};
use std::{
    cell::Cell,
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

/// An indirect eval gives the code its own lexical scope, while its var and
/// function declarations and undeclared assignments stay global. The result is
/// read inside that scope, so `let score` works. Strict code keeps even var to
/// itself, as any strict eval does.
fn eval_local<'js>(
    ctx: &Ctx<'js>,
    code: &str,
    name: &str,
) -> rquickjs::Result<Option<Coerced<JsString<'js>>>> {
    // Parsed alone first, so the appended read cannot complete unfinished code.
    let function: Function = ctx.globals().get("Function")?;
    let _: Value = function.call((code,))?;
    let eval: Function = ctx.globals().get("eval")?;
    eval.call((format!(
        "{code}\n;typeof {name} === 'undefined' ? undefined : {name}"
    ),))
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
    /// Set when a run left state that would fail or distort later runs.
    broken: Cell<bool>,
}

impl Interpreter {
    fn new() -> Result<Self, String> {
        let runtime = Runtime::new().map_err(|error| error.to_string())?;
        runtime.set_memory_limit(MAX_HEAP);
        runtime.set_max_stack_size(MAX_STACK);
        // Standard language intrinsics only. In particular, do not register a
        // module loader or expose filesystem, process, network or timer APIs.
        let context = Context::full(&runtime).map_err(|error| error.to_string())?;
        Ok(Self {
            context,
            runtime,
            broken: Cell::new(false),
        })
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
            self.broken.set(true);
            return Err("JavaScript cancelled".into());
        }
        if Instant::now() >= deadline {
            self.broken.set(true);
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
        // Keep the code's let, const and class declarations to this run.
        local: bool,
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
                let value: Option<Coerced<JsString>> = if local {
                    eval_local(&ctx, code, name)?
                } else {
                    eval(&ctx, code)?;
                    ctx.globals().get(name)?
                };
                value.map_or_else(
                    || Ok(String::new()),
                    |value| bounded_string(&ctx, value.0, MAX_OUTPUT),
                )
            })();
            result.map_err(|error| diagnostic(&ctx, error))
        })?;
        // Pending jobs stay queued, and a heap that is still mostly full
        // after a failure stays full.
        if self.runtime.is_job_pending()
            || text.is_err() && self.runtime.memory_usage().malloc_size > (MAX_HEAP / 2) as i64
        {
            self.broken.set(true);
        }
        let text = text?;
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
    /// A session that serves several batches.
    lasting: bool,
}

impl Session {
    /// The output budget is per batch in a session that outlives one.
    pub(super) fn start_batch(&mut self) {
        self.output_bytes = 0;
        self.lasting = true;
    }

    /// The interpreter cannot be relied on for another batch.
    pub(super) fn broken(&self) -> bool {
        self.interpreter
            .as_ref()
            .is_some_and(|interpreter| interpreter.broken.get())
    }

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
        // On Load definitions stay visible to the cells.
        let local = self.lasting && phase == "score";
        let text = session.run(&phase, &code, duration, &Budget::new(options), local)?;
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
    Interpreter::new()?.run("instrument", &code, 0., &Budget::new(options), false)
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
