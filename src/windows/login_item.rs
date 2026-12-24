use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, WrapErr};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

use crate::desktop::login_item::{LoginItemStatus, from_rune};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Hex";

fn rune_options() -> rune::login_item::LoginItemOptions {
    rune::login_item::LoginItemOptions::new()
        .app_id(VALUE_NAME)
        .args(["app", "--hidden"])
}

/// Return the Windows startup status, including `RequiresApproval` when the
/// user disabled Hex in Task Manager or Windows Startup Apps.
pub fn status() -> LoginItemStatus {
    if crate::app_paths::portable::active() {
        return match is_registered() {
            Ok(true) => LoginItemStatus::Enabled,
            _ => LoginItemStatus::Disabled,
        };
    }
    from_rune(rune::login_item::status_with(&rune_options()))
}

/// Register or unregister Hex for Windows startup and return the resulting
/// status (including `RequiresApproval` when blocked in Startup Apps).
pub fn set_status(enabled: bool) -> Result<LoginItemStatus> {
    if crate::app_paths::portable::active() {
        let current_user = RegKey::predef(HKEY_CURRENT_USER);
        set_portable_enabled(&current_user, RUN_KEY, &current_executable()?, enabled)?;
        return Ok(if enabled {
            LoginItemStatus::Enabled
        } else {
            LoginItemStatus::Disabled
        });
    }
    rune::login_item::set_enabled_with(enabled, &rune_options())
        .map(from_rune)
        .map_err(|error| color_eyre::eyre::eyre!("{error}"))
}

/// Whether the Windows `Run` value exists, regardless of whether Startup Apps
/// currently approves it (used when repointing an existing registration during
/// self-update).
fn is_registered() -> Result<bool> {
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let portable = crate::app_paths::portable::active()
        .then(current_executable)
        .transpose()?;
    let name = portable.as_deref().map(portable_value_name);
    registration_exists(
        &current_user,
        RUN_KEY,
        name.as_deref().unwrap_or(VALUE_NAME),
    )
}

fn registration_exists(root: &RegKey, run_key: &str, name: &str) -> Result<bool> {
    let key = match root.open_subkey_with_flags(run_key, KEY_READ) {
        Ok(key) => key,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error).wrap_err("could not read Windows startup applications"),
    };
    match key.get_value::<String, _>(name) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).wrap_err("could not read the Hex startup registration"),
    }
}

/// Return whether Hex is registered and approved to launch at Windows login.
pub fn is_enabled() -> Result<bool> {
    if crate::app_paths::portable::active() {
        return is_registered();
    }
    Ok(is_registered()? && status() == LoginItemStatus::Enabled)
}

fn current_executable() -> Result<PathBuf> {
    std::env::current_exe().wrap_err("could not locate the Hex executable")
}

fn delete_registration(root: &RegKey, run_key: &str, name: &str) -> Result<()> {
    let key = match root.open_subkey_with_flags(run_key, winreg::enums::KEY_WRITE) {
        Ok(key) => key,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).wrap_err("could not open Windows startup applications"),
    };
    if let Err(error) = key.delete_value(name)
        && error.kind() != ErrorKind::NotFound
    {
        return Err(error).wrap_err("could not unregister Hex from Windows startup");
    }
    Ok(())
}

fn set_portable_enabled(
    root: &RegKey,
    run_key: &str,
    executable: &Path,
    enabled: bool,
) -> Result<()> {
    let name = portable_value_name(executable);
    if !enabled {
        return delete_registration(root, run_key, &name);
    }
    let (key, _) = root
        .create_subkey(run_key)
        .wrap_err("could not open Windows startup applications")?;
    key.set_value(name, &portable_command(executable)?)
        .wrap_err("could not register portable Hex to launch at login")
}

// Each portable location owns one value alongside the installed app and other copies.
fn portable_value_name(executable: &Path) -> String {
    use sha2::{Digest, Sha256};
    let canonical = executable
        .canonicalize()
        .unwrap_or_else(|_| executable.into());
    let path = canonical.to_string_lossy().to_lowercase();
    // Keep the existing registration name for a regular drive or UNC path.
    let path = if let Some(unc) = path.strip_prefix(r"\\?\unc\") {
        format!(r"\\{unc}")
    } else {
        path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned()
    };
    let digest = Sha256::digest(path.as_bytes());
    let hash: String = digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("Hex Portable {hash}")
}

