//! Deployment of the exact native component built into this executable.
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pawhide_agent.dll"));

pub fn cache_path() -> Result<PathBuf> {
    let config = crate::config::config_path()?;
    let root = config.parent().context("missing PawHide data directory")?;
    Ok(root
        .join("agent-cache")
        .join(env!("PAWHIDE_AGENT_KEY"))
        .join("pawhide_agent.dll"))
}

pub fn prepare() -> Result<PathBuf> {
    let path = cache_path()?;
    prepare_at(&path, PAYLOAD)?;
    Ok(path)
}

fn verify(path: &Path, expected: &[u8]) -> Result<bool> {
    match fs::read(path) {
        Ok(actual) => {
            ensure!(
                actual == expected,
                "native component does not match the embedded build: {}",
                path.display()
            );
            Ok(true)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
    }
}

fn prepare_at(path: &Path, expected: &[u8]) -> Result<()> {
    if verify(path, expected)? {
        return Ok(());
    }
    let dir = path
        .parent()
        .context("missing native component cache directory")?;
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let temporary = dir.join(format!("agent-{}-{nonce}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .context("creating temporary native component")?;
    let result = (|| -> Result<()> {
        file.write_all(expected)?;
        file.sync_all()?;
        drop(file);
        // Publish the completed file without replacing a possibly mapped DLL.
        // Another PawHide helper may have published the same build first.
        if let Err(error) = fs::hard_link(&temporary, path) {
            if !verify(path, expected)? {
                return Err(error).context("publishing native component");
            }
        }
        ensure!(
            verify(path, expected)?,
            "native component was not published"
        );
        Ok(())
    })();
    let _ = fs::remove_file(&temporary);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_component_cache_is_verified_and_reusable() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "pawhide-agent-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        let path = root.join("pawhide_agent.dll");
        let result = (|| -> Result<()> {
            assert!(PAYLOAD.starts_with(b"MZ"));
            prepare_at(&path, PAYLOAD)?;
            prepare_at(&path, PAYLOAD)?;
            assert_eq!(fs::read(&path)?, PAYLOAD);
            fs::write(&path, b"wrong bytes")?;
            assert!(prepare_at(&path, PAYLOAD).is_err());
            assert_eq!(fs::read(&path)?, b"wrong bytes");
            Ok(())
        })();
        let _ = fs::remove_dir_all(root);
        result
    }
}
