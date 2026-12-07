//! `cargo xtask ci <task>`: GitHub Actions bookkeeping run through `gh`.

use crate::util::*;
use anyhow::{bail, Context, Result};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;

pub mod runner;

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// Classify the failed jobs of recent runs by known signatures.
    Baseline(BaselineArgs),
    /// Grade a WLCS run: GoogleTest XML into summary.json and summary.md.
    WlcsGrade(crate::wlcs::Args),
    /// Build WLCS (Linux) and run it against the Wawona core, then grade it.
    WlcsRun(crate::wlcs_run::Args),
    /// Import TestFlight screenshot and crash feedback into GitHub issues.
    Testflight(crate::testflight::Args),
    /// Gate iOS against Android snapshots of the same screens.
    UiParity(crate::parity::Args),
    /// Start a command in its own session, so a closing agent or CI shell
    /// cannot hang it up; append its output to --log and print its pid.
    Detach {
        #[arg(long)]
        log: String,
        #[arg(long)]
        pid_file: Option<String>,
        /// Set in the child only: K=V.
        #[arg(long = "env", value_parser = parse_kv)]
        env: Vec<(String, String)>,
        /// Remove from the child's environment.
        #[arg(long)]
        unset: Vec<String>,
        #[arg(last = true, required = true)]
        cmd: Vec<String>,
    },
    /// Wait until a Unix socket accepts a connection; exit 1 after --timeout seconds.
    WaitSocket {
        path: String,
        #[arg(long, default_value_t = 30)]
        timeout: u64,
    },
    /// Soft supersede: is_tip=false when a newer commit is on the branch
    /// (always exits 0; wawona-ci-no-cancel).
    Tip {
        #[arg(long)]
        force: bool,
    },
    /// Select the pinned Xcode 27 and export DEVELOPER_DIR to the job.
    SelectXcode,
    /// Make the platform SDKs of these targets visible (ios, ipados, tvos,
    /// watchos, visionos, all), downloading missing platform packs.
    WarmSdk { platforms: Vec<String> },
    /// Download a product artifact a successful run built for SHA.
    FetchProduct {
        sha: String,
        artifact: String,
        dest: String,
        #[arg(default_value_t = 5400)]
        wait: u64,
    },
    /// Run a command up to three times, retrying transient network failures.
    Retry {
        #[arg(last = true, required = true)]
        cmd: Vec<String>,
    },
    /// Run a command, echoing its output, until a line contains MARKER; exit
    /// 124 after --timeout seconds without it.
    Until {
        #[arg(long)]
        marker: String,
        #[arg(long, default_value_t = 60)]
        timeout: u64,
        #[arg(last = true, required = true)]
        cmd: Vec<String>,
    },
}

#[derive(clap::Args)]
pub struct BaselineArgs {
    #[arg(long, default_value = "Wawona/Wawona")]
    repo: String,
    #[arg(long, default_value = "packages.yml")]
    workflow: String,
    /// Runs to inspect.
    #[arg(long, default_value_t = 11)]
    limit: u32,
    #[arg(long, default_value = "ci-failure-baseline.md")]
    out: String,
    #[arg(long, default_value = "ci-failure-baseline.json")]
    out_json: String,
    /// Fail when this run has more than --max-blocker-count jobs per blocker signature.
    #[arg(long)]
    enforce_run_id: Option<String>,
    #[arg(long, num_args = 0.., default_values = ["toolchain_path_missing", "neon_builtin_mismatch", "gradle_daemon"])]
    blocker_signatures: Vec<String>,
    #[arg(long, default_value_t = 0)]
    max_blocker_count: usize,
}

