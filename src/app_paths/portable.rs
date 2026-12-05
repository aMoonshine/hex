use std::fs;
use std::io::ErrorKind;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use color_eyre::eyre::{Result, WrapErr, ensure};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

static PORTABLE: OnceLock<Paths> = OnceLock::new();

#[derive(Debug, PartialEq)]
struct Paths {
    data: PathBuf,
    profile: PathBuf,
    temp: PathBuf,
}

impl Paths {
    fn beside(executable: &Path) -> Result<Option<Self>> {
        let Some(root) = executable.parent() else {
            return Ok(None);
        };
        match fs::symlink_metadata(root.join("portable.mode")) {
            Ok(marker) => {
                ensure!(
                    marker.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
                    "{} must be a local file in the portable folder",
                    root.join("portable.mode").display()
                );
                Ok(marker.is_file().then(|| Self {
                    data: root.join("Data"),
                    profile: root.join("Profile"),
                    temp: root.join("Temp"),
                }))
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).wrap_err("could not read portable.mode"),
        }
    }

    fn prepare(&self, create_dirs: bool) -> Result<()> {
        for path in [&self.data, &self.profile, &self.temp] {
            if create_dirs
                && let Err(error) = fs::create_dir(path)
                && error.kind() != ErrorKind::AlreadyExists
            {
                return Err(error).wrap_err_with(|| format!("could not create {}", path.display()));
            }
            let metadata = match fs::symlink_metadata(path) {
                Err(error) if !create_dirs && error.kind() == ErrorKind::NotFound => continue,
                result => result?,
            };
            ensure!(
                metadata.is_dir() && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
                "{} must be a local directory in the portable folder",
                path.display()
            );
        }
        Ok(())
    }
}

pub(crate) fn active() -> bool {
    PORTABLE.get().is_some()
}

pub(super) fn profile() -> Option<PathBuf> {
    PORTABLE.get().map(|paths| paths.profile.clone())
}

/// Set the process paths after parsing and before dispatch or worker startup.
pub(crate) fn initialize() -> Result<()> {
    initialize_with_dirs(true)
}

/// Set the process paths without creating directories for read-only/control invocations.
pub(crate) fn initialize_env() -> Result<()> {
    initialize_with_dirs(false)
}

fn initialize_with_dirs(create_dirs: bool) -> Result<()> {
    let executable = std::env::current_exe().wrap_err("could not locate hex.exe")?;
    let Some(paths) = Paths::beside(&executable)? else {
        return Ok(());
    };
    paths.prepare(create_dirs)?;
    // SAFETY: Windows serializes environment changes. Startup has not begun
    // dispatching commands or starting worker threads yet.
    unsafe {
        std::env::set_var("HEX_APPLICATION_SUPPORT_DIR", &paths.data);
        std::env::set_var("HEX_DISABLE_UPDATES", "1");
        std::env::set_var("USERPROFILE", &paths.profile);
        std::env::set_var("APPDATA", &paths.profile);
        std::env::set_var("LOCALAPPDATA", &paths.profile);
        std::env::set_var("TEMP", &paths.temp);
        std::env::set_var("TMP", &paths.temp);
    }
    let _ = PORTABLE.set(paths);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_marker_resolves_three_directories_beside_executable() {
        let root = std::env::temp_dir().join(format!("hex-portable-paths-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let executable = root.join("hex.exe");
        assert_eq!(Paths::beside(&executable).unwrap(), None);

        fs::write(root.join("portable.mode"), "").unwrap();
        let paths = Paths::beside(&executable).unwrap().unwrap();
        assert_eq!(paths.data, root.join("Data"));
        assert_eq!(paths.profile, root.join("Profile"));
        assert_eq!(paths.temp, root.join("Temp"));
        paths.prepare(false).unwrap();
        assert!(!paths.data.exists());
        assert!(!paths.profile.exists());
        assert!(!paths.temp.exists());
        paths.prepare(true).unwrap();
        paths.prepare(true).unwrap();

        fs::remove_dir(&paths.profile).unwrap();
        fs::write(&paths.profile, "test file").unwrap();
        assert!(paths.prepare(true).is_err());
        assert!(paths.prepare(false).is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}
