use chrono::{DateTime, Duration as ChronoDuration, SecondsFormat, Utc};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Duration;
use wawona_gallery_sync::reactions::*;
use wawona_gallery_sync::{digest, Scope};

const SALT: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn scope() -> Scope {
    Scope {
        guild_id: "100".to_owned(),
        channel_id: "200".to_owned(),
    }
}

fn key(msg_id: &str, att_id: &str) -> String {
    let ns = format!(
        "sha256:{}",
        digest(format!("wawona-gallery-scope-v1\0{SALT}\0100\0200").as_bytes())
    );
    format!(
        "sha256:{}",
        digest(format!("{ns}\0{msg_id}\0{att_id}").as_bytes())
    )
}

fn ok_json(v: serde_json::Value) -> ReactionResponse {
    ReactionResponse {
        status: 200,
        retry_after: None,
        reset_after: None,
        remaining: Some("5".to_owned()),
        bytes: serde_json::to_vec(&v).unwrap(),
    }
}

fn no_content() -> ReactionResponse {
    ReactionResponse {
        status: 204,
        retry_after: None,
        reset_after: None,
        remaining: Some("5".to_owned()),
        bytes: Vec::new(),
    }
}

struct MockTransport {
    replies: VecDeque<ReactionResponse>,
    ops: Vec<String>,
    waits: Vec<Duration>,
}

impl MockTransport {
    fn new(replies: Vec<ReactionResponse>) -> Self {
        Self {
            replies: replies.into(),
            ops: Vec::new(),
            waits: Vec::new(),
        }
    }
}

impl ReactionTransport for MockTransport {
    fn send(
        &mut self,
        req: &ReactionRequest,
        _max_bytes: usize,
    ) -> wawona_gallery_sync::Result<ReactionResponse> {
        let label = match req {
            ReactionRequest::Identity => "GET /users/@me".to_owned(),
            ReactionRequest::Channel(c) => format!("GET /channels/{c}"),
            ReactionRequest::History(c, b) => format!("GET /channels/{c}/messages?before={b:?}"),
            ReactionRequest::PutOwnReaction(c, m, s) => {
                format!("PUT /channels/{c}/messages/{m}/reactions/{}/@me", s.emoji())
            }
            ReactionRequest::DeleteOwnReaction(c, m, s) => {
                format!(
                    "DELETE /channels/{c}/messages/{m}/reactions/{}/@me",
                    s.emoji()
                )
            }
            ReactionRequest::DeployedIndex => "GET /gallery/index.json".to_owned(),
            ReactionRequest::DeployedAsset(p) => format!("HEAD {p}"),
        };
        self.ops.push(label);
        self.replies.pop_front().ok_or("unexpected extra request")
    }

    fn wait(&mut self, d: Duration) -> wawona_gallery_sync::Result<()> {
        self.waits.push(d);
        Ok(())
    }
}

fn now() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-12-25T19:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

