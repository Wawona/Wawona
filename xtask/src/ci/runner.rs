//! Runner-side steps: the branch-tip supersede, the Xcode pin, Apple SDK
//! warm-up, product artifact handoff and transient-failure retry.

use crate::util::*;
use anyhow::{bail, Context, Result};
use std::path::Path;
use std::time::{Duration, Instant};

/// Appends `K=V` lines to the file a GitHub Actions variable names, or
/// prints them outside Actions.
pub fn gh_append(var: &str, lines: &[String]) -> Result<()> {
    let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
    match std::env::var(var) {
        Ok(p) if !p.is_empty() => std::io::Write::write_all(
            &mut std::fs::OpenOptions::new().append(true).create(true).open(p)?,
            body.as_bytes(),
        )?,
        _ => print!("{body}"),
    }
    Ok(())
}

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}

fn valid_commit_sha(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Exactly one full SHA and exact ref are required, not a cached tracking
/// branch, peeled tag, short SHA, or a response containing multiple matches.
fn parse_remote_tip(stdout: &str, full_ref: &str) -> Option<String> {
    let mut lines = stdout.lines();
    let (sha, observed_ref) = lines.next()?.split_once('\t')?;
    (lines.next().is_none() && observed_ref == full_ref && valid_commit_sha(sha))
        .then(|| sha.to_owned())
}

/// Ask the configured remote for its current branch directly. Unlike reading
/// origin/<branch> after an ignored fetch, a failed connection, missing ref,
/// or invalid response can never confer supersede eligibility.
fn remote_branch_tip(repo: &Path, branch: &str) -> Option<String> {
    let full_ref = format!("refs/heads/{branch}");
    let check = cmd("git").current_dir(repo).args(["check-ref-format", &full_ref]).output().ok()?;
    if !check.status.success() { return None; }
    let remote = cmd("git").current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["ls-remote", "--exit-code", "--refs", "origin", &full_ref])
        .output().ok()?;
    if !remote.status.success() { return None; }
    parse_remote_tip(std::str::from_utf8(&remote.stdout).ok()?, &full_ref)
}

fn classify_branch_tip(repo: &Path, sha: &str, branch: &str) -> (bool, String, String) {
    // A missing/mismatched checkout cannot be skipped. Run the checks.
    if !valid_commit_sha(sha) || branch.is_empty() {
        return (true, "missing-sha-or-ref".into(), "Could not validate commit or branch. Running checks to be safe.".into());
    }
    let checked_out = try_output(cmd("git").current_dir(repo).args(["rev-parse", "HEAD"]));
    if checked_out.as_deref() != Some(sha) {
        return (true, "tip-unresolved".into(), "Could not validate the checked-out commit. Running checks to be safe.".into());
    }
    match remote_branch_tip(repo, branch) {
        None => (true, "tip-unresolved".into(), "Could not verify the remote branch tip. Running checks to be safe.".into()),
        Some(t) if t == sha => (true, "branch-tip".into(), format!("This is the latest commit on {branch}.")),
        Some(t) => (
            false,
            format!("superseded:tip={t}:sha={sha}"),
            format!("Not the current commit anymore (remote tip: {}). Skipping this run, not a verification pass.", &t[..7]),
        ),
    }
}

/// Soft supersede for WIP CI (wawona-ci-no-cancel): an obsolete commit sets
/// is_tip=false and stays green; the tip runs the real checks. Always exits 0.
pub fn tip(force: bool) -> Result<()> {
    let (event, sha, branch) = (env("GITHUB_EVENT_NAME"), env("GITHUB_SHA"), env("GITHUB_REF_NAME"));
    let (is_tip, reason, human): (bool, String, String) = if force || env("WAWONA_CI_FORCE_TIP") == "1" {
        (true, "force".into(), "Forced run. Checking this commit.".into())
    } else if matches!(event.as_str(), "workflow_dispatch" | "schedule" | "release") {
        (true, format!("event:{event}"), "Manual or scheduled run. Checking this commit.".into())
    } else if event == "workflow_call" && !env("WAWONA_CI_INTENDED_REF").is_empty() {
        (true, format!("workflow_call:{}", env("WAWONA_CI_INTENDED_REF")), "Called for a specific ref.".into())
    } else if sha.is_empty() || branch.is_empty() {
        (true, "missing-sha-or-ref".into(), "Could not read commit or branch. Running checks to be safe.".into())
    } else if event == "pull_request" {
        (true, "pull_request".into(), "Pull request. Running checks on this PR commit.".into())
    } else {
        classify_branch_tip(&std::env::current_dir()?, &sha, &branch)
    };
    gh_append("GITHUB_OUTPUT", &[format!("is_tip={is_tip}"), format!("reason={reason}")])?;
    if !env("GITHUB_STEP_SUMMARY").is_empty() {
        let verdict = if is_tip { "**YES. Run the checks.**" } else { "**SUPERSEDED. Not verification or promotion evidence.**" };
        gh_append(
            "GITHUB_STEP_SUMMARY",
            &[
                format!("# Latest commit?\n\n{verdict}\n\n{human}\n"),
                format!("- Branch: `{branch}`\n- This commit: `{sha}`"),
            ],
        )?;
    }
    println!("Latest commit: {}. {human}", if is_tip { "YES" } else { "SUPERSEDED" });
    Ok(())
}

