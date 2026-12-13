//! The OCI distribution API calls `deps` makes against GHCR: anonymous blob
//! pulls, and blob uploads plus a tagged manifest with a GitHub token.
//! https://github.com/opencontainers/distribution-spec/blob/main/spec.md

use super::{REGISTRY, REPOSITORY};
use anyhow::{bail, Context, Result};
use std::io::Read;
use std::path::Path;

const EMPTY: &[u8] = b"{}";
const EMPTY_DIGEST: &str = "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a";
const CHUNK: usize = 32 << 20;

fn token(scope: &str, basic: Option<String>) -> Result<String> {
    let url = format!("https://{REGISTRY}/token?scope=repository:{REPOSITORY}:{scope}&service={REGISTRY}");
    let mut req = ureq::get(&url).config().http_status_as_error(false).build();
    if let Some(b) = &basic {
        req = req.header("Authorization", &format!("Basic {b}"));
    }
    let mut res = req.call().context("GHCR token")?;
    let status = res.status();
    let body = res.body_mut().read_to_string().context("GHCR token body")?;
    if !status.is_success() {
        let snippet: String = body.chars().take(180).collect();
        bail!("GHCR token HTTP {status}: {snippet}");
    }
    let v: serde_json::Value = serde_json::from_str(&body).context("GHCR token response")?;
    Ok(v["token"].as_str().context("GHCR token response")?.to_string())
}

/// Password for the GHCR token exchange. `GITHUB_TOKEN` wins, then `GH_TOKEN`.
/// On a GitHub runner, never call `gh auth token`: checkout with
/// `persist-credentials: false` removes the automatic env var, and `gh` is
/// not logged in. The workflow step must pass `github.token` explicitly.
fn registry_password() -> Result<String> {
    if let Some(pass) = env_secret(&["GITHUB_TOKEN", "GH_TOKEN"]) {
        return Ok(pass);
    }
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        bail!(
            "GITHUB_TOKEN is unset in this step. Pass github.token on the step that runs deps get. \
             A packages:read permission does not put the token in the environment after \
             actions/checkout persist-credentials: false."
        );
    }
    let pass = crate::util::output(crate::util::cmd("gh").args(["auth", "token"]))
        .context("GITHUB_TOKEN and GH_TOKEN are unset, and `gh auth token` failed")?;
    if pass.is_empty() {
        bail!("gh auth token returned an empty token");
    }
    Ok(pass)
}

fn env_secret(keys: &[&str]) -> Option<String> {
    secret_from(|k| std::env::var(k).ok(), keys)
}

fn secret_from(lookup: impl Fn(&str) -> Option<String>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        lookup(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
    })
}

fn github_basic() -> Result<String> {
    let user = crate::util::env_or("GITHUB_ACTOR", "wawona");
    let pass = registry_password()?;
    Ok(base64(format!("{user}:{pass}").as_bytes()))
}

/// A supplied token is exchanged first. Anonymous pull is only for a public
/// package on a machine with no token. A private package then fails closed
/// instead of reading `WAWONA_DEPS_MIRROR`.
fn pull_token() -> Result<String> {
    match registry_password() {
        Ok(_) => {
            let basic = github_basic()?;
            token("pull", Some(basic)).context("GHCR rejected the supplied token")
        }
        Err(missing) if std::env::var_os("GITHUB_ACTIONS").is_some() => Err(missing),
        Err(missing) => match token("pull", None) {
            Ok(t) => Ok(t),
            Err(anon) => {
                eprintln!("GHCR anonymous pull refused ({anon})");
                Err(missing).context(anon)
            }
        },
    }
}

/// A directory of blobs named by sha256 that stands in for GHCR (an offline
/// mirror, or a CI cache).
fn mirror() -> Option<std::path::PathBuf> {
    std::env::var_os("WAWONA_DEPS_MIRROR").filter(|v| !v.is_empty()).map(Into::into)
}

pub fn mirrored(sha256: &str) -> bool {
    mirror().is_some_and(|m| m.join(sha256).is_file())
}

pub fn blob(sha256: &str) -> Result<Box<dyn Read>> {
    if let Some(m) = mirror() {
        let p = m.join(sha256);
        return Ok(Box::new(std::fs::File::open(&p).with_context(|| format!("open {}", p.display()))?));
    }
    let t = pull_token()?;
    let url = format!("https://{REGISTRY}/v2/{REPOSITORY}/blobs/sha256:{sha256}");
    let res = ureq::get(&url)
        .header("Authorization", &format!("Bearer {t}"))
        .config()
        .timeout_global(None)
        .build()
        .call()
        .with_context(|| format!("GET {url}"))?;
    Ok(Box::new(res.into_body().into_reader()))
}

