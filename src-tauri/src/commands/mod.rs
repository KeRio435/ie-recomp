//! What the interface can ask of the launcher (Tauri commands), by subject. Each command only checks,
//! hands the work to its module (saves.rs, prepare.rs, account…) off the main thread, and answers.

use crate::*;

mod android_module;
mod cloud_saves;
mod editing;
mod launcher;
mod library;
mod listening;
mod mod_files;
mod online_side;
mod playing;
mod playing_online;
mod preparing;
mod reporting;
mod save_files;
mod screenshots;
mod signing_in;
mod updating;

pub(crate) use android_module::*;
pub(crate) use cloud_saves::*;
pub(crate) use editing::*;
pub(crate) use launcher::*;
pub(crate) use library::*;
pub(crate) use listening::*;
pub(crate) use mod_files::*;
pub(crate) use online_side::*;
pub(crate) use playing::*;
pub(crate) use playing_online::*;
pub(crate) use preparing::*;
pub(crate) use reporting::*;
pub(crate) use save_files::*;
pub(crate) use screenshots::*;
pub(crate) use signing_in::*;
pub(crate) use updating::*;

#[cfg(test)]
mod tests;
