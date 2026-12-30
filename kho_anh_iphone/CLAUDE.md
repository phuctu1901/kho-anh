# kho_anh_iphone

Imports photos and videos from a USB-connected iPhone or Android phone into the Kho Ảnh library through Apple's
`ImageCaptureCore` (iPhone and PTP cameras) and pure-Rust USB MTP (`nusb`) on macOS, or Windows Portable Devices
(WPD COM, `GENERIC_READ`) on Windows; no Tauri dependency, no phone app needed. Read-only towards the phone: never
add a call that deletes, renames, uploads to or syncs the device.

- `PhoneSource` (`src/device.rs`) is the seam: `ImageCaptureSource` (`src/macos/` + `src/mtp/` on macOS,
  `src/windows/` on Windows) is the real device, `tests/common/mod.rs` has the fake one. Planning, engine, folder
  filtering (`src/folders.rs`) and journal are plain Rust and run without hardware.
- `ImageCaptureCore` objects live on the main thread only (`src/macos/main_thread.rs`); other threads reach them
  through closures on the main dispatch queue and the mutex-protected `Shared` state. Read the threading section
  of `docs/ARCHITECTURE.md` before touching `src/macos/`.
- The device layer has NOT been run against a real iPhone yet; `docs/ARCHITECTURE.md` lists what to check.
- Files are placed as `<destination>/<YYYY>/<MM>/<name>`, never replacing anything; every placed file is journaled
  first in `<destination>/.kho-anh-import/<import id>.jsonl`.
- Check with a phone: `cargo run -p kho_anh_iphone --example phone_list -- --wait 30`, then
  `--example phone_import -- --dest <dir> --limit 3`.

Workspace rules: `../CLAUDE.md`. Details: `docs/ARCHITECTURE.md`.
