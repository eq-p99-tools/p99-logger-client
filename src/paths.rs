use super::{stream, Config};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub(super) fn health_temp(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".tmp");
    PathBuf::from(name)
}

/// Check every pair before opening outputs or repairing the stream spool.
pub(super) fn validate(config: &Config, config_path: &Path) -> Result<()> {
    let temp = config.health.as_deref().map(health_temp);
    let sysinfo = config.sysinfo_stamp();
    // The profile is optional: without its folder nothing is read or written there.
    let profile = config.pc_profile().filter(|path| {
        path.parent()
            .is_some_and(|folder| folder.as_os_str().is_empty() || folder.exists())
    });
    let paths = [
        ("config", Some(config_path)),
        ("assets", config.assets.as_deref()),
        ("output", config.output.as_deref()),
        ("health", config.health.as_deref()),
        ("health temporary file", temp.as_deref()),
        ("sysinfo stamp", sysinfo.as_deref()),
        ("pc_profile", profile),
        (
            "stream.spool",
            config.stream.as_ref().map(|s| s.spool.as_path()),
        ),
    ];
    for (index, (name, path)) in paths.iter().enumerate() {
        let Some(path) = path else { continue };
        for (other_name, other) in &paths[..index] {
            if let Some(other) = other {
                stream::require_distinct(path, other)
                    .with_context(|| format!("checking {name} and {other_name} paths"))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn health_and_temporary_writes_cannot_replace_the_log_without_streaming() {
        let mut config: Config = serde_json::from_str(
            r#"{"user":"test","pass":"test","server":"test","character":"test",
                "health":"chat.jsonl","output":"./chat.jsonl"}"#,
        )
        .unwrap();
        let source = Path::new("config.json");
        assert!(validate(&config, source).is_err());
        config.output = Some("chat.jsonl.tmp".into());
        assert!(validate(&config, source).is_err());
        config.output = Some("log.jsonl".into());
        validate(&config, source).unwrap();
        config.pc_profile = "log.jsonl".into();
        assert!(validate(&config, source).is_err());
    }

    #[test]
    fn config_assets_and_spool_are_protected_even_through_hard_links() {
        let dir = std::env::temp_dir().join(format!("p99-paths-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let source = dir.join("config.json");
        let assets = dir.join("assets.json");
        let health = dir.join("health.json");
        let temp = health_temp(&health);
        let mut config: Config = serde_json::from_value(serde_json::json!({
            "user":"test", "pass":"test", "server":"test", "character":"test",
            "health":health, "assets":assets, "output":dir.join("chat.jsonl"),
            "stream":{"listen":"127.0.0.1:0","stream_id":"test","token":"test",
                      "spool":dir.join("stream.jsonl")}
        }))
        .unwrap();
        fs::write(&source, "original").unwrap();
        fs::hard_link(&source, &temp).unwrap();
        assert!(validate(&config, &source).is_err());
        assert_eq!(fs::read_to_string(&source).unwrap(), "original");
        fs::remove_file(&temp).unwrap();
        validate(&config, &source).unwrap();
        config.stream.as_mut().unwrap().spool = temp;
        assert!(validate(&config, &source).is_err());
        config.stream = None;
        config.pc_profile = dir.join("sysinfo");
        assert!(validate(&config, &source).is_err());
        config.pc_profile = dir.join("missing").join("profile.json");
        validate(&config, &source).unwrap();
        config.output = Some(assets);
        assert!(validate(&config, &source).is_err());
        fs::remove_file(source).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
