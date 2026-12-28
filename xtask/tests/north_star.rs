//! The production xtask policy helpers, isolated from SDK-dependent fixtures.
#[path = "../src/prove/north_star.rs"]
mod north_star;

#[test]
fn repository_platform_inventory_matches_authoritative_alias() {
    let inventory = north_star::platforms(include_str!("../../platforms.json")).unwrap();
    assert!(inventory.contains_key("target:ios"));
    assert!(inventory.contains_key("member:ALL_TARGETS:ios"));
    assert!(north_star::retained(&inventory, &inventory).is_ok());
    assert!(north_star::parse_lock(include_str!("../../verification/bend/laws.lock")).is_ok());
}

#[test]
fn real_inventory_mutations_are_rejected_even_when_internally_consistent() {
    let text = include_str!("../../platforms.json");
    let old = north_star::platforms(text).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(text).unwrap();
    value["targets"].as_array_mut().unwrap().retain(|v| v["id"] != "ios");
    for members in value["aliases"].as_object_mut().unwrap().values_mut() {
        members.as_array_mut().unwrap().retain(|v| v != "ios");
    }
    let new = north_star::platforms(&serde_json::to_string(&value).unwrap()).unwrap();
    assert!(north_star::retained(&old, &new).unwrap_err().contains("target:ios"));

    let lock = north_star::parse_lock(include_str!("../../verification/bend/laws.lock")).unwrap();
    let mut modified = lock.clone();
    modified.remove("stop_idempotent").unwrap();
    assert!(north_star::retained(&lock, &modified).unwrap_err().contains("stop_idempotent"));
}
