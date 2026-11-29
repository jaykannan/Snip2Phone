//! Per-user Windows sign-in registration. No entry is created until opted in.
use std::{io, path::Path};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE},
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Snip2Phone";

fn launch_command(executable: &Path) -> Result<String, String> {
    let path = executable
        .to_str()
        .ok_or("The executable path is not valid Unicode")?;
    if path.contains('"') {
        return Err("The executable path contains an invalid quote".into());
    }
    Ok(format!("\"{path}\" --background"))
}

fn registered_command() -> Result<Option<String>, String> {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let key = match root.open_subkey_with_flags(RUN_KEY, KEY_READ) {
        Ok(key) => key,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    match key.get_value::<String, _>(VALUE_NAME) {
        Ok(command) => Ok(Some(command)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) fn enabled() -> Result<bool, String> {
    if !crate::session::current().startup_allowed {
        return Ok(false);
    }
    match registered_command()? {
        Some(command) => owns_command(
            &command,
            &std::env::current_exe().map_err(|e| e.to_string())?,
        ),
        None => Ok(false),
    }
}

fn owns_command(command: &str, executable: &Path) -> Result<bool, String> {
    Ok(command
        .trim()
        .eq_ignore_ascii_case(&launch_command(executable)?))
}

pub(crate) fn set_enabled(enabled: bool) -> Result<(), String> {
    if !crate::session::current().startup_allowed {
        return Err("Windows startup is managed by the installed release; this local session cannot change it.".into());
    }
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = RegKey::predef(HKEY_CURRENT_USER);
    if let Some(command) = registered_command()?
        && !command.trim().is_empty()
        && !owns_command(&command, &executable)?
    {
        return Err(
            "The startup entry belongs to another Snip2Phone copy; change it from that copy."
                .into(),
        );
    }
    if enabled {
        let command = launch_command(&executable)?;
        let (key, _) = root
            .create_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
            .map_err(|error| error.to_string())?;
        key.set_value(VALUE_NAME, &command)
            .map_err(|error| error.to_string())
    } else {
        let key = match root.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) {
            Ok(key) => key,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.to_string()),
        };
        match key.delete_value(VALUE_NAME) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_ownership_does_not_claim_a_different_executable() {
        let executable = Path::new(r"C:\Apps\Snip2Phone.exe");
        assert!(owns_command(r#""c:\apps\snip2phone.exe" --background"#, executable).unwrap());
        assert!(!owns_command(r#""C:\Other\Snip2Phone.exe" --background"#, executable).unwrap());
        assert!(!owns_command("", executable).unwrap());
    }
    #[test]
    fn startup_quotes_the_executable_and_starts_in_the_background() {
        assert_eq!(
            launch_command(Path::new(r"C:\My Apps\Snip2Phone.exe")).unwrap(),
            r#""C:\My Apps\Snip2Phone.exe" --background"#
        );
        assert!(launch_command(Path::new("bad\"path.exe")).is_err());
    }
}
