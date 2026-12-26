//! Windows portable Smithay source profile. Compose the existing verified
//! common-cancel materializer unchanged, then apply the disjoint ordered
//! Windows portability delta with exact line offsets and per-file hashes.
use anyhow::{bail, ensure, Context, Result};
use clap::Args;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use crate::source_patches::{materialize as materialize_common, SourcePatchArgs};

const PROFILE_SHA: &str = "79935eeeae9defb9612c0c237ca2831f6afab9213f1758b4e122355f2c30bf30";
const PATCH_SHA: &str = "4c724baeaf8ef707789b1a004a9d4548c246a147c4cd109df0b598fef301dfca";
const STOCK_KEY: &str = "9cb977acc4f1a2e3560c8d94290a0b9a016f8650e197d09ac3cebef3ef44c334";
const STOCK_TREE: &str = "37d15fa5feb28fb7cafd35df585cd4eb08ddee2bfe25276a3f2d87401deae7e3";
const PROFILE_TREE: &str = "1e317844619d017459ca9d53cae283ce393953f2e44edd4e021fd04d77af843b";
const EFFECTIVE_TREE: &str = "f652dfc5b8bb665c065c59e390eaee38b504a24a6a6698fec42f931f871e6bb2";
const TOUCH: &str = "src/input/touch/mod.rs";
static NEXT: AtomicU64 = AtomicU64::new(0);

type Files = BTreeMap<String, Vec<u8>>;
type Digests = BTreeMap<String, String>;

#[derive(Args, Debug)]
pub struct WindowsProfileArgs {
    /// Pinned Windows product root. Only exact manifest/lock/portable-I/O
    /// identities are accepted; the vendored Smithay tree is not read.
    #[arg(long)]
    pub platform_root: PathBuf,
    /// An explicit separate output directory; existing files are only verified.
    #[arg(long)]
    pub destination: PathBuf,
    /// Common Smithay source directory; default is .deps/src/smithay-0.7.0.
    #[arg(long)]
    pub stock_source: Option<PathBuf>,
    /// Exact registry archive or default verified local cache.
    #[arg(long)]
    pub archive: Option<PathBuf>,
    /// Allow the common bootstrap to fetch a missing authenticated archive.
    #[arg(long)]
    pub fetch: bool,
    /// Verify both existing source trees without creating files.
    #[arg(long, conflicts_with = "fetch")]
    pub check: bool,
}

fn sha(data: &[u8]) -> String { format!("{:x}", Sha256::digest(data)) }
fn str_field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v.get(key).and_then(Value::as_str).with_context(|| format!("missing profile field {key}"))
}
fn digest_map(v: &Value) -> Result<Digests> {
    let map = v.as_object().context("missing digest map")?;
    map.iter().map(|(k,v)| Ok((k.clone(),v.as_str().context("non-string digest")?.into()))).collect()
}
fn tree(digests: &Digests) -> String {
    let mut h=Sha256::new();
    for (path,digest) in digests {
        h.update((path.len() as u64).to_le_bytes());
        h.update(path.as_bytes());
        h.update(digest.as_bytes());
    }
    format!("{:x}",h.finalize())
}
fn file_digests(files: &Files) -> Digests {
    files.iter().map(|(k,v)|(k.clone(),sha(v))).collect()
}

fn platform_identity(root: &Path, profile: &Value) -> Result<()> {
    for (path,key) in [("Cargo.toml","platform_root_manifest_sha256"),("Cargo.lock","platform_root_lock_sha256")] {
        ensure!(sha(&fs::read(root.join(path))?) == str_field(profile,key)?,
            "unadmitted Windows product {path}; do not overwrite other patch stacks");
    }
    let expected=digest_map(&profile["platform_portable_io_files"])?;
    let prefix="crates/wawona-portable-io/";
    let mut files=Files::new();
    for (path,hash) in expected {
        let relative=path.strip_prefix(prefix).context("unexpected portable-I/O profile path")?;
        let data=fs::read(root.join(&path))?;
        ensure!(sha(&data)==hash,"portable-I/O profile source mismatch: {path}");
        files.insert(relative.to_owned(),data);
    }
    verify(&root.join("crates/wawona-portable-io"),&files)?;
    Ok(())
}

