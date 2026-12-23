use eq_network::{
    client::{
        CancellationToken, ClientEvent, ConnectionStage, ConnectionState, RunError, SessionStatus,
    },
    world::WorldEvent,
};
use eq_network_game::zoning::ZoningAnswer;
use std::{fmt, path::Path, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reason {
    Death,
    Zoning,
    LoginRejected,
    PlayerUnavailable,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Death => "the logged-in character died",
            Self::Zoning => "a zone transfer started",
            Self::LoginRejected => "login was rejected",
            Self::PlayerUnavailable => "cannot identify the logged-in character to watch for death",
        })
    }
}

impl std::error::Error for Reason {}

/// A fresh guard belongs to one login. Initial zone loading is expected.
#[derive(Default)]
pub(super) struct Guard {
    player: Option<(u64, u16)>,
}

impl Guard {
    pub(super) fn check(&mut self, event: &ClientEvent) -> anyhow::Result<()> {
        let reason = match event {
            ClientEvent::World(WorldEvent::Entered {
                session_id, player, ..
            }) => {
                if self.player.is_some() {
                    Reason::Zoning
                } else if player.spawn_id == 0 {
                    Reason::PlayerUnavailable
                } else {
                    self.player = Some((*session_id, player.spawn_id));
                    return Ok(());
                }
            }
            ClientEvent::World(WorldEvent::Death(death))
                if self
                    .player
                    .is_some_and(|(_, own)| u32::from(own) == death.spawn_id) =>
            {
                Reason::Death
            }
            ClientEvent::World(WorldEvent::BecameCorpse { spawn_id, .. })
                if self.player.is_some_and(|(_, own)| own == *spawn_id) =>
            {
                Reason::Death
            }
            ClientEvent::World(WorldEvent::ZoningAnswer(answer))
                if matches!(answer.event, ZoningAnswer::DeathBind)
                    && self.player.is_some_and(|(id, _)| id == answer.session_id) =>
            {
                Reason::Death
            }
            ClientEvent::World(WorldEvent::ZoneTransfer(_)) => Reason::Zoning,
            ClientEvent::Status(status)
                if self.player.is_some() && status.state == ConnectionState::Zoning =>
            {
                Reason::Zoning
            }
            ClientEvent::Progress(
                ConnectionStage::ConnectingWorld | ConnectionStage::ConnectingZone,
            ) if self.player.is_some() => Reason::Zoning,
            // In recording-only fallback the SDK stops delivering player deaths.
            ClientEvent::Progress(ConnectionStage::Recording) => Reason::PlayerUnavailable,
            _ => return Ok(()),
        };
        // Unwind the SDK synchronously so it cannot follow the handoff.
        Err(reason.into())
    }
}

pub(super) fn reason(error: &RunError) -> Option<Reason> {
    match error {
        RunError::Login(_) => Some(Reason::LoginRejected),
        RunError::PlayerAdmission(_) => Some(Reason::PlayerUnavailable),
        RunError::Handler(error) => error.downcast_ref::<Reason>().copied(),
        _ => None,
    }
}

/// The SDK and stream have closed. Exiting here would let Docker log in again.
pub(super) fn until_restart(reason: Reason, path: Option<&Path>, cancel: &CancellationToken) {
    eprintln!("Collector paused: {reason}. Restart the collector to log in again.");
    if let Some(path) = path {
        let stopped = SessionStatus::new(ConnectionState::Stopped, "");
        if let Err(error) = super::health(path, &stopped, Some(reason)) {
            eprintln!("Could not record paused state: {error}");
        }
    }
    while !cancel.is_cancelled() {
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(test)]
mod tests;
