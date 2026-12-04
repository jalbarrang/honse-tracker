mod config;
mod publisher;
mod transport;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

pub use config::{BearerToken, Channels, Config};
pub use prost::Message;
pub use publisher::Metrics;

#[allow(clippy::large_enum_variant, clippy::doc_markdown)]
pub mod pb {
    include!(concat!(env!("OUT_DIR"), "/hachimi.telemetry.v1.rs"));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Career,
    CareerExtras,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static SEQ: AtomicU32 = AtomicU32::new(0);
static CHANNELS: OnceLock<config::Channels> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitOutcome {
    Disabled,
    InvalidEndpoint(String),
    MissingToken(String),
    Enabled { endpoint: String },
}

pub fn init(cfg_path: Option<PathBuf>) -> InitOutcome {
    let cfg = match cfg_path {
        Some(p) => Config::load(&p),
        None => Config::default(),
    };
    let _ = CHANNELS.set(cfg.channels.clone());
    if !cfg.enabled {
        return InitOutcome::Disabled;
    }
    let Some(endpoint) = publisher::endpoint_from(&cfg) else {
        return InitOutcome::InvalidEndpoint(cfg.endpoint.clone());
    };
    let token = cfg.token_file().and_then(|f| config::load_token(&f));
    publisher::start(endpoint, token);
    ENABLED.store(true, Ordering::Release);
    InitOutcome::Enabled {
        endpoint: cfg.endpoint.clone(),
    }
}

#[must_use]
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

#[must_use]
pub fn channel_enabled(channel: Channel) -> bool {
    if !is_enabled() {
        return false;
    }
    let Some(ch) = CHANNELS.get() else {
        return false;
    };
    match channel {
        Channel::Career => ch.career,
        Channel::CareerExtras => ch.career_extras,
    }
}

pub fn publish(source: &str, payload: pb::envelope::Payload) {
    if !is_enabled() {
        return;
    }
    let envelope = pb::Envelope {
        sent_at_ms: now_ms(),
        seq: SEQ.fetch_add(1, Ordering::Relaxed),
        source: source.to_string(),
        payload: Some(payload),
    };
    publisher::enqueue(envelope.encode_to_vec());
}

pub fn shutdown() {
    ENABLED.store(false, Ordering::Release);
    publisher::stop();
}

#[must_use]
pub fn dropped_count() -> u64 {
    publisher::dropped_count()
}

#[must_use]
pub fn metrics() -> Metrics {
    publisher::metrics()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_roundtrip() {
        let env = pb::Envelope {
            sent_at_ms: 123,
            seq: 7,
            source: "training-tracker".to_string(),
            payload: Some(pb::envelope::Payload::CareerSnapshot(pb::CareerSnapshot::default())),
        };
        let bytes = env.encode_to_vec();
        let back = pb::Envelope::decode(bytes.as_slice()).expect("decode");
        assert_eq!(back.seq, 7);
        assert_eq!(back.source, "training-tracker");
        match back.payload.expect("payload") {
            pb::envelope::Payload::CareerSnapshot(snapshot) => {
                assert_eq!(snapshot.current_turn, 0);
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn envelope_legacy_variants_decode_with_pinned_field_numbers() {
        let snap_env = pb::Envelope {
            sent_at_ms: 1,
            seq: 1,
            source: "training-tracker".to_string(),
            payload: Some(pb::envelope::Payload::CareerSnapshot(pb::CareerSnapshot {
                current_turn: 42,
                ..Default::default()
            })),
        };
        let bytes = snap_env.encode_to_vec();
        assert!(bytes.contains(&0x52), "career_snapshot must keep field number 10");
        match pb::Envelope::decode(bytes.as_slice()).expect("decode").payload {
            Some(pb::envelope::Payload::CareerSnapshot(s)) => assert_eq!(s.current_turn, 42),
            other => panic!("wrong variant: {other:?}"),
        }

        let extras_env = pb::Envelope {
            sent_at_ms: 2,
            seq: 2,
            source: "training-tracker".to_string(),
            payload: Some(pb::envelope::Payload::CareerExtras(pb::CareerExtras {
                skill_points: Some(300),
                ..Default::default()
            })),
        };
        let bytes = extras_env.encode_to_vec();
        assert!(bytes.contains(&0x5A), "career_extras must keep field number 11");
        match pb::Envelope::decode(bytes.as_slice()).expect("decode").payload {
            Some(pb::envelope::Payload::CareerExtras(e)) => assert_eq!(e.skill_points, Some(300)),
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn envelope_settled_turn_roundtrip_is_atomic() {
        let turn = pb::SettledTurn {
            capture_id: "career-77-turn-12".to_string(),
            captured_at_ms: 1_700_000_000_000,
            snapshot: Some(pb::CareerSnapshot {
                is_playing: true,
                current_turn: 12,
                speed: 800,
                ..Default::default()
            }),
            extras: Some(pb::CareerExtras {
                skill_points: Some(500),
                skills: vec![pb::AcquiredSkill {
                    master_id: 100,
                    level: 2,
                    name: "Test".to_string(),
                }],
                ..Default::default()
            }),
        };
        let env = pb::Envelope {
            sent_at_ms: 3,
            seq: 3,
            source: "training-tracker".to_string(),
            payload: Some(pb::envelope::Payload::SettledTurn(turn)),
        };
        let bytes = env.encode_to_vec();
        assert!(bytes.contains(&0x62), "settled_turn must sit on field number 12");
        let back = pb::Envelope::decode(bytes.as_slice()).expect("decode");
        let Some(pb::envelope::Payload::SettledTurn(turn)) = back.payload else {
            panic!("wrong variant");
        };
        assert_eq!(turn.capture_id, "career-77-turn-12");
        assert_eq!(turn.captured_at_ms, 1_700_000_000_000);
        let snap = turn.snapshot.expect("snapshot present");
        assert!(snap.is_playing);
        assert_eq!(snap.current_turn, 12);
        assert_eq!(snap.speed, 800);
        let extras = turn.extras.expect("extras present");
        assert_eq!(extras.skill_points, Some(500));
        assert_eq!(extras.skills.len(), 1);
        assert_eq!(extras.skills[0].master_id, 100);
    }

    #[test]
    fn init_outcomes_fail_closed_without_starting() {
        let dir = std::env::temp_dir().join(format!("honse-telemetry-init-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tempdir");

        assert_eq!(init(Some(dir.join("absent.json"))), InitOutcome::Disabled);
        assert!(!is_enabled());

        let cfg = dir.join("bad-endpoint.json");
        std::fs::write(&cfg, r#"{"enabled":true,"endpoint":"https://127.0.0.1/v1/turns"}"#).expect("write");
        assert!(matches!(init(Some(cfg)), InitOutcome::InvalidEndpoint(_)));
        assert!(!is_enabled());

        let missing_token = dir.join("no-install.json");
        let cfg = dir.join("no-token.json");
        std::fs::write(
            &cfg,
            format!(
                r#"{{"enabled":true,"auth":{{"token_file":{}}}}}"#,
                serde_json::to_string(&missing_token).expect("path json")
            ),
        )
        .expect("write");
        match init(Some(cfg)) {
            InitOutcome::Enabled { .. } => {}
            other => panic!("expected Enabled (auth optional), got {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn publish_disabled_is_noop() {
        publish(
            "training-tracker",
            pb::envelope::Payload::CareerSnapshot(pb::CareerSnapshot::default()),
        );
    }

    #[test]
    fn channel_disabled_when_not_enabled() {
        assert!(!channel_enabled(Channel::Career));
    }
}