fn portable_command(executable: &Path) -> Result<String> {
    let launcher = executable.with_file_name("Start-Hex.vbs");
    if launcher.is_file() {
        let wscript = system_script_host()?;
        Ok(format!(
            r#""{}" "{}" --hidden"#,
            wscript.display(),
            launcher.display()
        ))
    } else {
        Ok(format!(r#""{}" --hidden"#, executable.display()))
    }
}

fn system_script_host() -> Result<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

    let mut buffer = [0; 260];
    // SAFETY: the OS writes at most the supplied number of UTF-16 code units.
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    color_eyre::eyre::ensure!(
        (1..buffer.len()).contains(&length),
        "could not locate the Windows system directory"
    );
    Ok(PathBuf::from(OsString::from_wide(&buffer[..length])).join("wscript.exe"))
}

fn refresh_portable_registration() -> Result<()> {
    let executable = current_executable()?;
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let name = portable_value_name(&executable);
    if !registration_exists(&user, RUN_KEY, &name)? {
        return Ok(());
    }
    let key = user.open_subkey_with_flags(RUN_KEY, KEY_READ | KEY_WRITE)?;
    let command = portable_command(&executable)?;
    if key.get_value::<String, _>(&name)? != command {
        key.set_value(&name, &command)?;
    }
    Ok(())
}

/// Rewrite an existing startup registration to a new executable, e.g.
/// after a self-update activates a new version directory. Does nothing
/// when no Run value is registered.
pub fn repoint(executable: &Path) -> Result<()> {
    if crate::app_paths::portable::active() || !is_registered()? {
        return Ok(());
    }
    write_startup_command(executable, "could not repoint the Hex startup registration")
}

/// Points Launch at login at this Hex when it starts another version of the
/// same managed install. Setup and install-windows.ps1 switch
/// `current-version` without touching the Run value, which names a
/// version's `hex.exe`, so after a manual upgrade signing in started the
/// version it replaced. Runs at every launch, before the single-instance
/// claim, so opening the new version once fixes it even while the old one
/// still runs. A disabled registration, a value outside the managed
/// `versions` folder, and a copy that isn't the current version stay as they
/// are.
pub fn follow_current_version() -> Result<()> {
    if crate::app_paths::portable::active() {
        return refresh_portable_registration();
    }
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let key = match current_user.open_subkey_with_flags(RUN_KEY, KEY_READ) {
        Ok(key) => key,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).wrap_err("could not read Windows startup applications"),
    };
    let command = match key.get_value::<String, _>(VALUE_NAME) {
        Ok(command) => command,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).wrap_err("could not read the Hex startup registration"),
    };
    let executable = std::env::current_exe().wrap_err("could not locate the Hex executable")?;
    let support = crate::app_paths::support_dir()?;
    let current = std::fs::read_to_string(support.join("current-version")).ok();
    if !starts_another_version(&command, &executable, &support, current.as_deref()) {
        return Ok(());
    }
    write_startup_command(
        &executable,
        "could not repoint the Hex startup registration",
    )?;
    tracing::info!(
        previous = %command,
        "pointed Launch at login at this version of Hex"
    );
    Ok(())
}

/// Whether the Run value `command` starts a `hex.exe` in `support\versions`
/// other than `executable`, which is that install's current version.
fn starts_another_version(
    command: &str,
    executable: &Path,
    support: &Path,
    current: Option<&str>,
) -> bool {
    let versions = format!(
        r"{}\",
        support
            .join("versions")
            .display()
            .to_string()
            .to_lowercase()
    );
    let running = executable.display().to_string().to_lowercase();
    let Some(version) = running.strip_prefix(&versions) else {
        return false;
    };
    let is_current = current.is_some_and(|current| {
        version.eq_ignore_ascii_case(&format!(r"{}\hex.exe", current.trim()))
    });
    is_current
        && command.to_lowercase().contains(&versions)
        && !command.eq_ignore_ascii_case(&startup_command(executable))
}

fn write_startup_command(executable: &Path, context: &'static str) -> Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(RUN_KEY)
        .wrap_err("could not open Windows startup applications")?;
    key.set_value(VALUE_NAME, &startup_command(executable))
        .wrap_err(context)?;
    Ok(())
}

