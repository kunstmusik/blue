//! Terminal arguments are resolved before GPUI starts. A batch has no grants.
//! Compilation is a separate one-shot command and never starts the workbench.
use crate::{Input, atomic_file, open_input, project::ProjectEditor, recovery};
use blue_data::project::RenderRange;
use gpui_kit::http_client::Url;
use std::{
    ffi::{OsStr, OsString},
    io::{self, Write},
    path::{Path, PathBuf},
};

#[cfg(test)]
mod tests;

pub(super) enum WindowInput {
    Document(Input),
    Backup(PathBuf),
}

#[derive(Default)]
struct Options {
    edit: bool,
    java: Option<PathBuf>,
    javascript: bool,
    audio: Option<PathBuf>,
}

fn invalid(reason: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason.into())
}

fn usage() -> io::Error {
    invalid(
        "Usage: Blue [FILE.blue | FILE.blue~ | FILE.csd] ...\n       Blue [--edit-project] [GRANTS] FILE.blue\n       Blue [GRANTS] --compile|-c FILE.blue [--output|-o NEW.csd]\nGRANTS: [--java-jar PATH] [--javascript] [--audio-root PATH] for one trusted project only.",
    )
}

fn at(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

fn local_path(value: &OsStr) -> io::Result<PathBuf> {
    if value.is_empty() {
        return Err(usage());
    }
    let path = Path::new(value);
    let Some(text) = value.to_str() else {
        return std::path::absolute(path);
    };
    let bad = || invalid(format!("Expected a local file URI: {text}"));
    if !text
        .get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("file:"))
    {
        if !path.is_absolute() && text.contains("://") {
            return Err(bad());
        }
        return std::path::absolute(path);
    }

    // URL parsing alone tolerates invalid escapes and normalizes backslashes.
    // Reject them before converting to a native path, especially Windows UNC.
    let rest = &text[5..];
    if !rest.starts_with('/')
        || text.contains('\\')
        || text.chars().any(char::is_control)
        || text.ends_with(' ')
        || rest.starts_with("////")
    {
        return Err(bad());
    }
    for part in rest.split('%').skip(1) {
        let byte = part
            .get(..2)
            .filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            .ok_or_else(bad)?;
        if matches!(byte, 0 | b'/' | b'\\') {
            return Err(bad());
        }
    }
    let url = Url::parse(text).map_err(|_| bad())?;
    if url.host().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path().starts_with("//")
    {
        return Err(bad());
    }
    // A bare drive (including C%3A) would become a drive-relative path
    // and can trip url's absolute-path assertion before we see the result.
    if cfg!(windows) && !url.path()[1..].contains('/') {
        return Err(bad());
    }
    let native = url.to_file_path().map_err(|_| bad())?;
    if !native.is_absolute() {
        return Err(bad());
    }
    Ok(native)
}

fn has_extension(path: &Path, expected: &str) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}

impl Options {
    fn scoped(&self) -> bool {
        self.edit || self.javascript || self.java.is_some() || self.audio.is_some()
    }

    fn project(&self, path: PathBuf) -> io::Result<ProjectEditor> {
        if !has_extension(&path, "blue") {
            return Err(at(&path, usage()));
        }
        let path = crate::workbench::files::project_target(path).map_err(invalid)?;
        let editor =
            ProjectEditor::with_runtime(path, self.edit, self.java.clone(), self.audio.clone());
        Ok(if self.javascript {
            editor.with_javascript()
        } else {
            editor
        })
    }

    fn open(&self, value: &OsStr) -> io::Result<WindowInput> {
        let path = local_path(value)?;
        if self.scoped() || has_extension(&path, "blue") {
            return self
                .project(path)
                .map(|editor| WindowInput::Document(editor.into()));
        }
        if recovery::is_backup(&path) {
            return Ok(WindowInput::Backup(path));
        }
        if !has_extension(&path, "csd") {
            return Err(at(&path, invalid("Expected .blue, .blue~ or .csd")));
        }
        open_input(Some(path.clone()))
            .map(WindowInput::Document)
            .map_err(|e| at(&path, e))
    }
}

enum Request {
    Open(Vec<OsString>),
    Compile(PathBuf, PathBuf),
}

fn parse(mut args: impl Iterator<Item = OsString>) -> io::Result<(Options, Request)> {
    let mut options = Options::default();
    let mut inputs = vec![];
    let mut compile = None;
    let mut output = None;
    while let Some(arg) = args.next() {
        let mut operand = || {
            let value = args
                .next()
                .filter(|v| !v.to_string_lossy().starts_with('-'))
                .ok_or_else(usage)?;
            local_path(&value)
        };
        match arg.to_str() {
            Some("--edit-project") if !options.edit => options.edit = true,
            Some("--javascript") if !options.javascript => options.javascript = true,
            Some("--java-jar") if options.java.is_none() => options.java = Some(operand()?),
            Some("--audio-root") if options.audio.is_none() => {
                let path = operand()?;
                let root = path.canonicalize().map_err(|e| at(&path, e))?;
                if !root.is_dir() {
                    return Err(at(&path, invalid("Expected an audio directory")));
                }
                options.audio = Some(root);
            }
            Some("--compile" | "-c") if compile.is_none() => compile = Some(operand()?),
            Some("--output" | "-o") if output.is_none() => output = Some(operand()?),
            Some("--") => {
                inputs.extend(args);
                break;
            }
            Some(flag) if flag.starts_with('-') => return Err(usage()),
            _ => inputs.push(arg),
        }
    }
    if let Some(input) = compile {
        if options.edit || !inputs.is_empty() || !has_extension(&input, "blue") {
            return Err(usage());
        }
        let output = output.unwrap_or_else(|| input.with_extension("csd"));
        if !has_extension(&output, "csd") {
            return Err(at(&output, invalid("Expected a new .csd output file")));
        }
        return Ok((options, Request::Compile(input, output)));
    }
    if output.is_some() || (options.scoped() && inputs.len() != 1) {
        return Err(usage());
    }
    Ok((options, Request::Open(inputs)))
}

