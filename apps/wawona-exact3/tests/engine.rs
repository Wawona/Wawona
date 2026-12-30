use exact_core_engine::{CoreEngine, HostInputs};
use exact_core_plan::StyleColumn;
use exact_engine_api::{Engine, Event, StyledPlatform, Verdict, Viewport};
use exact_scene::{Acknowledgement, Kind, Metrics, Revision, Snapshot};

struct WrappingMeasure;
impl StyledPlatform for WrappingMeasure {
    fn measure(&self, r: &exact_scene::text::Measurement<'_>) -> Metrics {
        let text: String = r.runs.iter().map(|run| run.text.as_ref()).collect();
        let char_w = r.paragraph.strut.font_size * 0.5;
        let line_h = (r.paragraph.strut.font_size * 1.25).ceil();
        let raw_w = (text.chars().count() as f32 * char_w).max(char_w);
        match r.width {
            exact_scene::text::AxisOffer::Definite(w) if w > 0.0 && raw_w > w => {
                let per = (w / char_w).floor().max(1.0);
                let lines = (text.chars().count() as f32 / per).ceil().max(1.0);
                Metrics::new(w, lines * line_h, (line_h * 0.8).min(lines * line_h))
            }
            _ => Metrics::new(raw_w, line_h, (line_h * 0.8).min(line_h)),
        }
    }
}

fn boot(plan: exact_plan::Plan, ios: bool) -> (CoreEngine, Snapshot) {
    let links = exact_core_link::dynamic(StyleColumn::Ios);
    let host = HostInputs {
        viewport: Viewport {
            width: if ios { 390. } else { 1280. },
            height: if ios { 844. } else { 832. },
            font: 14.0,
        },
        platform: Box::new(WrappingMeasure),
        column: StyleColumn::Ios,
    };
    let mut engine = CoreEngine::selected(plan, 1, host, links).expect("core engine");
    if ios {
        engine.set_host_platform(Some("ios"));
    }
    let mut snap = Snapshot::default();
    assert_eq!(engine.open("/").expect("open"), "/");
    let rev = engine.take_revision().expect("take").expect("initial");
    snap.apply(&rev).expect("apply");
    assert_eq!(
        engine.acknowledge(Acknowledgement {
            session: rev.header.session,
            generation: rev.header.generation,
            revision: rev.header.revision,
        }),
        Verdict::Accepted
    );
    (engine, snap)
}