// Input is the authenticated, sorted unified patch, not arbitrary text.
// Each hunk must occur at its declared old/new line offsets, each removed
// or context line must match, and every complete file is hashed afterward.
fn range(raw: &str, sign: char) -> Result<(usize,usize)> {
    let value=raw.strip_prefix(sign).context("unexpected hunk range sign")?;
    let (start,count)=value.split_once(',').unwrap_or((value,"1"));
    let start:usize=start.parse()?;
    let count:usize=count.parse()?;
    let index=if count==0 {start} else {start.checked_sub(1).context("invalid hunk line index")?};
    Ok((index,count))
}
fn hunk_header(line: &str) -> Result<((usize,usize),(usize,usize))> {
    let parts:Vec<_>=line.split_whitespace().collect();
    ensure!(parts.len()==4 && parts[0]=="@@" && parts[3]=="@@","unexpected unified hunk header");
    Ok((range(parts[1],'-')?,range(parts[2],'+')?))
}
fn corrected_file<'a,I>(
    original:&str, lines:&mut std::iter::Peekable<I>,
) -> Result<String> where I:Iterator<Item=&'a str> {
    let input:Vec<_>=original.split_inclusive('\n').collect();
    let mut pos=0usize;
    let mut output_lines=0usize;
    let mut output=String::new();
    let mut hunks=0usize;
    while lines.peek().is_some_and(|s|s.starts_with("@@ ")) {
        let header=lines.next().context("hunk header missing")?;
        let ((old_start,old_count),(new_start,new_count))=hunk_header(header)?;
        ensure!(old_start>=pos&&old_start<=input.len(),"hunk old offset mismatch");
        for line in &input[pos..old_start] { output.push_str(line); }
        output_lines+=old_start-pos;
        pos=old_start;
        ensure!(output_lines==new_start,"hunk new offset mismatch");
        let (mut seen_old,mut seen_new)=(0usize,0usize);
        while seen_old<old_count || seen_new<new_count {
            let line=lines.next().context("truncated hunk")?;
            ensure!(line.ends_with('\n'),"non-LF-terminated hunk line");
            let (prefix,body)=line.split_at_checked(1).context("empty hunk line")?;
            match prefix {
                " " | "-" => {
                    ensure!(seen_old<old_count && input.get(pos)==Some(&body),"exact old line mismatch");
                    seen_old+=1; pos+=1;
                    if prefix==" " {
                        ensure!(seen_new<new_count,"context exceeds new hunk");
                        output.push_str(body); output_lines+=1; seen_new+=1;
                    }
                }
                "+" => {
                    ensure!(seen_new<new_count,"addition exceeds new hunk");
                    output.push_str(body); output_lines+=1; seen_new+=1;
                }
                _=>bail!("unsupported unified hunk line"),
            }
        }
        ensure!(seen_old==old_count&&seen_new==new_count,"hunk count mismatch");
        hunks+=1;
    }
    ensure!(hunks>0,"empty changed-file patch");
    for line in &input[pos..] {output.push_str(line);}
    Ok(output)
}
fn filename<'a>(header:&'a str,prefix:&str)->Result<&'a str> {
    header.strip_prefix(prefix).and_then(|v|v.strip_suffix('\n')).context("unexpected patch file header")
}
fn apply_portability(files:&mut Files,patch:&[u8],profile:&Value)->Result<()> {
    ensure!(sha(patch)==PATCH_SHA,"unrecognized Windows portability patch");
    let expectations=profile["changed_files"].as_object().context("missing changed-file manifest")?;
    ensure!(expectations.len()==68&&!expectations.contains_key(TOUCH),"profile changed-file set/overlap mismatch");
    let mut lines=std::str::from_utf8(patch)?.split_inclusive('\n').peekable();
    let mut seen=BTreeSet::new();
    let mut previous=None::<String>;
    while let Some(header)=lines.next() {
        let path=filename(header,"--- a/")?;
        let dest=filename(lines.next().context("missing destination header")?,"+++ b/")?;
        ensure!(path==dest&&path!=TOUCH,"unexpected rename or common-cancel overlap");
        ensure!(previous.as_deref().is_none_or(|p|p<path),"patch file order must be sorted and unique");
        previous=Some(path.into());
        let expected=expectations.get(path).with_context(||format!("unadmitted Windows delta path {path}"))?;
        ensure!(seen.insert(path.to_owned()),"duplicate changed file");
        let raw=files.get_mut(path).with_context(||format!("missing source path {path}"))?;
        ensure!(sha(raw)==str_field(expected,"before_sha256")?,"old source digest mismatch: {path}");
        let corrected=corrected_file(std::str::from_utf8(raw)?,&mut lines)
            .with_context(||format!("apply exact portability delta: {path}"))?.into_bytes();
        ensure!(sha(&corrected)==str_field(expected,"after_sha256")?,"new source digest mismatch: {path}");
        *raw=corrected;
    }
    ensure!(seen.len()==expectations.len(),"incomplete portability delta");
    Ok(())
}

