use exact_engine_api::{Calls, Reply};
use exact_plan::Value;

fn commit(engine: &mut CoreEngine, scene: &mut Snapshot) {
    assert!(matches!(engine.run(), Verdict::Accepted | Verdict::Idle));
    let rev = engine.take_revision().unwrap().unwrap();
    scene.apply(&rev).unwrap();
    assert_eq!(
        engine.acknowledge(Acknowledgement {
            session: rev.header.session,
            generation: rev.header.generation,
            revision: rev.header.revision,
        }),
        Verdict::Accepted
    );
}

fn main() {
    let src = std::env::args().nth(1).unwrap();
    let (mut engine, mut scene) = boot(&src);
    let call = engine
        .take_calls()
        .into_iter()
        .find(|c| c.source == "machineProfiles")
        .unwrap();
    let empty = r#"{"profiles":[],"tags":[],"links":[],"nextTag":0}"#;
    assert_eq!(
        Value::from_bytes(&call.args).unwrap(),
        Value::list(vec![Value::str(empty)])
    );
    let profile = Value::record(vec![
        Value::str("north"),
        Value::str("North"),
        Value::str("Bridge"),
        Value::str("REMOTE"),
        Value::str("BRIDGE"),
        Value::str(""),
        Value::str("symbol:link"),
        Value::str(""),
        Value::Bool(false),
        Value::Bool(false),
        Value::str(""),
    ]);
    println!(
        "delivery {:?}",
        engine.deliver(
            &call.capability,
            Reply::Called(Ok(Value::list(vec![profile]).to_bytes()))
        )
    );
    commit(&mut engine, &mut scene);
    for (label, route) in [
        ("Pinned", "/"),
        ("All", "/"),
        ("Settings", "/settings"),
        ("Machines", "/"),
        ("Add Machine", "/add"),
        ("Back", "/"),
        ("North, Bridge, Remote", "/remote/north"),
        ("Back", "/"),
    ] {
        if label == "Back" {
            assert_eq!(engine.post(Event::Back), Verdict::Queued);
            commit(&mut engine, &mut scene);
        } else {
            press_label(&mut engine, &mut scene, label).unwrap();
        }
        let tabs: Vec<_> = scene
            .tables()
            .sides
            .roles
            .values()
            .filter(|(r, _)| r.role == exact_scene::Role::Tab as u32)
            .map(|(r, _)| (r.node, r.state))
            .collect();
        assert_eq!(tabs.len(), 2);
        assert_eq!(
            [tabs[0].1, tabs[1].1],
            if label == "Settings" { [0, 1] } else { [1, 0] }
        );
        let stack: Vec<_> = scene
            .entries()
            .iter()
            .filter(|(e, s)| e.node != 0 && s != "/settings")
            .map(|(_, s)| s.as_str())
            .collect();
        if route == "/settings" {
            assert!(scene
                .entries()
                .iter()
                .any(|(e, s)| e.node != 0 && s == route));
        } else {
            assert_eq!(stack.last(), Some(&route));
        }
        println!("{label} -> {route}");
        if route == "/remote/north" {
            let entry = |scene: &Snapshot| {
                let entries = scene.entries();
                let (entry, _) = entries.iter().find(|(_, s)| s == route).unwrap();
                (entry.visit, entry.column)
            };
            let (visit, column) = entry(&scene);
            assert_eq!(column, 0);
            for (width, height, expected) in [
                (667., 375., 0),
                (844., 390., 1),
                (1194., 834., 1),
                (520., 834., 0),
                (390., 844., 0),
            ] {
                assert_eq!(
                    engine.resize(Viewport {
                        width,
                        height,
                        font: 14.
                    }),
                    Verdict::Accepted
                );
                commit(&mut engine, &mut scene);
                assert_eq!(entry(&scene), (visit, expected));
                println!("{width}x{height} visit={visit} column={expected}");
            }
        }
    }
}
