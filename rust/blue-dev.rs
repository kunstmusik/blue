// Compile directly with rustc into rust/target. See rust/README.md.
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const HELP: &str = "Usage: blue-dev portable|gpui check|build|test [TEST_FILTER]
  portable  blue-data and blue-host
  gpui      Blue desktop
Uses the selected project's installed rustup release and frozen Cargo.
Only test accepts a filter. See rust/README.md for setup and full verification.";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn plan(args: &[String]) -> Result<(&'static str, Vec<&str>)> {
    let [project, task, rest @ ..] = args else {
        return Err(HELP.into());
    };
    let mut cargo = vec![task.as_str(), "--frozen"];
    let dir = match project.as_str() {
        "portable" => {
            cargo.extend(["-p", "blue-data", "-p", "blue-host"]);
            "rust"
        }
        "gpui" => "apps/blue",
        _ => return Err(HELP.into()),
    };
    match (task.as_str(), rest) {
        ("check" | "build" | "test", []) => {}
        ("test", [filter]) if !filter.is_empty() && !filter.starts_with('-') => {
            cargo.push(filter);
        }
        _ => return Err(HELP.into()),
    }
    Ok((dir, cargo))
}

// Accept only the repository's canonical pin format, never a floating channel.
fn channel(config: &str) -> Option<&str> {
    let mut entries = config
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'));
    if entries.next()? != "[toolchain]" {
        return None;
    }
    let pin = entries
        .next()?
        .strip_prefix("channel = \"")?
        .strip_suffix('"')?;
    let mut parts = pin.split('.');
    (!entries.any(|s| s.starts_with('[') || s.starts_with("channel"))
        && (0..3).all(|_| {
            parts
                .next()
                .is_some_and(|s| s.parse::<u32>().is_ok_and(|n| n.to_string() == s))
        })
        && parts.next().is_none())
    .then_some(pin)
}

fn check_config(dir: &Path) -> Result<()> {
    for key in [
        "RUSTC",
        "RUSTDOC",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "CARGO_BUILD_BUILD_DIR",
        "CARGO_BUILD_RUSTDOC",
        "CARGO_BUILD_TARGET_DIR",
        "CARGO_BUILD_RUSTC",
        "CARGO_BUILD_RUSTC_WRAPPER",
        "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER",
        "CARGO_BUILD_TARGET",
    ] {
        if env::var_os(key).is_some_and(|s| !s.is_empty()) {
            return Err(format!("Unset {key} before running blue-dev").into());
        }
    }
    // Cargo can hand the test program to a runner that never executes it.
    for (key, value) in env::vars_os() {
        let upper = key.to_string_lossy().to_ascii_uppercase();
        if upper.starts_with("CARGO_TARGET_") && upper.ends_with("_RUNNER") && !value.is_empty() {
            return Err(format!("Unset {} before running blue-dev", key.to_string_lossy()).into());
        }
    }
    // Keep this trial independent of a TOML parser and Cargo config includes.
    let home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|p| p.join(".cargo")))
        .ok_or("Cannot locate Cargo home")?;
    for base in dir
        .ancestors()
        .map(|p| p.join(".cargo"))
        .chain([dir.join(home)])
    {
        for file in ["config", "config.toml"] {
            let path = base.join(file);
            if path.try_exists()? {
                return Err(format!(
                    "blue-dev needs a clean Cargo configuration. Found {}",
                    path.display()
                )
                .into());
            }
        }
    }
    Ok(())
}

