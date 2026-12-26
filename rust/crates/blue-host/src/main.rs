//! Compile an explicitly selected file to stdout. No project is modified or performed.
use blue_data::project::ProjectDocument;
use blue_host::{JavaConfig, Options, compile};
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

const USAGE: &str =
    "Usage: blue-host [--javascript] [--java-jar PATH] [--audio-root DIR] [--disk] FILE.blue";

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let mut options = Options::default();
    let mut disk = false;
    let mut file = None;
    let mut jar = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--javascript") if !options.javascript => options.javascript = true,
            Some("--disk") if !disk => disk = true,
            Some("--java-jar") if jar.is_none() => {
                jar = Some(PathBuf::from(args.next().ok_or(USAGE)?))
            }
            Some("--audio-root") if options.audio_root.is_none() => {
                options.audio_root = Some(
                    PathBuf::from(args.next().ok_or(USAGE)?)
                        .canonicalize()
                        .map_err(|e| e.to_string())?,
                )
            }
            Some("--help") => {
                println!(
                    "{USAGE}\nEnable scripts only for trusted projects. Java code runs with your permissions.\nUse the rebuilt Blue helper JAR beside its pythonLib directory."
                );
                return Ok(());
            }
            Some(a) if a.starts_with('-') => return Err(USAGE.into()),
            _ if file.is_none() => file = Some(PathBuf::from(arg)),
            _ => return Err(USAGE.into()),
        }
    }
    let path = file.ok_or(USAGE)?;
    if options.audio_root.is_some() {
        options.project_dir = path
            .canonicalize()
            .map_err(|e| e.to_string())?
            .parent()
            .map(PathBuf::from);
    }
    if let Some(jar) = jar {
        let project = std::path::absolute(&path).map_err(|e| e.to_string())?;
        options.java = Some(JavaConfig::new(jar, project.parent().ok_or(USAGE)?));
    }
    let xml = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, &path.to_string_lossy(), "host");
    for d in report.diagnostics {
        eprintln!("{} {}: {}", d.issue.severity, d.issue.path, d.issue.message);
    }
    if !report.ok {
        return Err("Cannot compile invalid project.".into());
    }
    let csd = compile(&doc, disk, &options)?;
    io::stdout()
        .lock()
        .write_all(csd.as_bytes())
        .map_err(|e| e.to_string())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
