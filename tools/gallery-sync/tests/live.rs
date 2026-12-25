use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    time::Duration,
};
use wawona_gallery_sync::{live::*, *};

fn config(pages: usize, candidates: usize, recent_only: bool) -> LiveConfig {
    LiveConfig {
        source: Config {
            scope: Scope {
                guild_id: "100".into(),
                channel_id: "200".into(),
            },
            source_salt: "a".repeat(64),
        },
        witness_message: "300".into(),
        witness_attachment: "600".into(),
        max_pages: pages,
        max_candidates: candidates,
        recent_only,
    }
}
fn png() -> Vec<u8> {
    let mut out = vec![];
    PngEncoder::new(&mut out)
        .write_image(&[12, 34, 56, 255], 1, 1, ExtendedColorType::Rgba8)
        .unwrap();
    out
}
fn msg(id: &str, attachment: &str, size: usize) -> Value {
    json!({"id":id,"channel_id":"200","timestamp":"2026-01-01T00:00:00+00:00","edited_timestamp":null,"author":{"id":"101","bot":false},"mentions":[],"type":0,"content":"synthetic private caption","attachments":[{"id":attachment,"url":format!("https://cdn.discordapp.com/attachments/200/{attachment}/sample.png?signature=synthetic-secret"),"filename":"sample.png","size":size,"content_type":"image/png"}]})
}
fn api(v: Value) -> Response {
    Response {
        status: 200,
        retry_after: None,
        remaining: None,
        reset_after: None,
        bytes: serde_json::to_vec(&v).unwrap(),
    }
}
fn err(status: u16) -> Response {
    Response {
        status,
        retry_after: None,
        remaining: None,
        reset_after: None,
        bytes: vec![],
    }
}
fn witness() -> Value {
    msg("300", "600", png().len())
}
fn channel() -> Request {
    Request::Channel("200".into())
}
fn wreq() -> Request {
    Request::Witness("200".into(), "300".into())
}
fn history(before: Option<&str>) -> Request {
    Request::History("200".into(), before.map(str::to_owned))
}
struct Mock {
    replies: VecDeque<(Request, Response)>,
    waits: Vec<Duration>,
    requests: usize,
}
impl Mock {
    fn new() -> Self {
        Self {
            replies: VecDeque::new(),
            waits: vec![],
            requests: 0,
        }
    }
    fn push(&mut self, r: Request, v: Response) {
        self.replies.push_back((r, v));
    }
    fn preflight(&mut self) {
        self.push(Request::Identity, api(json!({"id":"900","bot":true})));
        self.push(
            channel(),
            api(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
        );
        self.push(wreq(), api(witness()));
    }
    fn finish(&self) {
        assert!(self.replies.is_empty());
    }
}
impl Transport for Mock {
    fn get(&mut self, r: &Request, limit: usize) -> Result<Response> {
        let (expected, response) = self
            .replies
            .pop_front()
            .expect("unexpected outbound HTTP request");
        assert!(*r == expected, "wrong request type or path");
        assert!(response.bytes.len() <= limit || response.status == 429);
        self.requests += 1;
        Ok(response)
    }
    fn wait(&mut self, d: Duration) -> Result<()> {
        self.waits.push(d);
        Ok(())
    }
}
fn full_history(t: &mut Mock) {
    t.preflight();
    t.push(
        history(None),
        api(json!([msg("500", "700", png().len()), witness()])),
    );
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), api(witness()));
}

#[test]
fn complete_visibility_verified_and_metadata_only() {
    let mut t = Mock::new();
    full_history(&mut t);
    let out = ingest(&mut t, &config(4, 0, false), &BTreeMap::new(), None).unwrap();
    assert!(out.complete && out.checkpoint.is_none());
    assert_eq!(out.inventory.unwrap().entries.len(), 2);
    assert_eq!(out.deferred_candidates, 2);
    assert!(out.candidates.is_empty());
    t.finish();
}

