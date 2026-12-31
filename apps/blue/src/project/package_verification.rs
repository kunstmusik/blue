//! Headless checks for the delivered desktop. Never accept a project, command,
//! engine path, fixture report or save destination from the caller.
use super::session::{Edit, ProjectSession, Publication, Save};
use crate::workbench::files::{bundled_root, catalog_entries};
use blue_data::project::{ProjectEdit, ProjectOperation};
use blue_host::engine::{EngineError, audio_io::RuntimeQuery};
use std::{env, fs, io, path::Path};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const PROJECT: &str = include_str!("../../samples/Untitled.blue");

pub(crate) fn run_if_requested() -> io::Result<bool> {
    let mut args = env::args_os().skip(1);
    let Some(arg) = args.next() else {
        return Ok(false);
    };
    if args.next().is_some() {
        return Ok(false);
    }
    let check = match arg.to_str() {
        Some("--blue-package-verify-metadata") => {
            let exe = env::current_exe()?;
            let bin = exe
                .parent()
                .ok_or_else(|| io::Error::other("Missing install folder"))?;
            let resources = if cfg!(target_os = "macos") {
                bin.with_file_name("Resources")
            } else {
                bin.to_owned()
            };
            verify_resources(bin, &resources)?;
            verify_resolution(&exe, &resources)?;
            "metadata"
        }
        Some("--blue-package-verify-project") => {
            verify_project(false)?;
            "project"
        }
        Some("--blue-package-verify-mismatch") => {
            verify_project(true)?;
            "mismatch"
        }
        _ => return Ok(false),
    };
    println!("blue-package-{check}-v1 {VERSION}");
    Ok(true)
}

const LIBRARY: &str = if cfg!(target_os = "macos") {
    "libzmq.5.dylib"
} else if cfg!(windows) {
    "libzmq.dll"
} else {
    "libzmq.so.5"
};

const RESOURCES: &[&str] = &[
    "blue-java.jar",
    "pythonLib/blue/pmask/COPYING",
    "manual/index.html",
    "manual/COPYING.GFDL",
    "licenses/GPL-3.0.txt",
    "licenses/ZeroMQ-client.txt",
];

// Exercise the desktop discovery paths without loading a library or starting
// Java. A development or system fallback must not satisfy an installed check.
fn verify_resolution(exe: &Path, resources: &Path) -> io::Result<()> {
    if env::var_os("BLUE_ENGINE_PATH").is_some() || env::var_os("BLUE_ZMQ_LIBRARY").is_some() {
        return Err(io::Error::other(
            "Remove engine overrides before verification",
        ));
    }
    let engine = crate::engine::executable()?;
    let client = crate::engine::client_library(Some(&engine)).map_err(io::Error::other)?;
    let manual = crate::about::manual_index().map_err(io::Error::other)?;
    let jar = crate::script_permission::java_candidates(None, "", Some(exe))
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| io::Error::other("Cannot locate installed Java helper"))?;
    if engine != exe.with_file_name(format!("blue-engine{}", env::consts::EXE_SUFFIX))
        || client != exe.with_file_name(LIBRARY)
        || manual != resources.join("manual/index.html")
        || jar.canonicalize()? != resources.join("blue-java.jar").canonicalize()?
        || bundled_root() != Some(resources.join("examples"))
    {
        return Err(io::Error::other(
            "Desktop discovery did not select the installed resources",
        ));
    }
    Ok(())
}

fn resources_list() -> impl Iterator<Item = std::path::PathBuf> {
    RESOURCES.iter().map(std::path::PathBuf::from).chain(
        catalog_entries()
            .into_iter()
            .map(|entry| Path::new("examples").join(entry)),
    )
}

fn verify_resources(bin: &Path, resources: &Path) -> io::Result<()> {
    let engine = format!("blue-engine{}", env::consts::EXE_SUFFIX);
    for path in [bin.join(engine), bin.join(LIBRARY)]
        .into_iter()
        .chain(resources_list().map(|name| resources.join(name)))
    {
        for parent in path.ancestors().skip(1) {
            if !fs::symlink_metadata(parent)?.is_dir() {
                return Err(io::Error::other(format!(
                    "Invalid package directory: {}",
                    parent.display()
                )));
            }
            if parent == resources || parent == bin {
                break;
            }
        }
        if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() > 0) {
            return Err(io::Error::other(format!(
                "Missing package resource: {}",
                path.display()
            )));
        }
    }
    let marker = resources.join("blue-version.txt");
    let expected = concat!(env!("CARGO_PKG_VERSION"), "\n").as_bytes();
    let meta = fs::symlink_metadata(&marker)?;
    if !meta.is_file() || meta.len() != expected.len() as u64 || fs::read(marker)? != expected {
        return Err(io::Error::other("Package and executable versions differ"));
    }
    Ok(())
}

