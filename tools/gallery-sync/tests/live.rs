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
        diagnose_quarantine: false,
        retry_embedded_profile: false,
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
        oversized: false,
        retry_after: None,
        remaining: None,
        reset_after: None,
        bytes: serde_json::to_vec(&v).unwrap(),
    }
}
fn err(status: u16) -> Response {
    Response {
        status,
        oversized: false,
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
            oversized: false,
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
            reason: None,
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
            oversized: false,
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

#[test]
fn rejection_classes_are_closed_and_legacy_receipts_remain_readable() {
    let old: Receipt =
        serde_json::from_value(json!({"fingerprint":"a".repeat(64),"state":"quarantined"}))
            .unwrap();
    assert!(matches!(old.state, ReceiptState::Quarantined) && old.reason.is_none());
    assert_eq!(
        classify_sanitizer_error("embedded color profile requires managed conversion"),
        RejectionReason::EmbeddedColorProfile
    );
    assert_eq!(
        classify_sanitizer_error("invalid color profile"),
        RejectionReason::InvalidColorProfile
    );
    assert_eq!(
        classify_sanitizer_error("animated PNG requires separate review"),
        RejectionReason::AnimatedPng
    );
    assert_eq!(
        classify_sanitizer_error("unsupported image depth"),
        RejectionReason::UnsupportedImageDepth
    );
    assert_eq!(
        classify_sanitizer_error("image pixel limit"),
        RejectionReason::ImagePixelLimit
    );
    assert_eq!(
        classify_sanitizer_error("untrusted error text"),
        RejectionReason::OtherSanitizerRejection
    );
    assert_eq!(
        serde_json::to_string(&RejectionReason::EmbeddedColorProfile).unwrap(),
        "\"embedded-color-profile\""
    );
}

fn diagnostic_fixture() -> (Checkpoint, BTreeMap<String, Receipt>, Vec<Value>) {
    retry_fixture(png().len())
}

fn retry_fixture(size: usize) -> (Checkpoint, BTreeMap<String, Receipt>, Vec<Value>) {
    let messages = vec![msg("500", "700", size), msg("400", "650", size), witness()];
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!(&messages)));
    t.push(wreq(), api(witness()));
    let first = ingest(&mut t, &config(1, 0, false), &BTreeMap::new(), None).unwrap();
    t.finish();
    assert!(first.inventory.is_none() && first.checkpoint.is_some());
    let checkpoint = first.checkpoint.unwrap();
    let value = serde_json::to_value(&checkpoint).unwrap();
    let mut receipts = BTreeMap::new();
    let mut selected = Vec::new();
    // Choose exactly two opaque locator keys from the synthetic fixture, as an
    // existing private quarantine index does. The third is never downloaded.
    for (key, row) in value["entries"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(key, _)| value["locators"][*key]["message_id"] != "300")
    {
        receipts.insert(
            key.clone(),
            Receipt {
                fingerprint: row["fingerprint"].as_str().unwrap().to_owned(),
                state: ReceiptState::Quarantined,
                reason: None,
            },
        );
        let wanted = value["locators"][key]["message_id"].as_str().unwrap();
        selected.push(messages.iter().find(|m| m["id"] == wanted).unwrap().clone());
    }
    (checkpoint, receipts, selected)
}

fn diagnostic_preflight(t: &mut Mock) {
    t.preflight();
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), api(witness()));
}

