//! Prints what the JavaScript console reads from one project, then the Java
//! `bindings` parameter, for rust/parity/console-bindings.test.mjs.
use blue_data::project::ProjectDocument;
use blue_host::{ConsoleBindings, JavaScriptConsole, Options};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn main() -> Result<(), String> {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let source = args
        .next()
        .ok_or("Usage: console_bindings SOURCE [SAVED_AS]")?;
    let saved_as = args.next();
    let xml = fs::read_to_string(&source).map_err(|error| error.to_string())?;
    let mut document = ProjectDocument::default();
    if !document.load_xml(&xml, "parity", "parity").ok {
        return Err("Cannot load the project".into());
    }
    let folder = saved_as.as_deref().and_then(Path::parent);
    let bindings = ConsoleBindings::new(&document, saved_as.as_deref(), folder)?;
    let java = serde_json::to_string(&bindings).map_err(|error| error.to_string())?;
    let console = JavaScriptConsole::start(&Options {
        javascript: true,
        ..Options::default()
    })?;
    let reply = console
        .submit(
            "JSON.stringify([blueData, blueProject, blueProjectDir])".into(),
            Some(bindings),
        )?
        .recv()
        .map_err(|error| error.to_string())??;
    println!("{}\n{java}", reply.result?);
    Ok(())
}
