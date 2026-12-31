use std::{path::Path, process::Command};

fn git(args: &[&str]) -> Option<String> {
    // Cargo runs here in apps/blue. Never discover a repository above a source archive.
    let output = Command::new("git")
        .arg("--git-dir=../../.git")
        .env_remove("GIT_COMMON_DIR")
        .args(args)
        .output()
        .ok()?;
    output.status.success().then_some(())?;
    let value = String::from_utf8(output.stdout).ok()?;
    let value = value.trim_end_matches(['\r', '\n']);
    (!value.is_empty() && !value.contains(['\r', '\n'])).then(|| value.to_owned())
}

fn revision() -> Option<String> {
    // In a linked worktree HEAD is private, but branch refs are shared.
    let head = git(&["rev-parse", "--git-path", "HEAD"])?;
    println!("cargo:rerun-if-changed={head}");
    if let Some(branch) = git(&["symbolic-ref", "--quiet", "HEAD"]) {
        let path = git(&["rev-parse", "--git-path", &branch])?;
        if Path::new(&path).is_file() {
            println!("cargo:rerun-if-changed={path}");
        } else {
            // A commit on a packed branch creates a loose ref without changing packed-refs.
            for name in ["packed-refs", "refs"] {
                let path = git(&["rev-parse", "--git-path", name])?;
                println!("cargo:rerun-if-changed={path}");
            }
        }
    }

    let hash = git(&["rev-parse", "--verify", "HEAD^{commit}"])?;
    (matches!(hash.len(), 40 | 64) && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hash[..12].to_owned())
}

fn main() {
    println!("cargo:rerun-if-env-changed=PATH");
    if Path::new("../../.git").is_file() {
        println!("cargo:rerun-if-changed=../../.git");
    }
    let hash = revision();
    println!(
        "cargo:rustc-env=BLUE_GIT_HASH={}",
        hash.as_deref().unwrap_or("unknown")
    );
}
