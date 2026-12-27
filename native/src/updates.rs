use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};
use std::{io::Write, path::PathBuf, time::Duration};

const CHANNEL: &str =
    "https://github.com/schemburkar/scriblers.app/releases/download/native-stable";
const PUBLIC_KEY: &str = "RWSj8ffrciZMxnNX97fttNQziRnlGLjZJ3KWJuVacRFc/eCgUrDy4f/c";

#[derive(Clone, serde::Deserialize)]
pub struct Release {
    pub version: String,
    product: String,
    sha256: String,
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
fn fetch(name: &str, limit: u64) -> Result<Vec<u8>, String> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(90)))
        .build()
        .new_agent();
    agent
        .get(format!("{CHANNEL}/{name}"))
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

fn verify(bytes: &[u8], signature: &[u8]) -> Result<Release, String> {
    let key = PublicKey::from_base64(PUBLIC_KEY).map_err(|e| e.to_string())?;
    let signature = std::str::from_utf8(signature)
        .map_err(|e| e.to_string())?
        .trim();
    let raw = STANDARD.decode(signature).map_err(|e| e.to_string())?;
    let sig = Signature::decode(std::str::from_utf8(&raw).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    key.verify(bytes, &sig, true).map_err(|e| e.to_string())?;
    let release: Release = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if release.product != "scriblers-native-windows-x86_64" {
        return Err("Incorrect release target".into());
    }
    Ok(release)
}

pub fn check() -> Result<State, String> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("Updates currently target Windows x64.".into());
    }
    let release = verify(
        &fetch("native.json", 65536)?,
        &fetch("native.json.sig", 65536)?,
    )?;
    let version = semver::Version::parse(&release.version).map_err(|e| e.to_string())?;
    if version > semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap() {
        Ok(State::Available(release))
    } else {
        Ok(State::Current)
    }
}

pub fn download(release: Release) -> Result<State, String> {
    let bytes = fetch("ScriblersNativeSetup.exe", 128 * 1024 * 1024)?;
    if !format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(&release.sha256) {
        return Err("Installer does not match the signed release manifest.".into());
    }
    let mut file = tempfile::Builder::new()
        .prefix("update-")
        .suffix(".exe")
        .tempfile_in(crate::storage::root()?)
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;
    let (_, path) = file.keep().map_err(|e| e.to_string())?;
    Ok(State::Ready(path))
}

#[test]
fn rejects_invalid_signatures() {
    PublicKey::from_base64(PUBLIC_KEY).unwrap();
    assert!(verify(b"{}", b"ZmFrZQ==").is_err());
}
