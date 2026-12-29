//! TEST-ONLY diagnostic compiled into the isolated product probe, never shipped.
use crate::{BootInputs, FixedMeasure, Session, window::AndroidApp};
use exact_engine_api::{SafeAreaInsets, Viewport};
use exact_scene::flag;

fn active_id(s: &Session, name: &str) -> Option<u32> {
    s.test_ids.iter().find_map(|(&id, label)| {
        if label != name { return None; }
        let node = &s.snapshot().item(id)?.node;
        (node.flags & flag::AUTHOREDINERT == 0).then_some(id)
    })
}

fn row_ids(s: &Session) -> Vec<String> {
    let mut rows = s.test_ids.iter().filter_map(|(&id, label)| {
        let key = label.strip_prefix("wwn.machines.row.")?;
        let node = &s.snapshot().item(id)?.node;
        (node.flags & flag::AUTHOREDINERT == 0).then(|| key.to_owned())
    }).collect::<Vec<_>>();
    rows.sort();
    rows.dedup();
    rows
}

fn rejected_presenter(s: &Session) -> Result<(), String> {
    if active_id(s, "watch-presenter-unavailable").is_none()
        || active_id(s, "watch-presenter-start").is_some()
        || active_id(s, "wwn.compositor.surface").is_some() {
        return Err("PRESENTER_CAPABILITY_FAIL_CLOSED_FAILURE".into());
    }
    Ok(())
}

pub fn run(plan: &[u8], ibc: &[u8], watch: bool, in_app: bool) -> Result<(), String> {
    if !cfg!(target_os = "android") || !cfg!(exact_core_product)
        || cfg!(exact_page) || !cfg!(feature = "ibex-carrier") {
        return Err("WRONG_TEST_SPECIALIZATION: Android+exact_core_product+ibex, visibility off required".into());
    }
    let raw = exact_plan::Plan::decode(plan).map_err(|e| e.to_string())?;
    if exact_core_plan::host_facts::reads_window_visibility(&raw)
        || !exact_core_plan::has_app_sources(&raw) || ibc.is_empty() {
        return Err("WRONG_PRODUCT_INPUTS: actual native plan requires IBC and does not read visibility".into());
    }
    let viewport = Viewport { width: 160., height: 160., font: 14. };
    let inputs = BootInputs { is_watch: watch, ibc: Some(ibc.to_vec()), ..Default::default() };
    let app = AndroidApp::from_bytes(plan)?;
    let mut session = if in_app {
        Session::new_in_app_with_hook(
            &app, 7, true, false, "/", None, inputs, viewport,
            SafeAreaInsets::default(), FixedMeasure, || {}, |_| Ok(()),
        )?
    } else {
        Session::boot_with_inputs(plan, 7, viewport, SafeAreaInsets::default(), FixedMeasure, inputs)?
    };
    let _initial = session.take_and_acknowledge_delta().ok_or("NO_FIRST_FRAME")?;
    let header = active_id(&session, "wawona-machines-header").is_some();
    let menu = active_id(&session, "watch-actions-open").is_some();
    let root = active_id(&session, "wawona-root").is_some();
    println!("OBSERVED watch={watch} in_app={in_app} root={root} android_header={header} wear_menu={menu}");
    if !root || header == watch || menu != watch {
        return Err(format!("IDENTITY_BRANCH_FAILURE watch={watch} in_app={in_app} header={header} menu={menu} root={root}"));
    }
    if !watch { return Ok(()); }
    let list = active_id(&session, "wawona-machines-rows").ok_or("WEAR_SEMANTIC_LIST_MISSING")?;
    let item = session.snapshot().item(list).ok_or("WEAR_LIST_NODE_MISSING")?;
    if session.snapshot().role(list).map(crate::wire_role) != Some(5) {
        return Err("WEAR_SEMANTIC_LIST_ROLE_FAILURE".into());
    }
    println!("WEAR_LIST_GEOMETRY width={} height={}",item.node.width,item.node.height);
    if item.node.width <= 0. || item.node.height <= 0. {
        return Err("WEAR_SEMANTIC_LIST_ZERO_GEOMETRY".into());
    }
    let rows = row_ids(&session);
    println!("WEAR_ROWS={rows:?}");
    let machine = rows.first().ok_or("WEAR_SEMANTIC_LIST_NO_REAL_ROWS")?;
    let route = format!("/machine/{machine}");
    if !session.open_url_at(&route, 50) { return Err("DIRECT_WEAR_ROUTE_REFUSED".into()); }
    let _ = session.take_and_acknowledge_delta();
    rejected_presenter(&session)?;
    // A provider record that claims ready with generation zero is invalid.
    // No provider is initialized in the regression process, so never mount.
    let _ = session.set_surface_record("wawona-present-capability", r#"{"ready":true,"generation":0}"#);
    let _ = session.take_and_acknowledge_delta();
    rejected_presenter(&session)?;
    println!("PRESENTER_DEFAULT_AND_INVALID_GENERATION_DENIED");
    Ok(())
}