/// Failure signatures, first match wins. docs/android-upgrade-guardrails.md
/// names the blockers among them.
pub const SIGNATURES: &[(&str, &str)] = &[
    ("neon_builtin_mismatch", r"incompatible constant for this __builtin_neon function"),
    ("toolchain_path_missing", r"is not a full path to an existing compiler tool"),
    ("libffi_print_multi_os", r"unsupported option '-print-multi-os-directory'"),
    ("cmake_notfound", r"The following variables are used in this project, but they are set to NOTFOUND"),
    ("cmake_asm_not_set", r"CMAKE_ASM_COMPILER not set"),
    ("cts_unknown_gl_target", r"ninja: error: unknown target 'glcts'"),
    ("cts_unknown_vk_target", r"ninja: error: unknown target 'deqp-vk'"),
    ("gradle_daemon", r"Could not connect to the Gradle daemon"),
    ("ios_errno_missing", r"fatal error: 'errno\.h' file not found"),
    ("network_dns", r"Could not resolve host"),
    ("gradle_oom", r"OutOfMemoryError: Java heap space"),
];

pub fn main(c: Cmd) -> Result<()> {
    match c {
        Cmd::Baseline(a) => baseline(a),
        Cmd::WlcsGrade(a) => crate::wlcs::grade(a),
        Cmd::WlcsRun(a) => crate::wlcs_run::run_wlcs(a),
        Cmd::Testflight(a) => crate::testflight::main(a),
        Cmd::UiParity(a) => crate::parity::main(a),
        Cmd::Tip { force } => runner::tip(force),
        Cmd::SelectXcode => runner::select_xcode(),
        Cmd::WarmSdk { platforms } => runner::warm_sdk(&platforms),
        Cmd::FetchProduct { sha, artifact, dest, wait } => runner::fetch_product(&sha, &artifact, &dest, wait),
        Cmd::Retry { cmd } => runner::retry(&cmd),
        Cmd::Until { marker, timeout, cmd } => until(&marker, timeout, &cmd),
        Cmd::Detach { log, pid_file, env, unset, cmd } => detach(&log, pid_file, env, unset, &cmd),
        Cmd::WaitSocket { path, timeout } => {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(timeout);
            while std::os::unix::net::UnixStream::connect(&path).is_err() {
                if std::time::Instant::now() >= end {
                    bail!("{path} accepted no connection within {timeout}s");
                }
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
            Ok(())
        }
    }
}

fn parse_kv(s: &str) -> Result<(String, String)> {
    let (k, v) = s.split_once('=').context("expected K=V")?;
    Ok((k.into(), v.into()))
}

fn detach(
    log: &str,
    pid_file: Option<String>,
    env: Vec<(String, String)>,
    unset: Vec<String>,
    argv: &[String],
) -> Result<()> {
    let mut c = cmd(&argv[0]);
    c.args(&argv[1..]).envs(env);
    for k in unset {
        c.env_remove(k);
    }
    let pid = detached(c, log)?;
    if let Some(p) = pid_file {
        write(p, pid.to_string())?;
    }
    println!("{pid}");
    Ok(())
}

fn until(marker: &str, timeout: u64, argv: &[String]) -> Result<()> {
    use std::io::{BufRead, BufReader};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    let mut child =
        cmd("sh").args(["-c", "exec \"$0\" \"$@\" 2>&1"]).args(argv).stdout(std::process::Stdio::piped()).spawn()?;
    let (tx, rx) = mpsc::channel();
    let out = child.stdout.take().unwrap();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines() {
            if tx.send(l.unwrap_or_default()).is_err() {
                break;
            }
        }
    });
    let deadline = Instant::now() + Duration::from_secs(timeout);
    loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(l) => {
                println!("{l}");
                if l.contains(marker) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Ok(());
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let s = child.wait()?;
                std::process::exit(s.code().unwrap_or(1));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let _ = child.kill();
                let _ = child.wait();
                eprintln!("error: {marker:?} not seen within {timeout}s");
                std::process::exit(124);
            }
        }
    }
}

fn gh_json(args: &[&str]) -> Result<Value> {
    Ok(serde_json::from_str(&output(cmd("gh").args(args))?)?)
}

