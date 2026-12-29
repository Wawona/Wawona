//! Immutable convergence planning. No network, dispatch, checkout or merge.
use super::{arr, fail, read, require, safe_child, safe_rel, sha, sha_format, hex_sha256, string, R};
use serde_json::{json, Value};
use std::{collections::{BTreeMap,BTreeSet}, path::Path};

#[derive(Debug)]
struct Node<'a> {
    id: &'a str,
    repo: &'a str,
    head: &'a str,
    requires: BTreeSet<&'a str>,
    runtime_paths: BTreeSet<&'a str>,
}

fn strings(v:&Value)->R<BTreeSet<&str>> {
    let a=arr(v)?;
    let s=a.iter().map(string).collect::<R<BTreeSet<_>>>()?;
    require(a.len()==s.len(),"duplicate list item")?;
    Ok(s)
}
fn paths(v:&Value)->R<BTreeSet<&str>> {
    let s=strings(v)?;
    require(s.iter().all(|p|safe_rel(p)),"unsafe tracked path")?;
    Ok(s)
}
fn pin(v:&Value)->R<&str> {
    let s=string(v)?;
    require(sha_format(s),"mutable or invalid Git pin")?;
    Ok(s)
}
fn count(v:&Value)->R<u64>{v.as_u64().ok_or("expected nonnegative count".into())}
fn object(v:&Value)->R<&serde_json::Map<String,Value>>{v.as_object().ok_or("expected object".into())}
fn nonempty(v:&Value)->R<&str>{let s=string(v)?;require(!s.trim().is_empty(),"empty scope")?;Ok(s)}
fn optional_pin(v:&Value)->R<Option<&str>>{
    if v.is_null(){Ok(None)}else{pin(v).map(Some)}
}

fn parse_node(v:&Value)->R<Node<'_>>{
    let repo=string(&v["repo"])?;
    let prefix=match repo {"Wawona/exact"=>"exact","Wawona/Wawona"=>"wawona",_=>return fail("unapproved repository")};
    let id=string(&v["id"])?;
    let pr=count(&v["pr"])?;
    require(pr>0&&id==format!("{prefix}#{pr}"),"node id/PR mismatch")?;
    nonempty(&v["branch"])?;nonempty(&v["base_branch"])?;
    let head=pin(&v["head"])?;
    pin(&v["tree"])?;pin(&v["base"])?;pin(&v["merge_base"])?;
    let ahead=count(&v["ahead"])?;let behind=count(&v["behind"])?;
    require(ahead>0,"empty PR delta")?;
    require(match string(&v["compare_status"])?{"ahead"=>behind==0,"diverged"=>behind>0,_=>false},"inconsistent ancestry")?;
    require(v["github_mergeable"].is_boolean(),"GitHub mergeability observation absent")?;
    let runtime_paths=paths(&v["runtime_paths"])?;
    let overlap=paths(&v["base_overlap"])?;
    require(runtime_paths.len() as u64<=count(&v["changed_paths"])?&&overlap.len() as u64<=count(&v["changed_paths"])?&&overlap.len() as u64<=count(&v["base_changed_paths"])?,"impossible changed path count")?;
    let d=&v["dry_run"];
    let conflicts=paths(&d["conflicts"])?;
    match string(&d["state"])?{
        "base_ancestor"=>require(behind==0&&v["base"]==v["merge_base"]&&d["exit"].is_null()&&d["tree"].is_null()&&conflicts.is_empty(),"invalid ancestor observation")?,
        "clean"|"conflict"=>{
            pin(&d["tree"])?;
            let expected=if d["state"]=="clean"{0}else{1};
            require(d["exit"]==expected&&(conflicts.is_empty()==(expected==0)),"invalid merge-tree verdict")?;
        },
        _=>return fail("unknown dry-run state"),
    }
    require(["owner_base","policy","candidate","proof_only","source_profile"].contains(&string(&v["role"])?),"unknown node role")?;
    Ok(Node{id,repo,head,requires:strings(&v["requires"])?,runtime_paths})
}

