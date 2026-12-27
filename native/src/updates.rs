use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

const MANIFEST_URL: &str =
    "https://github.com/schemburkar/scriblers.app/releases/latest/download/latest.json";
const PUBLIC_KEY: &str = "RWSj8ffrciZMxnNX97fttNQziRnlGLjZJ3KWJuVacRFc/eCgUrDy4f/c";

#[derive(Clone, Copy)]
enum Installer {
    Nsis,
    Msi,
}

impl Installer {
    fn target(self) -> &'static str {
        match self {
            Self::Nsis => "windows-x86_64-nsis",
            Self::Msi => "windows-x86_64-msi",
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::Nsis => ".exe",
            Self::Msi => ".msi",
        }
    }

    fn matches(self, bytes: &[u8]) -> bool {
        match self {
            Self::Nsis => bytes.starts_with(b"MZ"),
            Self::Msi => bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]),
        }
    }
}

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
    kind: Installer,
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
    if !release.kind.matches(bytes) {
        return Err("The installer format does not match this Scriblers installation.".into());
    }
    Ok(())
}

fn read_manifest(
    bytes: &[u8],
    installed: &semver::Version,
    kind: Installer,
) -> Result<State, String> {
    let mut manifest: Manifest = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let version = manifest
        .version
        .strip_prefix('v')
        .unwrap_or(&manifest.version);
    let version = semver::Version::parse(version).map_err(|e| e.to_string())?;
    if version <= *installed {
        return Ok(State::Current);
    }

    let installer = manifest.platforms.remove(kind.target()).ok_or_else(|| {
        format!(
            "No installer for {} is available for this release.",
            kind.target()
        )
    })?;
    Ok(State::Available(Release {
        version: version.to_string(),
        installer,
        kind,
    }))
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub fn check() -> Result<State, String> {
    let installed = semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
    read_manifest(
        &fetch(MANIFEST_URL, 64 * 1024)?,
        &installed,
        installed_kind()?,
    )
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub fn check() -> Result<State, String> {
    Err("Updates currently target Windows x64.".into())
}

pub fn download(release: Release) -> Result<State, String> {
    let bytes = fetch(&release.installer.url, 128 * 1024 * 1024)?;
    verify_installer(&bytes, &release)?;

    let mut file = tempfile::Builder::new()
        .prefix("update-")
        .suffix(release.kind.suffix())
        .tempfile_in(crate::storage::root()?)
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;
    let (_, path) = file.keep().map_err(|e| e.to_string())?;
    Ok(State::Ready(path))
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn installed_kind() -> Result<Installer, String> {
    use std::{ffi::OsString, io, os::windows::ffi::OsStringExt, ptr};
    use windows_sys::{
        Win32::{
            Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS},
            System::Registry::{
                HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW,
            },
        },
        w,
    };

    let mut value = vec![0u16; 32768];
    let mut size = (value.len() * size_of::<u16>()) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("Software\\Scriblers\\Scriblers"),
            w!("MsiExecutable"),
            RRF_SUBKEY_WOW6464KEY | RRF_RT_REG_SZ,
            ptr::null_mut(),
            value.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(Installer::Nsis),
        ERROR_SUCCESS => {}
        error => return Err(io::Error::from_raw_os_error(error as i32).to_string()),
    }
    let length = (size as usize / size_of::<u16>()).saturating_sub(1);
    let marker = PathBuf::from(OsString::from_wide(&value[..length]));
    let this_exe = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map_err(|e| e.to_string())?;
    Ok(
        if marker.canonicalize().is_ok_and(|path| path == this_exe) {
            Installer::Msi
        } else {
            Installer::Nsis
        },
    )
}

pub fn install(path: &Path) -> Result<(), String> {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("exe") => std::process::Command::new(path)
            .args(["/P", "/UPDATE", "/R"])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string()),
        #[cfg(windows)]
        Some("msi") => install_msi(path),
        _ => Err("Invalid update installer type.".into()),
    }
}

#[cfg(windows)]
fn install_msi(path: &Path) -> Result<(), String> {
    use std::{
        ffi::OsString,
        io,
        os::windows::ffi::{OsStrExt, OsStringExt},
        ptr,
    };
    use windows_sys::{
        Win32::{
            System::SystemInformation::GetSystemDirectoryW,
            UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOW},
        },
        w,
    };

    let mut system = vec![0u16; 32768];
    let length = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    if length == 0 || length >= system.len() {
        return Err(io::Error::last_os_error().to_string());
    }
    let msiexec = PathBuf::from(OsString::from_wide(&system[..length])).join("msiexec.exe");
    let exe = msiexec
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let mut parameters = OsString::from("/i \"");
    parameters.push(path);
    parameters.push("\" /passive /promptrestart AUTOLAUNCHAPP=1");
    let parameters = parameters.encode_wide().chain([0]).collect::<Vec<_>>();
    let status = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            w!("open"),
            exe.as_ptr(),
            parameters.as_ptr(),
            ptr::null(),
            SW_SHOW,
        )
    } as isize;
    if status <= 32 {
        return Err(format!(
            "Windows Installer could not start (shell error {status})."
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &[u8] = br#"{
        "version": "v0.3.0",
        "platforms": {
            "windows-x86_64": {"url": "https://example.com/setup.msi", "signature": "ZmFrZQ=="},
            "windows-x86_64-nsis": {"url": "https://example.com/setup.exe", "signature": "ZmFrZQ=="},
            "windows-x86_64-msi": {"url": "https://example.com/setup.msi", "signature": "ZmFrZQ=="}
        }
    }"#;

    #[test]
    fn reads_the_tauri_manifest() {
        for (kind, asset) in [
            (Installer::Nsis, "https://example.com/setup.exe"),
            (Installer::Msi, "https://example.com/setup.msi"),
        ] {
            let State::Available(release) =
                read_manifest(FEED, &semver::Version::new(0, 2, 0), kind).unwrap()
            else {
                panic!("expected newer release");
            };
            assert_eq!(release.version, "0.3.0");
            assert_eq!(release.installer.url, asset);
        }
        assert!(matches!(
            read_manifest(FEED, &semver::Version::new(0, 3, 0), Installer::Nsis).unwrap(),
            State::Current
        ));
    }

    #[test]
    fn rejects_invalid_signatures() {
        PublicKey::from_base64(PUBLIC_KEY).unwrap();
        let State::Available(release) =
            read_manifest(FEED, &semver::Version::new(0, 2, 0), Installer::Nsis).unwrap()
        else {
            panic!("expected newer release");
        };
        assert!(verify_installer(b"MZ", &release).is_err());
    }
}