fn press_label(engine: &mut CoreEngine, snap: &mut Snapshot, label: &str) -> Option<Revision> {
    let tables = snap.tables();
    let has_text = |id: u32| {
        tables
            .sides
            .texts
            .get(&u64::from(id))
            .is_some_and(|(_, s)| s == label)
            || tables
                .sides
                .labels
                .get(&u64::from(id))
                .is_some_and(|(_, s)| s == label)
    };
    let btn = tables
        .items
        .iter()
        .find(|it| {
            (it.node.kind == Kind::Button as u32
                || (label.contains(", Bridge, Remote") && has_text(it.node.node)))
                && (has_text(it.node.node) || it.children.iter().any(|&c| has_text(c)))
        })
        .map(|it| it.node.node)
        .unwrap_or_else(|| panic!("missing button `{label}`"));
    assert_eq!(engine.post(Event::Press { node: btn }), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    let rev = engine.take_revision().expect("take")?;
    snap.apply(&rev).expect("apply");
    assert_eq!(
        engine.acknowledge(Acknowledgement {
            session: rev.header.session,
            generation: rev.header.generation,
            revision: rev.header.revision,
        }),
        Verdict::Accepted
    );
    Some(rev)
}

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

fn routes(plan: exact_plan::Plan) {
    let (mut engine, mut scene) = boot(plan, true);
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
        ("Search", "/search"),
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
        assert_eq!(tabs.len(), 3);
        assert_eq!(
            [tabs[0].1, tabs[1].1, tabs[2].1],
            match label {
                "Settings" => [0, 1, 0],
                "Search" => [0, 0, 1],
                _ => [1, 0, 0],
            }
        );
        let stack: Vec<_> = scene
            .entries()
            .iter()
            .filter(|(e, s)| e.node != 0 && s != "/settings" && s != "/search")
            .map(|(_, s)| s.as_str())
            .collect();
        if route == "/settings" || route == "/search" {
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
                (667., 375., 1),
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
const PRODUCT: &str = include_str!("../app.contract");
fn line(prefix: &str) -> &'static str {
    PRODUCT
        .lines()
        .find(|s| s.starts_with(prefix))
        .unwrap_or_else(|| panic!("missing {prefix}"))
}
fn ordering() {
    let start = PRODUCT.find("type Machine = {").unwrap();
    let definition = &PRODUCT[start..=start + PRODUCT[start..].find('}').unwrap()];
    let helpers = ["hasTag", "connectionLabel", "catalogKey", "tabMachineId"]
        .map(|n| line(&format!("fn {n}(")))
        .join("\n");
    let derived = [
        "matchedMachines",
        "openMachineIds",
        "byIdentity",
        "byName",
        "orderedMachines",
        "pageStart",
        "shownMachines",
        "visiblePins",
        "unpinned",
    ]
    .map(|n| line(&format!("  derive {n} = ")))
    .join("\n");
    let render = |src: &str| {
        let (_, scene) = boot(contract::compile(src).expect("ordering fixture"), false);
        let tables = scene.tables();
        let texts = &tables.sides.texts;
        assert_eq!(texts.len(), 1);
        let result = texts.values().next().unwrap().1.to_string();
        result
    };
    for (field, direction, scope, tag, expected) in [
        ("name", "asc", "all", "", "abcz|ab|cz"),
        ("name", "desc", "all", "", "zcab|ab|zc"),
        ("kind", "asc", "all", "", "zabc|ab|zc"),
        ("kind", "desc", "all", "", "abcz|ab|cz"),
        ("status", "asc", "all", "", "zacb|ab|zc"),
        ("status", "desc", "all", "", "bacz|ba|cz"),
        ("name", "asc", "pinned", "Home", "b|b|"),
        ("name", "asc", "all", "Work", "abc|ab|c"),
        ("name", "asc", "all", "Gone", "||"),
    ] {
        let src = format!(
            r#"{definition}
{helpers}
component App:
  derive machines = [Machine(id="b", name="alpha", kind="REMOTE", pinned=true, tag="Work,Home", subtitle="", scope="BRIDGE", summary="", icon="", thumbnail="", running=false), Machine(id="z", name="Zulu", kind="PORT", pinned=false, tag="Home", subtitle="", scope="BRIDGE", summary="", icon="", thumbnail="", running=false), Machine(id="a", name="ALPHA", kind="REMOTE", pinned=true, tag="Work", subtitle="", scope="BRIDGE", summary="", icon="", thumbnail="", running=false), Machine(id="c", name="Beta", kind="REMOTE", pinned=false, tag="Work", subtitle="", scope="BRIDGE", summary="", icon="", thumbnail="", running=false)]
  state orderField = "{field}"
  state orderDirection = "{direction}"
  state libraryScope = "{scope}"
  state filterName = "{tag}"
  state clientTabEncs: string[16] = ["b|client|alpha"]
  state sortTags = false
  state libraryOffset = 0
{derived}
  view:
    text (shownMachines.map(m => m.id).join("") + "|" + visiblePins.map(m => m.id).join("") + "|" + unpinned.map(m => m.id).join(""))
"#
        );
        assert_eq!(render(&src), expected, "{field} {direction} {scope} {tag}");
        // Force a page boundary inside the equal-name pair and check
        // ordering after filtering, before grouping into pinned sections.
        let second = src.replace("state libraryOffset = 0", "state libraryOffset = 1");
        let sorted = expected.split('|').next().unwrap();
        if sorted.len() > 1 {
            let actual = render(&second);
            assert_eq!(actual.split('|').next().unwrap(), &sorted[1..]);
        }
        println!(
            "{field} {direction} {scope} {} {expected}",
            if tag.is_empty() { "*" } else { tag }
        );
        if field == "name" && direction == "asc" && scope == "all" && tag.is_empty() {
            let wrong = render(&src.replace(
                line("  derive byIdentity = "),
                "  derive byIdentity = matchedMachines",
            ));
            assert_ne!(wrong, expected);
            assert_eq!(wrong, "bacz|ba|cz");
            println!("control without ID tie-break {wrong}");
        }
    }
}
fn main() {
    let bytes = std::fs::read(std::env::args_os().nth(1).expect("compiled plan")).unwrap();
    routes(exact_plan::Plan::decode(&bytes).unwrap());
    ordering();
    if let Some(old) = std::env::args_os().nth(2) {
        catalog(&std::fs::read(old).unwrap(), true, false);
    }
    catalog(&bytes, false, false);
    catalog(&bytes, false, true);
}

fn catalog(bytes: &[u8], baseline: bool, large: bool) {
    let (mut engine, mut scene) = boot(exact_plan::Plan::decode(bytes).unwrap(), true);
    let call = engine
        .take_calls()
        .into_iter()
        .find(|c| c.source == "machineProfiles")
        .unwrap();
    // A descending source makes paging before the stable sort observable.
    let ids: Vec<_> = if large {
        (1..=2048).rev().chain([2049]).collect()
    } else {
        (1..=132).collect()
    };
    let profiles = ids
        .into_iter()
        .map(|i| {
            Value::record(vec![
                Value::str(&format!("id-{i:03}")),
                Value::str(&if large {
                    format!("Station {i:04}")
                } else {
                    format!("Station {i:03}")
                }),
                Value::str("Bridge"),
                Value::str("REMOTE"),
                Value::str("BRIDGE"),
                Value::str(""),
                Value::str("symbol:link"),
                Value::str(""),
                Value::Bool(false),
                Value::Bool(i == 132),
                Value::str("Work"),
            ])
        })
        .collect();
    assert_eq!(
        engine.deliver(
            &call.capability,
            Reply::Called(Ok(Value::list(profiles).to_bytes()))
        ),
        Verdict::Accepted
    );
    commit(&mut engine, &mut scene);
    let rows = |s: &Snapshot| {
        let mut ids: Vec<usize> = s
            .tables()
            .sides
            .labels
            .values()
            .filter_map(|(_, label)| {
                label
                    .strip_prefix("Station ")?
                    .split(',')
                    .next()?
                    .parse()
                    .ok()
            })
            .collect();
        ids.sort();
        ids
    };
    if large {
        assert!(scene
            .tables()
            .sides
            .texts
            .values()
            .any(|(_, s)| s.contains("Refine search")));
        let mut seen = rows(&scene);
        for _ in 1..64 {
            press_label(&mut engine, &mut scene, "Next").unwrap();
            seen.extend(rows(&scene));
        }
        assert_eq!(seen, (1..=2048).collect::<Vec<_>>());
        println!("2049 supplied, 64 pages in sorted ranges, 2048 distinct IDs, overflow notice");
        return;
    }
    let first = rows(&scene);
    println!(
        "baseline={baseline} initial rows={} largest label={:?}",
        first.len(),
        first.last()
    );
    if baseline {
        assert_eq!(first, (1..=128).collect::<Vec<_>>());
        return;
    }
    assert_eq!(first, (1..=32).collect::<Vec<_>>());
    let mut all = first;
    for _ in 0..4 {
        press_label(&mut engine, &mut scene, "Next").unwrap();
        all.extend(rows(&scene));
    }
    assert_eq!(all, (1..=132).collect::<Vec<_>>());
    press_label(&mut engine, &mut scene, "Station 132, Bridge, Remote").unwrap();
    assert!(scene
        .entries()
        .iter()
        .any(|(e, s)| e.node != 0 && s == "/remote/id-132"));
    assert_eq!(engine.post(Event::Back), Verdict::Queued);
    commit(&mut engine, &mut scene);
    assert_eq!(rows(&scene), vec![129, 130, 131, 132]);
    press_label(&mut engine, &mut scene, "Previous").unwrap();
    assert_eq!(rows(&scene), (97..=128).collect::<Vec<_>>());
    press_label(&mut engine, &mut scene, "Pinned").unwrap();
    assert_eq!(rows(&scene), vec![132]);
    press_label(&mut engine, &mut scene, "All").unwrap();
    assert_eq!(rows(&scene), (1..=32).collect::<Vec<_>>());
    println!("132 unique rows, /remote/id-132, Back, Previous, Pinned, All");
}