fn topological<'a>(nodes:&BTreeMap<&'a str,Node<'a>>)->R<Vec<Vec<&'a str>>>{
    let mut remaining:BTreeSet<&str>=nodes.keys().copied().collect();
    let mut done=BTreeSet::new();let mut levels=Vec::new();
    while !remaining.is_empty(){
        let ready:Vec<_>=remaining.iter().copied().filter(|id|nodes[id].requires.is_subset(&done)).collect();
        require(!ready.is_empty(),"cyclic convergence prerequisites")?;
        for id in &ready{remaining.remove(id);done.insert(*id);}
        levels.push(ready);
    }
    Ok(levels)
}

fn observed_heads<'a>(v:Option<&'a Value>,nodes:&BTreeMap<&str,Node<'_>>)->R<BTreeMap<&'a str,&'a str>>{
    let mut result=BTreeMap::new();
    if let Some(v)=v{
        require(v["schema"]==1,"unsupported heads schema")?;
        for row in arr(&v["heads"])?{
            let id=string(&row["id"])?;
            require(nodes.contains_key(id)&&result.insert(id,pin(&row["head"])?).is_none(),"unknown or duplicate observed head")?;
        }
        require(result.len()==nodes.len(),"incomplete observed head set")?;
    }
    Ok(result)
}

fn extensions(v:Option<&Value>,nodes:&BTreeMap<&str,Node<'_>>)->R<Vec<Value>>{
 let Some(v)=v.and_then(|h|h.get("candidate_extensions"))else{return Ok(Vec::new())};
 let rows=arr(v)?;require(rows.len()<=32,"unbounded candidate extensions")?;
 let mut ids=BTreeSet::new();
 for row in rows{
  let repo=string(&row["repo"])?;
  let prefix=match repo{"Wawona/exact"=>"exact","Wawona/Wawona"=>"wawona",_=>return fail("unapproved extension repository")};
  let id=string(&row["id"])?;
  require(id==format!("{prefix}#{}",count(&row["pr"])?)&&!nodes.contains_key(id)&&ids.insert(id),"duplicate/known or malformed unreviewed extension")?;
  pin(&row["head"])?;pin(&row["base"])?;nonempty(&row["branch"])?;nonempty(&row["scope"])?;
 }
 let mut result=Vec::new();let mut pending=BTreeMap::new();
 for row in rows{
  let id=string(&row["id"])?;
  let deps=strings(&row["requires"])?;
  require(!deps.is_empty()&&deps.iter().all(|x|*x!=id&&(nodes.contains_key(x)||ids.contains(x))),"unknown extension prerequisite")?;
  pending.insert(id,deps);
  result.push(json!({"observation":row,"state":"unreviewed_requires_refreshed_graph","dispatch":false,"release_claim":false}));
 }
 let mut done:BTreeSet<&str>=nodes.keys().copied().collect();
 while !pending.is_empty(){let ready:Vec<_>=pending.iter().filter(|(_,ds)|ds.is_subset(&done)).map(|(id,_)|*id).collect();require(!ready.is_empty(),"cyclic extension prerequisites")?;for id in ready{pending.remove(id);done.insert(id);}}
 Ok(result)
}