// Like Electron's packaged check, inject at the report boundary. Prove the
// fixture is valid first so a malformed report cannot masquerade as rejection.
fn verify_rejection() -> io::Result<()> {
    let mut report = serde_json::json!({
        "schemaVersion": 1, "ready": true,
        "engine": {"schemaVersion": 1, "engineVersion": "fixture", "protocolVersion": 2,
                   "features": ["csound-probe-v1"]},
        "csound": {"message": "ready"}
    });
    RuntimeQuery::Check
        .decode(report.to_string().as_bytes())
        .map_err(io::Error::other)?;
    report["engine"]["protocolVersion"] = 0.into();
    match RuntimeQuery::Check.decode(report.to_string().as_bytes()) {
        Err(EngineError::Protocol("unsupported protocol version")) => Ok(()),
        _ => Err(io::Error::other("Expected engine protocol mismatch")),
    }
}

fn verify_project(mismatch: bool) -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("Original.blue");
    let copy = dir.path().join("Saved copy.blue");
    fs::write(&source, PROJECT)?;
    let mut session = ProjectSession::open(source.clone(), true, None, None);
    let doc = session
        .document()
        .ok_or_else(|| io::Error::other("Cannot load fixture"))?;
    if doc.project().is_none_or(|p| p.view().title != "Untitled") {
        return Err(io::Error::other("Wrong original project"));
    }
    let title = "Packaged copy & reopen";
    let patch = doc.patch(
        None,
        ProjectEdit {
            title: Some(title.into()),
            score_text: None,
            instrument: None,
        },
    );
    if mismatch {
        verify_rejection()?;
    }
    let result = session
        .execute_with_playback(
            Edit::Operation(ProjectOperation::Text(patch), "Edit project", None),
            Some(Save::New(&copy)),
            |_| {},
        )
        .map_err(io::Error::other)?;
    if result.publication? != Publication::Retargeted
        || result.change.is_none()
        || session.path() != Some(copy.as_path())
        || fs::read(&source)? != PROJECT.as_bytes()
    {
        return Err(io::Error::other(
            "Save As did not preserve the original and publish a changed copy",
        ));
    }
    let reopened = ProjectSession::open(copy, true, None, None);
    if reopened
        .document()
        .and_then(|d| d.project())
        .is_none_or(|p| p.view().title != title)
        || reopened.history().is_none_or(|h| h.dirty())
    {
        return Err(io::Error::other("Saved copy did not reopen cleanly"));
    }
    dir.close()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_reopens_with_and_without_a_rejected_engine() {
        verify_project(false).unwrap();
        verify_project(true).unwrap();
    }

    #[test]
    fn requires_local_assets_and_matching_release_version() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path();
        let resources = bin.join("Resources");
        for name in resources_list() {
            let path = resources.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "fixture").unwrap();
        }
        let marker = resources.join("blue-version.txt");
        fs::write(&marker, format!("{}\n", "x".repeat(VERSION.len()))).unwrap();
        fs::write(
            bin.join(format!("blue-engine{}", env::consts::EXE_SUFFIX)),
            "engine",
        )
        .unwrap();
        fs::write(bin.join(LIBRARY), "client").unwrap();
        assert!(verify_resources(bin, &resources).is_err());
        fs::write(marker, format!("{VERSION}\n")).unwrap();
        verify_resources(bin, &resources).unwrap();
        fs::write(resources.join("manual/index.html"), "").unwrap();
        assert!(verify_resources(bin, &resources).is_err());
        fs::write(resources.join("manual/index.html"), "restored").unwrap();
        let example = resources.join("examples/features/blueLiveMidi.blue");
        fs::remove_file(&example).unwrap();
        assert!(verify_resources(bin, &resources).is_err());
        fs::write(example, "restored").unwrap();
        fs::remove_file(bin.join(LIBRARY)).unwrap();
        assert!(verify_resources(bin, &resources).is_err());
    }
}
