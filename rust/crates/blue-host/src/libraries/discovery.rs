//! Resolve Electron's Blue profile independently of GPUI's own preferences.
//! Discovery performs no migration or database writes.
use super::{Error, Profile};
use std::{
    env,
    path::{Path, PathBuf},
};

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
