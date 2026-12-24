//! The computer and user name in P99's login packet.

use crate::profile::PcProfile;
use anyhow::{Context, Result};
use eq_network::client::ClientIdentity;
use std::{fs, path::Path};

/// The host's own name, mounted here when the logger runs in a container.
const HOST_NAME: &str = "/pc-hostname";
/// This system's name. In a container that is usually the container's id.
const SYSTEM_NAME: &str = "/etc/hostname";
/// The longest name Windows gives a computer.
const NAME_BYTES: usize = 15;

/// The names of the PC this logger runs on.
///
/// # Errors
///
/// Returns an error when neither name file can be read.
pub fn of_this_pc(profile: Option<&PcProfile>) -> Result<ClientIdentity> {
    Ok(ClientIdentity::new(
        computer_name(Path::new(HOST_NAME), Path::new(SYSTEM_NAME))?,
        profile.map_or_else(
            || std::env::var("USER").unwrap_or_else(|_| "nobody".into()),
            |profile| profile.user_name().to_owned(),
        ),
    ))
}

fn computer_name(host: &Path, system: &Path) -> Result<String> {
    if let Some(name) = fs::read_to_string(host)
        .ok()
        .and_then(|name| windows_name(&name))
    {
        return Ok(name);
    }
    let name = fs::read_to_string(system).context("read this system's hostname")?;
    Ok(windows_name(&name).unwrap_or_else(|| name.trim().to_owned()))
}

/// A host name in the form Windows gives its own: the part before the first
/// dot, in capitals, with only letters, digits and inner hyphens, and at most
/// 15 characters. `None` if nothing is left that could name one computer.
fn windows_name(name: &str) -> Option<String> {
    let kept: String = name
        .trim()
        .split('.')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|char| char.is_ascii_alphanumeric() || *char == '-')
        .map(|char| char.to_ascii_uppercase())
        .collect();
    let kept = kept.trim_matches('-');
    // Only ASCII is left, so every byte is a character.
    let name = kept.get(..NAME_BYTES).unwrap_or(kept).trim_end_matches('-');
    (!name.is_empty() && name != "LOCALHOST").then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_take_the_windows_form() {
        for (name, want) in [
            ("sample\n", "SAMPLE"),
            ("sample-box.example.net", "SAMPLE-BOX"),
            ("under_score", "UNDERSCORE"),
            ("--edge--", "EDGE"),
            ("a-rather-long-host-name", "A-RATHER-LONG-H"),
            ("fourteen-chars-more", "FOURTEEN-CHARS"),
            ("0123456789ab", "0123456789AB"),
        ] {
            assert_eq!(windows_name(name).as_deref(), Some(want));
        }
        for name in ["", "\n", ".example.net", "---", "\u{e9}\u{e9}", "localhost"] {
            assert_eq!(windows_name(name), None);
        }
    }

    #[test]
    fn the_mounted_name_wins_and_an_unusable_one_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("p99-names-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let host = dir.join("host");
        let system = dir.join("system");
        fs::write(&system, "0123456789ab\n").unwrap();
        // No mount: the container's id, as before. The SDK capitalizes it.
        assert_eq!(computer_name(&host, &system).unwrap(), "0123456789AB");
        fs::write(&host, "sample-box.example.net\n").unwrap();
        assert_eq!(computer_name(&host, &system).unwrap(), "SAMPLE-BOX");
        fs::write(&host, "localhost\n").unwrap();
        assert_eq!(computer_name(&host, &system).unwrap(), "0123456789AB");
        // Docker mounts an empty folder where the host has no such file.
        fs::remove_file(&host).unwrap();
        fs::create_dir(&host).unwrap();
        assert_eq!(computer_name(&host, &system).unwrap(), "0123456789AB");
        fs::write(&system, "localhost\n").unwrap();
        assert_eq!(computer_name(&host, &system).unwrap(), "localhost");
        fs::remove_dir_all(dir).unwrap();
    }
}