#[test]
fn diagnostic_retries_only_matching_quarantines_and_never_stages_bytes() {
    let (checkpoint, receipts, selected) = diagnostic_fixture();
    let mut t = Mock::new();
    diagnostic_preflight(&mut t);
    for (i, message) in selected.iter().enumerate() {
        t.push(
            Request::Witness("200".into(), message["id"].as_str().unwrap().to_owned()),
            api(message.clone()),
        );
        let bytes = if i == 0 { vec![0; png().len()] } else { png() };
        t.push(
            Request::Cdn(
                message["attachments"][0]["url"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
            ),
            Response {
                status: 200,
                oversized: false,
                retry_after: None,
                reset_after: None,
                remaining: None,
                bytes,
            },
        );
    }
    let mut cfg = config(1, 2, false);
    cfg.diagnose_quarantine = true;
    let out = ingest(&mut t, &cfg, &receipts, Some(checkpoint)).unwrap();
    t.finish();
    assert_eq!(out.diagnostic_attempted, 2);
    assert!(out.complete && out.checkpoint.is_some());
    assert_eq!(out.inventory.as_ref().unwrap().entries.len(), 3);
    assert!(out.candidates.is_empty() && out.hints.is_empty());
    assert_eq!(out.quarantined.len(), 2);
    assert!(out
        .quarantined
        .values()
        .all(|r| matches!(r.state, ReceiptState::Quarantined)));
    assert_eq!(
        out.reason_counts[&RejectionReason::UnrecognizedImageFormat],
        1
    );
    assert_eq!(
        out.reason_counts[&RejectionReason::RetrySanitizedStillQuarantined],
        1
    );
    let summary = serde_json::to_string(&out.reason_counts).unwrap();
    assert!(
        !summary.contains("synthetic")
            && !summary.contains("sha256")
            && !summary.contains("https://")
    );
}

#[test]
fn diagnostic_mismatched_fingerprint_refuses_before_any_candidate_download() {
    let (checkpoint, mut receipts, _) = diagnostic_fixture();
    receipts.values_mut().next().unwrap().fingerprint = "f".repeat(64);
    let mut t = Mock::new();
    diagnostic_preflight(&mut t);
    let mut cfg = config(1, 2, false);
    cfg.diagnose_quarantine = true;
    assert!(ingest(&mut t, &cfg, &receipts, Some(checkpoint)).is_err());
    t.finish();
}

#[test]
fn diagnostic_scope_and_budget_are_not_optional() {
    let (checkpoint, receipts, _) = diagnostic_fixture();
    let mut no_prior = Mock::new();
    let mut cfg = config(1, 2, false);
    cfg.diagnose_quarantine = true;
    assert!(ingest(&mut no_prior, &cfg, &receipts, None).is_err());
    no_prior.finish();
    let mut too_many = Mock::new();
    let mut cfg = config(1, 3, false);
    cfg.diagnose_quarantine = true;
    assert!(ingest(&mut too_many, &cfg, &receipts, Some(checkpoint)).is_err());
    too_many.finish();
}

#[test]
fn diagnostic_never_retries_already_classified_quarantine_or_sanitized_receipt() {
    let (checkpoint, mut receipts, _) = diagnostic_fixture();
    for receipt in receipts.values_mut() {
        receipt.reason = Some(RejectionReason::EmbeddedColorProfile);
    }
    let mut t = Mock::new();
    let mut cfg = config(1, 2, false);
    cfg.diagnose_quarantine = true;
    assert!(ingest(&mut t, &cfg, &receipts, Some(checkpoint)).is_err());
    t.finish();
}

fn profiled_png() -> Vec<u8> {
    let mut out = vec![];
    let mut encoder = PngEncoder::new(&mut out);
    encoder
        .set_icc_profile(moxcms::ColorProfile::new_display_p3().encode().unwrap())
        .unwrap();
    encoder
        .write_image(&[128, 64, 32, 255], 1, 1, ExtendedColorType::Rgba8)
        .unwrap();
    out
}

#[test]
fn targeted_color_retry_stages_only_exact_previously_classified_profiles() {
    let raw = profiled_png();
    let (checkpoint, mut receipts, selected) = retry_fixture(raw.len());
    for r in receipts.values_mut() {
        r.reason = Some(RejectionReason::EmbeddedColorProfile);
    }
    let mut t = Mock::new();
    diagnostic_preflight(&mut t);
    for m in &selected {
        t.push(
            Request::Witness("200".into(), m["id"].as_str().unwrap().into()),
            api(m.clone()),
        );
        t.push(
            Request::Cdn(m["attachments"][0]["url"].as_str().unwrap().into()),
            Response {
                status: 200,
                oversized: false,
                retry_after: None,
                remaining: None,
                reset_after: None,
                bytes: raw.clone(),
            },
        );
    }
    let mut cfg = config(1, 2, false);
    cfg.retry_embedded_profile = true;
    let out = ingest(&mut t, &cfg, &receipts, Some(checkpoint)).unwrap();
    t.finish();
    assert_eq!(out.profile_retry_attempted, 2);
    assert_eq!(out.diagnostic_attempted, 0);
    assert!(out.complete && out.checkpoint.is_some());
    assert_eq!(out.candidates.len(), 2);
    assert!(out.quarantined.is_empty());
    assert_eq!(out.candidates[0].0.asset, out.candidates[1].0.asset);
    for (_, png) in out.candidates {
        let pixels = image::load_from_memory(&png).unwrap().into_rgba8();
        assert!(pixels
            .get_pixel(0, 0)
            .0
            .iter()
            .zip([138, 59, 21, 255])
            .all(|(a, b)| a.abs_diff(b) <= 2));
        assert!(!png.windows(4).any(|v| v == b"iCCP"));
    }
}

#[test]
fn targeted_color_retry_cannot_stage_unprofiled_or_unclassified_images() {
    let (checkpoint, mut receipts, selected) = diagnostic_fixture();
    let mut cfg = config(1, 2, false);
    cfg.retry_embedded_profile = true;
    let mut t = Mock::new();
    assert!(ingest(
        &mut t,
        &cfg,
        &receipts,
        Some(serde_json::from_value(serde_json::to_value(&checkpoint).unwrap()).unwrap())
    )
    .is_err());
    t.finish();
    for r in receipts.values_mut() {
        r.reason = Some(RejectionReason::EmbeddedColorProfile);
    }
    diagnostic_preflight(&mut t);
    for m in &selected {
        t.push(
            Request::Witness("200".into(), m["id"].as_str().unwrap().into()),
            api(m.clone()),
        );
        t.push(
            Request::Cdn(m["attachments"][0]["url"].as_str().unwrap().into()),
            Response {
                status: 200,
                oversized: false,
                retry_after: None,
                remaining: None,
                reset_after: None,
                bytes: png(),
            },
        );
    }
    let out = ingest(&mut t, &cfg, &receipts, Some(checkpoint)).unwrap();
    t.finish();
    assert!(out.candidates.is_empty() && out.hints.is_empty());
    assert_eq!(
        out.reason_counts[&RejectionReason::RefreshedProfileAbsent],
        2
    );
    assert_eq!(out.quarantined.len(), 2);
}

#[test]
fn twelve_item_backfill_resumes_remaining_without_repeat_downloads() {
    let bytes = png();
    let mut messages: Vec<_> = (0..12)
        .rev()
        .map(|i| {
            msg(
                &format!("{}", 400 + i),
                &format!("{}", 700 + i),
                bytes.len(),
            )
        })
        .collect();
    messages.push(witness());
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!(&messages)));
    t.push(wreq(), api(witness()));
    let first = ingest(&mut t, &config(1, 0, false), &BTreeMap::new(), None).unwrap();
    t.finish();
    let checkpoint = first.checkpoint.unwrap();
    let snapshot = serde_json::to_value(&checkpoint).unwrap();
    let order: Vec<_> = snapshot["locators"]
        .as_object()
        .unwrap()
        .values()
        .map(|v| v["message_id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(order.len(), 13);
    let enqueue = |t: &mut Mock, id: &str| {
        let m = messages.iter().find(|m| m["id"] == id).unwrap();
        t.push(Request::Witness("200".into(), id.into()), api(m.clone()));
        t.push(
            Request::Cdn(m["attachments"][0]["url"].as_str().unwrap().into()),
            Response {
                status: 200,
                oversized: false,
                retry_after: None,
                remaining: None,
                reset_after: None,
                bytes: bytes.clone(),
            },
        );
    };
    diagnostic_preflight(&mut t);
    for id in &order[..12] {
        enqueue(&mut t, id);
    }
    let a = ingest(
        &mut t,
        &config(1, 12, false),
        &BTreeMap::new(),
        Some(checkpoint),
    )
    .unwrap();
    t.finish();
    assert_eq!(a.candidates.len(), 12);
    assert_eq!(a.deferred_candidates, 1);
    let receipts = a
        .candidates
        .iter()
        .map(|(c, _)| {
            (
                c.source_key.clone(),
                Receipt {
                    fingerprint: c.fingerprint.clone(),
                    state: ReceiptState::Sanitized,
                    reason: None,
                },
            )
        })
        .collect();
    diagnostic_preflight(&mut t);
    enqueue(&mut t, &order[12]);
    let b = ingest(&mut t, &config(1, 12, false), &receipts, a.checkpoint).unwrap();
    t.finish();
    assert_eq!(b.candidates.len(), 1);
    assert_eq!(b.deferred_candidates, 0);
    assert!(b.complete && b.checkpoint.is_none());
}

#[test]
fn oversized_successful_cdn_quarantines_exact_candidate_and_continues() {
    let bytes = png();
    let messages = vec![
        msg("500", "700", bytes.len()),
        msg("400", "650", bytes.len()),
        witness(),
    ];
    let (checkpoint, _, _) = diagnostic_fixture();
    let snapshot = serde_json::to_value(&checkpoint).unwrap();
    let order: Vec<_> = snapshot["locators"]
        .as_object()
        .unwrap()
        .values()
        .map(|v| v["message_id"].as_str().unwrap().to_owned())
        .collect();
    let mut t = Mock::new();
    diagnostic_preflight(&mut t);
    for (i, id) in order[..2].iter().enumerate() {
        let m = messages.iter().find(|m| m["id"] == id.as_str()).unwrap();
        t.push(Request::Witness("200".into(), id.clone()), api(m.clone()));
        t.push(
            Request::Cdn(m["attachments"][0]["url"].as_str().unwrap().into()),
            Response {
                status: 200,
                oversized: i == 0,
                retry_after: None,
                remaining: (i == 0).then(|| "0".to_owned()),
                reset_after: (i == 0).then(|| "0.5".to_owned()),
                bytes: if i == 0 { vec![] } else { bytes.clone() },
            },
        );
    }
    let out = ingest(
        &mut t,
        &config(1, 2, false),
        &BTreeMap::new(),
        Some(checkpoint),
    )
    .unwrap();
    t.finish();
    assert!(out.complete && out.checkpoint.is_some());
    assert_eq!(out.candidates.len(), 1);
    assert_eq!(out.rejected_candidates, 1);
    assert_eq!(out.deferred_candidates, 1);
    assert_eq!(out.quarantined.len(), 1);
    assert_eq!(
        out.quarantined.values().next().unwrap().reason,
        Some(RejectionReason::DownloadExceedsDeclaredSize)
    );
    assert_eq!(
        out.reason_counts[&RejectionReason::DownloadExceedsDeclaredSize],
        1
    );
    assert!(t.waits.iter().any(|v| *v == Duration::from_millis(500)));
}

#[test]
fn oversized_api_history_is_fatal_not_an_attachment_quarantine() {
    let mut t = Mock::new();
    t.preflight();
    let mut overflow = api(json!([]));
    overflow.oversized = true;
    t.push(history(None), overflow);
    let error = ingest(&mut t, &config(2, 2, false), &BTreeMap::new(), None)
        .err()
        .unwrap();
    assert_eq!(error, "Discord API response exceeds byte limit");
    t.finish();
}

#[test]
fn oversized_cdn_rate_limit_body_is_fatal_not_an_attachment_quarantine() {
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!([witness()])));
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), api(witness()));
    t.push(wreq(), api(witness()));
    let mut overflow = err(429);
    overflow.oversized = true;
    t.push(
        Request::Cdn(witness()["attachments"][0]["url"].as_str().unwrap().into()),
        overflow,
    );
    let error = ingest(&mut t, &config(2, 1, false), &BTreeMap::new(), None)
        .err()
        .unwrap();
    assert_eq!(error, "Discord rate-limit response exceeds byte limit");
    t.finish();
}