fn startup_command(executable: &Path) -> String {
    format!(r#""{}" app --hidden"#, executable.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_login_registration_belongs_to_one_copy() -> Result<()> {
        use std::time::{SystemTime, UNIX_EPOCH};

        let id = format!(
            "{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        );
        let folder = std::env::temp_dir().join(format!("portable hex {id}"));
        std::fs::create_dir(&folder)?;
        let executable = folder.join("hex.exe");
        let script = folder.join("Start-Hex.vbs");
        std::fs::write(&executable, "")?;
        std::fs::create_dir(folder.join("alias"))?;
        let other = portable_value_name(&folder.join(r"other\hex.exe"));
        let name = portable_value_name(&executable);
        assert_ne!(name, other);
        assert_eq!(name, portable_value_name(&folder.join(r"alias\..\hex.exe")));

        let user = RegKey::predef(HKEY_CURRENT_USER);
        let run_key = format!(r"Software\HexStartupTest-{id}");
        let result = (|| {
            assert!(!registration_exists(&user, &run_key, &name)?);
            let (key, _) = user.create_subkey(&run_key)?;
            key.set_value(VALUE_NAME, &"installed Hex")?;
            key.set_value(&other, &"other copy")?;
            set_portable_enabled(&user, &run_key, &executable, true)?;
            assert!(registration_exists(&user, &run_key, &name)?);
            assert_eq!(
                key.get_value::<String, _>(&name)?,
                format!(r#""{}" --hidden"#, executable.display())
            );

            std::fs::write(&script, "")?;
            set_portable_enabled(&user, &run_key, &executable, true)?;
            assert_eq!(
                key.get_value::<String, _>(&name)?,
                format!(
                    r#""{}" "{}" --hidden"#,
                    system_script_host()?.display(),
                    script.display()
                )
            );
            std::fs::remove_file(script)?;
            assert!(registration_exists(&user, &run_key, &name)?);

            set_portable_enabled(&user, &run_key, &executable, false)?;
            set_portable_enabled(&user, &run_key, &executable, false)?;
            assert!(!registration_exists(&user, &run_key, &name)?);
            assert_eq!(key.get_value::<String, _>(VALUE_NAME)?, "installed Hex");
            assert_eq!(key.get_value::<String, _>(&other)?, "other copy");
            Ok(())
        })();
        user.delete_subkey(&run_key)?;
        std::fs::remove_file(executable)?;
        std::fs::remove_dir(folder.join("alias"))?;
        std::fs::remove_dir(&folder)?;
        result
    }

    #[test]
    fn startup_command_quotes_paths_with_spaces() {
        assert_eq!(
            startup_command(Path::new(r"C:\Program Files\Hex\hex.exe")),
            r#""C:\Program Files\Hex\hex.exe" app --hidden"#
        );
    }

    /// Setup or install-windows.ps1 put 3.4.0 over 3.3.0 and left Launch at
    /// login on the 3.3.0 executable.
    #[test]
    fn a_manual_upgrade_moves_launch_at_login_to_the_current_version() {
        let support = Path::new(r"C:\Users\Jürgen\AppData\Roaming\hex");
        let running = support.join(r"versions\3.4.0\hex.exe");
        let old = r#""C:\Users\Jürgen\AppData\Roaming\hex\versions\3.3.0\hex.exe" app --hidden"#;
        let moves = |command: &str, executable: &Path, current: Option<&str>| {
            starts_another_version(command, executable, support, current)
        };
        assert!(moves(old, &running, Some("3.4.0\n")));
        // Windows paths compare without case.
        assert!(moves(&old.to_uppercase(), &running, Some("3.4.0")));
        // Already this version's.
        assert!(!moves(&startup_command(&running), &running, Some("3.4.0")));
        // Not the version current-version names: an older copy started by
        // hand, or an update staged while this one runs.
        assert!(!moves(old, &running, Some("3.5.0")));
        assert!(!moves(old, &running, None));
        // A value outside the managed layout is the user's.
        assert!(!moves(
            r#""D:\Tools\hex.exe" app --hidden"#,
            &running,
            Some("3.4.0")
        ));
        // A copy running outside the layout, such as a build.
        assert!(!moves(
            old,
            Path::new(r"C:\src\hex\target\release\hex.exe"),
            Some("3.4.0")
        ));
    }
}