#[test]
fn bounded_checkpoints_resume_with_no_signed_urls_or_captions() {
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!([msg("500", "700", png().len())])));
    t.push(wreq(), api(witness()));
    let first = ingest(&mut t, &config(1, 0, false), &BTreeMap::new(), None).unwrap();
    t.finish();
    assert!(!first.complete && first.inventory.is_none());
    let checkpoint = serde_json::to_string(&first.checkpoint.unwrap()).unwrap();
    assert!(
        !checkpoint.contains("synthetic")
            && !checkpoint.contains("https://")
            && !checkpoint.contains("sample.png")
    );
    let mut t = Mock::new();
    t.preflight();
    t.push(history(Some("500")), api(json!([witness()])));
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), api(witness()));
    let resumed = ingest(
        &mut t,
        &config(2, 0, false),
        &BTreeMap::new(),
        Some(serde_json::from_str(&checkpoint).unwrap()),
    )
    .unwrap();
    assert!(resumed.complete);
    assert_eq!(resumed.inventory.unwrap().entries.len(), 2);
    t.finish();
}

#[test]
fn recent_observations_never_infer_absence() {
    let mut t = Mock::new();
    full_history(&mut t);
    let old = ingest(&mut t, &config(4, 0, false), &BTreeMap::new(), None)
        .unwrap()
        .inventory
        .unwrap();
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!([msg("800", "850", png().len())])));
    t.push(wreq(), api(witness()));
    let recent = ingest(&mut t, &config(1, 0, true), &BTreeMap::new(), None).unwrap();
    assert!(!recent.complete && recent.checkpoint.is_none());
    let (merged, delta) =
        reconcile_inventory(recent.inventory.unwrap(), Some(&old), false).unwrap();
    assert_eq!(merged.entries.len(), 3);
    assert_eq!(delta.added, 1);
    assert_eq!(delta.absent_requires_review, 0);
    t.finish();
}

#[test]
fn unverified_bot_wrong_channel_and_missing_witness_fail_closed() {
    let mut t = Mock::new();
    t.push(Request::Identity, api(json!({"id":"900","bot":false})));
    assert!(ingest(&mut t, &config(2, 0, false), &BTreeMap::new(), None).is_err());
    t.finish();
    let mut t = Mock::new();
    t.push(Request::Identity, api(json!({"id":"900","bot":true})));
    t.push(
        channel(),
        api(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":11})),
    );
    assert!(ingest(&mut t, &config(2, 0, false), &BTreeMap::new(), None).is_err());
    t.finish();
    let mut t = Mock::new();
    t.push(Request::Identity, api(json!({"id":"900","bot":true})));
    t.push(
        channel(),
        api(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
    );
    let mut w = witness();
    w["attachments"] = json!([]);
    t.push(wreq(), api(w));
    assert!(ingest(&mut t, &config(2, 0, false), &BTreeMap::new(), None).is_err());
    t.finish();
}

#[test]
fn witness_exceptions_and_midscan_permission_loss_fail() {
    let mut t = Mock::new();
    t.push(Request::Identity, api(json!({"id":"900","bot":true})));
    t.push(
        channel(),
        api(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
    );
    let mut w = witness();
    w["mentions"] = json!([{"id":"900","bot":true}]);
    t.push(wreq(), api(w));
    assert!(ingest(&mut t, &config(2, 0, false), &BTreeMap::new(), None).is_err());
    t.finish();
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!([witness()])));
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), err(403));
    assert!(ingest(&mut t, &config(2, 0, false), &BTreeMap::new(), None).is_err());
    t.finish();
}

