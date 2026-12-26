//! Self-update: download the latest GitHub release and replace this binary.
//!
//! Uses the system `curl`, `tar`, and `sha256sum` so no network or archive
//! dependency enters the binary. The archive checksum is verified before
//! anything is replaced, and the new binary lands by atomic rename.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

const REPO: &str = "hami9/LiDB";

fn run(program: &str, args: &[&str]) -> Result<Vec<u8>, io::Error> {
    let output = Command::new(program).args(args).output().map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("cannot run {program} (needed for update): {error}"),
        )
    })?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "{program} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(output.stdout)
}

fn arch() -> Result<&'static str, io::Error> {
    match std::env::consts::ARCH {
        "x86_64" => Ok("x86_64"),
        "aarch64" => Ok("aarch64"),
        other => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("no prebuilt release for {other}"),
        )),
    }
}

/// Latest release tag, e.g. `v0.0.55`.
pub fn latest_tag() -> Result<String, io::Error> {
    let body = run(
        "curl",
        &[
            "-fsSLI",
            "-o",
            "/dev/null",
            "-w",
            "%{url_effective}",
            &format!("https://github.com/{REPO}/releases/latest"),
        ],
    )?;
    parse_tag(&String::from_utf8_lossy(&body))
        .ok_or_else(|| io::Error::other("cannot read latest release tag"))
}

pub fn parse_tag(url: &str) -> Option<String> {
    let tag = url.trim().rsplit('/').next()?;
    (tag.starts_with('v')
        && tag.len() > 1
        && tag[1..].bytes().all(|b| b.is_ascii_digit() || b == b'.'))
    .then(|| tag.to_owned())
}

/// Downloads `tag`, verifies its checksum, and replaces `target`.
pub fn install(tag: &str, target: &Path) -> Result<(), io::Error> {
    let asset = format!("lidb-{tag}-linux-{}.tar.gz", arch()?);
    let base = format!("https://github.com/{REPO}/releases/download/{tag}");
    let dir = std::env::temp_dir().join(format!("lidash-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let archive = dir.join(&asset);
    let result = (|| {
        run(
            "curl",
            &[
                "-fsSL",
                "-o",
                archive.to_str().unwrap_or_default(),
                &format!("{base}/{asset}"),
            ],
        )?;
        let sums = run("curl", &["-fsSL", &format!("{base}/{asset}.sha256")])?;
        let expected = String::from_utf8_lossy(&sums)
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned();
        let actual = run("sha256sum", &[archive.to_str().unwrap_or_default()])?;
        let actual = String::from_utf8_lossy(&actual)
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned();
        if expected.is_empty() || expected != actual {
            return Err(io::Error::other("checksum mismatch; update aborted"));
        }
        run(
            "tar",
            &[
                "-xzf",
                archive.to_str().unwrap_or_default(),
                "-C",
                dir.to_str().unwrap_or_default(),
                &format!("lidb-{tag}-linux-{}/bin/lidash", arch()?),
            ],
        )?;
        let fresh = dir.join(format!("lidb-{tag}-linux-{}/bin/lidash", arch()?));
        let staged: PathBuf = target.with_extension("update-tmp");
        std::fs::copy(&fresh, &staged)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&staged, target)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[cfg(test)]
mod tests {
    use super::parse_tag;

    #[test]
    fn parses_latest_tag() {
        assert_eq!(
            parse_tag("https://github.com/hami9/LiDB/releases/tag/v0.0.55").as_deref(),
            Some("v0.0.55")
        );
        assert_eq!(parse_tag("https://example.com/"), None);
    }
}
