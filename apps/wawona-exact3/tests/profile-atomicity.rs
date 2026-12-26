use exact_core_plan::{Admitted, RootSettings, Session, StyleColumn};
use exact_plan::{ActionsId, Plan, SlotsId, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const OVERRIDES: [&str; 10] = [
    "socketOverrides", "hostOverrides", "portOverrides", "userOverrides", "profileTouch",
    "profileEmulation", "profileGraphics", "profileScale", "launchOverrides", "decorationOverrides",
];

#[derive(Default)]
struct MemorySettings(Mutex<BTreeMap<String, Vec<u8>>>);
impl RootSettings for MemorySettings {
    fn load(&self, plan: &Plan, id: SlotsId) -> Option<Value> {
        self.0.lock().unwrap().get(plan.str(plan.slot(id).name)).and_then(|bytes| Value::from_bytes(bytes).ok())
    }
    fn save(&self, plan: &Plan, id: SlotsId, value: &Value) {
        self.0.lock().unwrap().insert(plan.str(plan.slot(id).name).to_owned(), value.to_bytes());
    }
}
fn action(plan: &Plan, name: &str) -> ActionsId {
    ActionsId(plan.actions.iter().position(|a| plan.str(a.name) == name).unwrap() as u32)
}
fn slot(plan: &Plan, name: &str) -> SlotsId {
    SlotsId(plan.slots.iter().position(|a| plan.str(a.name) == name).unwrap() as u32)
}
fn value(s: &Session, p: &Plan, name: &str) -> Value {
    s.slot(slot(p, name)).unwrap().clone()
}
fn values(s: &Session, p: &Plan) -> Vec<Value> {
    OVERRIDES.iter().map(|n| value(s,p,n)).collect()
}
fn stored(store:&MemorySettings) -> Vec<Value> {
    let m=store.0.lock().unwrap();
    OVERRIDES.iter().map(|n|m.get(*n).and_then(|bytes|Value::from_bytes(bytes).ok()).unwrap_or_else(||Value::List(vec![].into()))).collect()
}
fn drain(session: &mut Session, platform: &str) {
    for _ in 0..64 {
        let calls=session.take_calls();
        if calls.is_empty() {return}
        for c in calls {
            // Refreshes may cancel earlier queued reads within a committed reply.
            if session.work_target(c.capability).is_none() { continue; }
            let v=match c.call.source.as_str(){
                "machineProfiles"|"machineTags"|"machineSearchHits"|"matchNameHighlights"=>Value::List(vec![].into()),
                "sidebarSnapshot"|"checkProfile"=>Value::Record(vec![Value::str("")].into()),
                "exactViewport"=>Value::Record(vec![Value::Number(1024.),Value::Number(768.),Value::str("fine")].into()),
                "exactPage"=>Value::Record(vec![Value::str(platform)].into()),
                other=>panic!("unhandled data fixture {other}"),
            };
            session.settle_work(c.capability,Some(v)).unwrap();
        }
    }
    panic!("fixtures did not settle");
}
fn ack(catalog: &str) -> Value {
    Value::Record(vec![Value::str(catalog)].into())
}
fn main() {
    let path=std::env::args_os().nth(1).unwrap();
    let plan=contract::compile_path(std::path::Path::new(&path)).unwrap();
    let catalog=r#"{"profiles":[{"id":"rollback-probe","name":"Rollback Probe","subtitle":"SSH","kind":"REMOTE","scope":"SSH","summary":"","icon":"symbol:link","thumbnail":"","running":false,"pinned":false,"tag":""}],"tags":[],"links":[],"nextTag":0}"#;
    let empty_catalog=r#"{"profiles":[],"tags":[],"links":[],"nextTag":0}"#;
    let pairs=[
      ("setDraftName","Rollback Probe"),("setDraftHost","host.example"),("setDraftUser","user"),
      ("setDraftPort","2200"),("setDraftBridgeSock","/tmp/probe.sock"),("changeTouchOverride","true"),
      ("changeEmulationOverride","false"),("changeGraphicsOverride","ANGLE"),("changeScaleOverride","true"),
      ("setLaunchOverride","tab"),("setDecoration","false")
    ];
    let expected=["/tmp/probe.sock","host.example","2200","user","true","false","ANGLE","true","tab","false"]
        .map(|v|Value::List(vec![Value::str(&format!("rollback-probe|{v}"))].into())).to_vec();
    let empty=vec![Value::List(vec![].into());10];
    for (platform,column) in [("web",StyleColumn::Web),("linux",StyleColumn::Neutral),("macos",StyleColumn::Mac),("ios",StyleColumn::Ios),("android",StyleColumn::Material)] {
        let store=Arc::new(MemorySettings::default());
        let mut admitted=Admitted::<true,{u32::MAX}>::new(&plan,exact_core_link::dynamic(column)).unwrap();
        admitted.set_root_settings(store.clone());
        let mut s=admitted.boot(1,Default::default(),"/add",0.).unwrap();
        drain(&mut s,platform);
        for (name,v) in pairs {
            s.action(action(&plan,name),&[Value::str(v)]).unwrap();
            drain(&mut s,platform);
        }
        assert_eq!(values(&s,&plan),empty);
        let route=s.slot(plan.router.unwrap()).unwrap().clone();
        s.action(action(&plan,"saveProfile"),&[]).unwrap();
        let sent=s.take_calls().into_iter().find(|c|c.call.source=="machineProfilePut").expect("actual save mutation");
        assert_eq!(values(&s,&plan),empty,"{platform}: overrides changed before ack");
        assert_eq!(stored(&store),empty,"{platform}: overrides persisted before ack");
        s.settle_work(sent.capability,None).unwrap();
        drain(&mut s,platform);
        assert_eq!(values(&s,&plan),empty,"{platform}: refused save changed overrides");
        assert_eq!(stored(&store),empty,"{platform}: refused save persisted overrides");
        assert_eq!(*s.slot(plan.router.unwrap()).unwrap(),route,"{platform}: refused save navigated");
        assert_eq!(value(&s,&plan,"draftName"),Value::str("Rollback Probe"));
        println!("{platform}: save refusal preserves all 10 overrides, store, editor and draft");

        s.action(action(&plan,"saveProfile"),&[]).unwrap();
        let sent=s.take_calls().into_iter().find(|c|c.call.source=="machineProfilePut").expect("retry mutation");
        assert_eq!(values(&s,&plan),empty);
        s.settle_work(sent.capability,Some(ack(catalog))).unwrap();
        drain(&mut s,platform);
        assert_eq!(values(&s,&plan),expected,"{platform}: successful save values");
        assert_eq!(stored(&store),expected,"{platform}: successful save memory settings");
        assert_eq!(value(&s,&plan,"catalogState"),Value::str(catalog));
        assert_ne!(*s.slot(plan.router.unwrap()).unwrap(),route,"{platform}: successful save did not leave editor");
        drop(s);
        let mut s=admitted.boot(2,Default::default(),"/",0.).unwrap();
        drain(&mut s,platform);
        assert_eq!(values(&s,&plan),expected,"{platform}: reopened save");
        assert_eq!(value(&s,&plan,"catalogState"),Value::str(catalog));
        println!("{platform}: acknowledged save commits all 10 override values and reloads them");

        s.action(action(&plan,"deleteMachine"),&[Value::str("rollback-probe")]).unwrap();
        let sent=s.take_calls().into_iter().find(|c|c.call.source=="machineProfileDelete").expect("actual delete");
        assert_eq!(values(&s,&plan),expected,"{platform}: delete changed prior to ack");
        s.settle_work(sent.capability,None).unwrap();
        drain(&mut s,platform);
        assert_eq!(values(&s,&plan),expected,"{platform}: refused delete");
        assert_eq!(stored(&store),expected,"{platform}: refused delete storage");
        assert_eq!(value(&s,&plan,"catalogState"),Value::str(catalog));

        s.action(action(&plan,"deleteMachine"),&[Value::str("rollback-probe")]).unwrap();
        let sent=s.take_calls().into_iter().find(|c|c.call.source=="machineProfileDelete").expect("retry delete");
        s.settle_work(sent.capability,Some(ack(empty_catalog))).unwrap();
        drain(&mut s,platform);
        assert_eq!(values(&s,&plan),empty,"{platform}: acknowledged delete");
        assert_eq!(stored(&store),empty,"{platform}: acknowledged delete store");
        drop(s);
        let mut s=admitted.boot(3,Default::default(),"/",0.).unwrap();
        drain(&mut s,platform);
        assert_eq!(values(&s,&plan),empty,"{platform}: reopened delete");
        assert_eq!(value(&s,&plan,"catalogState"),Value::str(empty_catalog));
        println!("{platform}: refused delete preserves all 10 values; acknowledged delete clears and reloads");
    }
    println!("PASS: five shared engine style columns; no native runtime or physical durability claim");
}