#[test]
fn server_retry_after_and_exhausted_bucket_waits() {
    let mut t = Mock::new();
    let mut rate = api(json!({"retry_after":1.25,"global":true}));
    rate.status = 429;
    rate.retry_after = Some("2.5".into());
    t.push(Request::Identity, rate);
    let mut identity = api(json!({"id":"900","bot":true}));
    identity.remaining = Some("0".into());
    identity.reset_after = Some("0.7".into());
    t.push(Request::Identity, identity);
    t.push(
        channel(),
        api(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
    );
    t.push(wreq(), api(witness()));
    t.push(history(None), err(502));
    t.push(history(None), api(json!([witness()])));
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), api(witness()));
    assert!(ingest(&mut t, &config(2, 0, false), &BTreeMap::new(), None).is_ok());
    assert!(
        t.waits.contains(&Duration::from_millis(2500))
            && t.waits.contains(&Duration::from_millis(700))
            && t.waits.contains(&Duration::from_secs(1))
    );
    t.finish();
}

#[test]
fn excessive_retry_redirect_and_missing_history_are_refused() {
    let mut t = Mock::new();
    let mut rate = api(json!({"retry_after":120}));
    rate.status = 429;
    t.push(Request::Identity, rate);
    assert!(ingest(&mut t, &config(2, 0, false), &BTreeMap::new(), None).is_err());
    assert!(t.waits.is_empty());
    t.finish();
    let mut t = Mock::new();
    t.push(Request::Identity, err(302));
    assert!(ingest(&mut t, &config(2, 0, false), &BTreeMap::new(), None).is_err());
    t.finish();
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!([])));
    assert!(ingest(&mut t, &config(2, 0, false), &BTreeMap::new(), None).is_err());
    t.finish();
}

#[test]
fn candidate_refresh_sanitizes_and_receipt_skips_unchanged_bytes() {
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!([witness()])));
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), api(witness()));
    t.push(wreq(), api(witness()));
    let raw = png();
    let url = witness()["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_owned();
    t.push(
        Request::Cdn(url),
        Response {
            bytes: raw,
            status: 200,
            retry_after: None,
            remaining: None,
            reset_after: None,
        },
    );
    let out = ingest(&mut t, &config(2, 1, false), &BTreeMap::new(), None).unwrap();
    t.finish();
    assert_eq!(out.candidates.len(), 1);
    let (candidate, bytes) = &out.candidates[0];
    assert_eq!(digest(bytes), candidate.asset.sha256);
    assert_eq!(out.hints[0].caption, "synthetic private caption");
    let text = serde_json::to_string(candidate).unwrap();
    assert!(!text.contains("synthetic") && !text.contains("https://"));
    let receipts = BTreeMap::from([(
        candidate.source_key.clone(),
        Receipt {
            fingerprint: candidate.fingerprint.clone(),
            state: ReceiptState::Sanitized,
        },
    )]);
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!([witness()])));
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), api(witness()));
    let replay = ingest(&mut t, &config(2, 1, false), &receipts, None).unwrap();
    assert!(replay.candidates.is_empty());
    t.finish();
}

#[test]
fn changed_or_unsafe_refreshed_url_never_fetched() {
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!([witness()])));
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), api(witness()));
    let mut edited = witness();
    edited["attachments"][0]["url"] = json!("https://example.invalid/private");
    t.push(wreq(), api(edited));
    let out = ingest(&mut t, &config(2, 1, false), &BTreeMap::new(), None).unwrap();
    assert_eq!(out.rejected_candidates, 1);
    assert!(out.candidates.is_empty());
    t.finish();
}

#[test]
fn corrupt_candidate_quarantine_is_distinct_from_sanitized() {
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!([witness()])));
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), api(witness()));
    t.push(wreq(), api(witness()));
    let url = witness()["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_owned();
    t.push(
        Request::Cdn(url),
        Response {
            bytes: vec![0; png().len()],
            status: 200,
            retry_after: None,
            remaining: None,
            reset_after: None,
        },
    );
    let out = ingest(&mut t, &config(2, 1, false), &BTreeMap::new(), None).unwrap();
    assert!(out.candidates.is_empty() && out.quarantined.len() == 1);
    assert!(matches!(
        out.quarantined.values().next().unwrap().state,
        ReceiptState::Quarantined
    ));
    t.finish();
}
