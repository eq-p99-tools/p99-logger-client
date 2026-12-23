//! Weekly P99 system-info report for the headless collector.
//!
//! The SDK hardcodes the Windows XP Service Pack 2 OS block when it encodes
//! the record. This host does not measure the container. It sends the SDK
//! default machine fields and keeps the send stamp on the writable data
//! volume.

use anyhow::{Context, Result};
use eq_network_game::sysinfo::{Machine, SysInfo};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Debug)]
pub struct LoggerMachine {
    stamp: PathBuf,
    last: AtomicU64,
}

impl LoggerMachine {
    pub fn open(stamp: PathBuf) -> Self {
        let last = read_stamp(&stamp).unwrap_or(0);
        Self {
            stamp,
            last: AtomicU64::new(last),
        }
    }

    pub fn record(&self, at: u64) -> Result<()> {
        write_stamp(&self.stamp, at)?;
        self.last.store(at, Ordering::Relaxed);
        Ok(())
    }
}

impl Machine for LoggerMachine {
    fn last_reported(&self) -> u64 {
        self.last.load(Ordering::Relaxed)
    }

    fn measure(&self) -> SysInfo {
        // The SDK writes Windows XP Service Pack 2 into every encoded
        // record. Leave the host-measured fields at the SDK default so the
        // collector does not invent a CPU, adapter, or display.
        SysInfo::default()
    }
}

/// Stamp file beside the health file, or beside the JSONL output.
pub fn stamp_path(health: Option<&Path>, output: Option<&Path>) -> Option<PathBuf> {
    if let Some(health) = health {
        return Some(health.with_file_name("sysinfo"));
    }
    output
        .and_then(Path::parent)
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(|parent| parent.join("sysinfo"))
}

fn read_stamp(path: &Path) -> Option<u64> {
    let text = fs::read_to_string(path).ok()?;
    text.trim().parse().ok()
}

fn write_stamp(path: &Path, at: u64) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let temporary = {
        let mut name = path.as_os_str().to_owned();
        name.push(".tmp");
        PathBuf::from(name)
    };
    fs::write(&temporary, format!("{at}\n"))
        .with_context(|| format!("write {}", path.display()))?;
    fs::rename(&temporary, path).with_context(|| format!("replace {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_uses_the_sdk_windows_xp_block() {
        let record = LoggerMachine::open(PathBuf::from("missing-sysinfo")).measure();
        let packet = record.encode();
        assert_eq!(record, SysInfo::default());
        assert_eq!(
            packet.body[196..212],
            [2, 0, 0, 0, 5, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]
        );
        assert!(packet.body[216..].starts_with(b"Service Pack 2\0"));
    }

    #[test]
    fn the_stamp_lives_beside_health_on_the_data_volume() {
        assert_eq!(
            stamp_path(Some(Path::new("/data/green/health.json")), None),
            Some(PathBuf::from("/data/green/sysinfo"))
        );
    }

    #[test]
    fn a_saved_stamp_is_read_back() {
        let dir = std::env::temp_dir().join(format!("p99-sysinfo-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let stamp = dir.join("sysinfo");
        let machine = LoggerMachine::open(stamp.clone());
        assert_eq!(machine.last_reported(), 0);
        machine.record(1_800_000_000).unwrap();
        assert_eq!(LoggerMachine::open(stamp).last_reported(), 1_800_000_000);
        fs::remove_dir_all(dir).unwrap();
    }
}