/// (job name, signature, first error line) for each failed job of a run.
fn failed_jobs(repo: &str, run: &str) -> Result<Vec<(String, String, String)>> {
    let first = Regex::new(r"(error: Cannot build .*|CMake Error:.*|ninja: error:.*|fatal error:.*|clang: error:.*)")?;
    let view = gh_json(&["run", "view", run, "--repo", repo, "--json", "status,conclusion,jobs"])?;
    let mut out = Vec::new();
    for j in view["jobs"].as_array().into_iter().flatten().filter(|j| j["conclusion"] == "failure") {
        let id = j["databaseId"].to_string();
        let log = try_output(cmd("gh").args(["api", &format!("repos/{repo}/actions/jobs/{id}/logs")]))
            .unwrap_or_else(|| "log-fetch-failed".into());
        let sig = SIGNATURES.iter().find(|(_, p)| Regex::new(p).unwrap().is_match(&log)).map_or("unknown", |s| s.0);
        let err = first.captures(&log).map(|m| m[1].trim().to_string()).unwrap_or_default();
        out.push((j["name"].as_str().unwrap_or("").to_string(), sig.to_string(), err));
    }
    Ok(out)
}

fn baseline(a: BaselineArgs) -> Result<()> {
    let runs = gh_json(&[
        "run",
        "list",
        "--repo",
        &a.repo,
        "--workflow",
        &a.workflow,
        "--limit",
        &a.limit.to_string(),
        "--json",
        "databaseId,status,conclusion,displayTitle,createdAt,url",
    ])?;
    let mut md = String::from(
        "# Gate: packages failure baseline\n\n| Run ID | Created | Failed Jobs | Top Signatures |\n|---|---|---:|---|\n",
    );
    let mut details = String::from("\n## Failed Job Details\n\n");
    let mut rows = Vec::new();
    for r in runs.as_array().into_iter().flatten() {
        let id = r["databaseId"].to_string();
        let jobs = failed_jobs(&a.repo, &id)?;
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for j in &jobs {
            *counts.entry(&j.1).or_default() += 1;
        }
        let mut top: Vec<_> = counts.into_iter().collect();
        top.sort_by_key(|x| std::cmp::Reverse(x.1));
        let top = if top.is_empty() {
            "none".to_string()
        } else {
            top.iter().take(4).map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(", ")
        };
        let (created, title) = (r["createdAt"].as_str().unwrap_or(""), r["displayTitle"].as_str().unwrap_or(""));
        md.push_str(&format!("| {id} | {created} | {} | {top} |\n", jobs.len()));
        details.push_str(&format!("### {id}. {title}\n"));
        if jobs.is_empty() {
            details.push_str("- No failed jobs.\n");
        }
        for (name, sig, err) in &jobs {
            if err.is_empty() {
                details.push_str(&format!("- `{name}`: `{sig}`\n"));
            } else {
                details.push_str(&format!("- `{name}`: `{sig}`. `{err}`\n"));
            }
        }
        details.push('\n');
        rows.push(serde_json::json!({"run_id": r["databaseId"], "createdAt": created, "title": title,
            "failed_count": jobs.len(), "top_signatures": top, "failed_jobs": jobs}));
    }
    write(&a.out, md + &details)?;
    write(&a.out_json, serde_json::to_string_pretty(&rows)?)?;
    println!("Wrote {}\nWrote {}", a.out, a.out_json);
    if let Some(run) = &a.enforce_run_id {
        let jobs = failed_jobs(&a.repo, run)?;
        let mut breach = Vec::new();
        for sig in &a.blocker_signatures {
            let n = jobs.iter().filter(|j| &j.1 == sig).count();
            if n > a.max_blocker_count {
                breach.push(format!("{sig}: {n} (max {})", a.max_blocker_count));
            }
        }
        if !breach.is_empty() {
            bail!("blocker threshold exceeded: {}", breach.join(", "));
        }
        println!("Blocker thresholds satisfied.");
    }
    Ok(())
}
