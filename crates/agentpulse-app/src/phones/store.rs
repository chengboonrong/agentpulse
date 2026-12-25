//! `phones.json` in the data directory: the pairings, without secrets (those are in the
//! Keychain, held by the bridge).
//!
//! ```json
//! {"pairings": [{"id": "…", "relay": "https://…", "phoneName": "…", "phoneKey": "…",
//!   "state": "paired", "createdAtMs": 0, "lastSeenMs": 0, "downSeq": 3, "upSeq": 1}]}
//! ```
//!
//! `downSeq` is the next `down` seq to send, `upSeq` the last `up` seq accepted (the
//! hello is 0). `alertSeq` is the next independent alert seq; `notify` holds the
//! phone's latest choices and `alertsOff` disables sending until its next `notify`.
//! Older files default to no choices and no alerts. Read errors block writes. A malformed file
//! is preserved under a fresh name before the worker accepts new pairings.

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const FILE_NAME: &str = "phones.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// The QR code is out; waiting for the phone's hello.
    Waiting,
    /// The hello arrived; the user compares codes.
    Confirming,
    Paired,
    /// Disabled. Keep this record until Keychain cleanup succeeds.
    Gone,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pairing {
    pub id: String,
    pub relay: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone_key: Option<String>,
    pub state: State,
    pub created_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen_ms: Option<i64>,
    #[serde(default)]
    pub down_seq: u64,
    #[serde(default)]
    pub up_seq: u64,
    #[serde(default)]
    pub alert_seq: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify: Option<super::notify::Choices>,
    #[serde(default)]
    pub alerts_off: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    pairings: Vec<Pairing>,
}

/// Only a missing file means no saved pairings.
pub fn load(dir: &Path) -> std::io::Result<Vec<Pairing>> {
    match fs::read(dir.join(FILE_NAME)) {
        Ok(bytes) => serde_json::from_slice::<File>(&bytes)
            .map(|file| file.pairings)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Only quarantine invalid JSON at startup. Never move an unreadable file or overwrite a backup.
pub fn recover(dir: &Path) -> std::io::Result<Vec<Pairing>> {
    match load(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            let file = dir.join(FILE_NAME);
            let backup = dir.join(format!("{FILE_NAME}.bad-{}", super::now_ms()));
            fs::hard_link(&file, &backup)?;
            fs::remove_file(file)?;
            tracing::warn!(error = %e, "set aside malformed phone pairings");
            Ok(Vec::new())
        }
        result => result,
    }
}

/// Replaces `dir/phones.json` (mode 0600) through a temp file and rename.
pub fn save(dir: &Path, pairings: &[Pairing]) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let file = File {
        pairings: pairings.to_vec(),
    };
    let text = serde_json::to_string_pretty(&file).expect("plain values serialize");
    let tmp = dir.join(format!("{FILE_NAME}.{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all((text + "\n").as_bytes())?;
    f.sync_all()?;
    fs::rename(&tmp, dir.join(FILE_NAME))
}
