use crate::{
    database::{self, error, Database, Result},
    filesystem,
    models::*,
};
use rusqlite::params;
#[cfg(windows)]
use std::process::Command;
use tauri::Emitter;
use tauri::{Manager, State};

struct InstallerSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    platforms: &'static [&'static str],
    is_base: bool,
    winget_id: &'static str,
    source_url: &'static str,
}
const INSTALLERS: &[InstallerSpec] = &[
    InstallerSpec {
        id: "retroarch",
        name: "OpenRetro Runtime",
        description:
            "Runtime mínimo integrado para consoles clássicos. Instala somente o core necessário ao jogar.",
        platforms: &[
            "nes", "snes", "n64", "gb", "gbc", "gba", "nds", "sms", "genesis", "gg", "psx", "psp",
            "ps2", "arcade", "dos",
        ],
        is_base: true,
        winget_id: "Libretro.RetroArch",
        source_url: "https://github.com/kauanbgs/openretro/tree/main/runtime/retroarch",
    },
    InstallerSpec {
        id: "pcsx2",
        name: "PCSX2",
        description: "PlayStation 2",
        platforms: &["ps2"],
        is_base: false,
        winget_id: "PCSX2Team.PCSX2",
        source_url: "https://pcsx2.net/downloads/",
    },
    InstallerSpec {
        id: "mgba",
        name: "mGBA",
        description: "Game Boy, Game Boy Color and Game Boy Advance",
        platforms: &["gb", "gbc", "gba"],
        is_base: false,
        winget_id: "JeffreyPfau.mGBA",
        source_url: "https://mgba.io/downloads.html",
    },
    InstallerSpec {
        id: "ppsspp",
        name: "PPSSPP",
        description: "PlayStation Portable",
        platforms: &["psp"],
        is_base: false,
        winget_id: "PPSSPPTeam.PPSSPP",
        source_url: "https://www.ppsspp.org/download/",
    },
    InstallerSpec {
        id: "duckstation",
        name: "DuckStation",
        description: "PlayStation",
        platforms: &["psx"],
        is_base: false,
        winget_id: "Stenzek.DuckStation",
        source_url: "https://www.duckstation.org/",
    },
];

