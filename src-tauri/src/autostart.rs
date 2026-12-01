//! Opening OpenRetro when the player signs in to Windows (or to a Linux desktop,
//! through an XDG autostart entry). It is a value in the
//! per-user Run key, so it needs no administrator rights and the player (or
//! Windows' own Startup apps page) can remove it at any time. Off until chosen.
#[cfg(windows)]
use crate::database::error;
use crate::database::Result;

#[cfg(windows)]
const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const NAME: &str = "OpenRetro";

#[cfg(windows)]
fn reg(args: &[&str]) -> std::io::Result<std::process::Output> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("reg.exe")
        .args(args)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
}

/// Linux desktops start the entries in ~/.config/autostart when the player
/// signs in (XDG Autostart); removing the file turns it off again.
#[cfg(target_os = "linux")]
fn desktop_entry() -> Option<std::path::PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config")))?;
    Some(config.join("autostart").join("openretro.desktop"))
}

#[tauri::command]
pub fn autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        reg(&["query", KEY, "/v", NAME])
            .map(|output| output.status.success())
            .unwrap_or(false)
    }
    #[cfg(target_os = "linux")]
    {
        desktop_entry().is_some_and(|path| path.is_file())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    false
}

#[tauri::command]
pub fn set_autostart(enabled: bool) -> Result<()> {
    #[cfg(windows)]
    {
        let output = if enabled {
            let exe = std::env::current_exe().map_err(error)?;
            let command = format!("\"{}\"", exe.display());
            reg(&["add", KEY, "/v", NAME, "/t", "REG_SZ", "/d", &command, "/f"])
        } else if autostart_enabled() {
            reg(&["delete", KEY, "/v", NAME, "/f"])
        } else {
            return Ok(());
        }
        .map_err(error)?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
        }
    }
    #[cfg(target_os = "linux")]
    {
        let path = desktop_entry().ok_or("Não foi possível achar a pasta de configuração.")?;
        if !enabled {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        // An AppImage runs from a temporary mount; $APPIMAGE is its real file.
        let exe = std::env::var_os("APPIMAGE")
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_file())
            .map_or_else(|| std::env::current_exe().map_err(|e| e.to_string()), Ok)?;
        let exe = exe.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=OpenRetro\nExec=\"{exe}\"\nIcon=openretro\nX-GNOME-Autostart-enabled=true\n"
        );
        std::fs::create_dir_all(path.parent().ok_or("Pasta de inicialização inválida.")?)
            .map_err(|e| e.to_string())?;
        std::fs::write(&path, entry).map_err(|e| e.to_string())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = enabled;
        Err("Iniciar com o sistema só está disponível no Windows e no Linux.".into())
    }
}
