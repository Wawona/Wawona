//! Narrow source-bound admission: known Wawona shared Contract and v2 provider closure.
//! This is not the Exact compiler, a runtime test, or release proof.
use super::*;

const PRODUCT:&str="apps/wawona-exact3/app.contract";
const MANIFEST:&str="exact3-integration.toml";
const BRIDGE:&str="crates/wawona-bridge/src/";
const SCHEMA:&str="crates/wawona-bridge/src/protocol.rs";
// Current reviewed source closure: intentional changes require a reviewed pin update
// with real provider/host regressions, not a caller-supplied override.
const CANONICAL:[(&str,&str);9]=[
 ("apps/wawona-exact3/app.ts","1e82d584faf43415838b7bc132477f7ebd29d243"),
 ("apps/wawona-exact3/modules/wawona-present/module.contract","b8a5eb57f882fa8a5b60a7fd82a684c8d799f350"),
 (SCHEMA,"ddc227cadc178890311777f4d5272bdd9435273b"),
 ("crates/wawona-bridge/src/ws_bridge_impl.rs","f31812677341e87f39c47fc1d3ef2865a2e92a4a"),
 ("crates/wawona-bridge/src/seat.rs","9395eda751951e457b70cec3b966012e785a9316"),
 ("crates/wawona-bridge/src/shm_transport.rs","96419472f2dbac6f6c52488a39cb0f32a5c40fc0"),
 ("crates/wawona-bridge/src/bin/wawona-bridge-host.rs","560555915e56c3e0efea2223ebebce6adbab64dc"),
 ("src/ffi/bridge_present.rs","891015c4a737b92138cc353e7123734ae49696ee"),
 ("crates/wawona-bridge/src/lib.rs","c5c86244bae428a42beeba037d9d7cfc3236efea"),
];

