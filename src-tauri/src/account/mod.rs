//! IE Recomp Account client, OAuth 2.0 + PKCE loopback sign-in (RFC 8252), token persistence,
//! and IE1 Online API client (decisions 0011 and 0012; server contract: `ie-recomp-server`).
//!
//! Offline by default: the server address comes strictly from the `IE_SERVER_URL` environment
//! variable. When unset or empty, this module performs zero network requests and zero disk writes.

use rand_core06::{OsRng, RngCore};
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod api;
mod encoding;
mod errors;
mod oauth;
mod online;
mod online_character;
mod online_matches;
mod online_preferences;
mod online_session;
mod online_social;
mod reports;
mod server;
mod session;
mod tokens;
mod types;
pub use api::*;
pub use encoding::*;
pub(crate) use errors::*;
pub use oauth::*;
pub use online::*;
pub use online_character::*;
pub use online_matches::*;
pub use online_preferences::*;
pub use online_session::*;
pub use online_social::*;
pub use reports::*;
pub use server::*;
pub use session::*;
pub use tokens::*;
pub use types::*;

/// Environment variable configuring the IE Recomp server base URL (empty = offline/disabled).
pub const SERVER_URL_ENV: &str = "IE_SERVER_URL";
/// Public RFC 8252 native client identifier registered on `ie-recomp-server` (no client secret).
pub const LAUNCHER_CLIENT_ID: &str = "ie-recomp-launcher";
/// Allowed `Accept-Language` codes matching the 6 full launcher locales and `ie-recomp-server`.
pub const ALLOWED_LANGS: &[&str] = &["en", "fr", "it", "ja", "es", "de"];

const ACCOUNT_FILE: &str = "account.json";
/// Advisory lock taken while the refresh token is rotated (shared with another launcher process).
const ACCOUNT_LOCK_FILE: &str = "account.lock";
const MAX_CALLBACK_REQUEST_BYTES: usize = 8 * 1024;
const TOKEN_REFRESH_SKEW_SECS: u64 = 60;
const DEFAULT_OAUTH_TIMEOUT_SECS: u64 = 180;
const HTTP_CONNECT_TIMEOUT_SECS: u64 = 10;
const HTTP_TOTAL_TIMEOUT_SECS: u64 = 25;
const APPEAL_TEXT_MAX_CHARS: usize = 2000;
const REPORT_REASON_MAX_CHARS: usize = 500;
const REPORT_CONTEXT_MAX_BYTES: usize = 2048;
const REPORT_CONTEXT_MAX_KEYS: usize = 16;
const REPORT_CONTEXT_MAX_DEPTH: usize = 3;

/// Serialises refresh-token rotations so concurrent commands never reuse a spent refresh token
/// (the server revokes the device if a rotated refresh token is presented twice). Held across the
/// network call; a second process sharing the data folder is kept out by `account.lock`.
static REFRESH_LOCK: Mutex<()> = Mutex::new(());
/// Guards every read and write of `account.json` in this process (held only for file I/O), so a
/// reader never sees the file between two writes and no write overwrites a newer token pair.
static SESSION_FILE_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(crate) mod tests;