#[cfg(test)]
mod tip_tests {
    use super::*;
    use std::path::PathBuf;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = loop {
                let path = std::env::temp_dir().join(format!(
                    "wawona-ci-tip-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match std::fs::create_dir(&path) {
                    Ok(()) => break path,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => panic!("create fixture: {e}"),
                }
            };
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    fn git(path: &Path, args: &[&str]) -> String {
        output(cmd("git").current_dir(path).args(args)).unwrap()
    }

    #[test]
    fn remote_tip_exact_output_only() {
        let sha = "0123456789abcdef0123456789abcdef01234567";
        let r = "refs/heads/development";
        let valid = format!("{sha}\t{r}\n");
        assert_eq!(parse_remote_tip(&valid, r), Some(sha.into()));
        for malformed in [
            "".into(),
            format!("1234567\t{r}\n"),
            format!("{sha}\trefs/tags/development\n"),
            format!("{sha}\trefs/heads/sub/development\n"),
            format!("{valid}{valid}"),
            format!("{sha} {r}\n"),
            format!("{}\t{r}\n", sha.to_uppercase()),
            format!("{sha}\t{r}\nwarning"),
        ] {
            assert_eq!(parse_remote_tip(&malformed, r), None, "{malformed:?}");
        }
    }

    #[test]
    fn live_local_remote_not_stale_tracking_ref_controls_tip() {
        let fixture = Fixture::new();
        let remote = fixture.0.join("remote.git");
        let producer = fixture.0.join("producer");
        let runner = fixture.0.join("runner");
        std::fs::create_dir(&remote).unwrap();
        std::fs::create_dir(&producer).unwrap();
        git(&remote, &["init", "--bare"]);
        git(&producer, &["init", "--initial-branch=development"]);
        git(&producer, &["config", "user.name", "CI Fixture"]);
        git(&producer, &["config", "user.email", "fixture@example.invalid"]);
        git(&producer, &["-c", "commit.gpgsign=false", "commit", "--allow-empty", "-m", "old"]);
        git(&producer, &["remote", "add", "origin", remote.to_str().unwrap()]);
        git(&producer, &["push", "origin", "development"]);
        let old = git(&producer, &["rev-parse", "HEAD"]);
        git(&fixture.0, &["clone", "--branch", "development", remote.to_str().unwrap(), runner.to_str().unwrap()]);

        // Actual old HEAD is the current remote branch, so run.
        assert_eq!(classify_branch_tip(&runner, &old, "development").0, true);
        assert_eq!(classify_branch_tip(&runner, &old, "development").1, "branch-tip");

        git(&producer, &["-c", "commit.gpgsign=false", "commit", "--allow-empty", "-m", "new"]);
        git(&producer, &["push", "origin", "development"]);
        let new = git(&producer, &["rev-parse", "HEAD"]);
        // Tracking ref intentionally still old; the remote advertisement is new.
        assert_eq!(git(&runner, &["rev-parse", "origin/development"]), old);
        let decision = classify_branch_tip(&runner, &old, "development");
        assert!(!decision.0);
        assert_eq!(decision.1, format!("superseded:tip={new}:sha={old}"));

        for bad in ["missing", "bad..ref", "*", "refs/heads/development"] {
            let decision = classify_branch_tip(&runner, &old, bad);
            assert!(decision.0);
            assert_eq!(decision.1, "tip-unresolved");
        }
        assert!(classify_branch_tip(&runner, "short", "development").0);
        // Missing or wrong checkout cannot be skipped even if remote exists.
        assert!(classify_branch_tip(&runner, &new, "development").0);
        git(&runner, &["fetch", "origin", "development"]);
        git(&runner, &["checkout", "--detach", &new]);
        assert_eq!(classify_branch_tip(&runner, &new, "development").1, "branch-tip");
        git(&runner, &["checkout", "--detach", &old]);
        // Successful fetch left the tracking ref at new. Force the local
        // transport to fail and ensure that stale ref cannot supersede old.
        assert_eq!(git(&runner, &["rev-parse", "origin/development"]), new);
        git(&runner, &["remote", "set-url", "origin", fixture.0.join("missing.git").to_str().unwrap()]);
        let decision = classify_branch_tip(&runner, &old, "development");
        assert!(decision.0);
        assert_eq!(decision.1, "tip-unresolved");
    }
}

/// The CI Xcode pin (the xcode-27 image). Bumping it is a deliberate change:
/// a silent newest-Xcode selection invalidates the impure Apple hashes.
const XCODE_APP: &str = "/Applications/Xcode_27.2.app";

/// Selects the pinned Xcode 27 (WAWONA_XCODE_APP or WAWONA_XCODE_VERSION
/// override it) and exports DEVELOPER_DIR to the job.
pub fn select_xcode() -> Result<()> {
    let app = match (env("WAWONA_XCODE_APP"), env("WAWONA_XCODE_VERSION")) {
        (a, _) if !a.is_empty() => a,
        (_, v) if !v.is_empty() => format!("/Applications/Xcode_{v}.app"),
        _ => XCODE_APP.into(),
    };
    // Runner images often symlink Xcode_27.2.app to a release candidate.
    let app = std::fs::canonicalize(&app).with_context(|| {
        let have: Vec<_> = std::fs::read_dir("/Applications")
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("Xcode"))
            .collect();
        format!(
            "pinned Xcode {app} not found (installed: {have:?}); set WAWONA_XCODE_APP or bump the pin in ci/runner.rs"
        )
    })?;
    let dev = app.join("Contents/Developer");
    run(cmd("sudo").arg("xcode-select").arg("-s").arg(&app))?;
    let out = output(cmd(dev.join("usr/bin/xcodebuild")).arg("-version"))?;
    println!("Selected Xcode (pinned): {}\n{out}", app.display());
    let ver = out.lines().find_map(|l| l.strip_prefix("Xcode ")).unwrap_or_default().to_string();
    if !ver.starts_with("27") {
        bail!("Wawona requires Xcode 27 (SDK 27); selected {ver}");
    }
    let path = format!("{}/usr/bin:{}", dev.display(), env("PATH"));
    gh_append(
        "GITHUB_ENV",
        &[
            format!("DEVELOPER_DIR={}", dev.display()),
            format!("XCODE_APP={}", app.display()),
            format!("PATH={path}"),
            "TOOLCHAINS=com.apple.dt.toolchain.XcodeDefault".into(),
        ],
    )?;
    gh_append(
        "GITHUB_OUTPUT",
        &[format!("version={ver}"), format!("developer_dir={}", dev.display()), format!("xcode_app={}", app.display())],
    )
}

