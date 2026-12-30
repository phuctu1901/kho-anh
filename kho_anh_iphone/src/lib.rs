//! Imports photos and videos from an iPhone or Android phone connected by USB into the Kho Ảnh library, through
//! Apple's `ImageCaptureCore` and pure-Rust USB MTP on macOS, or Windows Portable Devices (WPD) on Windows. No app
//! is needed on the phone, and nothing on the phone is ever deleted, changed or written.
//!
//! - Device layer: [`PhoneSource`] is the seam; [`ImageCaptureSource`] implements it. Its threading
//!   rules are in the [`ImageCaptureSource`] docs.
//! - Planning: [`plan_import`] decides from metadata what is new, asking the caller's [`LibraryIndex`].
//! - Engine: [`Importer`] downloads, verifies, hashes and places files under `<destination>/<YYYY>/<MM>/`,
//!   journaling every placed file so [`undo_import`] can take an import back.
//!
//! Details: `docs/ARCHITECTURE.md`.

mod dates;
mod device;
mod engine;
mod error;
mod folders;
mod fsutil;
mod group;
mod journal;
mod library;
#[cfg(target_os = "macos")]
mod macos;
mod model;
mod mtp;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod other_os;
mod plan;
#[cfg(target_os = "windows")]
mod windows;

pub use dates::{TAKEN_AT_FORMAT, UNDATED_FOLDER, format_taken_at};
pub use device::PhoneSource;
pub use engine::{ImportOptions, ImportOutcome, Importer, PlacedFile};
pub use error::{Failure, FailureKind, PhoneError};
pub use fsutil::available_bytes;
pub use journal::{ImportedFile, UndoReport, WORK_FOLDER, imported_files, list_imports, undo_import};
pub use library::{LibraryIndex, MemoryLibraryIndex};
#[cfg(target_os = "macos")]
pub use macos::{ImageCaptureSource, run_main_loop};
pub use model::{DeviceItem, ImportPlan, ImportRecord, ImportStage, ImportStatus, ItemKind, PhoneDevice};
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use other_os::{ImageCaptureSource, run_main_loop};
pub use plan::{Decision, DetailedPlan, FREE_SPACE_RESERVE, PlannedGroup, PlannedItem, plan_import};
#[cfg(target_os = "windows")]
pub use windows::{ImageCaptureSource, run_main_loop};
