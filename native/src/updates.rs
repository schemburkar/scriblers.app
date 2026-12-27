use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use std::{collections::HashMap, io::Write, path::PathBuf, time::Duration};

const MANIFEST_URL: &str =
    "https://github.com/schemburkar/scriblers.app/releases/latest/download/latest.json";
const PUBLIC_KEY: &str = "RWSj8ffrciZMxnNX97fttNQziRnlGLjZJ3KWJuVacRFc/eCgUrDy4f/c";
const WINDOWS_TARGET: &str = "windows-x86_64-nsis";

#[derive(serde::Deserialize)]
struct Manifest {
    version: String,
    platforms: HashMap<String, Platform>,
}

#[derive(Clone, serde::Deserialize)]
struct Platform {
    url: String,
    signature: String,
}

#[derive(Clone)]
pub struct Release {
    pub version: String,
    installer: Platform,
}

pub enum State {
    Idle,
    Checking,
    Current,
    Available(Release),
    Downloading,
    Ready(PathBuf),
    Failed(String),
}

fn fetch(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(90)))
        .build()
        .new_agent();

    agent
        .get(url)
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

fn verify_installer(bytes: &[u8], release: &Release) -> Result<(), String> {
    let key = PublicKey::from_base64(PUBLIC_KEY).map_err(|e| e.to_string())?;
    let raw = STANDARD
        .decode(release.installer.signature.trim())
        .map_err(|e| e.to_string())?;
    let signature = Signature::decode(std::str::from_utf8(&raw).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    key.verify(bytes, &signature, true)
        .map_err(|e| e.to_string())?;

    let version = signature
        .trusted_comment()
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"));
    if version != Some(release.version.as_str()) {
        return Err("The installer signature does not match the announced version.".into());
    }
    if !bytes.starts_with(b"MZ") {
        return Err("The release is missing a Windows setup executable.".into());
    }
    Ok(())
}

fn read_manifest(bytes: &[u8], installed: &semver::Version) -> Result<State, String> {
    let mut manifest: Manifest = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let version = manifest
        .version
        .strip_prefix('v')
        .unwrap_or(&manifest.version);
    let version = semver::Version::parse(version).map_err(|e| e.to_string())?;
    if version <= *installed {
        return Ok(State::Current);
    }

    let installer = manifest
        .platforms
        .remove(WINDOWS_TARGET)
        .ok_or("No Windows x64 installer is available for this release.")?;
    Ok(State::Available(Release {
        version: version.to_string(),
        installer,
    }))
}

pub fn check() -> Result<State, String> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("Updates currently target Windows x64.".into());
    }
    let installed = semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
    read_manifest(&fetch(MANIFEST_URL, 64 * 1024)?, &installed)
}

pub fn download(release: Release) -> Result<State, String> {
    let bytes = fetch(&release.installer.url, 128 * 1024 * 1024)?;
    verify_installer(&bytes, &release)?;

    let mut file = tempfile::Builder::new()
        .prefix("update-")
        .suffix(".exe")
        .tempfile_in(crate::storage::root()?)
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;
    let (_, path) = file.keep().map_err(|e| e.to_string())?;
    Ok(State::Ready(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &[u8] = br#"{"version":"v0.3.0","platforms":{"windows-x86_64-nsis":{"url":"https://example.com/setup.exe","signature":"ZmFrZQ=="}}}"#;

    #[test]
    fn reads_the_tauri_manifest() {
        let State::Available(release) =
            read_manifest(FEED, &semver::Version::new(0, 2, 0)).unwrap()
        else {
            panic!("expected newer release");
        };
        assert_eq!(release.version, "0.3.0");
        assert_eq!(release.installer.url, "https://example.com/setup.exe");
        assert!(matches!(
            read_manifest(FEED, &semver::Version::new(0, 3, 0)).unwrap(),
            State::Current
        ));
    }

    #[test]
    fn rejects_invalid_signatures() {
        PublicKey::from_base64(PUBLIC_KEY).unwrap();
        let State::Available(release) =
            read_manifest(FEED, &semver::Version::new(0, 2, 0)).unwrap()
        else {
            panic!("expected newer release");
        };
        assert!(verify_installer(b"MZ", &release).is_err());
    }
}
