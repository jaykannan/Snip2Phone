use std::{
    io::Write,
    path::{Path, PathBuf},
};

fn autostart_path() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|root| root.join("autostart/Snip2Phone.desktop"))
}

pub(crate) fn enabled() -> Result<bool, String> {
    let path = autostart_path().ok_or("The desktop autostart directory is unavailable")?;
    Ok(path.is_file())
}

fn escape_exec(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let escaped = raw
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`");
    format!("\"{escaped}\" --background")
}

pub(crate) fn set_enabled(enabled: bool) -> Result<(), String> {
    let path = autostart_path().ok_or("The desktop autostart directory is unavailable")?;
    if enabled {
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let parent = path
            .parent()
            .ok_or("The desktop autostart directory is unavailable")?;
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let data = format!(
            "[Desktop Entry]\nType=Application\nName=Snip2Phone\nComment=Capture and share screenshots over your local network\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            escape_exec(&executable)
        );
        let mut temp =
            tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
        temp.write_all(data.as_bytes())
            .map_err(|error| error.to_string())?;
        temp.as_file()
            .sync_all()
            .map_err(|error| error.to_string())?;
        temp.persist(path).map_err(|error| error.to_string())?;
    } else if path.exists() {
        std::fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_exec_quotes_paths_containing_spaces_and_shell_metacharacters() {
        let command = escape_exec(Path::new("/home/test/Apps/Snip $2Phone`x`\".AppImage"));
        assert_eq!(
            command,
            r#""/home/test/Apps/Snip \$2Phone\`x\`\".AppImage" --background"#
        );
    }
}