#[test]
fn lifecycle_seen_to_uploading_to_live_and_delete_before_put() {
    let mut state = ReactionState::new(String::new());
    let deployed = DeployedGallery {
        verified: true,
        live_sha256: BTreeSet::new(),
    };

    // 1. Discover -> Seen
    let mut t = MockTransport::new(vec![
        ok_json(json!({"id":"999","bot":true})),
        ok_json(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
        ok_json(json!([{
            "id":"500","channel_id":"200",
            "attachments":[{"id":"700","content_type":"image/png","filename":"a.png"}],
            "reactions":[{"me":false,"emoji":{"name":"👍"}}]
        }])),
        ok_json(json!([])),
        no_content(),
    ]);
    let cfg = ReactionSyncConfig {
        scope: scope(),
        source_salt: SALT.to_owned(),
        batch_limit: 10,
        status_by_source_key: BTreeMap::new(),
    };
    let s1 = sync_reactions(&mut t, &cfg, &mut state, &deployed, now()).unwrap();
    assert_eq!(s1.added, 1);
    assert_eq!(s1.seen, 1);
    assert!(t.ops.iter().any(|o| o.contains("PUT") && o.contains("👀")));
    // Human reaction 👍 was never deleted.
    assert!(!t
        .ops
        .iter()
        .any(|o| o.contains("DELETE") && o.contains("👍")));

    // 2. Duplicate run -> zero writes (idempotent).
    let mut t2 = MockTransport::new(vec![
        ok_json(json!({"id":"999","bot":true})),
        ok_json(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
        ok_json(json!([{
            "id":"500","channel_id":"200",
            "attachments":[{"id":"700","content_type":"image/png","filename":"a.png"}],
            "reactions":[{"me":true,"emoji":{"name":"👀"}},{"me":false,"emoji":{"name":"👍"}}]
        }])),
        ok_json(json!([])),
    ]);
    let s2 = sync_reactions(&mut t2, &cfg, &mut state, &deployed, now()).unwrap();
    assert_eq!(s2.already_correct, 1);
    assert_eq!(s2.added, 0);
    assert_eq!(s2.transitioned, 0);

    // 3. Uploading -> DELETE 👀 BEFORE PUT ⏳
    let mut map = BTreeMap::new();
    map.insert(
        key("500", "700"),
        ImagePipelineState::Uploading {
            started_at: (now() - ChronoDuration::minutes(10))
                .to_rfc3339_opts(SecondsFormat::AutoSi, true),
        },
    );
    let cfg3 = ReactionSyncConfig {
        status_by_source_key: map,
        ..ReactionSyncConfig {
            scope: scope(),
            source_salt: SALT.to_owned(),
            batch_limit: 10,
            status_by_source_key: BTreeMap::new(),
        }
    };
    let mut t3 = MockTransport::new(vec![
        ok_json(json!({"id":"999","bot":true})),
        ok_json(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
        ok_json(json!([{
            "id":"500","channel_id":"200",
            "attachments":[{"id":"700","content_type":"image/png","filename":"a.png"}],
            "reactions":[{"me":true,"emoji":{"name":"👀"}}]
        }])),
        ok_json(json!([])),
        no_content(),
        no_content(),
    ]);
    let s3 = sync_reactions(&mut t3, &cfg3, &mut state, &deployed, now()).unwrap();
    assert_eq!(s3.transitioned, 1);
    assert_eq!(s3.uploading, 1);
    let del_idx = t3
        .ops
        .iter()
        .position(|o| o.contains("DELETE") && o.contains("👀"))
        .unwrap();
    let put_idx = t3
        .ops
        .iter()
        .position(|o| o.contains("PUT") && o.contains("⏳"))
        .unwrap();
    assert!(del_idx < put_idx);

    // 4. Live -> DELETE ⏳ BEFORE PUT ✅
    let mut map_live = BTreeMap::new();
    map_live.insert(key("500", "700"), ImagePipelineState::Live);
    let cfg4 = ReactionSyncConfig {
        scope: scope(),
        source_salt: SALT.to_owned(),
        batch_limit: 10,
        status_by_source_key: map_live,
    };
    let mut t4 = MockTransport::new(vec![
        ok_json(json!({"id":"999","bot":true})),
        ok_json(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
        ok_json(json!([{
            "id":"500","channel_id":"200",
            "attachments":[{"id":"700","content_type":"image/png","filename":"a.png"}],
            "reactions":[{"me":true,"emoji":{"name":"⏳"}}]
        }])),
        ok_json(json!([])),
        no_content(),
        no_content(),
    ]);
    let s4 = sync_reactions(&mut t4, &cfg4, &mut state, &deployed, now()).unwrap();
    assert_eq!(s4.transitioned, 1);
    assert_eq!(s4.live, 1);
    let del_idx = t4
        .ops
        .iter()
        .position(|o| o.contains("DELETE") && o.contains("⏳"))
        .unwrap();
    let put_idx = t4
        .ops
        .iter()
        .position(|o| o.contains("PUT") && o.contains("✅"))
        .unwrap();
    assert!(del_idx < put_idx);
}

#[test]
fn multi_image_aggregation_and_stalled_upload_revert() {
    let t = now();
    let recent = (t - ChronoDuration::minutes(15)).to_rfc3339_opts(SecondsFormat::AutoSi, true);
    let stale = (t - ChronoDuration::hours(4)).to_rfc3339_opts(SecondsFormat::AutoSi, true);

    assert_eq!(
        aggregate_status(&[ImagePipelineState::Live, ImagePipelineState::Live], t),
        Some((ReactionStatus::Live, None))
    );
    assert_eq!(
        aggregate_status(&[ImagePipelineState::Live, ImagePipelineState::Seen], t),
        Some((ReactionStatus::Seen, Some("awaiting-review")))
    );
    assert_eq!(
        aggregate_status(
            &[
                ImagePipelineState::Live,
                ImagePipelineState::Quarantined {
                    reason: "icc".to_owned()
                }
            ],
            t
        ),
        Some((ReactionStatus::Seen, Some("quarantined")))
    );
    assert_eq!(
        aggregate_status(
            &[
                ImagePipelineState::Live,
                ImagePipelineState::Uploading {
                    started_at: recent.clone()
                }
            ],
            t
        ),
        Some((ReactionStatus::Uploading, None))
    );
    assert_eq!(
        aggregate_status(&[ImagePipelineState::Uploading { started_at: stale }], t),
        Some((ReactionStatus::Seen, Some("upload-stalled")))
    );
    assert_eq!(
        aggregate_status(
            &[
                ImagePipelineState::Uploading { started_at: recent },
                ImagePipelineState::Failed {
                    reason: "deploy".to_owned()
                }
            ],
            t
        ),
        Some((ReactionStatus::Seen, Some("pipeline-failed")))
    );
    assert_eq!(aggregate_status(&[], t), None);
}

#[test]
fn failed_deployment_never_shows_live() {
    let mut state = ReactionState::new(String::new());
    let mut map = BTreeMap::new();
    map.insert(key("500", "700"), ImagePipelineState::Live);
    let cfg = ReactionSyncConfig {
        scope: scope(),
        source_salt: SALT.to_owned(),
        batch_limit: 10,
        status_by_source_key: map,
    };
    let unverified = DeployedGallery {
        verified: false,
        live_sha256: BTreeSet::new(),
    };
    let mut t = MockTransport::new(vec![
        ok_json(json!({"id":"999","bot":true})),
        ok_json(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
        ok_json(json!([{
            "id":"500","channel_id":"200",
            "attachments":[{"id":"700","content_type":"image/png","filename":"a.png"}],
            "reactions":[]
        }])),
        ok_json(json!([])),
        no_content(),
    ]);
    let s = sync_reactions(&mut t, &cfg, &mut state, &unverified, now()).unwrap();
    assert_eq!(s.live, 0);
    assert_eq!(s.seen, 1);
    assert_eq!(
        state.messages["500"].reason.as_deref(),
        Some("deploy-not-verified")
    );
}

#[test]
fn http_429_retries_and_interrupted_duplicate_reactions_reconcile() {
    let mut state = ReactionState::new(String::new());
    let cfg = ReactionSyncConfig {
        scope: scope(),
        source_salt: SALT.to_owned(),
        batch_limit: 10,
        status_by_source_key: BTreeMap::new(),
    };
    let deployed = DeployedGallery::default();
    let mut t = MockTransport::new(vec![
        ok_json(json!({"id":"999","bot":true})),
        ok_json(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
        ok_json(json!([{
            "id":"500","channel_id":"200",
            "attachments":[{"id":"700","content_type":"image/png","filename":"a.png"}],
            "reactions":[
                {"me":true,"emoji":{"name":"👀"}},
                {"me":true,"emoji":{"name":"⏳"}}
            ]
        }])),
        ok_json(json!([])),
        ReactionResponse {
            status: 429,
            retry_after: Some("1.5".to_owned()),
            reset_after: None,
            remaining: Some("0".to_owned()),
            bytes: serde_json::to_vec(&json!({"retry_after": 1.5})).unwrap(),
        },
        no_content(),
    ]);
    let s = sync_reactions(&mut t, &cfg, &mut state, &deployed, now()).unwrap();
    assert_eq!(s.rate_limit_retries, 1);
    assert_eq!(s.seen, 1);
    assert!(t.waits.iter().any(|d| *d >= Duration::from_millis(1500)));
    assert!(t
        .ops
        .iter()
        .any(|o| o.contains("DELETE") && o.contains("⏳")));
    assert!(!t.ops.iter().any(|o| o.contains("PUT")));
}

#[test]
fn batch_limit_defers_excess_and_skips_non_image_messages() {
    let mut state = ReactionState::new(String::new());
    let cfg = ReactionSyncConfig {
        scope: scope(),
        source_salt: SALT.to_owned(),
        batch_limit: 1,
        status_by_source_key: BTreeMap::new(),
    };
    let deployed = DeployedGallery::default();
    let mut t = MockTransport::new(vec![
        ok_json(json!({"id":"999","bot":true})),
        ok_json(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
        ok_json(json!([
            {"id":"502","channel_id":"200","attachments":[{"id":"702","content_type":"image/png","filename":"b.png"}],"reactions":[]},
            {"id":"501","channel_id":"200","attachments":[],"reactions":[]},
            {"id":"500","channel_id":"200","attachments":[{"id":"700","content_type":"image/png","filename":"a.png"}],"reactions":[]}
        ])),
        ok_json(json!([])),
        no_content(),
    ]);
    let s = sync_reactions(&mut t, &cfg, &mut state, &deployed, now()).unwrap();
    assert_eq!(s.total_messages_with_images, 2);
    assert_eq!(s.added, 1);
    assert_eq!(s.deferred, 1);
}

#[test]
fn deployed_gallery_verification_checks_index_and_asset_head() {
    let sha = "a".repeat(64);
    let mut t = MockTransport::new(vec![
        ok_json(json!({
            "entries": [
                {"id": format!("sha256:{sha}"), "derivatives": {"largest": "/gallery/assets/a.jpg"}}
            ]
        })),
        ReactionResponse {
            status: 200,
            retry_after: None,
            reset_after: None,
            remaining: None,
            bytes: Vec::new(),
        },
    ]);
    let d = fetch_deployed_gallery(&mut t);
    assert!(d.verified);
    assert!(d.live_sha256.contains(&sha));

    let mut fail = MockTransport::new(vec![ReactionResponse {
        status: 503,
        retry_after: None,
        reset_after: None,
        remaining: None,
        bytes: Vec::new(),
    }]);
    assert!(!fetch_deployed_gallery(&mut fail).verified);
}