#[derive(Clone,Debug)]
struct Token { text:String,line:usize }
fn quote_end(b:&[u8],start:usize,q:u8)->R<usize>{
 let mut i=start+1;
 while i<b.len(){
  match b[i]{
   b'\\'=>{i+=2;},
   c if c==q=>return Ok(i+1),
   _=>i+=1,
  }
 }
 fail("unterminated quoted literal")
}
// Lexical subset only: never treats literals or comments as declarations.
// For Rust, handle raw strings and char literals separately from lifetimes.
fn lex(text:&str,rust:bool)->R<Vec<Token>>{
 let b=text.as_bytes();let mut i=0;let mut line=1usize;let mut out=Vec::new();
 while i<b.len(){
  let start=i;let start_line=line;let c=b[i];let mut emit=true;
  if c.is_ascii_whitespace(){i+=1;emit=false;}
  else if b.get(i..i+2)==Some(b"//"){while i<b.len()&&b[i]!=b'\n'{i+=1;}emit=false;}
  else if b.get(i..i+2)==Some(b"/*"){
   i+=2;let mut depth=1;
   while i<b.len()&&depth>0{
    if b.get(i..i+2)==Some(b"/*"){depth+=1;i+=2;}
    else if b.get(i..i+2)==Some(b"*/"){depth-=1;i+=2;}
    else{i+=1;}
   }
   require(depth==0,"unterminated block comment")?;emit=false;
  }else if rust&&(c==b'r'||(c==b'b'&&b.get(i+1)==Some(&b'r'))||(c==b'c'&&b.get(i+1)==Some(&b'r'))){
   let mut j=i+if c==b'r'{1}else{2};let mut hashes=0;
   while b.get(j)==Some(&b'#'){hashes+=1;j+=1;}
   if b.get(j)==Some(&b'"'){
    j+=1;let suffix=std::iter::once(b'"').chain(std::iter::repeat_n(b'#',hashes)).collect::<Vec<_>>();
    let end=b[j..].windows(suffix.len()).position(|x|x==suffix).ok_or("unterminated Rust raw string")?;
    i=j+end+suffix.len();
   }else{
    i+=1;while i<b.len()&&(b[i].is_ascii_alphanumeric()||b[i]==b'_'){i+=1;}
   }
  }else if c==b'"'||(!rust&&(c==b'\''||c==b'`')){
   i=quote_end(b,i,c)?;
  }else if rust&&c==b'\''{
   // A Rust lifetime starts with apostrophe and an identifier, not a quote.
   // Actual character literal has a closing apostrophe after one scalar/escape.
   let tail=&text[i+1..];let n=tail.chars().next().map(char::len_utf8).unwrap_or(0);
   if b.get(i+1)==Some(&b'\\'){
    i=quote_end(b,i,c)?;
   }else if b.get(i+1+n)==Some(&b'\''){i+=n+2;}else{i+=1;}
  }else if c.is_ascii_alphanumeric()||c==b'_'||(!rust&&matches!(c,b'-'|b'.')){
   i+=1;while i<b.len()&&(b[i].is_ascii_alphanumeric()||b[i]==b'_'||(!rust&&matches!(b[i],b'-'|b'.'))){i+=1;}
  }else{
   i+=text[i..].chars().next().ok_or("bad UTF-8 boundary")?.len_utf8();
  }
  require(i<=b.len(),"unterminated escape")?;
  line+=b[start..i].iter().filter(|&&x|x==b'\n').count();
  if emit {out.push(Token{text:text[start..i].to_owned(),line:start_line});}
 }
 Ok(out)
}
#[derive(Debug)]
struct Line { number:usize,indent:usize,words:Vec<String> }
fn lines(text:&str)->R<Vec<Line>>{
 let source=text.lines().collect::<Vec<_>>();
 let mut by:BTreeMap<usize,Vec<String>>=BTreeMap::new();
 for t in lex(text,false)? {by.entry(t.line).or_default().push(t.text);}
 let mut out=Vec::new();
 for (number,words) in by{
  let original=source.get(number-1).ok_or("token outside source")?;
  let indent=original.bytes().take_while(|&b|b==b' ').count();
  require(original.as_bytes().get(indent)!=Some(&b'\t'),"ambiguous tab-indented Contract")?;
  out.push(Line{number,indent,words});
 }
 Ok(out)
}
fn compact(words:&[String])->String {words.join("")}
fn inspect_contract(text:&str)->R<Value>{
 let ls=lines(text)?;let mut imports=0;let mut sites=Vec::new();let mut refused=Vec::new();
 let mut stack:Vec<&Line>=Vec::new();let mut shapes=BTreeSet::new();let mut checked_bindings=BTreeMap::new();
 for (i,l) in ls.iter().enumerate(){
  while stack.last().is_some_and(|p|p.indent>=l.indent){stack.pop();}
  let module_ref=l.words.iter().any(|w|w.contains("local/wawona-present"));
  let site_ref=l.words.iter().any(|w|w=="wayland-present");
  if l.words.len()>=2&&["fn","derive","let","state","persist"].contains(&l.words[0].as_str())&&["machineId","tabMachineId","tabClientKey"].contains(&l.words[1].as_str()){
   let name=l.words[1].clone();let body=compact(&l.words);
   if checked_bindings.insert(name.clone(),body).is_some(){refused.push(json!({"line":l.number,"reason":"duplicate/shadowed presenter binding","binding":name}));}
  }
  if l.words.first().is_some_and(|w|w=="use"){
   if l.words==["use","wayland-present","from","\"local/wawona-present\""] {imports+=1;}
   else if module_ref||site_ref||l.words.len()!=4||l.words[2]!="from"||!l.words[3].starts_with('"')||!l.words[3].ends_with('"'){
    refused.push(json!({"line":l.number,"reason":"unrecognized, dynamic or aliased presenter import"}));
   }
  }else if site_ref{
   let starts=l.words.first().is_some_and(|w|w=="wayland-present");
   // Current contract mounts named presenters with a dedicated first-line test ID.
   // Other syntax or dynamic property IDs remain blocked until reviewed.
   let exact_header=l.words==["wayland-present","testId","=","\"wwn.compositor.surface\""];
   let mut fields:BTreeMap<String,String>=BTreeMap::new();let mut duplicate=false;let mut nested_site=false;
   for child in ls.iter().skip(i+1).take_while(|c|c.indent>l.indent){
    if child.words.iter().any(|w|w=="wayland-present"){nested_site=true;}
    if child.words.len()>=3&&child.words[1]=="="{
     let key=child.words[0].clone();
     if fields.insert(key,compact(&child.words[2..])).is_some(){duplicate=true;}
    }
   }
   let machine=fields.get("machineId").map(String::as_str);
   let client=fields.get("clientKey").map(String::as_str);
   let tab=stack.iter().any(|p|compact(&p.words)=="forencinclientTabEncskey=enc:");
   let route=stack.iter().any(|p|compact(&p.words)=="elife.name==\"present\":");
   let shape=if machine==Some("tabMachineId(enc)")&&client==Some("tabClientKey(enc)")&&tab&&!route{"tab"}
      else if machine==Some("machineId")&&client.is_none()&&route&&!tab{"present_route"}else{"unknown"};
   let allowed=starts&&exact_header&&!duplicate&&!nested_site&&fields.get("testId").is_none()&&shape!="unknown"&&shapes.insert(shape);
   let report=json!({"line":l.number,"shape":shape,"header":compact(&l.words),"machine_binding":machine,"client_binding":client,"allowed":allowed});
   if !allowed{refused.push(report.clone());}sites.push(report);
  }
  stack.push(l);
 }
 for (name,expected) in [
  ("machineId","derivemachineId=top(nav).params.id"),
  ("tabMachineId",r#"fntabMachineId(enc:string)->string=enc.slice(0,64).split("|").slice(0,2).at(0)??"""#),
  ("tabClientKey",r#"fntabClientKey(enc:string)->string=enc.slice(0,64).split("|").slice(0,2).at(1)??"client""#)
 ]{
  if checked_bindings.get(name).map(String::as_str)!=Some(expected){
   refused.push(json!({"reason":"unresolved or changed presenter binding","binding":name}));
  }
 }
 let ok=imports==1&&sites.len()==2&&refused.is_empty()&&shapes==BTreeSet::from(["tab","present_route"]);
 Ok(json!({"status":if ok{"verified"}else{"rejected"},"imports":imports,"site_count":sites.len(),"allowed_sites":sites.iter().filter(|s|s["allowed"]==true).count(),"sites":sites,"binding_definitions":checked_bindings,"refusals":refused,"note":"Known two-site shape only; Exact compiler and runtime admission are separate."}))
}
fn rust_seat_count(text:&str)->R<usize>{
 let ts=lex(text,true)?;Ok(ts.windows(2).filter(|x|x[0].text=="enum"&&x[1].text=="SeatRequest").count())
}
fn blob(root:&Path,path:&str)->R<(String,String,PathBuf)>{
 let f=apple_receipt::tracked(root,path)?;
 let key=format!("HEAD:{path}");
 let oid=apple_receipt::git(root,&["rev-parse",&key])?;
 require(sha_format(&oid),"invalid tracked blob id")?;
 let actual=apple_receipt::git(root,&["hash-object","--no-filters",&f.to_string_lossy()])?;
 require(actual==oid,"working bytes differ from tracked Git blob (including checkout filters)")?;
 Ok((oid,sha(&f)?,f))
}
pub fn run(root:&Path,product:&Path,exact:&Path)->R<Value>{
 let(reg,p,pol,l)=super::load(root)?;super::validates(&reg,&p,&pol,&l)?;
 let product_head=apple_receipt::source_head(product)?;let exact_head=apple_receipt::source_head(exact)?;
 let mut failures=Vec::new();let mut bindings=BTreeMap::new();
 let (oid,digest,m)=blob(product,MANIFEST)?;
 let declared=apple_receipt::exact_pin(&fs::read_to_string(m).map_err(|e|e.to_string())?)?;
 bindings.insert(MANIFEST,json!({"blob":oid,"sha256":digest}));
 if declared!=exact_head{failures.push(json!({"gate":"exact_pin","declared":declared,"actual":exact_head}));}
 let (oid,digest,c)=blob(product,PRODUCT)?;
 let contract=inspect_contract(&fs::read_to_string(c).map_err(|e|e.to_string())?)?;
 bindings.insert(PRODUCT,json!({"blob":oid,"sha256":digest}));
 if contract["status"]!="verified"{failures.push(json!({"gate":"presenter_sites","site_count":contract["site_count"],"allowed_sites":contract["allowed_sites"]}));}
 for (path,expected) in CANONICAL{
  match blob(product,path){
   Ok((actual,digest,_))=>{bindings.insert(path,json!({"blob":actual,"sha256":digest,"expected_blob":expected}));
    if actual!=expected{failures.push(json!({"gate":"canonical_blob","path":path,"expected":expected,"actual":actual}));}}
   Err(error)=>failures.push(json!({"gate":"canonical_blob","path":path,"error":error})),
  }
 }
 let mut owners=Vec::new();
 let listed=apple_receipt::git(product,&["ls-files","--",BRIDGE])?;
 for path in listed.lines().filter(|p|p.ends_with(".rs")){
  let (_,digest,f)=blob(product,path)?;
  let count=rust_seat_count(&fs::read_to_string(f).map_err(|e|e.to_string())?)?;
  if count>0 {owners.push(json!({"path":path,"count":count,"sha256":digest}));}
 }
 if owners.len()!=1||owners[0]["path"]!=SCHEMA||owners[0]["count"]!=1{failures.push(json!({"gate":"wire_schema_single_owner","actual":owners}));}
 let status=if failures.is_empty(){"verified"}else{"rejected"};
 Ok(json!({"schema":1,"kind":"shared_product_structural_admission","status":status,"product":product_head,"exact":exact_head,"declared_exact":declared,"contract":contract,"bindings":bindings,"wire_schema_owners":owners,"failures":failures,"compiler_verified":false,"independent_runtime_verified":false,"release_claim":false,"physical_device":false,"note":"Reviewed exact source bytes and narrow lexical structural gate only; no build, runtime or device proof. Canonical blob drift requires review and new proof."}))
}

#[cfg(test)]
mod tests{
 use super::*;
 const GOOD:&str=r#"use wayland-present from "local/wawona-present"
fn tabMachineId(enc: string) -> string = enc.slice(0, 64).split("|").slice(0, 2).at(0) ?? ""
fn tabClientKey(enc: string) -> string = enc.slice(0, 64).split("|").slice(0, 2).at(1) ?? "client"
screen:
  derive machineId = top(nav).params.id
  // wayland-present machineId="settings-graphics"
  text "wayland-present machineId=wrong"
  for enc in clientTabEncs key=enc:
    column:
      wayland-present testId="wwn.compositor.surface"
        machineId=tabMachineId(enc)
        clientKey=tabClientKey(enc)
  elif e.name == "present":
    column:
      wayland-present testId="wwn.compositor.surface"
        machineId=machineId
"#;
 #[test]fn known_sites() {
  let v=inspect_contract(GOOD).unwrap();assert_eq!(v["status"],"verified");assert_eq!(v["site_count"],2);
  let comment=GOOD.replace("screen:","screen:\n  /* wayland-present machineId=bad */\n  text `literal wayland-present`");
  assert_eq!(inspect_contract(&comment).unwrap()["status"],"verified");
 }
 #[test]fn reject_wrong_and_duplicate(){
  for bad in [format!("{GOOD}\n  wayland-present machineId=\"settings-graphics\""),
      GOOD.replace("machineId=tabMachineId(enc)","machineId=arbitrary"),
      GOOD.replace("testId=\"wwn.compositor.surface\"","testId=dynamic"),
      GOOD.replace("use wayland-present","use other"),
      GOOD.replace("machineId=machineId","machineId=machineId\n        machineId=unknown"),
      GOOD.replace("for enc in clientTabEncs key=enc:","for enc in arbitrary key=enc:"),
      GOOD.replace("derive machineId = top(nav).params.id","derive machineId = \"settings-graphics\""),
      GOOD.replace("screen:","use hidden from `local/wawona-present`\nscreen:"),
      GOOD.replace("text \"wayland-present machineId=wrong\"","text \"unterminated")] {
   assert!(inspect_contract(&bad).map_or(true,|v|v["status"]=="rejected"));
  }
 }
 #[test]fn rust_owner_lexical(){
  let s=r###"// enum SeatRequest
 const X: &str = "enum SeatRequest";
 const Y: &str = r#"enum SeatRequest"#;
 /* enum SeatRequest */
 enum
 SeatRequest { A }
 "###;assert_eq!(rust_seat_count(s).unwrap(),1);
  assert_eq!(rust_seat_count(&format!("{s}\nenum SeatRequest {{ B }}")).unwrap(),2);
 }
}
