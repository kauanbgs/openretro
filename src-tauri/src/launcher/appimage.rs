//! Emulators OpenRetro installs on Linux come as AppImages. Each is extracted
//! once into its own folder, so playing needs no FUSE and starts at once.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Unpacks the verified `archive` into `directory/app` with the AppImage's
/// own extractor and returns its entry point, `app/AppRun`.
pub fn extract(archive: &Path, directory: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(archive, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    // The classic runtime unpacks into squashfs-root; uruntime (DwarFS
    // images) may use AppDir.
    let outputs = ["squashfs-root", "AppDir"].map(|name| directory.join(name));
    let clean = || {
        for output in &outputs {
            let _ = std::fs::remove_dir_all(output);
        }
    };
    clean();
    let status = Command::new(archive)
        .arg("--appimage-extract")
        .current_dir(directory)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let staging = outputs.iter().find(|output| output.join("AppRun").is_file()).cloned();
    let Some(staging) = staging.filter(|_| status.success()) else {
        clean();
        return Err(format!("the AppImage did not unpack ({status})"));
    };
    let app = directory.join("app");
    let _ = std::fs::remove_dir_all(&app);
    std::fs::rename(&staging, &app).map_err(|e| e.to_string())?;
    Ok(app.join("AppRun"))
}
