//! Resolve Electron's Blue profile independently of GPUI's own preferences.
//! Discovery performs no migration or database writes.
use super::{Error, Profile, Runtime};
use std::{
    env,
    path::{Path, PathBuf},
};

const HELPER: &str = "blue-libraries.cjs";

fn explicit(name: &str) -> Result<Option<PathBuf>, Error> {
    env::var_os(name)
        .map(|value| {
            let path = PathBuf::from(value);
            if !path.is_absolute() {
                return Err(Error::Configuration(format!(
                    "Set {name} to an absolute path"
                )));
            }
            Ok(path)
        })
        .transpose()
}

impl Profile {
    /// Mirrors app.setName('Blue') and the userData override in Electron main.
    pub fn electron() -> Result<Self, Error> {
        let home = env::home_dir()
            .filter(|dir| dir.is_absolute())
            .ok_or_else(|| Error::Configuration("Cannot locate the Blue home directory".into()))?;
        let user_data = match explicit("BLUE_VERIFY_USER_DATA_PATH")? {
            Some(path) => path,
            None => app_data(&home)?.join("Blue"),
        };
        let legacy = explicit("BLUE_LIBRARY_LEGACY")?.unwrap_or_else(|| home.join(".blue"));
        Self::at(&user_data, &legacy)
    }

    /// An explicit pair is also useful for portable profiles and isolated tests.
    pub fn at(user_data: &Path, legacy: &Path) -> Result<Self, Error> {
        if !user_data.is_absolute() || !legacy.is_absolute() {
            return Err(Error::Configuration(
                "Expected absolute Blue profile paths".into(),
            ));
        }
        Ok(Self {
            database: user_data.join("blue_libraries.sqlite"),
            state: user_data.join("blue-libraries-state.json"),
            legacy: legacy.to_owned(),
        })
    }
}

fn app_data(home: &Path) -> Result<PathBuf, Error> {
    #[cfg(target_os = "macos")]
    {
        Ok(home.join("Library/Application Support"))
    }
    #[cfg(windows)]
    {
        let _ = home;
        explicit("APPDATA")?.ok_or_else(|| Error::Configuration("Cannot locate APPDATA".into()))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Ok(env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .unwrap_or_else(|| home.join(".config")))
    }
}

impl Runtime {
    /// Use only a configured artifact or a companion of this application.
    /// Never resolve a script relative to a project or the working directory.
    pub fn discover() -> Result<Self, Error> {
        let helper = match explicit("BLUE_LIBRARY_HELPER")? {
            Some(path) => path,
            None => {
                let exe = env::current_exe().map_err(Error::Io)?;
                let sibling = exe.with_file_name(HELPER);
                #[cfg(target_os = "macos")]
                if let Some(contents) = exe
                    .parent()
                    .filter(|p| p.ends_with("MacOS"))
                    .and_then(Path::parent)
                {
                    return Self::from_helper(contents.join("Resources/libraries").join(HELPER));
                }
                sibling
            }
        };
        Self::from_helper(helper)
    }

    fn from_helper(helper: PathBuf) -> Result<Self, Error> {
        if !helper.is_file() {
            return Err(Error::Configuration("Library helper unavailable. Build it with pnpm rust:libraries:build or set BLUE_LIBRARY_HELPER.".into()));
        }
        let node = match explicit("BLUE_LIBRARY_NODE")? {
            Some(node) => node,
            None => {
                let path = env::var_os("PATH").unwrap_or_default();
                let executable = if cfg!(windows) { "node.exe" } else { "node" };
                let paths = env::split_paths(&path).filter(|dir| dir.is_absolute());
                #[cfg(target_os = "macos")]
                let paths = paths.chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
                paths
                    .map(|dir| dir.join(executable))
                    .find(|file| file.is_file())
                    .ok_or_else(|| {
                        Error::Configuration(
                            "Libraries require Node. Set BLUE_LIBRARY_NODE to the Node executable."
                                .into(),
                        )
                    })?
            }
        };
        Ok(Self { node, helper })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_data_and_legacy_are_independent_and_never_relative() {
        let base = env::temp_dir();
        let data = base.join("Blue profile");
        let legacy = base.join("Legacy music");
        let profile = Profile::at(&data, &legacy).unwrap();
        assert_eq!(profile.database, data.join("blue_libraries.sqlite"));
        assert_eq!(profile.state, data.join("blue-libraries-state.json"));
        assert_eq!(profile.legacy, legacy);
        assert!(Profile::at(Path::new("relative"), &legacy).is_err());
        assert!(Profile::at(&data, Path::new("relative")).is_err());
    }
}
