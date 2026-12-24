//! Weekly P99 system-info report for the headless collector.
//!
//! A container has no display or adapter to measure, so the report describes
//! the PC in the shared [profile](crate::profile), or one fixed, modest PC
//! when there is no profile. The send stamp is kept on the writable data
//! volume.

use anyhow::{Context, Result};
use eq_network_game::sysinfo::{Machine, SysInfo, WindowsVersion};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// The game's smallest usual window, given for the desktop as well.
const SCREEN: (u32, u32) = (800, 600);

/// The PC a collector without a profile reports.
pub fn built_in_pc() -> SysInfo {
    SysInfo {
        windows: WindowsVersion::XpServicePack2,
        cpu: "Intel(R) Core(TM)2 Duo CPU     E8400  @ 3.00GHz".into(),
        // The memory, colour depth, texture memory and format answers are the
        // ones the graphical client sends.
        physical_mb: 1024,
        virtual_mb: 2048,
        color_depth: 32,
        desktop_width: SCREEN.0,
        desktop_height: SCREEN.1,
        screen_width: SCREEN.0,
        screen_height: SCREEN.1,
        refresh_hz: 60,
        texture_memory: 0x3f60_0000,
        formats: [1, 1, 1],
        adapter: "NVIDIA GeForce 9500 GT".into(),
        device: r"\\.\DISPLAY1".into(),
    }
}

#[derive(Debug)]
pub struct LoggerMachine {
    pc: SysInfo,
    stamp: PathBuf,
    last: AtomicU64,
}

impl LoggerMachine {
    pub fn open(pc: SysInfo, stamp: PathBuf) -> Self {
        let last = read_stamp(&stamp).unwrap_or(0);
        Self {
            pc,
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
        self.pc.clone()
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
    fn the_report_describes_a_whole_windows_xp_pc() {
        let body = LoggerMachine::open(built_in_pc(), PathBuf::from("missing-sysinfo"))
            .measure()
            .encode()
            .body;
        let word = |at: usize| u32::from_le_bytes(body[at..at + 4].try_into().unwrap());
        // Each string is whole and ends inside its field.
        assert!(body[25..76].starts_with(b"Intel(R) Core(TM)2 Duo CPU     E8400  @ 3.00GHz\0"));
        assert!(body[123..155].starts_with(b"NVIDIA GeForce 9500 GT\0"));
        assert!(body[155..188].starts_with(b"\\\\.\\DISPLAY1\0"));
        assert_eq!((word(76), word(80)), (1024, 2048));
        // Colour depth, width and height of the screen, then of the desktop.
        assert_eq!((word(84), word(88), word(92)), (32, 800, 600));
        assert_eq!((word(100), word(104), word(108)), (32, 800, 600));
        assert_eq!(word(112), 60);
        assert_eq!(word(116), 0x3f60_0000);
        assert_eq!(body[120..123], [1, 1, 1]);
        // Windows XP Service Pack 2.
        assert_eq!([word(196), word(200), word(204), word(208)], [2, 5, 1, 2]);
        assert!(body[216..].starts_with(b"Service Pack 2\0"));
        // Everything between the fields is zero.
        let gaps = [73..76, 96..100, 145..155, 167..196, 212..216, 230..344];
        assert!(gaps.into_iter().flatten().all(|at| body[at] == 0));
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
        let machine = LoggerMachine::open(built_in_pc(), stamp.clone());
        assert_eq!(machine.last_reported(), 0);
        machine.record(1_800_000_000).unwrap();
        assert_eq!(
            LoggerMachine::open(built_in_pc(), stamp).last_reported(),
            1_800_000_000
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
