//! The PC that every logger on one computer describes.
//!
//! The profile is a small JSON file in a folder the loggers share. The first
//! logger to start creates it, and nothing here changes it afterwards: it can
//! be edited by hand or copied to another PC. Without the shared folder there
//! is no profile, because one kept privately would make two loggers on the
//! same PC describe different ones.

use crate::{
    hardware,
    pick::weighted,
    user_names::{self, USER_NAME_BYTES},
};
use anyhow::{anyhow, ensure, Context, Result};
use eq_network_game::sysinfo::{SysInfo, WindowsVersion};
use rand::{rngs::OsRng, Rng};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// The report's processor field, without its terminator.
const CPU_BYTES: usize = 50;
const SMALLEST_DESKTOP: [u32; 2] = [1280, 1024];
const SMALLEST_WINDOW: [u32; 2] = [640, 480];
/// Direct3D's largest surface, so no display is larger.
const LARGEST_DESKTOP: u32 = 16_384;

/// The Windows of a new profile. The two XP versions are what a current PC
/// reports for a game that runs in that compatibility mode.
const NEW_WINDOWS: &[(Windows, u32)] = &[
    (Windows::Win10Or11, 50),
    (Windows::XpSp2, 30),
    (Windows::XpSp3, 20),
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum Windows {
    #[serde(rename = "xp_sp2")]
    XpSp2,
    #[serde(rename = "xp_sp3")]
    XpSp3,
    #[serde(rename = "win10_11")]
    Win10Or11,
}

impl Windows {
    const fn version(self) -> WindowsVersion {
        match self {
            Self::XpSp2 => WindowsVersion::XpServicePack2,
            Self::XpSp3 => WindowsVersion::XpServicePack3,
            Self::Win10Or11 => WindowsVersion::Windows11,
        }
    }

    /// Room for the graphics card's name in this version's report.
    const fn card_bytes(self) -> usize {
        match self {
            Self::XpSp2 | Self::XpSp3 => 32,
            Self::Win10Or11 => 64,
        }
    }

    /// What Direct3D 9 answers for free texture memory under this version.
    const fn texture_memory(self) -> u32 {
        match self {
            Self::XpSp2 | Self::XpSp3 => 0x3f60_0000,
            Self::Win10Or11 => 0xfff0_0000,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PcProfile {
    user_name: String,
    windows: Windows,
    cpu: String,
    graphics_card: String,
    desktop: [u32; 2],
    window: [u32; 2],
    refresh_hz: u32,
}

/// Where a loaded profile came from, for the start-up log line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    Created,
    Found,
}

impl PcProfile {
    /// Read the PC's profile, creating it on the first start.
    ///
    /// `Ok(None)` means there is no profile and none can be made here. The
    /// reason has then been logged, and the caller reports the built-in PC.
    ///
    /// # Errors
    ///
    /// Returns an error when a profile exists but cannot be used. It is left
    /// as it is.
    pub fn load(path: &Path) -> Result<Option<Self>> {
        let (profile, origin) = match Self::read(path)? {
            Some(profile) => (profile, Origin::Found),
            None => match Self::create(path) {
                Ok(origin) => {
                    let profile = Self::read(path)?
                        .with_context(|| format!("PC profile {} disappeared", path.display()))?;
                    (profile, origin)
                }
                Err(error) => {
                    eprintln!(
                        "No PC profile, so the built-in PC is reported: {error:#}. Mount a \
                         writable folder of the host at {}, the same one for every logger on this PC.",
                        path.parent().unwrap_or(path).display()
                    );
                    return Ok(None);
                }
            },
        };
        let origin = match origin {
            Origin::Created => "created",
            Origin::Found => "found",
        };
        eprintln!("PC profile {} ({origin})", path.display());
        Ok(Some(profile))
    }

    pub fn user_name(&self) -> &str {
        &self.user_name
    }

    /// The weekly report for this PC. What follows from the Windows version,
    /// or never varies, is filled in here and is not part of the file.
    pub fn sysinfo(&self) -> SysInfo {
        let windows = self.windows.version();
        SysInfo {
            windows,
            cpu: self.cpu.clone(),
            // Any current PC has more memory than the version lets Titanium see.
            physical_mb: windows.physical_mb(u32::MAX),
            virtual_mb: WindowsVersion::VIRTUAL_MB,
            color_depth: 32,
            desktop_width: self.desktop[0],
            desktop_height: self.desktop[1],
            screen_width: self.window[0],
            screen_height: self.window[1],
            refresh_hz: self.refresh_hz,
            texture_memory: self.windows.texture_memory(),
            formats: [1, 1, 1],
            adapter: self.graphics_card.clone(),
            device: r"\\.\DISPLAY1".into(),
        }
    }

    fn read(path: &Path) -> Result<Option<Self>> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error).with_context(|| format!("read PC profile {}", path.display()))
            }
        };
        Self::parse(&bytes)
            .map(Some)
            .with_context(|| format!("PC profile {}", path.display()))
    }

    /// Errors name the field and never repeat its value.
    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut fields: Map<String, Value> =
            serde_json::from_slice(bytes).context("not a JSON object")?;
        let profile = Self {
            user_name: take(&mut fields, "user_name", "text")?,
            windows: take(&mut fields, "windows", "xp_sp2, xp_sp3 or win10_11")?,
            cpu: take(&mut fields, "cpu", "text")?,
            graphics_card: take(&mut fields, "graphics_card", "text")?,
            desktop: take(&mut fields, "desktop", "[width, height]")?,
            window: take(&mut fields, "window", "[width, height]")?,
            refresh_hz: take(&mut fields, "refresh_hz", "a whole number")?,
        };
        if let Some(name) = fields.keys().next() {
            return Err(anyhow!("unknown field `{name}`"));
        }
        profile.check()?;
        Ok(profile)
    }

    fn check(&self) -> Result<()> {
        check_text("user_name", &self.user_name, USER_NAME_BYTES)?;
        check_text("cpu", &self.cpu, CPU_BYTES)?;
        check_text(
            "graphics_card",
            &self.graphics_card,
            self.windows.card_bytes(),
        )?;
        ensure!(
            fits(SMALLEST_DESKTOP, self.desktop) && fits(self.desktop, [LARGEST_DESKTOP; 2]),
            "`desktop` must be at least {} by {} and at most {LARGEST_DESKTOP} either way",
            SMALLEST_DESKTOP[0],
            SMALLEST_DESKTOP[1],
        );
        ensure!(
            fits(SMALLEST_WINDOW, self.window) && fits(self.window, self.desktop),
            "`window` must be at least {} by {} and no larger than `desktop`",
            SMALLEST_WINDOW[0],
            SMALLEST_WINDOW[1],
        );
        ensure!(
            (1..=1000).contains(&self.refresh_hz),
            "`refresh_hz` must be from 1 to 1000"
        );
        Ok(())
    }

    fn generate(rng: &mut impl Rng) -> Self {
        let (pc, display) = hardware::generate(rng);
        Self {
            user_name: user_names::generate(rng),
            windows: *weighted(NEW_WINDOWS, rng),
            cpu: pc.cpu.into(),
            graphics_card: pc.graphics_card.into(),
            desktop: display.size,
            window: hardware::window(display.size, rng),
            refresh_hz: display.hz,
        }
    }

    /// Put a new profile at `path` unless another logger was quicker.
    ///
    /// The file is written whole under a name of its own and then linked to
    /// `path`. Linking fails if `path` exists, so a profile is never replaced
    /// and never seen half written.
    fn create(path: &Path) -> Result<Origin> {
        let mut bytes = serde_json::to_vec_pretty(&Self::generate(&mut OsRng))?;
        bytes.push(b'\n');
        // Loggers in containers often share a process id, so it can't tell
        // their files apart.
        let temporary = with_suffix(path, &format!(".{:016x}.tmp", OsRng.gen::<u64>()));
        let linked =
            write_shared(&temporary, &bytes).and_then(|()| fs::hard_link(&temporary, path));
        // Nothing to remove if the file could not even be created.
        let _ = fs::remove_file(&temporary);
        match linked {
            Ok(()) => Ok(Origin::Created),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(Origin::Found),
            Err(error) => Err(error).with_context(|| format!("create {}", path.display())),
        }
    }
}

