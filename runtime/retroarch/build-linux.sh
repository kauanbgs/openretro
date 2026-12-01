#!/usr/bin/env bash
# Builds the Linux OpenRetro Runtime: the same pinned RetroArch commit, patches
# and feature set as build-mingw64.sh, with Linux video, audio and input
# drivers. The result lands in src-tauri/resources/runtime/retroarch, where the
# Tauri bundle (AppImage, .deb) picks it up.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
source "$SCRIPT_DIR/upstream.env"

CACHE_ROOT="${OPENRETRO_RUNTIME_CACHE:-$PROJECT_ROOT/.cache/openretro-runtime-linux}"
SOURCE_DIR="$CACHE_ROOT/RetroArch"
AUTOCONFIG_DIR="$CACHE_ROOT/retroarch-joypad-autoconfig"
OUTPUT_ROOT="${OPENRETRO_RUNTIME_OUTPUT:-$PROJECT_ROOT/src-tauri/resources/runtime/retroarch}"
DIST_ROOT="${OPENRETRO_RUNTIME_DIST:-$PROJECT_ROOT/dist-runtime}"
SOURCE_STAGE="$CACHE_ROOT/source-package"
INCREMENTAL="${OPENRETRO_RUNTIME_INCREMENTAL:-0}"
ARCH="$(uname -m)"

for command in git make gcc g++ pkg-config strip patchelf ldd sha256sum tar gzip; do
  command -v "$command" >/dev/null 2>&1 || {
    echo "Missing build command: $command" >&2
    exit 1
  }
done

checkout_pinned() {
  local repository="$1"
  local commit="$2"
  local destination="$3"
  if [[ ! -d "$destination/.git" ]]; then
    rm -rf "$destination"
    git clone --filter=blob:none --no-checkout "$repository" "$destination"
  fi
  git -C "$destination" cat-file -e "$commit^{commit}" 2>/dev/null ||
    git -C "$destination" fetch --depth 1 origin "$commit"
  if [[ "$INCREMENTAL" != 1 || "$(git -C "$destination" rev-parse HEAD)" != "$commit" ]]; then
    git -C "$destination" checkout --detach --force "$commit"
  fi
  local actual
  actual="$(git -C "$destination" rev-parse HEAD)"
  [[ "$actual" == "$commit" ]] || {
    echo "Pinned source mismatch: expected $commit, got $actual" >&2
    exit 1
  }
}