#[test]
fn daily_new_only_holds_existing_edits_without_download() {
    let mut t = Mock::new();
    t.preflight();
    t.push(history(None), api(json!([witness()])));
    t.push(history(Some("300")), api(json!([])));
    t.push(wreq(), api(witness()));
    let old = ingest(&mut t, &config(2, 0, false), &BTreeMap::new(), None)
        .unwrap()
        .inventory
        .unwrap();
    t.finish();
    let key = old.entries.keys().next().unwrap().clone();
    let previous = Receipt {
        fingerprint: "b".repeat(64),
        state: ReceiptState::Sanitized,
        reason: None,
    };
    let receipts = BTreeMap::from([(key.clone(), previous)]);
    let mut t = Mock::new();
    full_history(&mut t);
    let new = msg("500", "700", png().len());
    t.push(
        Request::Witness("200".into(), "500".into()),
        api(new.clone()),
    );
    t.push(
        Request::Cdn(new["attachments"][0]["url"].as_str().unwrap().into()),
        Response {
            bytes: png(),
            status: 200,
            oversized: false,
            retry_after: None,
            remaining: None,
            reset_after: None,
        },
    );
    let out = ingest_new_only(&mut t, &config(2, 1, false), &receipts, None).unwrap();
    t.finish();
    assert_eq!(out.held_existing_changes, 1);
    assert_eq!(out.candidates.len(), 1);
    assert_ne!(out.candidates[0].0.source_key, key);
    assert!(out.quarantined.is_empty());
    let candidate = &out.candidates[0].0;
    let mut next = receipts;
    next.insert(
        candidate.source_key.clone(),
        Receipt {
            fingerprint: candidate.fingerprint.clone(),
            state: ReceiptState::Sanitized,
            reason: None,
        },
    );
    let mut t = Mock::new();
    full_history(&mut t);
    let replay = ingest_new_only(&mut t, &config(2, 1, false), &next, None).unwrap();
    t.finish();
    assert!(replay.candidates.is_empty());
    assert_eq!(replay.held_existing_changes, 1);
    assert_eq!(replay.deferred_candidates, 0);
}

#[test]
fn daily_new_only_enforces_cap_and_never_combines_retry_modes() {
    let mut t = Mock::new();
    assert!(ingest_new_only(&mut t, &config(2, 3, false), &BTreeMap::new(), None).is_err());
    assert!(ingest_new_only(&mut t, &config(2, 1, true), &BTreeMap::new(), None).is_err());
    let mut cfg = config(2, 1, false);
    cfg.retry_embedded_profile = true;
    assert!(ingest_new_only(&mut t, &cfg, &BTreeMap::new(), None).is_err());
    assert_eq!(t.requests, 0);
}
