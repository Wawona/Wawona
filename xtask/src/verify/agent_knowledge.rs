//! CLEANUP-003b: active agent instructions and MCP retrieval vs dispositions.

use super::{Check, Opts};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

fn wwn_mcp_bin(root: &Path) -> PathBuf {
    if let Ok(p) = std::env::var("WWN_MCP") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let script = root.join("scripts/wwn-mcp");
    if script.is_file() {
        return script;
    }
    if let Ok(home) = std::env::var("HOME") {
        let venv = PathBuf::from(home)
            .join(".local/venvs/wwn-mcp/bin/wwn-mcp");
        if venv.is_file() {
            return venv;
        }
    }
    PathBuf::from("wwn-mcp")
}

const INSTRUCTION_SCRIPT: &str = "../.cleanup-records/check-agent-instructions.sh";
const MCP_REGRESSION: &str = "../.cleanup-records/mcp-retrieval-regression.sh";

fn run_script(c: &mut Check, rel: &str, label: &str) -> Result<()> {
    let path = c.root.join(rel);
    if !path.is_file() {
        c.fail(format!("missing {label}: {}", path.display()));
        return Ok(());
    }
    let out = Command::new(&path).current_dir(&c.root).output().with_context(|| {
        format!("spawn {}", path.display())
    })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        c.fail(format!(
            "{label} failed (exit {:?}):\n{stdout}{stderr}",
            out.status.code()
        ));
    }
    Ok(())
}

pub fn agent_knowledge(c: &mut Check, _: &Opts) -> Result<String> {
    run_script(c, INSTRUCTION_SCRIPT, "check-agent-instructions")?;
    let bin = wwn_mcp_bin(&c.root);
    let wwn_mcp_ok = Command::new(&bin)
        .arg("search")
        .arg("--help")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if wwn_mcp_ok {
        run_script(c, MCP_REGRESSION, "mcp-retrieval-regression")?;
    } else {
        c.fail("wwn-mcp not on PATH; run mcp-retrieval-regression after `wwn-mcp index --only wwn-knowledge-wawona`");
    }
    Ok("CLEANUP-003b agent knowledge".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn wwn_mcp_bin_prefers_repo_launcher() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let bin = wwn_mcp_bin(root);
        assert!(
            bin.ends_with("scripts/wwn-mcp"),
            "expected scripts/wwn-mcp, got {}",
            bin.display()
        );
        assert!(bin.is_file());
    }
}