#[tauri::command(async)]
pub fn list_library(db: State<Database>) -> Result<Vec<LibraryGame>> {
    let conn = db.read()?;
    database::library(&conn)
}
#[tauri::command(async)]
pub fn list_emulators(db: State<Database>) -> Result<Vec<Emulator>> {
    let conn = db.read()?;
    database::emulators(&conn)
}
#[tauri::command]
pub fn emulator_install_options() -> Vec<EmulatorInstall> {
    // The runtime installs itself (see `ensure_runtime`); only optional
    // emulators are offered.
    INSTALLERS
        .iter()
        .filter(|installer| installer.id != "retroarch")
        .map(|installer| EmulatorInstall {
            id: installer.id.into(),
            name: installer.name.into(),
            description: installer.description.into(),
            supported_platforms: installer
                .platforms
                .iter()
                .map(|platform| (*platform).into())
                .collect(),
            source_name: if installer.id == "retroarch" {
                "Integrado ao OpenRetro"
            } else {
                "Download oficial do projeto"
            }
            .into(),
            source_url: installer.source_url.into(),
            is_base: installer.is_base,
        })
        .collect()
}
#[tauri::command]
pub async fn install_emulator(id: String, app: tauri::AppHandle) -> Result<String> {
    tauri::async_runtime::spawn_blocking(move || install_emulator_blocking(&id, &app))
        .await
        .map_err(error)?
}
fn install_emulator_blocking(id: &str, app: &tauri::AppHandle) -> Result<String> {
    let installer = INSTALLERS
        .iter()
        .find(|installer| installer.id == id)
        .ok_or("This emulator installer is not supported.")?;
    // OpenRetro Runtime is part of the installer on Windows and Linux. It is
    // copied into the application data directory once so its configuration
    // and cores never touch a user-installed RetroArch instance.
    if installer.id == "retroarch" {
        emit_install_progress(app, id, installer.name, 12, "Preparing OpenRetro runtime");
        let executable = install_bundled_retroarch(app)?;
        emit_install_progress(
            app,
            id,
            installer.name,
            82,
            "Configuring classic console support",
        );
        register_retroarch(app, executable)?;
        emit_install_progress(app, id, installer.name, 100, "Ready to play");
        return Ok("O OpenRetro Runtime está pronto. O core compatível será instalado automaticamente ao jogar.".into());
    }
    #[cfg(target_os = "linux")]
    {
        if installer.id == "pcsx2" {
            let executable = install_pcsx2_appimage(app, id, installer.name)?;
            register_pcsx2(app, executable)?;
            emit_install_progress(app, id, installer.name, 100, "Ready to configure");
            return Ok("PCSX2 was installed and added to OpenRetro. Add your legally obtained PlayStation 2 BIOS in the game configuration before playing.".into());
        }
        return Err(format!(
            "On Linux, install {} from your distribution's app store (Flatpak), then choose Detect installed or add it by hand.",
            installer.name
        ));
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    return Err("The built-in emulator installer is currently available on Windows and Linux only.".into());
    #[cfg(windows)]
    {
        emit_install_progress(
            app,
            id,
            installer.name,
            8,
            "Preparing the official installer",
        );
        let mut child = Command::new("winget")
            .args([
                "install", "--exact", "--id", installer.winget_id,
                "--accept-package-agreements", "--accept-source-agreements",
                "--disable-interactivity", "--force",
            ])
            .spawn()
            .map_err(|_| "Windows App Installer (winget) is required to install emulators. Install it from Microsoft Store, then try again.")?;
        emit_install_progress(
            app,
            id,
            installer.name,
            28,
            "Downloading from the official package source",
        );
        emit_install_progress(
            app,
            id,
            installer.name,
            68,
            "Installing and registering the application",
        );
        let result = child.wait().map_err(error)?;
        if !result.success() {
            return Err(format!(
                "{} could not be installed. Check the Windows installer prompt and try again.",
                installer.name
            ));
        }
        emit_install_progress(
            app,
            id,
            installer.name,
            88,
            "Locating the installed emulator",
        );
        if installer.id == "pcsx2" {
            if let Some(executable) = managed_pcsx2_path() {
                register_pcsx2(app, executable)?;
                emit_install_progress(app, id, installer.name, 100, "Ready to configure");
                return Ok("PCSX2 was installed and added to OpenRetro. Add your legally obtained PlayStation 2 BIOS in the game configuration before playing.".into());
            }
            return Err("PCSX2 was installed, but pcsx2-qt.exe was not found yet. Restart OpenRetro, then use Detect installed.".into());
        }
        emit_install_progress(app, id, installer.name, 100, "Installation complete");
        Ok(format!(
            "{} was installed. Choose Detect installed to add it to OpenRetro.",
            installer.name
        ))
    }
}
fn copy_directory(source: &std::path::Path, destination: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(destination).map_err(error)?;
    for entry in std::fs::read_dir(source).map_err(error)? {
        let entry = entry.map_err(error)?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        if source_path.is_dir() {
            copy_directory(&source_path, &destination_path)?;
        } else {
            std::fs::copy(&source_path, &destination_path).map_err(error)?;
        }
    }
    Ok(())
}
/// Copies a newer runtime over the installed one. The installed folder also
/// holds the first player's saves, states, screenshots and BIOS, so nothing
/// is deleted. The manifest goes last: an interrupted copy is retried on the
/// next launch instead of being taken for an up-to-date runtime.
fn update_runtime(bundled: &std::path::Path, runtime: &std::path::Path) -> Result<()> {
    let manifest = runtime.join("runtime-manifest.json");
    if manifest.is_file() {
        std::fs::remove_file(&manifest).map_err(error)?;
    }
    std::fs::create_dir_all(runtime).map_err(error)?;
    for entry in std::fs::read_dir(bundled).map_err(error)? {
        let entry = entry.map_err(error)?;
        let (source, destination) = (entry.path(), runtime.join(entry.file_name()));
        if source.is_dir() {
            copy_directory(&source, &destination)?;
        } else if entry.file_name() != "runtime-manifest.json" {
            std::fs::copy(&source, &destination).map_err(error)?;
        }
    }
    std::fs::copy(bundled.join("runtime-manifest.json"), &manifest).map_err(error)?;
    Ok(())
}
/// The runtime's executable inside its folder.
pub(crate) const RUNTIME_BINARY: &str = if cfg!(windows) { "retroarch.exe" } else { "retroarch" };
pub(crate) fn install_bundled_retroarch(app: &tauri::AppHandle) -> Result<std::path::PathBuf> {
    // Startup and a game launch may both get here; one copy runs at a time.
    static COPYING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _copying = COPYING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let runtime = app
        .path()
        .app_data_dir()
        .map_err(error)?
        .join("runtime")
        .join("retroarch");
    let executable = runtime.join(RUNTIME_BINARY);
    let bundled = app
        .path()
        .resource_dir()
        .map_err(error)?
        .join("runtime")
        .join("retroarch");
    if executable.is_file() && !bundled.join(RUNTIME_BINARY).is_file() {
        return Ok(executable);
    }
    if !bundled.join(RUNTIME_BINARY).is_file()
        || !bundled.join("runtime-manifest.json").is_file()
    {
        return Err("O OpenRetro Runtime não está presente nesta build. Execute npm run build:runtime (Windows) ou npm run build:runtime:linux antes de empacotar o aplicativo.".into());
    }
    let bundled_manifest = std::fs::read(bundled.join("runtime-manifest.json")).map_err(error)?;
    if executable.is_file()
        && std::fs::read(runtime.join("runtime-manifest.json"))
            .is_ok_and(|installed| installed == bundled_manifest)
    {
        return Ok(executable);
    }
    update_runtime(&bundled, &runtime)?;
    if executable.is_file() {
        Ok(executable)
    } else {
        Err("OpenRetro could not prepare its bundled RetroArch runtime.".into())
    }
}
fn emit_install_progress(app: &tauri::AppHandle, id: &str, name: &str, progress: u8, stage: &str) {
    let _ = app.emit(
        "emulator-install-progress",
        serde_json::json!({
            "id": id,
            "name": name,
            "progress": progress,
            "stage": stage,
        }),
    );
}
#[cfg(windows)]
fn managed_retroarch_path() -> Option<std::path::PathBuf> {
    let standalone = std::path::PathBuf::from(r"C:\RetroArch-Win64\retroarch.exe");
    if standalone.is_file() {
        return Some(standalone);
    }
    let mut roots = Vec::new();
    if let Some(program_files) = std::env::var_os("ProgramFiles") {
        roots.push(std::path::PathBuf::from(program_files));
    }
    if let Some(program_files) = std::env::var_os("ProgramW6432") {
        roots.push(std::path::PathBuf::from(program_files));
    }
    if let Some(program_files_x86) = std::env::var_os("ProgramFiles(x86)") {
        roots.push(std::path::PathBuf::from(program_files_x86));
    }
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        let local = std::path::PathBuf::from(local_app_data);
        roots.push(local.join("Programs"));
        roots.push(local);
    }
    roots
        .into_iter()
        .map(|root| root.join("RetroArch").join("retroarch.exe"))
        .find(|path| path.is_file())
        .or_else(|| {
            Command::new("where")
                .arg("retroarch.exe")
                .output()
                .ok()
                .filter(|output| output.status.success())
                .and_then(|output| String::from_utf8(output.stdout).ok())
                .and_then(|paths| {
                    paths
                        .lines()
                        .map(std::path::PathBuf::from)
                        .find(|path| path.is_file())
                })
        })
        .or_else(|| {
            let root = std::env::var_os("LOCALAPPDATA")
                .map(std::path::PathBuf::from)?
                .join("Microsoft")
                .join("WinGet")
                .join("Packages");
            std::fs::read_dir(root)
                .ok()?
                .filter_map(std::result::Result::ok)
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("Libretro.RetroArch")
                })
                .flat_map(|entry| {
                    let root = entry.path();
                    let nested = std::fs::read_dir(&root)
                        .ok()
                        .into_iter()
                        .flatten()
                        .filter_map(std::result::Result::ok)
                        .map(|entry| entry.path().join("retroarch.exe"));
                    std::iter::once(root.join("retroarch.exe")).chain(nested)
                })
                .find(|path| path.is_file())
        })
}
#[cfg(windows)]
fn managed_pcsx2_path() -> Option<std::path::PathBuf> {
    let mut roots = Vec::new();
    for key in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(key) {
            roots.push(std::path::PathBuf::from(root));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        roots.push(std::path::PathBuf::from(local).join("Programs"));
    }
    roots
        .into_iter()
        .map(|root| root.join("PCSX2").join("pcsx2-qt.exe"))
        .find(|path| path.is_file())
        .or_else(|| {
            Command::new("where")
                .arg("pcsx2-qt.exe")
                .output()
                .ok()
                .filter(|output| output.status.success())
                .and_then(|output| String::from_utf8(output.stdout).ok())
                .and_then(|paths| {
                    paths
                        .lines()
                        .map(std::path::PathBuf::from)
                        .find(|path| path.is_file())
                })
        })
}
fn register_retroarch(app: &tauri::AppHandle, executable: std::path::PathBuf) -> Result<()> {
    let emulator = Emulator {
        id: "openretro-retroarch".into(),
        name: "OpenRetro Runtime".into(),
        executable_path: filesystem::executable(&executable.to_string_lossy())?
            .to_string_lossy()
            .into_owned(),
        supported_platforms: INSTALLERS[0]
            .platforms
            .iter()
            .map(|platform| (*platform).into())
            .collect(),
        version: None,
        default_platforms: INSTALLERS[0]
            .platforms
            .iter()
            .map(|platform| (*platform).into())
            .collect(),
    };
    let database = app.state::<Database>();
    let mut conn = database.0.lock().map_err(error)?;
    let transaction = conn.transaction().map_err(error)?;
    for mut other in database::emulators(&transaction)? {
        if other.id != emulator.id {
            other
                .default_platforms
                .retain(|platform| !emulator.default_platforms.contains(platform));
            transaction
                .execute(
                    "UPDATE emulators SET data=?1 WHERE id=?2",
                    params![serde_json::to_string(&other).map_err(error)?, other.id],
                )
                .map_err(error)?;
        }
    }
    transaction.execute("INSERT INTO emulators(id,data) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data", params![emulator.id, serde_json::to_string(&emulator).map_err(error)?]).map_err(error)?;
    transaction.commit().map_err(error)
}
/// Runtimes registered before a console was added to the runtime gain it at
/// startup. It only becomes their default when no other emulator claims it.
pub fn sync_runtime_platforms(db: &Database) -> Result<()> {
    let mut conn = db.0.lock().map_err(error)?;
    let transaction = conn.transaction().map_err(error)?;
    let emulators = database::emulators(&transaction)?;
    let Some(mut runtime) = emulators.iter().find(|e| e.id == "openretro-retroarch").cloned() else {
        return Ok(());
    };
    let mut changed = false;
    for platform in INSTALLERS[0].platforms {
        let platform = (*platform).to_string();
        if !runtime.supported_platforms.contains(&platform) {
            runtime.supported_platforms.push(platform.clone());
            changed = true;
            if !emulators.iter().any(|e| e.default_platforms.contains(&platform)) {
                runtime.default_platforms.push(platform);
            }
        }
    }
    if changed {
        transaction
            .execute(
                "UPDATE emulators SET data=?1 WHERE id=?2",
                params![serde_json::to_string(&runtime).map_err(error)?, runtime.id],
            )
            .map_err(error)?;
    }
    transaction.commit().map_err(error)
}
/// Installs, updates and registers the bundled runtime when OpenRetro starts,
/// so every console works without visiting Emulators. A registered runtime
/// keeps the defaults its player chose.
pub fn ensure_runtime(app: &tauri::AppHandle) -> Result<()> {
    let executable = install_bundled_retroarch(app)?;
    let registered = {
        let database = app.state::<Database>();
        let conn = database.0.lock().map_err(error)?;
        database::emulators(&conn)?
            .iter()
            .any(|emulator| emulator.id == "openretro-retroarch")
    };
    if !registered {
        register_retroarch(app, executable)?;
        let _ = app.emit("emulators-changed", ());
    }
    Ok(())
}
/// PS3 games always have an emulator: RPCS3 installs itself on the first
/// launch, so it is registered before its files exist.
#[cfg(any(windows, target_os = "linux"))]
pub fn register_rpcs3(db: &Database, data: &std::path::Path) -> Result<()> {
    let emulator = Emulator {
        id: crate::launcher::rpcs3::EMULATOR_ID.into(),
        name: "PlayStation 3 (RPCS3)".into(),
        executable_path: crate::launcher::rpcs3::executable(&data.join("rpcs3"))
            .to_string_lossy()
            .into_owned(),
        supported_platforms: vec!["ps3".into()],
        version: None,
        default_platforms: vec!["ps3".into()],
    };
    db.0.lock().map_err(error)?.execute("INSERT INTO emulators(id,data) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data", params![emulator.id, serde_json::to_string(&emulator).map_err(error)?]).map_err(error)?;
    Ok(())
}
/// The tested PCSX2 release for Linux, as its official AppImage.
#[cfg(target_os = "linux")]
const PCSX2_APPIMAGE: &str = "https://github.com/PCSX2/pcsx2/releases/download/v2.2.0/pcsx2-v2.2.0-linux-appimage-x64-Qt.AppImage";
#[cfg(target_os = "linux")]
const PCSX2_SHA256: &str = "188cd6a7db7dab8dd509b744f5f02f7dc5746f9d637303b08063f46a779967ab";