pub fn validate(m:&Value,all:&BTreeSet<String>,heads:Option<&Value>)->R<Value>{
    require(m["schema"]==1&&m["release_claim"]==false&&m["physical_device"]==false,"convergence cannot promote release or physical support")?;
    nonempty(&m["captured_at_utc"])?;nonempty(&m["scope"])?;
    let mut nodes=BTreeMap::new();let mut conflicts=Vec::new();let mut discrepancies=Vec::new();
    let entries=arr(&m["nodes"])?;
    require(!entries.is_empty()&&entries.len()<=128,"unbounded/missing nodes")?;
    for v in entries{
        let n=parse_node(v)?;let id=n.id;
        require(nodes.insert(id,n).is_none(),"duplicate node")?;
        if v["dry_run"]["state"]=="conflict"{conflicts.push(json!({"node":id,"conflicts":v["dry_run"]["conflicts"]}));}
        if v["github_mergeable"]==false&&v["dry_run"]["state"]=="clean"{discrepancies.push(id);}
    }
    for n in nodes.values(){require(n.requires.iter().all(|d|*d!=n.id&&nodes.contains_key(d)),"unknown dependency or self edge")?;}
    let levels=topological(&nodes)?;
    let observed=observed_heads(heads,&nodes)?;
    let pending_extensions=extensions(heads,&nodes)?;
    let drift:Vec<_>=nodes.values().filter_map(|n|observed.get(n.id).filter(|s|**s!=n.head).map(|s|json!({"node":n.id,"frozen":n.head,"observed":s}))).collect();
    let t=object(&m["targets"])?;
    require(t.keys().cloned().collect::<BTreeSet<_>>()==*all,"ALL_TARGETS convergence coverage drift")?;
    for row in t.values(){
        require(["active","blocked","paused","planned"].contains(&string(&row["state"])?),"invalid target state")?;
        let n=strings(&row["nodes"])?;
        require(!n.is_empty()&&n.iter().all(|id|nodes.contains_key(id)),"unmapped target driver")?;
        nonempty(&row["next"])?;
    }
    let providers=object(&m["providers"])?;
    require(providers.keys().map(String::as_str).collect::<BTreeSet<_>>()==BTreeSet::from(["contract","framework","core","store","transport","smithay_source","orchestration"]),"provider boundary drift")?;
    for p in providers.values(){
        let owner=string(&p["owner"])?;
        let c=strings(&p["contributors"])?;
        require(nodes.contains_key(owner)&&!c.contains(owner)&&c.iter().all(|id|nodes.contains_key(id)),"invalid canonical owner or duplicate contributor")?;
        require(!paths(&p["paths"])?.is_empty(),"missing provider source paths")?;
        nonempty(&p["rule"])?;
    }
    // Paths are exact Git tree-delta paths, not asserted semantic conflicts.
    let mut by_path:BTreeMap<(&str,&str),Vec<&str>>=BTreeMap::new();
    for n in nodes.values(){for p in &n.runtime_paths{by_path.entry((n.repo,*p)).or_default().push(n.id);}}
    let overlaps:Vec<_>=by_path.into_iter().filter(|(_,ns)|ns.len()>1).map(|((repo,path),ns)|json!({"repo":repo,"path":path,"nodes":ns})).collect();
    let mut pair_ids=BTreeSet::new();
    for p in arr(&m["pair_checks"])?{
        let a=string(&p["left"])?;let b=string(&p["right"])?;let r=string(&p["repo"])?;
        require(a!=b&&nodes.get(a).is_some_and(|n|n.repo==r)&&nodes.get(b).is_some_and(|n|n.repo==r)&&pair_ids.insert(if a<b{(a,b)}else{(b,a)}),"invalid/duplicate pair")?;
        pin(&p["merge_base"])?;pin(&p["tree"])?;
        let c=paths(&p["conflicts"])?;
        require((p["exit"]==0&&c.is_empty())||(p["exit"]==1&&!c.is_empty()),"invalid pair dry-run verdict")?;
    }
    let mut active=BTreeSet::new();let mut jobs=BTreeSet::new();
    for j in arr(&m["active_jobs"])?{
        let target=string(&j["target"])?;let id=string(&j["node"])?;
        require(t.contains_key(target)&&strings(&t[target]["nodes"])?.contains(id)&&jobs.insert(count(&j["run"])?),"invalid/duplicate observed job")?;
        require(count(&j["run"])? >0&&count(&j["job"])? >0,"invalid job identity")?;
        pin(&j["source"])?;nonempty(&j["reason"])?;
        match string(&j["state"])?{
            "in_progress"|"completed_pending_archive"=>{require(t[target]["state"]=="active","active lane state mismatch")?;active.insert(target);},
            "completed_archived"=>require(t[target]["state"]=="paused","archived lane not paused")?,
            "failed_stopped"=>require(t[target]["state"]=="blocked","stopped lane not blocked")?,
            _=>return fail("unknown job state"),
        }
    }
    require(active==t.iter().filter(|(_,v)|v["state"]=="active").map(|(k,_)|k.as_str()).collect(),"active lane missing observed job")?;
    let mut proof_ids=BTreeSet::new();let mut proof_rows=Vec::new();
    for p in arr(&m["proofs"])?{
        let id=string(&p["node"])?;let n=nodes.get(id).ok_or("unknown proof node")?;
        require(proof_ids.insert(id),"duplicate proof node")?;
        let source=optional_pin(&p["source"])?;optional_pin(&p["evidence"])?;optional_pin(&p["exact"])?;
        let state=string(&p["state"])?;
        require(["verified_development","blocked","partial","historical_unbound"].contains(&state),"unsupported proof scope")?;
        require((state=="historical_unbound")==source.is_none(),"unbound proof incorrectly promoted")?;
        if !p["run"].is_null(){require(count(&p["run"])? >0,"invalid run")?;}
        if !p["artifact"].is_null(){require(count(&p["artifact"])? >0&&!p["run"].is_null()&&hex_sha256(string(&p["sha256"])?),"invalid artifact binding")?;}else{require(p["sha256"].is_null(),"orphan artifact digest")?;}
        nonempty(&p["scope"])?;nonempty(&p["limitations"])?;
        let binding=match source{None=>"unbound",Some(s) if s==n.head=>"same_frozen_source",Some(_)=>"historical_source"};
        let framework=optional_pin(&p["exact"])?;
        let matching_framework:Vec<_>=nodes.values().filter(|x|x.repo=="Wawona/exact"&&Some(x.head)==framework).map(|x|x.id).collect();
        proof_rows.push(json!({"node":id,"binding":binding,"framework_matches_frozen_nodes":matching_framework,"observed_head_matches_source":observed.get(id).map(|h|Some(*h)==source),"observation":p,"release_claim":false}));
    }
    let a=&m["apple_lane"];
    require(a["state"]=="blocked_reproducibility","Apple runner not reproducible")?;
    pin(&a["source"])?;let declared=pin(&a["declared_exact_pin"])?;let reported=pin(&a["reported_exact_pin"])?;
    require(declared!=reported&&a["source"]==nodes.get("wawona#257").ok_or("missing product owner")?.head,"Apple source/pin audit mismatch")?;
    require(safe_rel(string(&a["runner"])? )&&safe_rel(string(&a["receipt"])?),"unsafe Apple lane path")?;
    require(!strings(&a["blockers"])?.is_empty()&&!strings(&a["prerequisites"])?.is_empty(),"Apple readiness lacks blocker or prerequisite")?;
    let required=strings(&a["required_receipt_fields"])?;
    require(["product_source","framework_source","sdk_identity","simulator_profile","build_exit","xcodebuild_exit","client_full_exit","client_restart_exit","capture_hashes","xcresult_sha256","physical_device_false"].iter().all(|k|required.contains(k)),"incomplete Apple receipt contract")?;
    require(arr(&a["observed_commands"])?.len()>=4,"missing Apple command shapes")?;
    for command in arr(&a["observed_commands"])?{require(!arr(command)?.is_empty()&&arr(command)?.iter().all(|v|v.as_str().is_some_and(|s|!s.is_empty())),"invalid Apple command shape")?;}
    nonempty(&a["command_scope"])?;
    Ok(json!({"schema":1,"kind":"convergence_plan","snapshot_time":m["captured_at_utc"],"nodes":nodes.len(),"all_targets":all.len(),"logical_prerequisite_levels":levels,"frozen_base_conflicts":conflicts,"github_vs_local_discrepancies":discrepancies,"pair_checks":m["pair_checks"],"runtime_path_overlap_count":overlaps.len(),"runtime_path_overlaps":overlaps,"targets":t,"provider_boundaries":providers,"historical_proof_bindings":proof_rows,"observed_jobs":m["active_jobs"],"live_heads_checked":heads.is_some(),"head_drift":drift,"unreviewed_candidate_extensions":pending_extensions,"apple_lane":a,"jobs_dispatched":0,"release_claim":false,"physical_device":false,"note":"Planning only. Clean merge-tree is not merged code or compatibility. Historical proof binds only exact source; do not roll it forward. Reconcile one shared Contract/core/store/transport; no duplicate providers."}))
}

