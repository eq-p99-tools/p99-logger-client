use super::*;
use eq_network::{
    client::LoginError,
    world::{titanium_player, Position},
};
use eq_network_game::{
    stamp::Admitted,
    zoning::{Death, ZoneOffer},
};

fn entered() -> ClientEvent {
    let mut spawn = [0; 385];
    spawn[340] = 7;
    let player = titanium_player(&[0; 19592], &spawn, 256.0).unwrap();
    ClientEvent::World(WorldEvent::Entered {
        capabilities: vec![],
        choices: vec![],
        session_id: 42,
        zone: "ecommons".into(),
        zone_id: 22,
        player: Box::new(player),
        far_clip: None,
        server: eq_network::client::ServerProtocol::Project1999.server(),
    })
}

fn death(id: u32) -> ClientEvent {
    ClientEvent::World(WorldEvent::Death(Death {
        spawn_id: id,
        killer_id: 7,
        corpse_id: 0,
        bind_zone_id: 0,
        killing_blow: None,
        corpse_name: None,
    }))
}

fn pause_on(guard: &mut Guard, event: ClientEvent) -> Option<Reason> {
    let err = guard.check(&event).unwrap_err();
    reason(&RunError::Handler(err))
}

#[test]
fn admission_is_allowed_but_a_later_transfer_interrupts_the_handler() {
    let mut guard = Guard::default();
    let zoning = || ClientEvent::Status(SessionStatus::new(ConnectionState::Zoning, "initial"));
    guard.check(&zoning()).unwrap();
    guard
        .check(&ClientEvent::Progress(ConnectionStage::ConnectingZone))
        .unwrap();
    guard.check(&entered()).unwrap();
    guard
        .check(&ClientEvent::Status(SessionStatus::new(
            ConnectionState::Connected,
            "ok",
        )))
        .unwrap();
    let transfer = ClientEvent::World(WorldEvent::ZoneTransfer(ZoneOffer {
        zone_id: 21,
        instance_id: 0,
        position: Position::default(),
        reason: 0,
        to_bind: false,
        solicited: true,
    }));
    assert_eq!(pause_on(&mut guard, transfer), Some(Reason::Zoning));
    assert_eq!(pause_on(&mut guard, zoning()), Some(Reason::Zoning));
    assert_eq!(pause_on(&mut guard, entered()), Some(Reason::Zoning));
}

#[test]
fn only_own_death_corpse_or_current_death_bind_pauses() {
    let mut guard = Guard::default();
    guard.check(&entered()).unwrap();
    let corpse = |spawn_id| {
        ClientEvent::World(WorldEvent::BecameCorpse {
            spawn_id,
            position: [0.0; 3],
        })
    };
    let bind = |session_id| {
        ClientEvent::World(WorldEvent::ZoningAnswer(Admitted {
            session_id,
            event: ZoningAnswer::DeathBind,
        }))
    };
    guard.check(&death(8)).unwrap();
    guard.check(&death(65543)).unwrap();
    guard.check(&corpse(8)).unwrap();
    guard.check(&bind(41)).unwrap();
    assert_eq!(pause_on(&mut guard, death(7)), Some(Reason::Death));
    assert_eq!(pause_on(&mut guard, corpse(7)), Some(Reason::Death));
    assert_eq!(pause_on(&mut guard, bind(42)), Some(Reason::Death));
}

#[test]
fn pause_when_monitoring_is_impossible_or_credentials_are_rejected() {
    assert_eq!(
        pause_on(
            &mut Guard::default(),
            ClientEvent::Progress(ConnectionStage::Recording)
        ),
        Some(Reason::PlayerUnavailable)
    );
    assert_eq!(
        reason(&RunError::Login(LoginError::InvalidCredentials)),
        Some(Reason::LoginRejected)
    );
    assert_eq!(
        reason(&RunError::Handler(anyhow::anyhow!("disk full"))),
        None
    );
    assert_eq!(reason(&RunError::Failed(anyhow::anyhow!("timeout"))), None);
}

#[test]
fn paused_health_survives_until_shutdown() {
    let path = std::env::temp_dir().join(format!("logger-hold-{}.json", std::process::id()));
    let cancel = CancellationToken::default();
    let worker_cancel = cancel.clone();
    let health = path.clone();
    let worker =
        std::thread::spawn(move || until_restart(Reason::Death, Some(&health), &worker_cancel));
    for _ in 0..200 {
        if path.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!worker.is_finished());
    cancel.cancel();
    worker.join().unwrap();
    let status: crate::HealthStatus =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(status.state, ConnectionState::Stopped);
    assert_eq!(status.paused, Some(Reason::Death));
    std::fs::remove_file(path).unwrap();
}