fn dirs(files:&Files)->BTreeSet<String> {
    files.keys().flat_map(|name|name.match_indices('/').map(move |(i,_)|name[..i].to_owned())).collect()
}
fn verify(root:&Path,files:&Files)->Result<()> {
    ensure!(fs::symlink_metadata(root)?.file_type().is_dir(),"profile destination not a real directory");
    let expected_dirs=dirs(files);
    let mut observed_files=BTreeSet::new();
    let mut observed_dirs=BTreeSet::new();
    let mut pending=vec![root.to_owned()];
    while let Some(dir)=pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry=entry?;
            let path=entry.path();
            let name=path.strip_prefix(root)?.components().map(|c|c.as_os_str().to_str().context("non UTF-8 path"))
                .collect::<Result<Vec<_>>>()?.join("/");
            let ty=entry.file_type()?;
            if ty.is_dir() {
                ensure!(expected_dirs.contains(&name),"unexpected profile directory: {name}");
                observed_dirs.insert(name);pending.push(path);
            } else if ty.is_file() {
                let expected=files.get(&name).with_context(||format!("unexpected profile source: {name}"))?;
                ensure!(fs::metadata(&path)?.len()==expected.len() as u64 && fs::read(path)?==*expected,
                    "profile source content mismatch: {name}");
                observed_files.insert(name);
            } else {bail!("profile source symlink/special entry: {name}");}
        }
    }
    ensure!(observed_files.len()==files.len()&&observed_dirs==expected_dirs,"profile source tree incomplete");
    Ok(())
}
fn exists(path:&Path)->Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_)=>Ok(true),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),
        Err(e)=>Err(e.into()),
    }
}
fn publish(out:&Path,files:&Files,check:bool)->Result<bool> {
    if exists(out)? {verify(out,files)?;return Ok(true);}
    ensure!(!check,"profile output is not materialized");
    let parent=out.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let stage=(0..32).find_map(|_|{
        let p=parent.join(format!(".smithay-windows-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
        fs::create_dir(&p).ok().map(|_|p)
    }).context("allocate Windows source profile staging directory")?;
    let result=(||->Result<()> {
        for (name,bytes) in files {
            let path=stage.join(name);
            fs::create_dir_all(path.parent().context("source file parent")?)?;
            fs::write(path,bytes)?;
        }
        verify(&stage,files)?;
        if exists(out)? {verify(out,files)?;}
        else if let Err(e)=fs::rename(&stage,out) {
            if !exists(out)? {return Err(e.into());} verify(out,files)?;
        }
        Ok(())
    })();
    if exists(&stage)? {fs::remove_dir_all(stage)?;}
    result?;
    Ok(false)
}

pub fn materialize(root:&Path,a:&WindowsProfileArgs)->Result<Value> {
    let profile_bytes=fs::read(root.join("third_party/smithay-windows-profile.json"))?;
    ensure!(sha(&profile_bytes)==PROFILE_SHA,"unrecognized Windows source profile manifest");
    let profile:Value=serde_json::from_slice(&profile_bytes)?;
    ensure!(str_field(&profile,"schema")?=="wwn-smithay-windows-profile-v1","profile schema mismatch");
    platform_identity(&a.platform_root,&profile)?;
    let stock=a.stock_source.clone().unwrap_or_else(||root.join(".deps/src/smithay-0.7.0"));
    ensure!(stock!=a.destination,"Windows profile must not overwrite common source output");
    let common=materialize_common(root,&SourcePatchArgs {
        dependency:"smithay".into(),archive:a.archive.clone(),fetch:a.fetch,
        destination:Some(stock.clone()),check:a.check
    })?;
    ensure!(common["tree_sha256"]==STOCK_TREE&&common["source_key"]==STOCK_KEY,"common source pin mismatch");
    let mut files=Files::new();
    for (name,expected) in digest_map(&common["files"])? {
        let raw=fs::read(stock.join(&name))?;
        ensure!(sha(&raw)==expected,"common source bytes changed: {name}");
        files.insert(name,raw);
    }
    apply_portability(&mut files,&fs::read(root.join("third_party/smithay-windows-portability.patch"))?,&profile)?;
    let digests=file_digests(&files);
    let metadata=&profile["metadata"];
    ensure!(digests.get("LICENSE.txt").map(String::as_str)==Some(str_field(metadata,"license_sha256")?)&&
        digests.get("Cargo.lock").map(String::as_str)==Some(str_field(metadata,"self_lock_sha256")?)&&
        !digests.contains_key(".cargo-ok"),"source license/self-lock/cache metadata mismatch");
    ensure!(digests.get("Cargo.toml").map(String::as_str)==Some(str_field(&profile,"platform_smithay_manifest_sha256")?),
        "Windows dependency manifest bytes mismatch");
    let effective:Digests=digests.iter().filter(|(k,_)|!matches!(k.as_str(),"LICENSE.txt"|"Cargo.lock"))
        .map(|(k,v)|(k.clone(),v.clone())).collect();
    ensure!(digests.len()==270&&effective.len()==268&&tree(&digests)==PROFILE_TREE&&tree(&effective)==EFFECTIVE_TREE,
        "full/effective Windows source identity mismatch");
    let reused=publish(&a.destination,&files,a.check)?;
    platform_identity(&a.platform_root,&profile)?;
    let tool_sha=sha(include_bytes!("windows_smithay_profile.rs"));
    let key=sha(format!("wwn-smithay-windows-profile-v1\0{STOCK_KEY}\0{PROFILE_SHA}\0{PATCH_SHA}\0{tool_sha}").as_bytes());
    Ok(json!({"schema":"wwn-smithay-windows-profile-v1","source_key":key,"source_profile_sha256":PROFILE_SHA,
        "profile_tool_sha256":tool_sha,"portability_patch_sha256":PATCH_SHA,"common_tree_sha256":STOCK_TREE,
        "common_source_key":STOCK_KEY,"profile_tree_sha256":PROFILE_TREE,"effective_tree_sha256":EFFECTIVE_TREE,
        "file_count":digests.len(),"effective_file_count":effective.len(),"changed_files":profile["changed_files"],
        "metadata":metadata,"files":digests,"cache_hit":reused,"root_locks_modified":false}))
}
