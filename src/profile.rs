//! The PC that every logger on one computer describes.
//!
//! The profile is a small JSON file in a folder the loggers share. The first
//! logger to start creates it, and nothing here changes it afterwards: it can
//! be edited by hand or copied to another PC. Without the shared folder there
//! is no profile, because one kept privately would make two loggers on the
//! same PC describe different ones.

use anyhow::{anyhow, ensure, Context, Result};
use eq_network_game::sysinfo::{SysInfo, WindowsVersion};
use rand::{rngs::OsRng, seq::SliceRandom, Rng};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// The longest user name the login packet carries.
const USER_NAME_BYTES: usize = 15;
/// The report's processor field, without its terminator.
const CPU_BYTES: usize = 50;
const SMALLEST_DESKTOP: [u32; 2] = [1280, 1024];
const SMALLEST_WINDOW: [u32; 2] = [640, 480];
/// Direct3D's largest surface, so no display is larger.
const LARGEST_DESKTOP: u32 = 16_384;
/// The game's smallest usual window.
const NEW_WINDOW: [u32; 2] = [800, 600];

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
        let pc = pick(PCS, rng);
        let display = pick(pc.displays, rng);
        Self {
            user_name: (*pick(USER_NAMES, rng)).into(),
            windows: Windows::XpSp2,
            cpu: pc.cpu.into(),
            graphics_card: pc.graphics_card.into(),
            desktop: display.size,
            window: NEW_WINDOW,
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

/// The tables below are never empty.
fn pick<'a, T>(from: &'a [T], rng: &mut impl Rng) -> &'a T {
    from.choose(rng).expect("a built-in table has entries")
}

struct Display {
    size: [u32; 2],
    hz: u32,
}

const fn display(width: u32, height: u32, hz: u32) -> Display {
    Display {
        size: [width, height],
        hz,
    }
}

const SXGA: Display = display(1280, 1024, 60);
const WSXGA: Display = display(1680, 1050, 60);
const FULL_HD: Display = display(1920, 1080, 60);
const FULL_HD_144: Display = display(1920, 1080, 144);
const WUXGA: Display = display(1920, 1200, 60);
const QHD: Display = display(2560, 1440, 60);
const QHD_144: Display = display(2560, 1440, 144);
const UHD: Display = display(3840, 2160, 60);

/// A processor and a graphics card that were sold for the same kind of PC in
/// the same years, spelled the way Windows reports them, and the displays that
/// suit them. A display listed twice is twice as likely.
struct Pc {
    cpu: &'static str,
    graphics_card: &'static str,
    displays: &'static [Display],
}