fn tools(pin: &str) -> Result<PathBuf> {
    // Unlike +toolchain, rustup run without --install requires an installed release.
    let output = Command::new("rustup")
        .args(["run", pin, "rustc", "--print", "sysroot"])
        .output()
        .map_err(|e| format!("Cannot run rustup for Rust {pin}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "Need installed Rust {pin}. Run rustup toolchain install {pin} --profile minimal\n{}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let bin = Path::new(std::str::from_utf8(&output.stdout)?.trim_end()).join("bin");
    if !bin.is_absolute() {
        return Err("Expected an absolute rustup toolchain path".into());
    }
    for tool in ["rustc", "cargo"] {
        let exe = bin.join(tool).with_extension(env::consts::EXE_EXTENSION);
        let version = Command::new(&exe)
            .arg("--version")
            .output()
            .map_err(|e| format!("Cannot check {}: {e}", exe.display()))?;
        let actual = std::str::from_utf8(&version.stdout)?.trim();
        if !version.status.success() || actual.split_whitespace().take(2).ne([tool, pin]) {
            return Err(format!("Expected {tool} {pin} at {}, got {actual}", exe.display()).into());
        }
    }
    Ok(bin)
}

fn run() -> Result<ExitCode> {
    let args = env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| "Expected UTF-8 arguments"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if matches!(args.as_slice(), [arg] if arg == "--help" || arg == "-h") {
        println!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    let (relative, cargo) = plan(&args)?;
    let exe = env::current_exe()?;
    let root = exe
        .ancestors()
        .nth(3)
        .ok_or("Compile blue-dev into rust/target")?;
    if exe.parent() != Some(&root.join("rust/target")) {
        return Err("Compile blue-dev into rust/target".into());
    }
    let dir = root.join(relative);
    for file in ["Cargo.toml", "Cargo.lock"] {
        if !dir.join(file).is_file() {
            return Err(format!("Missing {}", dir.join(file).display()).into());
        }
    }
    check_config(&dir)?;
    let path = dir.join("rust-toolchain.toml");
    let config = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let pin =
        channel(&config).ok_or_else(|| format!("Expected exact channel in {}", path.display()))?;
    let bin = tools(pin)?;
    let path = env::var_os("PATH").unwrap_or_default();
    let search = env::join_paths(std::iter::once(bin.clone()).chain(env::split_paths(&path)))?;
    eprintln!("[{} Rust {pin}] cargo {}", dir.display(), cargo.join(" "));
    let status = Command::new(bin.join("cargo").with_extension(env::consts::EXE_EXTENSION))
        .current_dir(&dir)
        .env("PATH", search)
        .env("RUSTUP_TOOLCHAIN", pin)
        .env(
            "RUSTC",
            bin.join("rustc").with_extension(env::consts::EXE_EXTENSION),
        )
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .args(cargo)
        .status()?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        eprintln!("blue-dev: {error}");
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_only_one_exact_release() {
        assert_eq!(
            channel("[toolchain]\r\nchannel = \"1.101.0\"\r\n"),
            Some("1.101.0")
        );
        for pin in ["stable", "1.91", "1.91.0-beta", "1.2.3.4", "1..3", "01.2.3"] {
            assert!(channel(&format!("[toolchain]\nchannel = \"{pin}\"")).is_none());
        }
        assert!(channel("[toolchain]\nchannel = \"1.91.0\"\nchannel = \"1.101.0\"").is_none());
    }

    #[test]
    fn require_the_canonical_toolchain_section() {
        for prefix in ["", "[other]\n", "[toolchain]\n[other]\n", "[[toolchain]]\n"] {
            assert!(channel(&format!("{prefix}channel = \"1.91.0\"")).is_none());
        }
        assert!(channel("[toolchain]\nchannel = \"1.91.0\"\n[toolchain]").is_none());
    }

    #[test]
    fn select_frozen_projects_and_keep_one_filter() {
        for task in ["build", "check", "test"] {
            let args = ["portable".into(), task.into()];
            assert_eq!(
                plan(&args).unwrap(),
                (
                    "rust",
                    vec![task, "--frozen", "-p", "blue-data", "-p", "blue-host"]
                )
            );
        }
        let args = ["gpui", "test", "launch::tests::"].map(String::from);
        assert_eq!(
            plan(&args).unwrap(),
            ("apps/blue", vec!["test", "--frozen", "launch::tests::"])
        );
    }

    #[test]
    fn reject_other_commands_and_cargo_overrides() {
        for line in [
            "",
            "portable",
            "other check",
            "gpui run",
            "portable build extra",
            "gpui test --ignored",
            "gpui test --manifest-path=x",
            "gpui test a b",
        ] {
            assert!(
                plan(
                    &line
                        .split_whitespace()
                        .map(String::from)
                        .collect::<Vec<_>>()
                )
                .is_err()
            );
        }
    }
}
