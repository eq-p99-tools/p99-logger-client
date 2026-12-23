use anyhow::{bail, Context, Result};
use eq_network::client::RunOptions;
use std::{num::NonZeroU64, time::Duration};

/// Parse the entire suffix after CONFIG so a malformed one-shot run cannot
/// silently start an unattended collector.
pub(super) fn run_options(args: &[String]) -> Result<RunOptions> {
    let mut options = RunOptions::default();
    match args {
        [] => {}
        [flag] if flag == "--world-only" => options.world_only = true,
        [flag, value] if flag == "--duration" => {
            let seconds = value
                .parse::<NonZeroU64>()
                .context("--duration requires a positive whole number of seconds")?;
            options.zone_duration = Some(Duration::from_secs(seconds.get()));
        }
        _ => bail!("usage: p99-logger-client CONFIG [--world-only | --duration SECONDS]"),
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_continuous_and_one_shot_runs() {
        let continuous = run_options(&[]).unwrap();
        assert!(!continuous.world_only);
        assert_eq!(continuous.zone_duration, None);

        let world = run_options(&["--world-only".into()]).unwrap();
        assert!(world.world_only);
        assert_eq!(world.zone_duration, None);

        let timed = run_options(&["--duration".into(), "15".into()]).unwrap();
        assert!(!timed.world_only);
        assert_eq!(timed.zone_duration, Some(Duration::from_secs(15)));
    }

    #[test]
    fn rejects_malformed_or_conflicting_options() {
        for line in [
            "--world-onyl",
            "extra.json",
            "--duration",
            "--duration 0",
            "--duration -1",
            "--duration 0.5",
            "--duration 18446744073709551616",
            "--duration --world-only",
            "--world-only --world-only",
            "--duration 10 --duration 20",
            "--world-only --duration 10",
            "--duration 10 --world-only",
            "--duration 10 extra",
        ] {
            let args: Vec<_> = line.split_whitespace().map(String::from).collect();
            assert!(run_options(&args).is_err(), "accepted {line}");
        }
    }
}