fn publish(output: &Path, csd: &str) -> io::Result<()> {
    let staged = atomic_file::stage(output, |file| file.write_all(csd.as_bytes()))?;
    staged.persist_noclobber(output).map_err(|e| e.error)?;
    Ok(())
}

fn compile(options: Options, input: PathBuf, output: &Path) -> io::Result<()> {
    let parent = output.parent().ok_or_else(usage)?;
    if !parent.metadata().map_err(|e| at(parent, e))?.is_dir() {
        return Err(at(parent, invalid("Expected an existing output directory")));
    }
    match output.symlink_metadata() {
        Ok(_) => {
            return Err(at(
                output,
                io::Error::new(io::ErrorKind::AlreadyExists, "Output already exists"),
            ));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(at(output, e)),
    }
    let editor = options.project(input.clone())?;
    let (host, mut document) = editor
        .disk_snapshot()
        .ok_or_else(|| at(&input, invalid(editor.diagnostics().join("\n"))))?;
    // Java CompileProcessor always requests the whole score. Override only
    // this detached snapshot, never the saved render selection.
    let mut patch = document
        .transport()
        .ok_or_else(|| at(&input, invalid("No score transport")))?
        .patch;
    patch.range = RenderRange {
        start: 0.,
        end: -1.,
        looping: false,
    };
    document
        .apply_transport(patch)
        .map_err(|e| at(&input, invalid(format!("{e:?}"))))?;
    let csd = blue_host::compile_observed(&document, true, &host)
        .0
        .map_err(|e| {
            at(
                &input,
                io::Error::other(crate::project::compile_diagnostic(e)),
            )
        })?;
    publish(output, &csd).map_err(|e| at(output, e))?;
    println!("Compiled {} to {}", input.display(), output.display());
    Ok(())
}

/// None means compilation completed. An empty window list requests Welcome.
pub(super) fn prepare(
    args: impl Iterator<Item = OsString>,
) -> io::Result<Option<Vec<WindowInput>>> {
    let (options, request) = parse(args)?;
    let inputs = match request {
        Request::Compile(input, output) => {
            compile(options, input, &output)?;
            return Ok(None);
        }
        Request::Open(inputs) => inputs,
    };
    let mut windows = vec![];
    let mut errors = vec![];
    for input in inputs {
        match options.open(&input) {
            Ok(window) => {
                if let WindowInput::Document(Input::Project(editor)) = &window
                    && editor.document().is_none()
                {
                    eprintln!(
                        "{}: {}",
                        input.to_string_lossy(),
                        editor.diagnostics().join("\n")
                    );
                }
                windows.push(window);
            }
            Err(error) => errors.push(error.to_string()),
        }
    }
    if !errors.is_empty() {
        if windows.is_empty() {
            return Err(invalid(errors.join("\n")));
        }
        for message in errors {
            eprintln!("{message}");
        }
    }
    Ok(Some(windows))
}

/// Only one document at a time can own the initial recovery scan and
/// activation questions. Explicitly requested backups get their own review,
/// including when the original in the same batch is newer than the copy.
pub(super) fn present(inputs: Vec<WindowInput>, cx: &mut gpui_kit::App) {
    let mut backups = Vec::new();
    let mut documents = Vec::new();
    for input in inputs {
        match input {
            WindowInput::Document(input) => documents.push(input),
            WindowInput::Backup(path) if !backups.contains(&path) => backups.push(path),
            WindowInput::Backup(_) => {}
        }
    }
    let welcome = documents.is_empty() || !backups.is_empty();
    cx.spawn(async move |cx| {
        let mut startup = crate::lifecycle::Startup::default();
        for input in documents {
            // Directory identity may require filesystem I/O. Pass the batch
            // through the worker and keep the original order for Welcome.
            let mut explicit = false;
            if !backups.is_empty()
                && let Input::Project(project) = &input
                && let Some(path) = project.path().map(Path::to_owned)
            {
                (explicit, backups) = cx
                    .background_executor()
                    .spawn(async move {
                        let reserved = crate::workbench::files::explicit_sibling(&path, &backups);
                        (reserved, backups)
                    })
                    .await;
            }
            let opening =
                cx.update(|cx| crate::workbench::files::open_prepared(input, explicit, cx));
            let result = opening.await;
            cx.update(|cx| startup.observe(result, cx));
        }
        if welcome {
            let opening = cx.update(|cx| {
                crate::open_app_window_task(cx, move |window, cx| {
                    crate::launch_welcome(backups, window, cx)
                })
            });
            let result = opening.await.map(|(handle, _)| handle);
            cx.update(|cx| startup.observe(result, cx));
        }
        if cx.update(|cx| startup.rollback_if_failed(cx)) {
            std::process::exit(1);
        }
    })
    .detach();
}

#[cfg(test)]
pub(super) fn startup_input(args: impl Iterator<Item = OsString>) -> io::Result<Option<Input>> {
    let (options, Request::Open(inputs)) = parse(args)? else {
        return Err(usage());
    };
    match inputs.as_slice() {
        [] => Ok(None),
        [arg] => match options.open(arg)? {
            WindowInput::Document(input) => Ok(Some(input)),
            WindowInput::Backup(_) => Err(usage()),
        },
        _ => Err(usage()),
    }
}

#[cfg(test)]
pub(super) fn parse_input(args: impl Iterator<Item = OsString>) -> io::Result<Input> {
    match startup_input(args)? {
        Some(input) => Ok(input),
        None => open_input(None),
    }
}