const PCS: &[Pc] = &[
    Pc {
        // Intel put two spaces before "CPU" in this one.
        cpu: "Intel(R) Core(TM) i5-4460  CPU @ 3.20GHz",
        graphics_card: "NVIDIA GeForce GTX 960",
        displays: &[FULL_HD, FULL_HD, FULL_HD, SXGA, WSXGA],
    },
    Pc {
        cpu: "Intel(R) Core(TM) i5-4590 CPU @ 3.30GHz",
        graphics_card: "NVIDIA GeForce GTX 970",
        displays: &[FULL_HD, FULL_HD, FULL_HD, WSXGA, WUXGA],
    },
    Pc {
        cpu: "Intel(R) Core(TM) i7-6700K CPU @ 4.00GHz",
        graphics_card: "NVIDIA GeForce GTX 1070",
        displays: &[FULL_HD, FULL_HD, FULL_HD_144, WUXGA, QHD],
    },
    Pc {
        cpu: "Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz",
        graphics_card: "NVIDIA GeForce GTX 1060 6GB",
        displays: &[FULL_HD, FULL_HD, FULL_HD_144, SXGA, WSXGA],
    },
    Pc {
        cpu: "Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz",
        graphics_card: "NVIDIA GeForce GTX 1080",
        displays: &[FULL_HD, FULL_HD_144, QHD, QHD_144, UHD],
    },
    Pc {
        cpu: "Intel(R) Core(TM) i5-9400F CPU @ 2.90GHz",
        graphics_card: "NVIDIA GeForce GTX 1650",
        displays: &[FULL_HD, FULL_HD, FULL_HD, SXGA, WSXGA],
    },
    Pc {
        cpu: "Intel(R) Core(TM) i5-10400F CPU @ 2.90GHz",
        graphics_card: "NVIDIA GeForce GTX 1660 SUPER",
        displays: &[FULL_HD, FULL_HD, FULL_HD_144, WUXGA, QHD],
    },
    Pc {
        // AMD pads its names with spaces to 47 characters.
        cpu: "AMD Ryzen 5 3600 6-Core Processor              ",
        graphics_card: "NVIDIA GeForce RTX 2060",
        displays: &[FULL_HD, FULL_HD, FULL_HD_144, QHD, QHD_144],
    },
    Pc {
        cpu: "AMD Ryzen 5 5600X 6-Core Processor             ",
        graphics_card: "NVIDIA GeForce RTX 3060",
        displays: &[FULL_HD, FULL_HD_144, QHD, QHD_144, UHD],
    },
    Pc {
        cpu: "12th Gen Intel(R) Core(TM) i5-12400F",
        graphics_card: "NVIDIA GeForce RTX 3060",
        displays: &[FULL_HD, FULL_HD_144, QHD, QHD_144, UHD],
    },
];

const USER_NAMES: &[&str] = &[
    "john", "joe", "mike", "sarah", "dave", "chris", "matt", "steve", "kevin", "brian", "scott",
    "mark", "eric", "jeff", "tom", "dan", "ryan", "jason", "amy", "lisa", "karen", "anna", "emily",
    "jen", "laura", "paul", "tim", "greg", "nick", "rob",
];

#[cfg(test)]
mod tests {
    use super::*;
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
    fn everything_that_can_be_generated_is_valid() {
        let sizes = [
            [1280, 1024],
            [1680, 1050],
            [1920, 1080],
            [1920, 1200],
            [2560, 1440],
            [3840, 2160],
        ];
        let mut full_hd = 0;
        for pc in PCS {
            for display in pc.displays {
                assert!(sizes.contains(&display.size));
                assert!(match display.size {
                    [1920, 1080] | [2560, 1440] => [60, 144].contains(&display.hz),
                    _ => display.hz == 60,
                });
                full_hd += usize::from(display.size == [1920, 1080]);
                PcProfile {
                    user_name: "sample".into(),
                    windows: Windows::XpSp2,
                    cpu: pc.cpu.into(),
                    graphics_card: pc.graphics_card.into(),
                    desktop: display.size,
                    window: NEW_WINDOW,
                    refresh_hz: display.hz,
                }
                .check()
                .unwrap();
            }
            if pc.cpu.starts_with("AMD") {
                assert_eq!(pc.cpu.len(), 47);
            }
        }
        // Every PC lists five displays, so this is the share of all profiles.
        assert!(PCS.iter().all(|pc| pc.displays.len() == 5));
        assert!(full_hd * 2 >= PCS.len() * 5);
        for name in USER_NAMES {
            check_text("user_name", name, USER_NAME_BYTES).unwrap();
            assert!(name.bytes().all(|byte| byte.is_ascii_lowercase()));
        }
        assert_eq!(USER_NAMES.iter().collect::<HashSet<_>>().len(), 30);
    }

    #[test]
    fn a_generated_profile_survives_its_file() {
        for _ in 0..200 {
            let profile = PcProfile::generate(&mut OsRng);
            let bytes = serde_json::to_vec_pretty(&profile).unwrap();
            assert_eq!(PcProfile::parse(&bytes).unwrap(), profile);
            assert_eq!(profile.windows, Windows::XpSp2);
            assert_eq!(profile.window, [800, 600]);
        }
    }
}