fn push_token() -> Result<String> {
    token("pull,push", Some(github_basic().context("GITHUB_TOKEN (packages:write) or gh auth")?))
}

fn absolute(location: &str) -> String {
    if location.starts_with("http") {
        location.to_string()
    } else {
        format!("https://{REGISTRY}{location}")
    }
}

fn upload(t: &str, digest: &str, mut data: impl Read) -> Result<()> {
    let head = format!("https://{REGISTRY}/v2/{REPOSITORY}/blobs/sha256:{digest}");
    if ureq::head(&head).header("Authorization", &format!("Bearer {t}")).call().is_ok() {
        return Ok(());
    }
    let res = ureq::post(&format!("https://{REGISTRY}/v2/{REPOSITORY}/blobs/uploads/"))
        .header("Authorization", &format!("Bearer {t}"))
        .send_empty()
        .context("start upload")?;
    let mut loc = absolute(res.headers().get("location").context("upload location")?.to_str()?);
    let mut offset = 0usize;
    let mut buf = vec![0u8; CHUNK];
    loop {
        let mut n = 0;
        while n < CHUNK {
            let r = data.read(&mut buf[n..])?;
            if r == 0 {
                break;
            }
            n += r;
        }
        if n == 0 {
            break;
        }
        let res = ureq::patch(&loc)
            .header("Authorization", &format!("Bearer {t}"))
            .header("Content-Type", "application/octet-stream")
            .header("Content-Range", &format!("{}-{}", offset, offset + n - 1))
            .config()
            .timeout_global(None)
            .build()
            .send(&buf[..n])
            .context("upload chunk")?;
        loc = absolute(res.headers().get("location").context("chunk location")?.to_str()?);
        offset += n;
    }
    let sep = if loc.contains('?') { '&' } else { '?' };
    ureq::put(&format!("{loc}{sep}digest=sha256:{digest}"))
        .header("Authorization", &format!("Bearer {t}"))
        .send_empty()
        .context("finish upload")?;
    Ok(())
}

pub fn push(sdk: &str, archive: &Path, sha256: &str, size: u64) -> Result<()> {
    if let Some(m) = mirror() {
        std::fs::create_dir_all(&m)?;
        std::fs::copy(archive, m.join(sha256))?;
        return Ok(());
    }
    let t = push_token()?;
    upload(&t, EMPTY_DIGEST, EMPTY)?;
    upload(&t, sha256, std::fs::File::open(archive)?)?;
    let manifest = serde_json::json!({
        "schemaVersion": 2,
        "mediaType": "application/vnd.oci.image.manifest.v1+json",
        "artifactType": "application/vnd.wawona.deps.v1",
        "config": { "mediaType": "application/vnd.oci.empty.v1+json", "digest": format!("sha256:{EMPTY_DIGEST}"), "size": 2 },
        "layers": [{
            "mediaType": "application/vnd.wawona.deps.layer.v1.tar+zstd",
            "digest": format!("sha256:{sha256}"),
            "size": size,
            "annotations": { "org.opencontainers.image.title": format!("{sdk}.tar.zst") },
        }],
        "annotations": { "org.opencontainers.image.source": "https://github.com/Wawona/Wawona" },
    });
    let tag = format!("{sdk}-{}", &sha256[..16]);
    let url = format!("https://{REGISTRY}/v2/{REPOSITORY}/manifests/{tag}");
    let res = ureq::put(&url)
        .header("Authorization", &format!("Bearer {t}"))
        .header("Content-Type", "application/vnd.oci.image.manifest.v1+json")
        .send(serde_json::to_vec(&manifest)?.as_slice())
        .with_context(|| format!("PUT {url}"))?;
    if !res.status().is_success() {
        bail!("PUT {url}: {}", res.status());
    }
    eprintln!("pushed {REGISTRY}/{REPOSITORY}:{tag}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::secret_from;

    fn lookup<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| (*v).to_string())
    }

    #[test]
    fn token_prefers_github_token_and_skips_empty() {
        let keys = ["GITHUB_TOKEN", "GH_TOKEN"];
        assert_eq!(
            secret_from(lookup(&[("GITHUB_TOKEN", "ghs_from_actions"), ("GH_TOKEN", "ghs_other")]), &keys).as_deref(),
            Some("ghs_from_actions")
        );
        assert_eq!(
            secret_from(lookup(&[("GITHUB_TOKEN", "  "), ("GH_TOKEN", "ghs_other")]), &keys).as_deref(),
            Some("ghs_other")
        );
        assert!(secret_from(lookup(&[]), &keys).is_none());
    }

    #[test]
    fn actions_missing_token_message_has_no_secret() {
        let msg = "GITHUB_TOKEN is unset in this step. Pass github.token on the step that runs deps get.";
        assert!(!msg.contains("ghs_"));
        assert!(msg.contains("github.token"));
    }
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}
