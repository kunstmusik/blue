//! Where the Java helper is. Nothing here comes from a project or from the
//! current directory, and finding it gives no permission.
use std::path::{Path, PathBuf};

pub(crate) const NO_HELPER: &str =
    "The Java helper, blue-java.jar, was not found. Choose it on the Scripts page of the settings.";
pub(crate) const NO_JAVA: &str =
    "Java was not found. Install Java 17 or later and make sure that \"java\" is on your PATH.";

/// The helper to run, or what is missing.
pub(super) fn find(
    launch: Option<&Path>,
    chosen: &str,
    #[cfg_attr(not(test), allow(unused_variables))] cx: &gpui_kit::App,
) -> Result<PathBuf, &'static str> {
    #[cfg(any(test, all(feature = "visual-audit", target_os = "macos")))]
    if let Some(found) = cx.try_global::<TestRuntime>() {
        return found.0.clone();
    }
    let executable = std::env::current_exe().ok();
    let jar = candidates(launch, chosen, executable.as_deref())
        .into_iter()
        .find(|path| path.is_file())
        .ok_or(NO_HELPER)?;
    if !java_installed() {
        return Err(NO_JAVA);
    }
    Ok(jar)
}

/// Stands in for this computer's helper and Java.
#[cfg(any(test, all(feature = "visual-audit", target_os = "macos")))]
pub(crate) struct TestRuntime(pub Result<PathBuf, &'static str>);
#[cfg(any(test, all(feature = "visual-audit", target_os = "macos")))]
impl gpui_kit::Global for TestRuntime {}

pub(crate) fn candidates(
    launch: Option<&Path>,
    chosen: &str,
    executable: Option<&Path>,
) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = launch.map(Path::to_path_buf).into_iter().collect();
    if Path::new(chosen).is_absolute() {
        paths.push(chosen.into());
    }
    if let Some(folder) = executable.and_then(Path::parent) {
        paths.push(folder.join("blue-java.jar"));
        paths.push(folder.join("../Resources/blue-java.jar"));
    }
    if cfg!(debug_assertions) {
        paths.push(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../packages/blue-java/target/distribution/blue-java.jar"),
        );
    }
    paths
}

/// Whether the `java` that the helper would be started with can run it.
fn java_installed() -> bool {
    usable(blue_host::find_java().as_deref(), || {
        std::process::Command::new("/usr/libexec/java_home")
            .output()
            .is_ok_and(|found| found.status.success())
    })
}

/// macOS ships a `/usr/bin/java` that only offers to install Java.
fn usable(java: Option<&Path>, installed: impl FnOnce() -> bool) -> bool {
    java.is_some_and(|java| {
        !cfg!(target_os = "macos") || java != Path::new("/usr/bin/java") || installed()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_comes_from_launch_then_settings_then_the_application() {
        let root = std::env::temp_dir();
        let launch = root.join("launch.jar");
        let chosen = root.join("chosen.jar");
        let exe = root.join("app/bin/blue");
        let paths = candidates(Some(&launch), chosen.to_str().unwrap(), Some(&exe));
        assert_eq!(
            paths[..3],
            [launch, chosen, root.join("app/bin/blue-java.jar")]
        );
        // A relative setting would be read from the current directory.
        let paths = candidates(None, "blue-java.jar", None);
        assert!(paths.iter().all(|path| path.is_absolute()));
    }

    #[test]
    fn the_macos_java_stub_is_not_java() {
        let stub = Path::new("/usr/bin/java");
        assert!(!usable(None, || true));
        assert_eq!(usable(Some(stub), || false), !cfg!(target_os = "macos"));
        assert!(usable(Some(stub), || true));
        assert!(usable(Some(Path::new("/opt/jdk/bin/java")), || false));
    }
}
