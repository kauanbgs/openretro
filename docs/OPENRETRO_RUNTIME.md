# OpenRetro Runtime

OpenRetro Runtime is a downstream, minimal build of RetroArch used only as the
native Libretro host. It is launched as a private child process; every visible
screen, download, update, profile and in-game action belongs to OpenRetro.
On Windows, its native video window is reparented into the main OpenRetro HWND,
resized to the client area and removed from the taskbar. Keeping the runtime in
a child process preserves crash isolation without exposing a second app window.

## Included boundary

The runtime keeps dynamic Libretro core loading, configuration files, D3D11,
OpenGL and Vulkan hardware contexts, SDL2 and Windows controller input, WASAPI
and XAudio, threading, ZIP/7z/CHD support, save data, save states, screenshots
and the command channel used by OpenRetro's in-game menu. Networking is built
only for direct-IP netplay: OpenRetro starts it with `--host` or `--connect`,
turns off lobby announcements and relay servers, and lets the host open its
port through UPnP. The remote gamepad is built so phone play can relay each
phone's buttons; OpenRetro's patches bind it to loopback and make it read every
queued packet. On Windows another patch publishes frames in shared memory
named after the runtime's process, which OpenRetro streams to phones: every
software frame from the core, and, while OpenRetro marks a phone as watching,
an asynchronous readback of GPU-drawn frames. Game-only stereo PCM is also
published through a process-specific shared-memory ring, after DSP and
resampling; OpenRetro never needs to record the Windows output device. The
build has no SSL or LAN discovery.

It excludes the RetroArch menu drivers, widgets, database, playlists, online
updater, netplay lobby and discovery, achievements, Discord, recording, streaming,
media viewers, overlays, cheats, rewind, runahead, filters, translation,
accessibility, microphone, CD handling and unused legacy Windows drivers. The
authoritative list is `runtime/retroarch/configure-flags.txt`.

No emulator core, game or BIOS is bundled. A supported core is still downloaded
on first play and cached in the application data directory. The core is a
separate program with its own project and license.

## Reproducible inputs

`runtime/retroarch/upstream.env` pins full Git commits for RetroArch and the
controller profiles. `build-mingw64.sh` refuses a checkout whose `HEAD` differs
from the pin. The resulting package contains:

- `runtime-manifest.json`, including commits and the executable SHA-256;
- `SOURCE.md`, with the exact source locations;
- the RetroArch GPLv3 notice;
- licenses for copied MinGW runtime dependencies;
- SDL2 controller profiles only;
- `retroarch.exe`, its required non-system DLLs and a minimal base config.

The release workflow also uploads the binary runtime ZIP and the complete
corresponding RetroArch source archive to the OpenRetro GitHub release.

## Build on Windows

Install MSYS2, open its MINGW64 terminal and install the prerequisites once:

```sh
pacman -S --needed git make base-devel \
  mingw-w64-x86_64-toolchain \
  mingw-w64-x86_64-SDL2 \
  mingw-w64-x86_64-vulkan-headers \
  mingw-w64-x86_64-vulkan-loader \
  mingw-w64-x86_64-ntldd
```

From PowerShell in the OpenRetro repository:

```powershell
npm run build:runtime
npm run prepare:runtime
npm run bundle:windows
```

The build writes the installable runtime under
`src-tauri/resources/runtime/retroarch` and distributable archives under
`dist-runtime`. Both directories contain generated files and stay outside Git.

To iterate faster, also install `mingw-w64-x86_64-ccache`; the build uses it
automatically when present. `npm run build:runtime:dev` keeps the previous
objects and only reruns `configure` when `configure-flags.txt` changes, so a
rebuild without source changes takes seconds. Release packages always use the
clean `npm run build:runtime`.

The runtime must be built with the stdin command interface: OpenRetro pauses,
saves states, takes screenshots, resets and quits through it. MinGW's
`configure` drops it because `fcntl()` is missing, so the build forces it on
and fails if it is absent.

For development only, `npm run prepare:runtime:official` prepares the trimmed
official distribution. Release builds reject that fallback and require a
manifest whose kind is `openretro-minimal`.

## Build on Linux

`runtime/retroarch/build-linux.sh` builds the same pinned commit with the same
patches and feature list. It drops the Windows-only drivers from
`configure-flags.txt` and appends `configure-flags-linux.txt` (OpenGL through
GLX and EGL, X11 and Wayland, PulseAudio and ALSA, SDL2 and udev input). The
patches that publish frames and audio for phone play are Windows-only and
compile out. SDL2 is copied into `lib/` and found through the binary's
`$ORIGIN/lib` RUNPATH; graphics, display, sound and udev libraries come from
the user's system. Build on the oldest distribution you support (CI uses
Ubuntu 22.04) so the binary runs on newer glibc versions.

```bash
npm run build:runtime:linux
```

The package goes to `src-tauri/resources/runtime/retroarch`; the archives are
`dist-runtime/openretro-runtime-linux-<arch>.tar.gz` and
`dist-runtime/openretro-runtime-source-linux-<version>-r<revision>.tar.gz`.
`npm run build:runtime:linux:dev` reuses the previous checkout and objects.

## Updating upstream

The validation and publication workflows share the local
`.github/actions/runtime` action. It caches the prepared runtime **together
with its binary ZIP and corresponding source archive**, keyed by all files
under `runtime/retroarch`, the composite action and the package verifier.
An exact hit skips MSYS2 installation and compilation. A changed input builds
the runtime cleanly; no incremental runtime objects are used for releases.
`scripts/verify-runtime-package.ps1` checks the pinned manifest, executable
SHA-256, packaged executable, license and source archive on both paths.

Push validation on `main` populates caches that release tags can restore.
GitHub isolates caches belonging to different tags, so a cache produced only
by one tag cannot accelerate another tag. Let main's validation finish before
publishing a tag to get the full benefit. The Windows desktop validation also
warms optimized Rust dependencies with the same shared cache key as release.
The first build, dependency/toolchain changes, cache eviction and changes to
the runtime recipe still require compilation. To force a fresh runtime build
without a recipe change, bump the `runtime-v1` cache-key prefix in the action.

1. Choose a released RetroArch revision and record its full commit in
   `upstream.env`.
2. Update the controller-profile commit separately.
3. Run `npm run test:runtime-recipe`.
4. Build the runtime and test every supported platform, controllers, save/load,
   screenshots, pause/resume and clean exit on a fresh Windows account.
5. Compare the runtime manifest, package size and dependency licenses.
6. Increase `OPENRETRO_RUNTIME_REVISION` whenever the flags or packaging change.

Keep downstream source changes small. If a source patch becomes necessary, put
it under `runtime/retroarch/patches`, apply it after commit verification and
include it in the corresponding source package. Configuration-only changes do
not require carrying a long-lived source fork.