pub fn run(root:&Path,heads_path:Option<&str>)->R<Value>{
    let manifest=safe_child(root,"verification/lab/convergence.json")?;
    let platforms=read(&root.join("platforms.json"))?;
    let all=super::targets(&platforms)?;
    let m=read(&manifest)?;
    let heads=heads_path.map(|p|read(&safe_child(root,p)?)).transpose()?;
    let mut result=validate(&m,&all,heads.as_ref())?;
    result["manifest_sha256"]=json!(sha(&manifest)?);
    Ok(result)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn fixture()->(Value,BTreeSet<String>){
        let r=Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        (read(&r.join("verification/lab/convergence.json")).unwrap(),super::super::targets(&read(&r.join("platforms.json")).unwrap()).unwrap())
    }
    #[test]fn actual_manifest(){let(m,t)=fixture();let q=validate(&m,&t,None).unwrap();assert_eq!(q["all_targets"],18);assert_eq!(q["jobs_dispatched"],0);assert_eq!(q["release_claim"],false);assert_eq!(q["live_heads_checked"],false);assert!(q["runtime_path_overlap_count"].as_u64().unwrap()>0);}
    #[test]fn reject_mutants(){
        let(m,t)=fixture();
        let mut b=m.clone();b["nodes"][0]["head"]=json!("main");assert!(validate(&b,&t,None).is_err());
        let mut b=m.clone();b["nodes"][0]["requires"]=json!([m["nodes"][0]["id"]]);assert!(validate(&b,&t,None).is_err());
        let mut b=m.clone();b["nodes"][0]["requires"]=json!([m["nodes"][1]["id"]]);b["nodes"][1]["requires"]=json!([m["nodes"][0]["id"]]);assert!(validate(&b,&t,None).is_err());
        let mut b=m.clone();b["targets"].as_object_mut().unwrap().remove("ios");assert!(validate(&b,&t,None).is_err());
        let mut b=m.clone();b["providers"]["contract"]["contributors"]=json!([b["providers"]["contract"]["owner"]]);assert!(validate(&b,&t,None).is_err());
        let mut b=m.clone();b["proofs"][0]["source"]=Value::Null;assert!(validate(&b,&t,None).is_err());
        let mut b=m.clone();b["release_claim"]=json!(true);assert!(validate(&b,&t,None).is_err());
        let mut b=m.clone();b["apple_lane"]["state"]=json!("verified");assert!(validate(&b,&t,None).is_err());
    }
    #[test]fn supplied_head_drift(){
        let(m,t)=fixture();
        let rows:Vec<_>=arr(&m["nodes"]).unwrap().iter().map(|n|json!({"id":n["id"],"head":n["head"]})).collect();
        let mut h=json!({"schema":1,"heads":rows});assert_eq!(validate(&m,&t,Some(&h)).unwrap()["head_drift"],json!([]));
        h["heads"][0]["head"]=json!("0000000000000000000000000000000000000001");
        let q=validate(&m,&t,Some(&h)).unwrap();assert_eq!(arr(&q["head_drift"]).unwrap().len(),1);assert_eq!(q["release_claim"],false);
        h["candidate_extensions"]=json!([{"id":"exact#8","repo":"Wawona/exact","pr":8,"head":"0000000000000000000000000000000000000001","base":m["nodes"][0]["head"],"branch":"draft","scope":"unreviewed","requires":[m["nodes"][0]["id"]]}]);assert_eq!(arr(&validate(&m,&t,Some(&h)).unwrap()["unreviewed_candidate_extensions"]).unwrap().len(),1);
        h["candidate_extensions"][0]["head"]=json!("main");assert!(validate(&m,&t,Some(&h)).is_err());
        h["heads"].as_array_mut().unwrap().pop();assert!(validate(&m,&t,Some(&h)).is_err());
    }
}