/// Take one field out of the file, so what is left over is unknown.
fn take<T: DeserializeOwned>(
    fields: &mut Map<String, Value>,
    name: &str,
    expected: &str,
) -> Result<T> {
    let value = fields
        .remove(name)
        .with_context(|| format!("`{name}` is missing"))?;
    serde_json::from_value(value).map_err(|_| anyhow!("`{name}` must be {expected}"))
}

fn check_text(name: &str, text: &str, most: usize) -> Result<()> {
    ensure!(
        !text.trim().is_empty()
            && text.len() <= most
            && text.bytes().all(|byte| (b' '..=b'~').contains(&byte)),
        "`{name}` must be 1 to {most} printable ASCII characters"
    );
    Ok(())
}

const fn fits(inner: [u32; 2], outer: [u32; 2]) -> bool {
    inner[0] <= outer[0] && inner[1] <= outer[1]
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Write a new file that loggers under other user ids can read too.
fn write_shared(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o644))?;
    }
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};
    use std::{collections::HashSet, sync::Barrier, thread};

    const SAMPLE: &str = r#"{
        "user_name": "sample",
        "windows": "xp_sp2",
        "cpu": "Sample CPU @ 1.00GHz  ",
        "graphics_card": "Sample Card 100",
        "desktop": [1920, 1080],
        "window": [1024, 768],
        "refresh_hz": 75
    }"#;

    /// A folder of its own for one test, removed again at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("p99-pc-{:016x}", OsRng.gen::<u64>()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn profile(&self) -> PathBuf {
            self.0.join("profile.json")
        }

        fn files(&self) -> usize {
            fs::read_dir(&self.0).unwrap().count()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample_with(field: &str, value: Value) -> Vec<u8> {
        let mut fields: Map<String, Value> = serde_json::from_str(SAMPLE).unwrap();
        fields.insert(field.into(), value);
        serde_json::to_vec(&fields).unwrap()
    }

    fn word(body: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(body[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn the_first_start_creates_the_profile_and_later_ones_read_it() {
        let folder = Folder::new();
        let path = folder.profile();
        assert_eq!(PcProfile::read(&path).unwrap(), None);
        let first = PcProfile::load(&path).unwrap().unwrap();
        let bytes = fs::read(&path).unwrap();
        assert_eq!(PcProfile::load(&path).unwrap().unwrap(), first);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(folder.files(), 1, "no temporary file stays behind");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o644);
        }
    }

    #[test]
    fn loggers_that_start_together_end_with_one_profile() {
        const LOGGERS: usize = 32;
        let folder = Folder::new();
        let path = folder.profile();
        let start = Barrier::new(LOGGERS);
        let loaded: Vec<_> = thread::scope(|scope| {
            let loggers: Vec<_> = (0..LOGGERS)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        PcProfile::load(&path).unwrap().unwrap()
                    })
                })
                .collect();
            loggers.into_iter().map(|one| one.join().unwrap()).collect()
        });
        let report = loaded[0].sysinfo().encode().body;
        for one in &loaded {
            assert_eq!(one.sysinfo().encode().body, report);
            assert_eq!(one.user_name(), loaded[0].user_name());
        }
        assert_eq!(folder.files(), 1);
    }

    #[test]
    fn a_logger_that_loses_the_race_leaves_the_winner_alone() {
        let folder = Folder::new();
        let path = folder.profile();
        fs::write(&path, SAMPLE).unwrap();
        assert_eq!(PcProfile::create(&path).unwrap(), Origin::Found);
        assert_eq!(fs::read_to_string(&path).unwrap(), SAMPLE);
        assert_eq!(folder.files(), 1);
    }

    #[test]
    fn without_the_shared_folder_there_is_no_profile() {
        let folder = Folder::new();
        let path = folder.0.join("missing").join("profile.json");
        assert_eq!(PcProfile::load(&path).unwrap(), None);
        assert_eq!(folder.files(), 0, "the folder is not made either");
    }

    #[test]
    fn a_profile_that_cannot_be_used_is_refused_and_kept() {
        let folder = Folder::new();
        let path = folder.profile();
        for bytes in [
            b"".to_vec(),
            b"{".to_vec(),
            b"[]".to_vec(),
            sample_with("windows", "win7".into()),
        ] {
            fs::write(&path, &bytes).unwrap();
            assert!(PcProfile::load(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(PcProfile::load(&path).is_err());
        assert_eq!(folder.files(), 1);
    }

    #[test]
    fn a_bad_field_is_named_without_its_value() {
        let card = |bytes: usize| Value::from("x".repeat(bytes));
        for (field, value) in [
            ("user_name", "".into()),
            ("user_name", "   ".into()),
            ("user_name", "sixteen-letters!".into()),
            ("user_name", "zo\u{eb}".into()),
            ("user_name", 5.into()),
            ("windows", "win7".into()),
            ("cpu", "x".repeat(51).into()),
            ("cpu", "tab\there".into()),
            ("graphics_card", card(33)),
            ("graphics_card", "".into()),
            ("desktop", vec![1279, 1024].into()),
            ("desktop", vec![1366, 768].into()),
            ("desktop", vec![16_385, 1080].into()),
            ("desktop", vec![1920].into()),
            ("desktop", vec![-1920, 1080].into()),
            ("window", vec![639, 480].into()),
            ("window", vec![1921, 1080].into()),
            ("window", vec![1920, 1081].into()),
            ("refresh_hz", 0.into()),
            ("refresh_hz", 59.94.into()),
            ("refresh_hz", Value::Null),
            ("memory_mb", 4096.into()),
        ] {
            let error = PcProfile::parse(&sample_with(field, value.clone())).unwrap_err();
            let message = format!("{error:#}");
            assert!(message.contains(&format!("`{field}`")), "{message}");
            if let Some(text) = value.as_str().filter(|text| !text.trim().is_empty()) {
                assert!(!message.contains(text), "{message}");
            }
        }
        for field in ["user_name", "windows", "cpu", "graphics_card", "desktop"] {
            let mut fields: Map<String, Value> = serde_json::from_str(SAMPLE).unwrap();
            fields.remove(field);
            let error = PcProfile::parse(&serde_json::to_vec(&fields).unwrap()).unwrap_err();
            assert!(error.to_string().contains(&format!("`{field}`")));
        }
    }

    #[test]
    fn a_long_card_name_needs_the_windows_10_layout() {
        let mut fields: Map<String, Value> = serde_json::from_str(SAMPLE).unwrap();
        fields.insert("graphics_card".into(), "x".repeat(64).into());
        fields.insert("windows".into(), "win10_11".into());
        PcProfile::parse(&serde_json::to_vec(&fields).unwrap()).unwrap();
        fields.insert("windows".into(), "xp_sp3".into());
        assert!(PcProfile::parse(&serde_json::to_vec(&fields).unwrap()).is_err());
    }

    #[test]
    fn every_field_reaches_its_place_in_the_report() {
        let body = PcProfile::parse(SAMPLE.as_bytes())
            .unwrap()
            .sysinfo()
            .encode()
            .body;
        assert!(body[25..].starts_with(b"Sample CPU @ 1.00GHz  \0"));
        assert_eq!((word(&body, 76), word(&body, 80)), (1024, 2048));
        // The window comes before the desktop.
        assert_eq!((word(&body, 88), word(&body, 92)), (1024, 768));
        assert_eq!((word(&body, 104), word(&body, 108)), (1920, 1080));
        assert_eq!(word(&body, 112), 75);
        assert_eq!(word(&body, 116), 1_063_256_064);
        assert!(body[123..155].starts_with(b"Sample Card 100\0"));
        assert!(body[155..].starts_with(b"\\\\.\\DISPLAY1\0"));
        assert!(body[216..].starts_with(b"Service Pack 2\0"));
    }

    #[test]
    fn the_windows_version_decides_memory_and_layout() {
        let report = |windows: &str| {
            PcProfile::parse(&sample_with("windows", windows.into()))
                .unwrap()
                .sysinfo()
                .encode()
                .body
        };
        let words = |body: &[u8]| [196, 200, 204, 208].map(|at| word(body, at));
        let third = report("xp_sp3");
        assert_eq!(words(&third), [2, 5, 1, 3]);
        assert_eq!(word(&third, 76), 1024);
        assert_eq!(word(&third, 116), 1_063_256_064);
        let current = report("win10_11");
        assert_eq!(words(&current), [2, 6, 2, 0]);
        assert_eq!((word(&current, 76), word(&current, 80)), (2048, 2048));
        assert_eq!(word(&current, 116), 4_293_918_720);
        assert!(current[138..188].iter().all(|&byte| byte == 0));
        assert!(current[216..].iter().all(|&byte| byte == 0));
    }

    #[test]
    fn every_pc_is_valid_with_every_windows() {
        for (pc, display) in hardware::all() {
            for (windows, _) in NEW_WINDOWS {
                PcProfile {
                    user_name: "sample".into(),
                    windows: *windows,
                    cpu: pc.cpu.into(),
                    graphics_card: pc.graphics_card.into(),
                    desktop: display.size,
                    window: display.size,
                    refresh_hz: display.hz,
                }
                .check()
                .unwrap();
            }
        }
    }

    #[test]
    fn a_generated_profile_survives_its_file() {
        for _ in 0..500 {
            let profile = PcProfile::generate(&mut OsRng);
            let bytes = serde_json::to_vec_pretty(&profile).unwrap();
            assert_eq!(PcProfile::parse(&bytes).unwrap(), profile);
        }
    }

    #[test]
    fn generated_profiles_differ() {
        const PROFILES: usize = 1000;
        let mut rng = StdRng::seed_from_u64(1);
        let profiles: Vec<_> = (0..PROFILES)
            .map(|_| PcProfile::generate(&mut rng))
            .collect();
        let reports: HashSet<_> = profiles
            .iter()
            .map(|one| one.sysinfo().encode().body)
            .collect();
        assert!(reports.len() > PROFILES * 3 / 4, "{}", reports.len());
        for (windows, share) in NEW_WINDOWS {
            let count = profiles
                .iter()
                .filter(|one| one.windows == *windows)
                .count();
            let expected = PROFILES * *share as usize / 100;
            assert!(
                count.abs_diff(expected) < PROFILES / 20,
                "{windows:?}: {count}"
            );
        }
    }
}