/// Downloads the pinned PCSX2 AppImage, checks it and extracts it into
/// OpenRetro's data folder, as winget installs it on Windows.
#[cfg(target_os = "linux")]
fn install_pcsx2_appimage(app: &tauri::AppHandle, id: &str, name: &str) -> Result<std::path::PathBuf> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let directory = app.path().app_data_dir().map_err(error)?.join("emulators").join("pcsx2");
    std::fs::create_dir_all(&directory).map_err(error)?;
    emit_install_progress(app, id, name, 8, "Downloading from the official release");
    let mut response = reqwest::blocking::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(20))
        .timeout(std::time::Duration::from_secs(20 * 60))
        .build()
        .map_err(error)?
        .get(PCSX2_APPIMAGE)
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|_| "Could not download PCSX2. Check your connection and try again.".to_string())?;
    let archive = directory.join("pcsx2.AppImage");
    let mut file = std::fs::File::create(&archive).map_err(error)?;
    let (mut hasher, mut buffer, mut total) = (Sha256::new(), vec![0u8; 1 << 20], 0u64);
    loop {
        let count = response.read(&mut buffer).map_err(|_| "The PCSX2 download was interrupted. Try again.".to_string())?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > 200 << 20 {
            drop(file);
            let _ = std::fs::remove_file(&archive);
            return Err("The PCSX2 download is unexpectedly large.".into());
        }
        hasher.update(&buffer[..count]);
        std::io::Write::write_all(&mut file, &buffer[..count]).map_err(error)?;
    }
    drop(file);
    if format!("{:x}", hasher.finalize()) != PCSX2_SHA256 {
        let _ = std::fs::remove_file(&archive);
        return Err("The PCSX2 download arrived damaged. Try again.".into());
    }
    emit_install_progress(app, id, name, 68, "Installing and registering the application");
    let extracted = crate::launcher::appimage::extract(&archive, &directory);
    let _ = std::fs::remove_file(&archive);
    extracted.map_err(|e| format!("PCSX2 could not be installed: {e}"))
}

