# Kho Ảnh (`phuctu1901/kho-anh`)

Cargo workspace (Rust edition 2024) for **Kho Ảnh** — an offline-first desktop photo and video library for Windows 10/11 and macOS (Immich-style timeline, on-device Vietnamese AI search & face clustering, iPhone & Android USB/Wi-Fi import, end-to-end encrypted Google Drive backup, and reversible duplicate/broken-file cleanup built on an enhanced fork of `czkawka_core`).

## Workspace layout

| Crate / Folder | Role |
|----------------|------|
| `kho_anh` | Main Tauri 2 desktop app (`Kho Ảnh`): SQLite index, `kho://` custom media/tile protocol (`Range` 206), live folder watcher (`FSEvents` / `ReadDirectoryChangesW`), background thumbnail + AI jobs, cleanup orchestration |
| `kho_anh/ui` | Svelte 5 + TypeScript + Vite frontend. All user-facing strings are Vietnamese in `src/lib/i18n/vi.ts`. Read `kho_anh/ui/PRODUCT.md` and `kho_anh/ui/DESIGN.md` before changing any UI |
| `kho_anh_ml` | On-device ONNX Runtime (`ort`) inference: `ViT-B-16-SigLIP2__webli` multilingual semantic search + `buffalo_l` face detection/recognition (`coreml` on macOS, `directml` + CPU ArcFace on Windows) |
| `kho_anh_iphone` | Read-only USB photo/video import for iPhone & Android (`ImageCaptureCore` + pure-Rust `nusb` MTP on macOS; WPD COM on Windows with external SSD filtering), smart folder filter, per-batch undo |
| `kho_anh_server` | Embedded Immich-compatible HTTP server (`:2283`) so the official iOS/Android Immich app backs up photos, Live Photos, and Android Motion Photos over LAN Wi-Fi |
| `kho_anh_backup` | End-to-end encrypted (`age` X25519) append-only Google Drive backup (`drive.file` scope, OS Keychain / Windows Credential Manager, resumable upload) |
| `landing` | Vietnamese static product page, interactive UI simulator, and `serve.py` (`Range` 206 `.exe` server), deployed at `https://khoanh.1labs.space` |
| `czkawka_core` | Shared multithreaded Rust scanning engine (upstream fork enhanced with JPEG MPF/Motion Photo tolerance, pure-Rust HEIC validation, broken-to-good copy pairing, and reversible `organize` / `organize-undo` by EXIF date) |
| `krokiet` | Standalone Slint file-cleaner GUI (100% Vietnamese translation + photo organizer tab) |
| `czkawka_cli`, `cedinia`, `czkawka_gui` | Upstream CLI / Android / legacy GTK crates kept in workspace compatibility |

## Non-negotiable engineering rules

1. **Safety of user photos first**: Never modify, move, or delete original files silently. Library watching and USB phone import are strictly read-only; cleanup actions move items through reversible Trash; cross-volume organize verifies `BLAKE3` before removing the source and writes `.photo-organizer/journal-*.jsonl`.
2. **Git & commits**:
   - Main development branch is `kho-anh` (`origin` = `https://github.com/phuctu1901/kho-anh.git`, `upstream` = `https://github.com/qarmin/czkawka.git`).
   - Use standard **Conventional Commits** in English (e.g. `feat(kho-anh): ...`, `fix(kho-anh): ...`). Do **NOT** use upstream's `[AI] ` commit prefix unless preparing a PR specifically targeting `upstream`.
3. **Standalone Windows Tauri builds**:
   - Whenever building `kho_anh` via `cargo build` outside `cargo tauri build` (such as in `kho_anh/windows/build_windows.ps1`), always pass `--features kho_anh/custom-protocol` after `pnpm --dir kho_anh/ui build` so `kho_anh.exe` embeds `ui/dist` instead of pointing WebView2 at `http://localhost:1420`.
4. **UI & Vietnamese language**:
   - UI text is 100% calm, plain Vietnamese in `kho_anh/ui/src/lib/i18n/vi.ts`; code, comments, and commits stay in English.
   - Follow `kho_anh/ui/PRODUCT.md` and `kho_anh/ui/DESIGN.md` (no fake data in production builds; synthetic fixture lives only in `kho_anh/ui/src/dev/` for `?fixture`).
   - Map views (`kho_anh/src/tiles.rs`, `kho_anh/ui/src/lib/map/sovereignty.ts`) must always preserve Vietnam territorial sovereignty labels for **Hoàng Sa** and **Trường Sa**.

## Common commands

- Frontend typecheck & build: `pnpm --dir kho_anh/ui check && pnpm --dir kho_anh/ui build`
- Frontend dev with synthetic fixture: `pnpm --dir kho_anh/ui dev` (`http://localhost:1420/?fixture`)
- Rust tests for Kho Ảnh crates: `cargo test -p kho_anh -p kho_anh_ml -p kho_anh_iphone -p kho_anh_backup -p kho_anh_server`
- Clippy check: `cargo clippy -p kho_anh -p kho_anh_ml -p kho_anh_iphone -p kho_anh_backup -p kho_anh_server --all-targets -- -D warnings`
- Windows full-AI installer packaging: `powershell -ExecutionPolicy Bypass -File kho_anh\windows\build_windows.ps1 -BundleModels`
