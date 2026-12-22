//! The user's Render and Open program. Blue starts it, reaps it and never kills it.
use super::command::OpenCommand;
use std::{
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

/// Published Windows paths are canonical and carry a verbatim prefix that many
/// programs reject.
#[cfg(windows)]
fn conventional(path: &Path) -> PathBuf {
    path.to_str()
        .map_or_else(|| path.to_owned(), |text| strip_verbatim(text).into())
}

#[cfg(not(windows))]
fn conventional(path: &Path) -> PathBuf {
    path.to_owned()
}

#[cfg(any(windows, test))]
fn strip_verbatim(path: &str) -> String {
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
    }
}

/// The returned worker yields a message if the program ends unsuccessfully.
/// Dropping the handle leaves the program running and still reaps it.
pub(crate) fn launch(
    command: &OpenCommand,
    outfile: &Path,
) -> Result<thread::JoinHandle<Option<String>>, String> {
    let name = format!("Render and Open command \"{}\"", command.program);
    let spawn = || -> io::Result<_> {
        let mut child = Command::new(&command.program)
            .args(command.arguments(&conventional(outfile)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let name = name.clone();
        thread::Builder::new()
            .name("blue-open-command".into())
            .spawn(move || match child.wait() {
                Ok(status) if status.success() => None,
                Ok(status) => Some(format!("{name} failed ({status}).")),
                Err(error) => Some(format!("{name} could not be observed: {error}")),
            })
    };
    spawn().map_err(|error| format!("{name} could not start: {error}"))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn verbatim_windows_paths_become_conventional() {
        for (path, expected) in [
            (r"\\?\C:\My Audio\a.wav", r"C:\My Audio\a.wav"),
            (r"\\?\UNC\server\share\a.wav", r"\\server\share\a.wav"),
            (r"D:\a.wav", r"D:\a.wav"),
        ] {
            assert_eq!(strip_verbatim(path), expected);
        }
    }

    #[test]
    fn open_command_passes_one_path_argument_and_reports_failures() {
        let dir = tempfile::tempdir().unwrap();
        let outfile = dir.path().join("take one $HOME.wav");
        let program = crate::test_support::script(
            &dir.path().join("record it"),
            "printf '%s\\n' \"$#\" \"$1\" > \"$0.log\"\nexit 3",
        );
        let text = format!("\"{}\" $outfile", program.display());
        let command = OpenCommand::parse(&text).unwrap().unwrap();
        let failure = launch(&command, &outfile).unwrap().join().unwrap();
        assert!(failure.unwrap().contains("record it"));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("record it.log")).unwrap(),
            format!("1\n{}\n", outfile.display())
        );
        let missing = OpenCommand::parse("/no/such/program").unwrap().unwrap();
        assert!(
            launch(&missing, &outfile)
                .unwrap_err()
                .contains("/no/such/program")
        );
    }
}