#[cfg(any(windows, target_os = "linux"))]
fn register_pcsx2(app: &tauri::AppHandle, executable: std::path::PathBuf) -> Result<()> {
    let emulator = Emulator {
        id: "openretro-pcsx2".into(),
        name: "PCSX2".into(),
        executable_path: filesystem::executable(&executable.to_string_lossy())?
            .to_string_lossy()
            .into_owned(),
        supported_platforms: vec!["ps2".into()],
        version: None,
        default_platforms: vec!["ps2".into()],
    };
    let database = app.state::<Database>();
    let mut conn = database.0.lock().map_err(error)?;
    let transaction = conn.transaction().map_err(error)?;
    for mut other in database::emulators(&transaction)? {
        if other.id != emulator.id {
            other.default_platforms.retain(|platform| platform != "ps2");
            transaction
                .execute(
                    "UPDATE emulators SET data=?1 WHERE id=?2",
                    params![serde_json::to_string(&other).map_err(error)?, other.id],
                )
                .map_err(error)?;
        }
    }
    transaction.execute("INSERT INTO emulators(id,data) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data", params![emulator.id, serde_json::to_string(&emulator).map_err(error)?]).map_err(error)?;
    transaction.commit().map_err(error)
}
#[tauri::command]
pub async fn inspect_game(path: String) -> Result<ImportCandidate> {
    tauri::async_runtime::spawn_blocking(move || filesystem::inspect(&path))
        .await
        .map_err(error)?
}
#[tauri::command]
pub async fn inspect_game_folder(path: String) -> Result<Vec<ImportCandidate>> {
    tauri::async_runtime::spawn_blocking(move || filesystem::inspect_folder(&path))
        .await
        .map_err(error)?
}
#[tauri::command(async)]
pub fn file_exists(path: String) -> bool {
    filesystem::canonical_file(&path).is_ok()
}
#[tauri::command]
pub async fn add_game(
    app: tauri::AppHandle,
    game: GameMetadata,
    candidate: ImportCandidate,
) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let inspected = filesystem::reuse_inspected(&candidate)?;
        insert_library_game(&app, game, inspected)
    }).await.map_err(error)?
}
/// Adds a file the backend has just inspected itself, without hashing it again.
pub fn insert_library_game(
    app: &tauri::AppHandle,
    game: GameMetadata,
    inspected: ImportCandidate,
) -> Result<()> {
    if !inspected.platform_ids.contains(&game.platform_id) {
        return Err("The selected platform does not match this file extension.".into());
    }
    if game.title.trim().is_empty() {
        return Err("Give this game a title before importing it.".into());
    }
    let db = app.state::<Database>();
    let mut conn = db.0.lock().map_err(error)?;
    let tx = conn.transaction().map_err(error)?;
    let duplicate: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM library_items WHERE sha256=?1)",
            [&inspected.sha256],
            |r| r.get(0),
        )
        .map_err(error)?;
    if duplicate {
        return Err("This file is already in your library.".into());
    }
    let item_id = uuid::Uuid::new_v4().to_string();
    tx.execute("INSERT INTO games(id,metadata) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET metadata=excluded.metadata",params![game.id,serde_json::to_string(&game).map_err(error)?]).map_err(error)?;
    tx.execute("INSERT INTO library_items(id,game_id,platform_id,source_provider,source_path,added_at,sha256) VALUES(?1,?2,?3,'local',?4,?5,?6)",params![item_id,game.id,game.platform_id,inspected.path,chrono::Utc::now().to_rfc3339(),inspected.sha256]).map_err(error)?;
    if game.platform_id == "switch" {
        use_bundled_switch_emulator(&tx, &item_id, &inspected.path)?;
    }
    tx.commit().map_err(error)?;
    log::info!("Imported game {}", game.id);
    Ok(())
}
/// The yuzu-style emulator sitting in a game's folder or above it, as a
/// portable install keeps its games inside its own storage.
fn bundled_switch_emulator(game: &std::path::Path) -> Option<std::path::PathBuf> {
    const NAMES: [&str; 7] = ["yuzu", "eden", "citron", "suyu", "sudachi", "torzu", "ryujinx"];
    let in_folder = |dir: &std::path::Path| {
        let mut found: Vec<_> = std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .filter(|entry| entry.path().is_file())
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                name.ends_with(".exe")
                    && !name.contains("cmd")
                    && NAMES.iter().any(|prefix| name.starts_with(prefix))
            })
            .map(|entry| entry.path())
            .collect();
        // yuzu.exe before yuzu_ea.exe.
        found.sort_by_key(|path| path.as_os_str().len());
        found.into_iter().next()
    };
    game.ancestors().skip(1).take(8).find_map(|dir| {
        // Packaged games keep the emulator in an `emu` folder next to `data`.
        in_folder(dir).or_else(|| {
            std::fs::read_dir(dir).ok()?.flatten().filter(|entry| {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                ["emu", "emulator", "emulador"].contains(&name.as_str()) && entry.path().is_dir()
            }).find_map(|entry| in_folder(&entry.path()))
        })
    })
}
/// A game inside a portable emulator plays with that emulator: it is
/// registered (once) and chosen for the game.
fn use_bundled_switch_emulator(
    tx: &rusqlite::Connection,
    item_id: &str,
    game_path: &str,
) -> Result<()> {
    let Some(exe) = bundled_switch_emulator(std::path::Path::new(game_path)) else {
        return Ok(());
    };
    let Ok(exe) = filesystem::executable(&exe.to_string_lossy()) else {
        return Ok(());
    };
    let path = exe.to_string_lossy().into_owned();
    let digest = <sha2::Sha256 as sha2::Digest>::digest(path.to_lowercase().as_bytes());
    let id = format!("switch-{}", &format!("{digest:x}")[..12]);
    let folder = exe
        .parent()
        .and_then(|dir| dir.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let emulator = Emulator {
        id: id.clone(),
        name: format!(
            "{} ({folder})",
            exe.file_stem().unwrap_or_default().to_string_lossy()
        ),
        executable_path: path,
        supported_platforms: vec!["switch".into()],
        version: None,
        default_platforms: vec![],
    };
    tx.execute("INSERT INTO emulators(id,data) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data",params![emulator.id,serde_json::to_string(&emulator).map_err(error)?]).map_err(error)?;
    tx.execute("UPDATE library_items SET emulator_id=?1 WHERE id=?2", params![id, item_id]).map_err(error)?;
    Ok(())
}
/// Switch games that lost their emulator (it was removed, or never registered)
/// take the one in their own folder again.
pub fn heal_switch_emulators(db: &Database) {
    let Ok(conn) = db.0.lock() else { return };
    let orphans: Vec<(String, String)> = conn
        .prepare(
            "SELECT id, source_path FROM library_items WHERE platform_id='switch' AND (emulator_id IS NULL OR emulator_id NOT IN (SELECT id FROM emulators))",
        )
        .and_then(|mut statement| {
            statement
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
        .unwrap_or_default();
    for (item, path) in orphans {
        if let Err(message) = use_bundled_switch_emulator(&conn, &item, &path) {
            log::warn!("Could not restore the emulator of a Switch game: {message}");
        }
    }
}
/// Adds the other files of a game (a Switch update or DLC) to the library
/// entry the file with `sha256` created.
pub fn add_launch_files(app: &tauri::AppHandle, sha256: &str, paths: &[String]) -> Result<()> {
    let db = app.state::<Database>();
    let conn = db.0.lock().map_err(error)?;
    let item: String = conn
        .query_row("SELECT id FROM library_items WHERE sha256=?1", [sha256], |r| r.get(0))
        .map_err(error)?;
    for path in paths {
        conn.execute(
            "INSERT OR IGNORE INTO launch_files(library_item_id,path) VALUES(?1,?2)",
            params![item, path],
        )
        .map_err(error)?;
    }
    Ok(())
}
/// What deleting a game's files removes: the whole folder of the OpenRetro
/// download it came from (archive, extracted files and all), unless another
/// library game came from the same download; otherwise just the game file.
struct Removal {
    path: std::path::PathBuf,
    /// The download whose folder goes, so its entry leaves Downloads too.
    job: Option<String>,
}

fn removal(conn: &rusqlite::Connection, id: &str) -> Result<Removal> {
    let source: String = conn
        .query_row("SELECT source_path FROM library_items WHERE id=?1", [id], |r| r.get(0))
        .map_err(|_| "This game is no longer in your library.".to_string())?;
    let file = std::fs::canonicalize(&source)
        .map_err(|_| "The game file could not be found to delete it.".to_string())?;
    if !file.is_file() {
        return Err("The game path is not a file.".into());
    }
    let mut stmt = conn
        .prepare("SELECT id, json_extract(data,'$.directory') FROM download_jobs")
        .map_err(error)?;
    let jobs = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?;
    let mut others = conn
        .prepare("SELECT source_path FROM library_items WHERE id<>?1")
        .map_err(error)?;
    let others = others
        .query_map([id], |r| r.get::<_, String>(0))
        .map_err(error)?
        .filter_map(|path| std::fs::canonicalize(path.ok()?).ok())
        .collect::<Vec<_>>();
    for (job, directory) in jobs {
        let Some(directory) = directory.and_then(|d| std::fs::canonicalize(d).ok()) else {
            continue;
        };
        if file.starts_with(&directory) && directory.is_dir() {
            if others.iter().any(|other| other.starts_with(&directory)) {
                break;
            }
            return Ok(Removal { path: directory, job: Some(job) });
        }
    }
    Ok(Removal { path: file, job: None })
}

fn disk_size(path: &std::path::Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::read_dir(path)
            .map(|entries| entries.flatten().map(|entry| disk_size(&entry.path())).sum())
            .unwrap_or(0),
        Ok(meta) => meta.len(),
        Err(_) => 0,
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRemoval {
    /// What deleting the files removes, or None when the file is already gone.
    path: Option<String>,
    /// The game came from an OpenRetro download, so its whole folder goes.
    downloaded: bool,
    bytes: u64,
}

/// What removing a game with its files would delete, for the confirmation.
#[tauri::command(async)]
pub fn game_removal(id: String, db: State<Database>) -> Result<GameRemoval> {
    let conn = db.read()?;
    Ok(match removal(&conn, &id) {
        Ok(removal) => GameRemoval {
            bytes: disk_size(&removal.path),
            downloaded: removal.job.is_some(),
            path: Some(removal.path.to_string_lossy().trim_start_matches(r"\\?\").to_string()),
        },
        Err(_) => GameRemoval { path: None, downloaded: false, bytes: 0 },
    })
}

#[tauri::command(async)]
pub fn remove_game(
    app: tauri::AppHandle,
    id: String,
    delete_file: bool,
    db: State<Database>,
) -> Result<()> {
    let conn = db.0.lock().map_err(error)?;
    let active: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM play_sessions WHERE library_item_id=?1 AND finished_at IS NULL)", [&id], |r| r.get(0)).map_err(error)?;
    if active {
        return Err("Close the running game before removing it from your library.".into());
    }
    let target = if delete_file {
        Some(removal(&conn, &id)?)
    } else {
        conn.query_row("SELECT 1 FROM library_items WHERE id=?1", [&id], |_| Ok(()))
            .map_err(|_| "This game is no longer in your library.".to_string())?;
        None
    };
    drop(conn);
    if let Some(target) = &target {
        if target.job.is_some() {
            std::fs::remove_dir_all(&target.path)
        } else {
            std::fs::remove_file(&target.path)
        }
        .map_err(|_| "Os arquivos do jogo não puderam ser apagados. Feche programas que possam estar usando-os e tente de novo.".to_string())?;
    }
    // Modified copies are OpenRetro's own files; they go with the game.
    crate::mods::forget_library_item(&app, &id)?;
    let conn = db.0.lock().map_err(error)?;
    // Recommendations learn from it; failing to note it never blocks the removal.
    if let Err(e) = crate::recommendations::record_removal(&conn, &id) {
        log::warn!("Could not note the removal for recommendations: {e}");
    }
    conn.execute("DELETE FROM library_items WHERE id=?1", [id])
        .map_err(error)?;
    if let Some(job) = target.and_then(|target| target.job) {
        conn.execute("DELETE FROM download_jobs WHERE id=?1", [job])
            .map_err(error)?;
    }
    Ok(())
}
#[tauri::command(async)]
pub fn set_favorite(id: String, favorite: bool, db: State<Database>) -> Result<()> {
    let conn = db.0.lock().map_err(error)?;
    conn.execute(
        "UPDATE library_items SET favorite=?1 WHERE id=?2",
        params![favorite, id],
    )
    .map_err(error)?;
    Ok(())
}
#[tauri::command(async)]
pub fn configure_game(
    id: String,
    emulator_id: Option<String>,
    bios_path: Option<String>,
    runtime_args: Vec<String>,
    db: State<Database>,
) -> Result<()> {
    if let Some(path) = &bios_path {
        filesystem::canonical_file(path)?;
    }
    if runtime_args.len() > 64
        || runtime_args
            .iter()
            .any(|a| a.contains('\0') || a.len() > 4096)
    {
        return Err("Launch arguments exceed the allowed size.".into());
    }
    db.0.lock()
        .map_err(error)?
        .execute(
            "UPDATE library_items SET emulator_id=?1,bios_path=?2,runtime_args=?3 WHERE id=?4",
            params![
                emulator_id,
                bios_path,
                serde_json::to_string(&runtime_args).map_err(error)?,
                id
            ],
        )
        .map_err(error)?;
    Ok(())
}
#[tauri::command]
pub async fn relocate_game(
    app: tauri::AppHandle,
    id: String,
    candidate: ImportCandidate,
) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let inspected = filesystem::inspect(&candidate.path)?;
        let db = app.state::<Database>();
        let conn = db.0.lock().map_err(error)?;
        let platform: String = conn
            .query_row(
                "SELECT platform_id FROM library_items WHERE id=?1",
                [&id],
                |r| r.get(0),
            )
            .map_err(error)?;
        if !inspected.platform_ids.contains(&platform) {
            return Err("Choose a file compatible with this game's platform.".into());
        }
        conn.execute(
            "UPDATE library_items SET source_path=?1,sha256=?2 WHERE id=?3",
            params![inspected.path, inspected.sha256, id],
        )
        .map_err(error)?;
        Ok(())
    })
    .await
    .map_err(error)?
}
#[tauri::command]
pub async fn verify_game(app: tauri::AppHandle, id: String) -> Result<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        let db = app.state::<Database>();
        let (path, expected): (String, String) =
            db.0.lock()
                .map_err(error)?
                .query_row(
                    "SELECT source_path,sha256 FROM library_items WHERE id=?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(error)?;
        Ok(filesystem::hash(&filesystem::canonical_file(&path)?)? == expected)
    })
    .await
    .map_err(error)?
}
#[tauri::command(async)]
pub fn save_emulator(mut emulator: Emulator, db: State<Database>) -> Result<()> {
    emulator.executable_path = filesystem::executable(&emulator.executable_path)?
        .to_string_lossy()
        .into_owned();
    if emulator.name.trim().is_empty() || emulator.supported_platforms.is_empty() {
        return Err("Name the emulator and select at least one supported platform.".into());
    }
    if emulator
        .default_platforms
        .iter()
        .any(|p| !emulator.supported_platforms.contains(p))
    {
        return Err("Defaults must be supported platforms.".into());
    }
    let mut conn = db.0.lock().map_err(error)?;
    let tx = conn.transaction().map_err(error)?;
    for mut other in database::emulators(&tx)? {
        if other.id == emulator.id {
            continue;
        }
        other
            .default_platforms
            .retain(|p| !emulator.default_platforms.contains(p));
        tx.execute(
            "UPDATE emulators SET data=?1 WHERE id=?2",
            params![serde_json::to_string(&other).map_err(error)?, other.id],
        )
        .map_err(error)?;
    }
    tx.execute("INSERT INTO emulators(id,data) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data",params![emulator.id,serde_json::to_string(&emulator).map_err(error)?]).map_err(error)?;
    tx.commit().map_err(error)?;
    Ok(())
}
#[tauri::command(async)]
pub fn remove_emulator(id: String, db: State<Database>) -> Result<()> {
    db.0.lock()
        .map_err(error)?
        .execute("DELETE FROM emulators WHERE id=?1", [id])
        .map_err(error)?;
    Ok(())
}
#[tauri::command(async)]
pub fn test_emulator(id: String, db: State<Database>) -> Result<String> {
    let list = database::emulators(&*db.0.lock().map_err(error)?)?;
    let emulator = list
        .iter()
        .find(|e| e.id == id)
        .ok_or("This emulator is no longer configured.")?;
    filesystem::executable(&emulator.executable_path)?;
    Ok("Executable found and permissions validated. Launch a game to verify platform compatibility.".into())
}
/// A file a game can start from: the entry's own, or one the player added.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchFile {
    pub path: String,
    /// The library entry's own file; it cannot be removed.
    pub original: bool,
    pub exists: bool,
}
#[tauri::command(async)]
pub fn list_launch_files(item_id: String, db: State<Database>) -> Result<Vec<LaunchFile>> {
    let conn = db.read()?;
    let source: String = conn
        .query_row(
            "SELECT source_path FROM library_items WHERE id=?1",
            [&item_id],
            |r| r.get(0),
        )
        .map_err(|_| "This game is no longer in your library.".to_string())?;
    let mut files = vec![LaunchFile {
        exists: std::path::Path::new(&source).is_file(),
        path: source,
        original: true,
    }];
    let mut statement = conn
        .prepare("SELECT path FROM launch_files WHERE library_item_id=?1 ORDER BY id")
        .map_err(error)?;
    let extra = statement
        .query_map([&item_id], |r| r.get::<_, String>(0))
        .map_err(error)?;
    for path in extra {
        let path = path.map_err(error)?;
        files.push(LaunchFile {
            exists: std::path::Path::new(&path).is_file(),
            path,
            original: false,
        });
    }
    Ok(files)
}
#[tauri::command(async)]
pub fn add_launch_file(item_id: String, path: String, db: State<Database>) -> Result<()> {
    let file = filesystem::canonical_file(&path)?;
    let platform: String = {
        let conn = db.read()?;
        conn.query_row(
            "SELECT platform_id FROM library_items WHERE id=?1",
            [&item_id],
            |r| r.get(0),
        )
        .map_err(|_| "This game is no longer in your library.".to_string())?
    };
    if !filesystem::platform_ids_for_file(&file).contains(&platform) {
        return Err("Este arquivo não é de um jogo deste console.".into());
    }
    db.0.lock()
        .map_err(error)?
        .execute(
            "INSERT OR IGNORE INTO launch_files(library_item_id,path) VALUES(?1,?2)",
            params![item_id, file.to_string_lossy()],
        )
        .map_err(error)?;
    Ok(())
}
#[tauri::command(async)]
pub fn remove_launch_file(item_id: String, path: String, db: State<Database>) -> Result<()> {
    db.0.lock()
        .map_err(error)?
        .execute(
            "DELETE FROM launch_files WHERE library_item_id=?1 AND path=?2",
            params![item_id, path],
        )
        .map_err(error)?;
    Ok(())
}
/// The launcher Flatpak exports for an emulator installed from Flathub, which
/// passes its arguments (the game) to the sandboxed app.
fn flatpak_export(bin: &str) -> Option<std::path::PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let app = match bin {
        "retroarch" => "org.libretro.RetroArch",
        "pcsx2-qt" => "net.pcsx2.PCSX2",
        "mgba" => "io.mgba.mGBA",
        "duckstation-qt" => "org.duckstation.DuckStation",
        "ppsspp" => "org.ppsspp.PPSSPP",
        "snes9x" => "com.snes9x.Snes9x",
        "melonDS" => "net.kuribo64.melonDS",
        "ryujinx" => "io.github.ryubing.Ryujinx",
        _ => return None,
    };
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    [Some(std::path::PathBuf::from("/var/lib/flatpak")), home.map(|h| h.join(".local/share/flatpak"))]
        .into_iter()
        .flatten()
        .map(|root| root.join("exports/bin").join(app))
        .find(|path| path.is_file())
}
#[tauri::command(async)]
pub fn detect_emulators() -> Vec<Emulator> {
    let mut detected = Vec::new();
    #[cfg(windows)]
    if let Some(path) = managed_retroarch_path() {
        detected.push(Emulator {
            id: "detected-retroarch".into(),
            name: "RetroArch".into(),
            executable_path: path.to_string_lossy().into_owned(),
            supported_platforms: INSTALLERS[0]
                .platforms
                .iter()
                .map(|platform| (*platform).into())
                .collect(),
            version: None,
            default_platforms: vec![],
        });
    }
    #[cfg(windows)]
    if let Some(path) = managed_pcsx2_path() {
        detected.push(Emulator {
            id: "detected-pcsx2".into(),
            name: "PCSX2".into(),
            executable_path: path.to_string_lossy().into_owned(),
            supported_platforms: vec!["ps2".into()],
            version: None,
            default_platforms: vec![],
        });
    }
    let specs = [
        (
            "retroarch",
            "RetroArch",
            vec![
                "nes", "snes", "n64", "gb", "gbc", "gba", "nds", "sms", "genesis", "gg", "psx",
                "psp", "arcade", "dos",
            ],
        ),
        ("pcsx2-qt", "PCSX2", vec!["ps2"]),
        ("mgba", "mGBA", vec!["gb", "gbc", "gba"]),
        ("duckstation-qt", "DuckStation", vec!["psx"]),
        ("ppsspp", "PPSSPP", vec!["psp"]),
        ("snes9x", "Snes9x", vec!["snes"]),
        ("fceux", "FCEUX", vec!["nes"]),
        ("melonDS", "melonDS", vec!["nds"]),
        ("ryujinx", "Ryujinx", vec!["switch"]),
        ("eden", "Eden", vec!["switch"]),
        ("citron", "Citron", vec!["switch"]),
        ("yuzu", "yuzu", vec!["switch"]),
    ];
    let paths = std::env::var_os("PATH").unwrap_or_default();
    detected.extend(
        specs
            .iter()
            // Windows finds these two through their installers' own folders.
            .filter(|(bin, _, _)| !cfg!(windows) || !["retroarch", "pcsx2-qt"].contains(bin))
            .filter_map(|(bin, name, platforms)| {
                let path = std::env::split_paths(&paths)
                    .map(|dir| dir.join(format!("{bin}{}", std::env::consts::EXE_SUFFIX)))
                    .find(|p| p.is_file())
                    .or_else(|| flatpak_export(bin))?;
                Some(Emulator {
                    id: format!("detected-{bin}"),
                    name: name.to_string(),
                    executable_path: path.to_string_lossy().into_owned(),
                    supported_platforms: platforms.iter().map(|s| s.to_string()).collect(),
                    version: None,
                    default_platforms: vec![],
                })
            })
            .collect::<Vec<_>>(),
    );
    detected
}
#[tauri::command(async)]
pub fn get_settings(db: State<Database>) -> Result<serde_json::Value> {
    let conn = db.read()?;
    let raw: std::result::Result<String, _> =
        conn.query_row("SELECT value FROM settings WHERE key='app'", [], |r| {
            r.get(0)
        });
    match raw {
        Ok(s) => serde_json::from_str(&s).map_err(error),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(
            serde_json::json!({"theme":"dark","density":"comfortable","animations":true,"language":"en","downloadDirectory":"","concurrentDownloads":2,"bandwidthLimit":0,"developerMode":false}),
        ),
        Err(e) => Err(error(e)),
    }
}
/// Party video is 720p unless the player chose 1080p.
pub fn apply_party_resolution(settings: &serde_json::Value) {
    crate::remote_play::video::set_full_hd(settings["partyResolution"] == "1080p");
}
pub fn apply_saved_party_resolution(db: &Database) {
    let saved = db.0.lock().ok().and_then(|conn| {
        conn.query_row("SELECT value FROM settings WHERE key='app'", [], |r| r.get::<_, String>(0)).ok()
    });
    if let Some(settings) = saved.and_then(|raw| serde_json::from_str(&raw).ok()) {
        apply_party_resolution(&settings);
    }
}
#[tauri::command(async)]
pub fn save_settings(settings: serde_json::Value, db: State<Database>) -> Result<()> {
    apply_party_resolution(&settings);
    db.0.lock().map_err(error)?.execute("INSERT INTO settings(key,value) VALUES('app',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[settings.to_string()]).map_err(error)?;
    Ok(())
}
#[tauri::command]
pub fn app_paths(app: tauri::AppHandle) -> Result<serde_json::Value> {
    Ok(
        serde_json::json!({"database":app.path().app_data_dir().map_err(error)?.join("openretro.sqlite"),"cache":app.path().app_cache_dir().map_err(error)?,"logs":app.path().app_log_dir().map_err(error)?}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_inside_a_portable_yuzu_plays_with_that_yuzu() {
        let root = std::env::temp_dir().join(format!("openretro-yuzu-{}", uuid::Uuid::new_v4()));
        let registered = root.join("user/nand/user/Contents/registered");
        std::fs::create_dir_all(&registered).unwrap();
        for name in ["yuzu_ea.exe", "yuzu.exe", "yuzu-cmd.exe", "unins000.exe"] {
            std::fs::write(root.join(name), b"").unwrap();
        }
        let game = registered.join("450a70da.nca");
        std::fs::write(&game, b"").unwrap();
        assert_eq!(bundled_switch_emulator(&game), Some(root.join("yuzu.exe")));
        let elsewhere = std::env::temp_dir().join(format!("openretro-alone-{}.nsp", uuid::Uuid::new_v4()));
        assert_eq!(bundled_switch_emulator(&elsewhere), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_game_next_to_an_emu_folder_plays_with_its_ryujinx() {
        let root = std::env::temp_dir().join(format!("openretro-ryu-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("emu")).unwrap();
        std::fs::create_dir_all(root.join("data/games")).unwrap();
        std::fs::write(root.join("emu/Ryujinx.exe"), b"").unwrap();
        let game = root.join("data/games/MPS.nsp");
        std::fs::write(&game, b"").unwrap();
        assert_eq!(bundled_switch_emulator(&game), Some(root.join("emu/Ryujinx.exe")));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn removing_files_takes_the_whole_download_unless_shared() {
        let root = std::env::temp_dir().join(format!("openretro-remove-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let db = crate::database::initialize(&root.join("db.sqlite")).unwrap();
        let conn = db.0.lock().unwrap();
        let download = root.join("downloads").join("job-1");
        let extracted = download.join("extracted");
        std::fs::create_dir_all(&extracted).unwrap();
        std::fs::write(download.join("Game.zip"), "zip").unwrap();
        let add = |id: &str, path: &std::path::Path| {
            std::fs::write(path, id).unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO games(id,metadata) VALUES('g','{}')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO library_items(id,game_id,platform_id,source_provider,source_path,added_at,sha256) \
                 VALUES(?1,'g','snes','local',?2,'now',?1)",
                params![id, path.to_string_lossy()],
            )
            .unwrap();
        };
        add("a", &extracted.join("A.sfc"));
        add("loose", &root.join("Loose.sfc"));
        conn.execute(
            "INSERT INTO download_jobs(id,data) VALUES('job-1',?1)",
            [serde_json::json!({"directory": download.canonicalize().unwrap()}).to_string()],
        )
        .unwrap();
        let whole = removal(&conn, "a").unwrap();
        assert_eq!(whole.path, download.canonicalize().unwrap());
        assert_eq!(whole.job.as_deref(), Some("job-1"));
        assert_eq!(disk_size(&whole.path), 4);
        let loose = removal(&conn, "loose").unwrap();
        assert!(loose.path.ends_with("Loose.sfc") && loose.job.is_none());
        // A second game from the same download keeps the folder for it.
        add("b", &extracted.join("B.sfc"));
        let shared = removal(&conn, "a").unwrap();
        assert!(shared.path.ends_with("A.sfc") && shared.job.is_none());
        drop(conn);
        drop(db);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn runtime_updates_keep_player_saves() {
        let root = std::env::temp_dir().join(format!("openretro-runtime-{}", uuid::Uuid::new_v4()));
        let (bundled, runtime) = (root.join("bundled"), root.join("installed"));
        std::fs::create_dir_all(bundled.join("autoconfig")).unwrap();
        std::fs::write(bundled.join("retroarch.exe"), "new").unwrap();
        std::fs::write(bundled.join("autoconfig").join("pad.cfg"), "pad").unwrap();
        std::fs::write(bundled.join("runtime-manifest.json"), "r5").unwrap();
        std::fs::create_dir_all(runtime.join("saves").join("Snes9x")).unwrap();
        std::fs::write(runtime.join("retroarch.exe"), "old").unwrap();
        std::fs::write(runtime.join("runtime-manifest.json"), "r2").unwrap();
        std::fs::write(runtime.join("saves").join("Snes9x").join("Kart.srm"), "save").unwrap();

        update_runtime(&bundled, &runtime).unwrap();
        let read = |path: std::path::PathBuf| std::fs::read_to_string(path).unwrap();
        assert_eq!(read(runtime.join("retroarch.exe")), "new");
        assert_eq!(read(runtime.join("autoconfig").join("pad.cfg")), "pad");
        assert_eq!(read(runtime.join("runtime-manifest.json")), "r5");
        assert_eq!(read(runtime.join("saves").join("Snes9x").join("Kart.srm")), "save");

        // A copy that fails leaves no manifest, so the next launch retries.
        std::fs::remove_file(bundled.join("runtime-manifest.json")).unwrap();
        assert!(update_runtime(&bundled, &runtime).is_err());
        assert!(!runtime.join("runtime-manifest.json").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn existing_runtime_gains_new_consoles_without_stealing_defaults() {
        let path = std::env::temp_dir().join(format!("openretro-sync-{}.sqlite", uuid::Uuid::new_v4()));
        let db = database::initialize(&path).unwrap();
        let emulator = |id: &str, supported: &[&str], defaults: &[&str]| Emulator {
            id: id.into(),
            name: id.into(),
            executable_path: String::new(),
            supported_platforms: supported.iter().map(|p| p.to_string()).collect(),
            version: None,
            default_platforms: defaults.iter().map(|p| p.to_string()).collect(),
        };
        {
            let conn = db.0.lock().unwrap();
            for e in [
                emulator("openretro-retroarch", &["nes"], &["nes"]),
                emulator("detected-pcsx2", &["ps2"], &["ps2"]),
            ] {
                conn.execute(
                    "INSERT INTO emulators(id,data) VALUES(?1,?2)",
                    params![e.id, serde_json::to_string(&e).unwrap()],
                )
                .unwrap();
            }
        }
        sync_runtime_platforms(&db).unwrap();
        let runtime = database::emulators(&db.0.lock().unwrap())
            .unwrap()
            .into_iter()
            .find(|e| e.id == "openretro-retroarch")
            .unwrap();
        assert!(runtime.supported_platforms.contains(&"ps2".to_string()));
        assert!(!runtime.default_platforms.contains(&"ps2".to_string()));
        assert!(runtime.default_platforms.contains(&"snes".to_string()));
        drop(db);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }
}
