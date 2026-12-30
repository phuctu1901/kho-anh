//! Read-only USB Media Transfer Protocol (MTP, ISO 15740) initiator for Android phones.
//!
//! Used on macOS, where `ImageCaptureCore` handles iPhones and PTP cameras while Android's default "File
//! transfer" mode speaks MTP over USB bulk endpoints. Only read operations (`Get*`, `OpenSession`, `CloseSession`)
//! exist here; nothing on the phone can ever be written, renamed or deleted.

#[cfg(any(target_os = "macos", test))]
pub(crate) mod protocol;
#[cfg(target_os = "macos")]
pub(crate) mod usb;