fn sdk_present(token: &str) -> bool {
    try_output(cmd("xcrun").args(["--sdk", token, "--show-sdk-path"]))
        .is_some_and(|p| std::path::Path::new(&p).is_dir())
}

/// Makes the platform SDKs the given Apple targets need visible to xcrun,
/// downloading the platform packs that are missing.
pub fn warm_sdk(platforms: &[String]) -> Result<()> {
    let platforms: Vec<&str> = match platforms.iter().map(String::as_str).collect::<Vec<_>>() {
        p if p.is_empty() => vec!["ios"],
        p if p.contains(&"all") => vec!["ios", "tvos", "watchos", "visionos"],
        p => p,
    };
    let table = |p: &str| match p {
        "ios" | "ipados" => Ok(("iphonesimulator", "iphoneos", "iOS")),
        "tvos" => Ok(("appletvsimulator", "appletvos", "tvOS")),
        "watchos" => Ok(("watchsimulator", "watchos", "watchOS")),
        "visionos" => Ok(("xrsimulator", "xros", "xrOS")),
        _ => bail!("unknown platform {p} (ios, ipados, tvos, watchos, visionos, all)"),
    };
    // The tv, watch and vision device packs are separate downloads.
    let device = platforms.iter().any(|p| matches!(*p, "tvos" | "watchos" | "visionos"));
    let mut need: Vec<(&'static str, &'static str)> = vec![("iphoneos", "iOS")];
    for p in &platforms {
        let (sim, dev, pack) = table(p)?;
        need.push((sim, pack));
        if device {
            need.push((dev, pack));
        }
    }
    need.sort();
    need.dedup();
    let missing =
        |n: &[(&'static str, &'static str)]| n.iter().filter(|(t, _)| !sdk_present(t)).cloned().collect::<Vec<_>>();
    let mut m = missing(&need);
    if !m.is_empty() {
        println!("warming platforms for {m:?}");
        let mut packs: Vec<&str> = m.iter().map(|(_, p)| *p).collect();
        packs.dedup();
        for p in packs {
            if !cmd("xcodebuild").args(["-downloadPlatform", p]).status()?.success() {
                println!("::warning::xcodebuild -downloadPlatform {p} failed");
            }
        }
        for _ in 0..15 {
            m = missing(&need);
            if m.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    }
    if m.is_empty() {
        println!("all required Apple SDK paths present");
        gh_append("GITHUB_ENV", &["WAWONA_SKIP_IOS_SIMULATOR_PLATFORM_DOWNLOAD=1".into()])
    } else {
        println!("::warning::still missing SDK paths: {m:?}");
        Ok(())
    }
}

/// Workflows whose runs upload product-* artifacts.
const PRODUCERS: &[&str] = &[
    "device-gate.yml",
    "release.yml",
    "product-build.yml",
    "bundled-clients-matrix.yml",
    "leak-idle-gate.yml",
];

/// Downloads a product artifact a successful run built for `sha`, waiting
/// while a producer for it is still running. Fails fast when none is.
pub fn fetch_product(sha: &str, artifact: &str, dest: &str, wait: u64) -> Result<()> {
    let repo = crate::util::env_or("GITHUB_REPOSITORY", "Wawona/Wawona");
    let grace = Duration::from_secs(env("RESOLVE_PRODUCT_GRACE_SECS").parse().unwrap_or(120));
    let (start, deadline) = (Instant::now(), Instant::now() + Duration::from_secs(wait));
    let runs = |wf: &str, filter: &str| -> Vec<String> {
        try_output(cmd("gh").args([
            "run",
            "list",
            "--repo",
            &repo,
            "--workflow",
            wf,
            "--commit",
            sha,
            "--limit",
            "30",
            "--json",
            "databaseId,status,conclusion",
            "--jq",
            &format!("[.[] | select({filter})] | .[].databaseId"),
        ]))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
    };
    let has = |id: &str| {
        try_output(cmd("gh").args([
            "api",
            &format!("repos/{repo}/actions/runs/{id}/artifacts"),
            "--jq",
            &format!("[.artifacts[] | select(.name == \"{artifact}\" and .expired == false)] | length > 0"),
        ]))
        .is_some_and(|o| o == "true")
    };
    let run_id = loop {
        if let Some(id) = PRODUCERS
            .iter()
            .flat_map(|wf| runs(wf, r#".status=="completed" and .conclusion=="success""#))
            .find(|id| has(id))
        {
            break id;
        }
        if Instant::now() >= deadline {
            bail!("no successful product run with artifact {artifact} for {sha} within {wait}s");
        }
        if PRODUCERS.iter().any(|wf| !runs(wf, r#".status=="in_progress" or .status=="queued""#).is_empty()) {
            println!("== a product run for {sha} is still running; waiting for {artifact} ==");
            std::thread::sleep(Duration::from_secs(30));
        } else if start.elapsed() >= grace {
            bail!("no product producer is running for {sha} after {}s (artifact {artifact}); call a product-*.yml from this workflow instead", grace.as_secs());
        } else {
            std::thread::sleep(Duration::from_secs(15));
        }
    };
    std::fs::create_dir_all(dest)?;
    println!("== downloading {artifact} from run {run_id} into {dest} ==");
    run(cmd("gh").args(["run", "download", &run_id, "--repo", &repo, "--name", artifact, "--dir", dest]))
}

/// Network failures, and the read-only MetalToolchain cleanup Xcode can fail
/// on after a successful build.
const TRANSIENT: &str = r"Could not resolve host|HTTP error 418|timed out|Connection reset by peer|502 Bad Gateway|503 Service Unavailable|504 Gateway Timeout|cannot unlink .*Read-only file system|MetalToolchain/.*/RestoreVersion\.plist";

/// Runs a command up to three times, retrying only transient failures.
pub fn retry(argv: &[String]) -> Result<()> {
    let transient = regex::Regex::new(TRANSIENT)?;
    for attempt in 1..=3 {
        println!("==> attempt {attempt}/3: {}", argv.join(" "));
        let mut c = cmd(&argv[0]);
        c.args(&argv[1..]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let out = c.output()?;
        let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        print!("{log}");
        if out.status.success() {
            return Ok(());
        }
        if !transient.is_match(&log) || attempt == 3 {
            break;
        }
        println!("transient failure; retrying in {}s", attempt * 20);
        std::thread::sleep(Duration::from_secs(attempt * 20));
    }
    bail!("{} failed (non-retryable, or retries exhausted)", argv.join(" "))
}

