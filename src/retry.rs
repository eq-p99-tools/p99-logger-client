use crate::pause;
use anyhow::Result;
use eq_network::client::{
    CancellationToken, Client, ClientEvent, ConnectionState, RunError, RunOptions,
};
use std::time::{Duration, Instant};

const MAX_DELAY: Duration = Duration::from_secs(300);

struct Backoff {
    initial: Duration,
    next: Duration,
}

impl Backoff {
    fn new(initial: Duration) -> Self {
        let initial = initial.min(MAX_DELAY);
        Self {
            initial,
            next: initial,
        }
    }

    fn after_failure(&mut self, connected_for: Option<Duration>) -> Duration {
        // A brief admission followed by an immediate drop is still a failure.
        if connected_for.is_some_and(|uptime| uptime >= self.initial) {
            self.next = self.initial;
        }
        let delay = self.next;
        self.next = (delay * 2).min(MAX_DELAY);
        delay
    }
}

fn should_retry(options: &RunOptions, error: &RunError) -> bool {
    !options.world_only
        && options.zone_duration.is_none()
        && matches!(error, RunError::Failed(_) | RunError::Terminated(_))
}

/// Keep the log and stream open between sessions. Only this loop schedules retries.
pub fn run(
    client: &Client,
    cancel: &CancellationToken,
    mut options: RunOptions,
    initial: Duration,
    mut handle: impl FnMut(ClientEvent) -> Result<()>,
) -> Result<Option<pause::Reason>> {
    options.reconnect = false;
    let mut backoff = Backoff::new(initial);
    while !cancel.is_cancelled() {
        let mut guard = pause::Guard::default();
        let mut connected_at = None;
        let result = client.run(cancel, options, |event| {
            guard.check(&event)?;
            if let ClientEvent::Status(status) = &event {
                if status.state == ConnectionState::Connected {
                    connected_at.get_or_insert_with(Instant::now);
                }
            }
            handle(event)
        });
        let error = match result {
            Ok(()) => break,
            Err(error) if should_retry(&options, &error) => error,
            Err(error) => {
                if !options.world_only && options.zone_duration.is_none() {
                    if let Some(reason) = pause::reason(&error) {
                        return Ok(Some(reason));
                    }
                }
                return Err(error.into());
            }
        };
        let delay = backoff.after_failure(connected_at.map(|at| at.elapsed()));
        eprintln!(
            "Connection ended: {error:#}. Reconnecting in {} seconds",
            delay.as_secs()
        );
        wait(cancel, delay);
    }
    Ok(None)
}

fn wait(cancel: &CancellationToken, delay: Duration) {
    let started = Instant::now();
    while !cancel.is_cancelled() {
        let Some(remaining) = delay.checked_sub(started.elapsed()) else {
            break;
        };
        std::thread::sleep(remaining.min(Duration::from_millis(200)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eq_network::client::{LoginError, PlayerAdmissionError};

    #[test]
    fn retries_continue_past_the_sdk_limit_and_reset_after_a_stable_session() {
        let mut backoff = Backoff::new(Duration::from_secs(crate::default_reconnect()));
        for seconds in [30, 60, 120, 240, 300, 300, 300] {
            assert_eq!(backoff.after_failure(None).as_secs(), seconds);
        }
        assert_eq!(
            backoff.after_failure(Some(Duration::from_secs(29))),
            MAX_DELAY
        );
        assert_eq!(
            backoff
                .after_failure(Some(Duration::from_secs(30)))
                .as_secs(),
            30
        );
        assert_eq!(backoff.after_failure(None).as_secs(), 60);
    }

    #[test]
    fn custom_delays_are_capped_even_on_the_first_retry() {
        let mut backoff = Backoff::new(Duration::from_secs(175));
        assert_eq!(backoff.after_failure(None).as_secs(), 175);
        assert_eq!(backoff.after_failure(None), MAX_DELAY);
        assert_eq!(Backoff::new(Duration::MAX).after_failure(None), MAX_DELAY);
    }

    #[test]
    fn terminal_failures_and_one_shot_modes_do_not_retry() {
        let mut options = RunOptions::default();
        let transient = RunError::Failed(anyhow::anyhow!("timed out"));
        assert!(should_retry(&options, &transient));
        assert!(!should_retry(
            &options,
            &RunError::Login(LoginError::InvalidCredentials)
        ));
        assert!(!should_retry(
            &options,
            &RunError::PlayerAdmission(PlayerAdmissionError)
        ));
        assert!(!should_retry(
            &options,
            &RunError::Handler(anyhow::anyhow!("disk full"))
        ));
        options.world_only = true;
        assert!(!should_retry(&options, &transient));
        options.world_only = false;
        options.zone_duration = Some(Duration::from_secs(30));
        assert!(!should_retry(&options, &transient));
    }
}