# Same patch handling as build-mingw64.sh: restack in reverse when the recipe
# changed, skip when an incremental tree already carries these patches.
PATCH_FILES=("$SCRIPT_DIR"/patches/*.patch)
PATCH_STAMP="$(cat "${PATCH_FILES[@]}" | sha256sum | cut -d' ' -f1)"
NEEDS_PATCHES=1
if [[ "$INCREMENTAL" == 1 && -d "$SOURCE_DIR/.git" \
   && "$(git -C "$SOURCE_DIR" rev-parse HEAD)" == "$RETROARCH_COMMIT" \
   && "$(cat "$SOURCE_DIR/.openretro-patches" 2>/dev/null)" == "$PATCH_STAMP" ]]; then
  NEEDS_PATCHES=0
elif [[ -d "$SOURCE_DIR/.git" ]]; then
  for ((i=${#PATCH_FILES[@]}-1; i>=0; i--)); do
    if git -C "$SOURCE_DIR" apply --reverse --check --whitespace=nowarn "${PATCH_FILES[i]}" 2>/dev/null; then
      git -C "$SOURCE_DIR" apply --reverse --whitespace=nowarn "${PATCH_FILES[i]}"
    fi
  done
fi

mkdir -p "$CACHE_ROOT"
checkout_pinned "$RETROARCH_REPOSITORY" "$RETROARCH_COMMIT" "$SOURCE_DIR"
checkout_pinned "$AUTOCONFIG_REPOSITORY" "$AUTOCONFIG_COMMIT" "$AUTOCONFIG_DIR"
if [[ "$NEEDS_PATCHES" == 1 ]]; then
  for patch in "${PATCH_FILES[@]}"; do
    git -C "$SOURCE_DIR" apply --whitespace=nowarn "$patch"
  done
  echo "$PATCH_STAMP" > "$SOURCE_DIR/.openretro-patches"
fi

gcc -std=c99 -I"$SOURCE_DIR/input" -I"$SOURCE_DIR/libretro-common/include" \
  "$SCRIPT_DIR/tests/party-input.c" -o "$CACHE_ROOT/party-input-test"
"$CACHE_ROOT/party-input-test"
gcc -std=c99 -I"$SOURCE_DIR/audio" "$SCRIPT_DIR/tests/game-audio.c" -o "$CACHE_ROOT/game-audio-test"
"$CACHE_ROOT/game-audio-test"

read_flags() {
  sed -e 's/[[:space:]]*#.*$//' -e '/^[[:space:]]*$/d' "$1"
}
# Windows-only drivers in the shared feature list; the Linux file replaces them.
WINDOWS_ONLY='^--(enable|disable)-(d3d9|d3d10|d3d11|d3d12|winrawinput|dinput|wasapi|xaudio|dsound|winmm|nvda)$'
mapfile -t CONFIGURE_FLAGS < <(
  read_flags "$SCRIPT_DIR/configure-flags.txt" | grep -Ev "$WINDOWS_ONLY"
  read_flags "$SCRIPT_DIR/configure-flags-linux.txt"
)

COMPILERS=()
if command -v ccache >/dev/null 2>&1; then
  COMPILERS=(CC="ccache gcc" CXX="ccache g++")
  echo "Using ccache for the runtime build."
fi
CONFIGURE_STAMP="$(printf '%s\n' "${CONFIGURE_FLAGS[@]}" "${COMPILERS[@]}" | sha256sum | cut -d' ' -f1)"

pushd "$SOURCE_DIR" >/dev/null
if [[ "$INCREMENTAL" != 1 ]]; then
  make clean >/dev/null 2>&1 || true
fi
if [[ "$INCREMENTAL" != 1 || ! -f config.mk || "$(cat .openretro-configure 2>/dev/null)" != "$CONFIGURE_STAMP" ]]; then
  rm -f config.mk config.log .openretro-configure
  env "${COMPILERS[@]}" \
  CFLAGS="-O2 -DNDEBUG -ffunction-sections -fdata-sections" \
  CXXFLAGS="-O2 -DNDEBUG -ffunction-sections -fdata-sections" \
  LDFLAGS="-Wl,--gc-sections -Wl,-rpath,\$ORIGIN/lib" \
    ./configure "${CONFIGURE_FLAGS[@]}"
  echo "$CONFIGURE_STAMP" > .openretro-configure
fi
# OpenRetro's in-game menu talks to the runtime over stdin.
grep -q '^HAVE_STDIN_CMD = 1$' config.mk || {
  echo "The runtime must be built with stdin commands enabled." >&2
  exit 1
}
for required in HAVE_OPENGL HAVE_SDL2 HAVE_X11 HAVE_EGL HAVE_WAYLAND HAVE_PULSE HAVE_ALSA HAVE_UDEV HAVE_DYLIB; do
  grep -q "^$required = 1$" config.mk || {
    echo "The runtime needs $required; install its development package." >&2
    exit 1
  }
done
make -j"$(nproc)"
strip -s retroarch
popd >/dev/null

rm -rf "$OUTPUT_ROOT"
mkdir -p "$OUTPUT_ROOT/licenses" "$OUTPUT_ROOT/autoconfig/sdl2" "$OUTPUT_ROOT/lib" "$DIST_ROOT"
# The empty folder is tracked in Git through this placeholder.
echo > "$OUTPUT_ROOT/.gitkeep"
cp "$SOURCE_DIR/retroarch" "$OUTPUT_ROOT/retroarch"
cp "$SCRIPT_DIR/retroarch.cfg" "$OUTPUT_ROOT/retroarch.cfg"
# Windows builds are portable: saves and states default to folders beside the
# executable. Linux RetroArch would use ~/.config/retroarch, shared with a
# RetroArch the player installed, so point them at the runtime's folder (":"
# is RetroArch's application directory). OpenRetro passes this file with
# --config.
cat >> "$OUTPUT_ROOT/retroarch.cfg" <<'EOF_CFG'
savefile_directory = ":/saves"
savestate_directory = ":/states"
EOF_CFG
cp "$SOURCE_DIR/COPYING" "$OUTPUT_ROOT/licenses/RetroArch-GPL-3.0.txt"
cp -R "$AUTOCONFIG_DIR/sdl2/." "$OUTPUT_ROOT/autoconfig/sdl2/"
if [[ -f "$AUTOCONFIG_DIR/COPYING" ]]; then
  cp "$AUTOCONFIG_DIR/COPYING" "$OUTPUT_ROOT/licenses/RetroArch-autoconfig.txt"
fi

cat > "$OUTPUT_ROOT/DEPENDENCIES.txt" <<'EOF'
OpenRetro Runtime dynamic dependencies (Linux)

The C library, graphics drivers (libGL, libEGL, libdrm, libgbm), display
servers (X11, Wayland), sound servers (PipeWire, PulseAudio, ALSA) and udev
belong to the user's system and are not copied: they must match the running
kernel, GPU driver and desktop session. SDL2 is copied into lib/ so controllers
behave the same on every distribution. Entries list the build system package.
EOF

# Copy SDL2 beside the runtime; the binary's RUNPATH is $ORIGIN/lib.
sdl="$(ldd "$OUTPUT_ROOT/retroarch" | awk '/libSDL2-2\.0\.so/ { print $3 }')"
[[ -n "$sdl" && -f "$sdl" ]] || {
  echo "The runtime is not linked against SDL2." >&2
  exit 1
}
cp -L "$sdl" "$OUTPUT_ROOT/lib/$(basename "$sdl")"
patchelf --set-rpath '$ORIGIN' "$OUTPUT_ROOT/lib/$(basename "$sdl")"
if command -v dpkg >/dev/null 2>&1; then
  package="$(dpkg -S "$(readlink -f "$sdl")" 2>/dev/null | cut -d: -f1 | head -n1 || true)"
  if [[ -n "$package" ]]; then
    printf '%s — %s %s\n' "$(basename "$sdl")" "$package" \
      "$(dpkg-query -W -f='${Version}' "$package" 2>/dev/null)" >> "$OUTPUT_ROOT/DEPENDENCIES.txt"
    if [[ -f "/usr/share/doc/$package/copyright" ]]; then
      cp "/usr/share/doc/$package/copyright" "$OUTPUT_ROOT/licenses/SDL2.txt"
    fi
  fi
fi
patchelf --set-rpath '$ORIGIN/lib' "$OUTPUT_ROOT/retroarch"

# The packaged binary must start from its own folder, with the copied SDL2,
# and keep the command interface OpenRetro drives.
features="$("$OUTPUT_ROOT/retroarch" --features 2>&1)"
for feature in "Command interface support: yes" "SDL2 input/audio/video drivers: yes" \
  "Video driver: yes" "PulseAudio" "zip extraction support: yes"; do
  grep -q "$feature" <<<"$features" || {
    echo "The packaged runtime is missing: $feature" >&2
    exit 1
  }
done

binary_sha="$(sha256sum "$OUTPUT_ROOT/retroarch" | awk '{print $1}')"
# A changed base config must reach installed runtimes too: OpenRetro copies
# the runtime again whenever this manifest differs.
config_sha="$(sha256sum "$OUTPUT_ROOT/retroarch.cfg" | awk '{print $1}')"
cat > "$OUTPUT_ROOT/runtime-manifest.json" <<EOF
{
  "kind": "openretro-minimal",
  "runtimeRevision": $OPENRETRO_RUNTIME_REVISION,
  "retroarchVersion": "$RETROARCH_VERSION",
  "retroarchCommit": "$RETROARCH_COMMIT",
  "autoconfigCommit": "$AUTOCONFIG_COMMIT",
  "target": "linux-$ARCH",
  "menuIncluded": false,
  "coresIncluded": false,
  "retroarchSha256": "$binary_sha",
  "configSha256": "$config_sha"
}
EOF

cat > "$OUTPUT_ROOT/SOURCE.md" <<EOF
# OpenRetro Runtime source

This package contains a minimal build of RetroArch $RETROARCH_VERSION under
GPL-3.0-or-later. The exact corresponding source is commit
$RETROARCH_COMMIT from $RETROARCH_REPOSITORY.

The build recipe, pinned dependencies and configuration are distributed in the
runtime/retroarch directory of OpenRetro. The feature set is selected by
configure-flags.txt and configure-flags-linux.txt; the patches in
openretro-build/patches are applied to the upstream source before compiling.

The controller profiles come from commit $AUTOCONFIG_COMMIT of
$AUTOCONFIG_REPOSITORY. Emulator cores are not part of this package.

See DEPENDENCIES.txt for the copied SDL2 library and its notice.
EOF

rm -rf "$SOURCE_STAGE"
mkdir -p "$SOURCE_STAGE/RetroArch-$RETROARCH_VERSION/openretro-build"
git -C "$SOURCE_DIR" archive --format=tar --prefix="RetroArch-$RETROARCH_VERSION/" \
  -o "$SOURCE_STAGE/source.tar" "$RETROARCH_COMMIT"
cp "$SCRIPT_DIR"/{build-linux.sh,build-mingw64.sh,configure-flags.txt,configure-flags-linux.txt,retroarch.cfg,upstream.env} \
  "$SOURCE_STAGE/RetroArch-$RETROARCH_VERSION/openretro-build/"
cp -R "$SCRIPT_DIR/tests" "$SCRIPT_DIR/patches" "$SOURCE_STAGE/RetroArch-$RETROARCH_VERSION/openretro-build/"
tar -rf "$SOURCE_STAGE/source.tar" -C "$SOURCE_STAGE" "RetroArch-$RETROARCH_VERSION/openretro-build"
gzip -9 -c "$SOURCE_STAGE/source.tar" \
  > "$DIST_ROOT/openretro-runtime-source-linux-$RETROARCH_VERSION-r$OPENRETRO_RUNTIME_REVISION.tar.gz"

tar -C "$OUTPUT_ROOT" -czf "$DIST_ROOT/openretro-runtime-linux-$ARCH.tar.gz" .

size_bytes="$(du -sb "$OUTPUT_ROOT" | awk '{print $1}')"
echo "OpenRetro Runtime ready: $OUTPUT_ROOT ($((size_bytes / 1024 / 1024)) MB)"
echo "Binary package: $DIST_ROOT/openretro-runtime-linux-$ARCH.tar.gz"
echo "Source package: $DIST_ROOT/openretro-runtime-source-linux-$RETROARCH_VERSION-r$OPENRETRO_RUNTIME_REVISION.tar.gz"
