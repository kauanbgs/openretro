// Runs the Tauri CLI on any system. Windows goes through tauri.ps1, which
// finds Rust and the MSVC linker when a plain terminal lacks them; Linux and
// macOS terminals already have cargo on PATH, so the CLI runs directly.
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const result =
  process.platform === "win32"
    ? spawnSync(
        "powershell",
        ["-ExecutionPolicy", "Bypass", "-File", join(root, "scripts", "tauri.ps1"), ...args],
        { stdio: "inherit" },
      )
    : spawnSync(join(root, "node_modules", ".bin", "tauri"), args, { stdio: "inherit" });
if (result.error) {
  console.error(result.error.message);
  process.exit(1);
}
process.exit(result.status ?? 1);
