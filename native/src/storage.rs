use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::SystemTime,
};

use ropey::Rope;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tempfile::Builder;

#[derive(Clone, Default)]
pub struct Record {
    pub id: u64,
    pub name: String,
    pub path: Option<PathBuf>,
    pub text: Rope,
    pub dirty: bool,
    pub revision: u64,
    pub anchor: usize,
    pub cursor: usize,
    pub warning: Option<String>,
    pub stamp: Option<FileStamp>,
    pub unloaded: bool,
}

#[derive(Clone)]
pub struct Session {
    pub tabs: Vec<Record>,
    pub selected: u64,
    pub sidebar: Value,
    pub dark: Option<bool>,
    pub reopen: bool,
    pub zoom: f32,
    pub handles: Option<bool>,
    pub wrap: bool,
    pub spell: Option<bool>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            selected: 0,
            sidebar: Value::Array(Vec::new()),
            dark: None,
            reopen: true,
            zoom: 100.0,
            handles: None,
            wrap: false,
            spell: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
    #[cfg(unix)]
    changed: (i64, i64),
}

impl FileStamp {
    fn read(metadata: &fs::Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;

        Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
            #[cfg(unix)]
            device: metadata.dev(),
            #[cfg(unix)]
            inode: metadata.ino(),
            #[cfg(unix)]
            changed: (metadata.ctime(), metadata.ctime_nsec()),
        }
    }
}

fn report(action: &str, path: &Path, error: impl std::fmt::Display) -> String {
    format!("{action} {}: {error}", path.display())
}

fn file_metadata(path: &Path) -> io::Result<fs::Metadata> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    Ok(metadata)
}

pub fn stamp(path: &Path) -> Result<Option<FileStamp>, String> {
    match file_metadata(path) {
        Ok(metadata) => Ok(Some(FileStamp::read(&metadata))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(report("Could not inspect", path, error)),
    }
}

pub fn load(path: &Path) -> Result<Rope, String> {
    load_stamped(path).map(|(text, _)| text)
}

pub fn load_stamped(path: &Path) -> Result<(Rope, FileStamp), String> {
    let read = || -> io::Result<(Rope, FileStamp)> {
        file_metadata(path)?;
        let mut file = fs::File::open(path)?;
        let before = FileStamp::read(&file.metadata()?);
        let text = Rope::from_reader(&mut file)?;
        let after = FileStamp::read(&file_metadata(path)?);
        if before != after {
            return Err(io::Error::other("file changed during the read"));
        }
        Ok((text, after))
    };
    read().map_err(|error| report("Could not read", path, error))
}

#[cfg(test)]
pub fn save(path: &Path, text: &Rope) -> Result<(), String> {
    save_checked(path, text, stamp(path)?).map(|_| ())
}

pub fn save_checked(
    path: &Path,
    text: &Rope,
    expected: Option<FileStamp>,
) -> Result<FileStamp, String> {
    // Resolve an existing symlink before replacing the target so the link survives the save.
    let destination = match fs::canonicalize(path) {
        Ok(resolved) => resolved,
        Err(error) if error.kind() == io::ErrorKind::NotFound => path.to_path_buf(),
        Err(error) => return Err(report("Could not resolve", path, error)),
    };
    let parent = containing_directory(&destination);
    let changed = || report("Could not save", path, "file changed on disk");
    if stamp(path)? != expected {
        return Err(changed());
    }
    let write = || -> io::Result<_> {
        let mut temporary = Builder::new()
            .prefix(".scriblers-save-")
            .tempfile_in(parent)?;
        text.write_to(temporary.as_file_mut())?;
        if expected.is_some() {
            let metadata = file_metadata(&destination)?;
            if metadata.permissions().readonly() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "file is read-only",
                ));
            }
            temporary
                .as_file()
                .set_permissions(metadata.permissions())?;
        }
        temporary.as_file().sync_all()?;
        Ok(temporary)
    };
    let temporary = write().map_err(|error| report("Could not stage", path, error))?;
    if stamp(path)? != expected {
        return Err(changed());
    }
    let metadata = temporary
        .as_file()
        .metadata()
        .map_err(|error| report("Could not inspect staged", path, error))?;
    let committed = if expected.is_some() {
        temporary.persist(&destination)
    } else {
        temporary.persist_noclobber(&destination)
    }
    .map_err(|error| report("Could not save", path, error.error))?;
    sync_directory(parent);
    Ok(FileStamp::read(&committed.metadata().unwrap_or(metadata)))
}

fn containing_directory(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

#[cfg(unix)]
fn sync_directory(path: &Path) {
    // The file has already been committed. Some filesystems do not support directory sync.
    let _ = fs::File::open(path).and_then(|directory| directory.sync_all());
}

#[cfg(not(unix))]
fn sync_directory(_: &Path) {}

const MANIFEST: &str = "session.json";
const DRAFTS: &str = "drafts";
const APP_ID: &str = "app.scriblers";
const NATIVE_PROFILE: &str = "native";
const VERSION: u32 = 1;

#[derive(Deserialize, Serialize)]
struct Manifest {
    version: u32,
    tabs: Vec<StoredTab>,
    selected: u64,
    sidebar: Value,
    dark: Option<bool>,
    reopen: bool,
    zoom: f32,
    #[serde(default)]
    handles: Option<bool>,
    #[serde(default)]
    wrap: bool,
    #[serde(default)]
    spell: Option<bool>,
}

#[derive(Deserialize, Serialize)]
struct StoredTab {
    id: u64,
    name: String,
    #[serde(default, with = "stored_path")]
    path: Option<PathBuf>,
    draft: Option<String>,
    dirty: bool,
    revision: u64,
    anchor: usize,
    cursor: usize,
    stamp: Option<FileStamp>,
}

mod stored_path {
    use std::path::{Path, PathBuf};

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Deserialize, Serialize)]
    #[serde(untagged)]
    enum EncodedPath {
        Text(String),
        #[cfg(unix)]
        Unix {
            bytes: Vec<u8>,
        },
        #[cfg(windows)]
        Windows {
            wide: Vec<u16>,
        },
    }

    impl EncodedPath {
        fn encode(path: &Path) -> Result<Self, &'static str> {
            if let Some(text) = path.to_str() {
                return Ok(Self::Text(text.to_owned()));
            }
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStrExt;
                Ok(Self::Unix {
                    bytes: path.as_os_str().as_bytes().to_vec(),
                })
            }
            #[cfg(windows)]
            {
                use std::os::windows::ffi::OsStrExt;
                Ok(Self::Windows {
                    wide: path.as_os_str().encode_wide().collect(),
                })
            }
            #[cfg(not(any(unix, windows)))]
            Err("path contains unsupported characters")
        }

        fn decode(self) -> PathBuf {
            match self {
                Self::Text(text) => PathBuf::from(text),
                #[cfg(unix)]
                Self::Unix { bytes } => {
                    use std::os::unix::ffi::OsStringExt;
                    PathBuf::from(std::ffi::OsString::from_vec(bytes))
                }
                #[cfg(windows)]
                Self::Windows { wide } => {
                    use std::os::windows::ffi::OsStringExt;
                    PathBuf::from(std::ffi::OsString::from_wide(&wide))
                }
            }
        }
    }

    pub fn serialize<S: Serializer>(
        path: &Option<PathBuf>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        path.as_deref()
            .map(EncodedPath::encode)
            .transpose()
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<PathBuf>, D::Error> {
        Ok(Option::<EncodedPath>::deserialize(deserializer)?.map(EncodedPath::decode))
    }
}

struct CachedDraft {
    filename: String,
    text: Rope,
}

type DraftCache = HashMap<(PathBuf, u64), CachedDraft>;

fn draft_cache() -> &'static Mutex<DraftCache> {
    static CACHE: OnceLock<Mutex<DraftCache>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

fn profile_override() -> Option<PathBuf> {
    env::var_os("SCRIBLERS_NATIVE_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

fn app_data_root() -> Result<PathBuf, String> {
    directories::BaseDirs::new()
        .map(|base| base.data_dir().join(APP_ID))
        .ok_or_else(|| "Could not locate Scriblers' application data directory".to_owned())
}

pub fn root() -> Result<PathBuf, String> {
    match profile_override() {
        Some(path) => Ok(path),
        None => Ok(app_data_root()?.join(NATIVE_PROFILE)),
    }
}

pub fn restore() -> Result<Session, String> {
    match profile_override() {
        Some(path) => Ok(restore_native(&path)?.unwrap_or_default()),
        None => restore_app_data(&app_data_root()?),
    }
}

fn restore_app_data(app_data: &Path) -> Result<Session, String> {
    let root = app_data.join(NATIVE_PROFILE);
    if let Some(session) = restore_native(&root)? {
        return Ok(session);
    }
    let Some(legacy) = restore_legacy(app_data)? else {
        return Ok(Session::default());
    };
    let import = persist_session(&root, &legacy, true);
    // If another launch completed the import first, restore its committed session.
    match restore_native(&root)? {
        Some(session) => Ok(session),
        None => import.map(|()| legacy),
    }
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(report("Could not read", path, error)),
    }
}

fn parse_manifest(bytes: &[u8], path: &Path) -> Result<Manifest, String> {
    let manifest: Manifest =
        serde_json::from_slice(bytes).map_err(|error| report("Could not decode", path, error))?;
    if manifest.version != VERSION {
        return Err(report(
            "Could not decode",
            path,
            "unsupported session version",
        ));
    }
    Ok(manifest)
}

fn draft_path(root: &Path, filename: &str) -> Result<PathBuf, String> {
    let mut parts = Path::new(filename).components();
    if !filename.starts_with("draft-")
        || !filename.ends_with(".txt")
        || !matches!(parts.next(), Some(Component::Normal(_)))
        || parts.next().is_some()
    {
        return Err(format!("Invalid draft filename: {filename}"));
    }
    Ok(root.join(DRAFTS).join(filename))
}

fn restore_native(root: &Path) -> Result<Option<Session>, String> {
    let mut cache = draft_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let path = root.join(MANIFEST);
    let Some(bytes) = read_optional(&path)? else {
        return Ok(None);
    };
    let manifest = parse_manifest(&bytes, &path)?;
    let mut tabs = Vec::with_capacity(manifest.tabs.len());
    let mut restored_drafts = Vec::new();
    for stored in manifest.tabs {
        let mut unloaded = stored.path.is_some();
        let mut text = Rope::new();
        if let Some(filename) = stored.draft {
            text = load(&draft_path(root, &filename)?)?;
            restored_drafts.push((
                stored.id,
                CachedDraft {
                    filename,
                    text: text.clone(),
                },
            ));
            unloaded = false;
        } else if stored.dirty || stored.path.is_none() {
            return Err(report(
                "Could not decode",
                &path,
                "tab is missing a draft reference",
            ));
        }
        tabs.push(Record {
            id: stored.id,
            name: stored.name,
            path: stored.path,
            dirty: stored.dirty,
            revision: stored.revision,
            anchor: if unloaded {
                stored.anchor
            } else {
                stored.anchor.min(text.len_chars())
            },
            cursor: if unloaded {
                stored.cursor
            } else {
                stored.cursor.min(text.len_chars())
            },
            stamp: stored.stamp,
            text,
            unloaded,
            warning: None,
        });
    }
    cache.retain(|(directory, _), _| directory != root);
    cache.extend(
        restored_drafts
            .into_iter()
            .map(|(id, draft)| ((root.to_path_buf(), id), draft)),
    );
    let selected = valid_selection(&tabs, manifest.selected);
    Ok(Some(Session {
        tabs,
        selected,
        sidebar: manifest.sidebar,
        dark: manifest.dark,
        reopen: manifest.reopen,
        zoom: manifest.zoom,
        handles: manifest.handles,
        wrap: manifest.wrap,
        spell: manifest.spell,
    }))
}

fn valid_selection(tabs: &[Record], selected: u64) -> u64 {
    if tabs.iter().any(|tab| tab.id == selected) {
        selected
    } else {
        tabs.first().map_or(0, |tab| tab.id)
    }
}

pub fn persist(session: &Session) -> Result<(), String> {
    persist_at(&root()?, session)
}

fn persist_at(root: &Path, session: &Session) -> Result<(), String> {
    persist_session(root, session, false)
}

fn persist_session(root: &Path, session: &Session, first_write: bool) -> Result<(), String> {
    let mut cache = draft_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let path = root.join(MANIFEST);
    let previous_bytes = read_optional(&path)?;
    if first_write && previous_bytes.is_some() {
        return Ok(());
    }
    let previous = previous_bytes
        .as_deref()
        .map(|bytes| parse_manifest(bytes, &path))
        .transpose()?;
    let last_drafts: HashMap<_, _> = previous
        .iter()
        .flat_map(|manifest| &manifest.tabs)
        .filter_map(|tab| Some((tab.id, tab.draft.as_ref()?)))
        .collect();
    let draft_dir = root.join(DRAFTS);
    fs::create_dir_all(&draft_dir)
        .map_err(|error| report("Could not create", &draft_dir, error))?;
    let mut pending = Vec::new();
    let mut manifest = Manifest {
        version: VERSION,
        tabs: Vec::with_capacity(session.tabs.len()),
        selected: session.selected,
        sidebar: session.sidebar.clone(),
        dark: session.dark,
        reopen: session.reopen,
        zoom: session.zoom,
        handles: session.handles,
        wrap: session.wrap,
        spell: session.spell,
    };
    for tab in &session.tabs {
        let draft = if tab.dirty || tab.path.is_none() {
            let existing = cache.get(&(root.to_path_buf(), tab.id)).filter(|cached| {
                last_drafts
                    .get(&tab.id)
                    .is_some_and(|last| **last == cached.filename)
                    && (cached.text.is_instance(&tab.text) || cached.text == tab.text)
                    && draft_dir.join(&cached.filename).is_file()
            });
            if let Some(cached) = existing {
                Some(cached.filename.clone())
            } else {
                let staged = stage_draft(&draft_dir, &tab.text)?;
                let filename = staged
                    .path()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                pending.push((
                    staged.into_temp_path(),
                    tab.id,
                    tab.text.clone(),
                    filename.clone(),
                ));
                Some(filename)
            }
        } else {
            None
        };
        manifest.tabs.push(StoredTab {
            id: tab.id,
            name: tab.name.clone(),
            path: tab.path.clone(),
            draft,
            dirty: tab.dirty,
            revision: tab.revision,
            anchor: tab.anchor,
            cursor: tab.cursor,
            stamp: tab.stamp,
        });
    }
    let bytes =
        serde_json::to_vec(&manifest).map_err(|error| report("Could not encode", &path, error))?;
    if previous_bytes.as_deref() == Some(&bytes) {
        return Ok(());
    }

    // Synchronize complete drafts before publishing the manifest that references them.
    sync_directory(&draft_dir);
    let mut new_drafts = Vec::with_capacity(pending.len());
    for (temporary, id, text, filename) in pending {
        match temporary.keep() {
            Ok(path) => new_drafts.push((path, id, CachedDraft { filename, text })),
            Err(error) => {
                for (path, _, _) in new_drafts {
                    let _ = fs::remove_file(path);
                }
                return Err(report("Could not retain draft in", &draft_dir, error));
            }
        }
    }
    if let Err(error) = write_manifest(&path, &bytes, first_write) {
        for (path, _, _) in new_drafts {
            let _ = fs::remove_file(path);
        }
        return Err(error);
    }

    let active: HashSet<_> = manifest
        .tabs
        .iter()
        .filter_map(|tab| tab.draft.as_deref())
        .collect();
    cache.retain(|(directory, _), draft| {
        directory != root || active.contains(draft.filename.as_str())
    });
    cache.extend(
        new_drafts
            .into_iter()
            .map(|(_, id, draft)| ((root.to_path_buf(), id), draft)),
    );
    for filename in last_drafts
        .values()
        .filter(|name| !active.contains(name.as_str()))
    {
        if let Ok(path) = draft_path(root, filename) {
            let _ = fs::remove_file(path);
        }
    }
    Ok(())
}

fn stage_draft(directory: &Path, text: &Rope) -> Result<tempfile::NamedTempFile, String> {
    let stage = || -> io::Result<_> {
        let mut temporary = Builder::new()
            .prefix("draft-")
            .suffix(".txt")
            .tempfile_in(directory)?;
        text.write_to(temporary.as_file_mut())?;
        temporary.as_file().sync_all()?;
        Ok(temporary)
    };
    stage().map_err(|error| report("Could not write draft in", directory, error))
}

fn write_manifest(path: &Path, bytes: &[u8], first_write: bool) -> Result<(), String> {
    let parent = containing_directory(path);
    let write = || -> io::Result<()> {
        let mut temporary = Builder::new()
            .prefix(".scriblers-session-")
            .tempfile_in(parent)?;
        temporary.write_all(bytes)?;
        temporary.as_file().sync_all()?;
        if first_write {
            temporary.persist_noclobber(path)?;
        } else {
            temporary.persist(path)?;
        }
        sync_directory(parent);
        Ok(())
    };
    write().map_err(|error| report("Could not commit", path, error))
}

fn legacy_store(root: &Path, filename: &str) -> Result<Option<Map<String, Value>>, String> {
    let path = root.join(filename);
    match read_optional(&path)? {
        Some(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| report("Could not decode", &path, error)),
        None => Ok(None),
    }
}

fn restore_legacy(root: &Path) -> Result<Option<Session>, String> {
    let files = legacy_store(root, "openFiles.json")?;
    let order = legacy_store(root, "fileorder.json")?;
    let settings = legacy_store(root, "settings.json")?;
    if files.is_none() && order.is_none() && settings.is_none() {
        return Ok(None);
    }
    let files = files.unwrap_or_default();
    let order = order.unwrap_or_default();
    let settings = settings.unwrap_or_default();
    let ordered = order
        .get("order")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    let mut ids = HashMap::new();
    let mut tabs = Vec::new();
    for old_id in ordered.chain(files.keys().map(String::as_str)) {
        if ids.contains_key(old_id) {
            continue;
        }
        let Some(file) = files.get(old_id).and_then(Value::as_object) else {
            continue;
        };
        let id = tabs.len() as u64 + 1;
        ids.insert(old_id, id);
        let path = file
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from);
        let content = file
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let edited = file
            .get("edited")
            .and_then(Value::as_bool)
            .unwrap_or(!content.is_empty());
        let unloaded = path.is_some() && !edited;
        let baseline = if path.is_some() && edited {
            path.as_deref().and_then(|path| stamp(path).ok().flatten())
        } else {
            None
        };
        tabs.push(Record {
            id,
            name: file
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Untitled")
                .to_owned(),
            path,
            text: if unloaded {
                Rope::new()
            } else {
                Rope::from_str(content)
            },
            dirty: edited || (!unloaded && !content.is_empty()),
            stamp: baseline,
            unloaded,
            ..Record::default()
        });
    }

    let legacy_id = |value: &Value| value.as_str().and_then(|id| ids.get(id).copied());
    let sidebar = order
        .get("sidebar")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let mut entry = entry.clone();
            match entry.get("kind")?.as_str()? {
                "tab" => entry["id"] = Value::String(legacy_id(entry.get("id")?)?.to_string()),
                "group" => {
                    let group = entry.get_mut("group")?.as_object_mut()?;
                    let tabs = group
                        .get("tabs")?
                        .as_array()?
                        .iter()
                        .filter_map(legacy_id)
                        .map(|id| Value::String(id.to_string()))
                        .collect();
                    group.insert("tabs".to_owned(), Value::Array(tabs));
                }
                _ => return None,
            }
            Some(entry)
        })
        .collect();
    let selected = valid_selection(
        &tabs,
        order.get("selected").and_then(legacy_id).unwrap_or(0),
    );
    Ok(Some(Session {
        tabs,
        selected,
        sidebar: Value::Array(sidebar),
        dark: match settings.get("theme").and_then(Value::as_str) {
            Some("light") => Some(false),
            Some("dark") => Some(true),
            _ => None,
        },
        reopen: settings.get("startup_tabs").and_then(Value::as_str) != Some("new-tab"),
        ..Session::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn save_checks_external_changes_and_preserves_utf8_and_line_endings() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("note.txt");
        let original = Rope::from_str("\u{feff}hello\r\nनमस्ते\r\n");
        let saved = save_checked(&path, &original, None).unwrap();
        let (text, loaded) = load_stamped(&path).unwrap();
        assert_eq!(saved, loaded);
        assert_eq!(text, original);

        fs::write(&path, "an outside edit").unwrap();
        assert!(save_checked(&path, &original, Some(loaded)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "an outside edit");
        save(&path, &original).unwrap();
        assert_eq!(load(&path).unwrap(), original);
    }

    #[test]
    fn session_restores_drafts_and_lazy_paths_without_rewriting_equal_drafts() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let path = root.join("external.txt");
        let mut session = Session {
            tabs: vec![
                Record {
                    id: 1,
                    name: "Notes".into(),
                    text: Rope::from_str("🦀 Notes"),
                    dirty: true,
                    cursor: 3,
                    ..Record::default()
                },
                Record {
                    id: 2,
                    name: "Linked".into(),
                    path: Some(path.clone()),
                    cursor: 50,
                    ..Record::default()
                },
            ],
            selected: 2,
            dark: Some(true),
            ..Session::default()
        };

        persist_at(root, &session).unwrap();
        let drafts = || {
            fs::read_dir(root.join(DRAFTS))
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect::<Vec<_>>()
        };
        let first = drafts();
        assert_eq!(first.len(), 1);
        session.tabs[0].cursor = 4;
        persist_at(root, &session).unwrap();
        assert_eq!(drafts(), first);

        let mut restored = restore_native(root).unwrap().unwrap();
        assert_eq!(restored.selected, 2);
        assert_eq!(restored.dark, Some(true));
        assert_eq!(restored.tabs[0].text, "🦀 Notes");
        assert_eq!(restored.tabs[0].cursor, 4);
        assert!(restored.tabs[0].dirty);
        assert_eq!(restored.tabs[1].path.as_deref(), Some(path.as_path()));
        assert!(restored.tabs[1].unloaded);
        assert_eq!(restored.tabs[1].cursor, 50);

        restored.tabs[0].text = Rope::from_str("A new draft at the same revision");
        persist_at(root, &restored).unwrap();
        assert_eq!(drafts().len(), 1);
        assert_ne!(drafts(), first);
        assert_eq!(
            restore_native(root).unwrap().unwrap().tabs[0].text,
            restored.tabs[0].text
        );
    }

    #[test]
    fn production_import_keeps_legacy_session_and_leaves_preview_untouched() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join(APP_ID);
        fs::create_dir(&root).unwrap();
        let preview_root = directory.path().join("app.scriblers.native");
        let preview = Session {
            tabs: vec![Record {
                id: 1,
                name: "Preview".into(),
                text: Rope::from_str("preview draft"),
                ..Record::default()
            }],
            selected: 1,
            dark: Some(false),
            ..Session::default()
        };
        persist_at(&preview_root, &preview).unwrap();
        let preview_manifest = fs::read(preview_root.join(MANIFEST)).unwrap();
        let changed = directory.path().join("changed.txt");
        let saved = directory.path().join("saved.txt");
        fs::write(&changed, "original linked contents").unwrap();
        fs::write(&saved, "saved linked contents").unwrap();
        let files = json!({
            "uuid-a": {"name": "Local", "content": "scratch"},
            "uuid-b": {"name": "Changed", "path": changed, "content": "", "edited": true},
            "uuid-c": {"name": "Saved", "path": saved, "edited": false}
        });
        let order = json!({
            "selected": "uuid-a",
            "order": ["uuid-b", "uuid-a", "uuid-c"],
            "sidebar": [
                {"id": "g", "kind": "group", "group": {
                    "id": "g", "name": "Work", "color": "Blue",
                    "collapsed": true, "tabs": ["uuid-a", "missing", "uuid-b"]
                }},
                {"id": "uuid-c", "kind": "tab"}
            ]
        });
        let settings = json!({"theme": "dark", "startup_tabs": "new-tab"});
        let files_path = root.join("openFiles.json");
        fs::write(&files_path, files.to_string()).unwrap();
        fs::write(root.join("fileorder.json"), order.to_string()).unwrap();
        fs::write(root.join("settings.json"), settings.to_string()).unwrap();

        let session = restore_app_data(&root).unwrap();
        assert_eq!(session.selected, 2);
        assert_eq!(
            session.sidebar[0]["group"],
            json!({"id": "g", "name": "Work", "color": "Blue", "collapsed": true, "tabs": ["2", "1"]})
        );
        assert_eq!(session.sidebar[1]["id"], "3");
        assert_eq!(session.dark, Some(true));
        assert!(!session.reopen);
        assert!(session.tabs[0].text.len_chars() == 0 && session.tabs[0].dirty);
        assert_eq!(session.tabs[0].path.as_deref(), Some(changed.as_path()));
        assert_eq!(session.tabs[1].text, "scratch");
        assert_eq!(session.tabs[2].path.as_deref(), Some(saved.as_path()));
        assert!(session.tabs[2].unloaded);
        assert_eq!(
            fs::read_to_string(&changed).unwrap(),
            "original linked contents"
        );
        assert_eq!(fs::read_to_string(&files_path).unwrap(), files.to_string());
        assert_eq!(
            fs::read_to_string(root.join("fileorder.json")).unwrap(),
            order.to_string()
        );
        assert_eq!(
            fs::read_to_string(root.join("settings.json")).unwrap(),
            settings.to_string()
        );
        assert_eq!(
            fs::read(preview_root.join(MANIFEST)).unwrap(),
            preview_manifest
        );
        let preview_session = restore_native(&preview_root).unwrap().unwrap();
        assert_eq!(preview_session.tabs[0].text, "preview draft");

        let production = root.join(NATIVE_PROFILE);
        let manifest = fs::read(production.join(MANIFEST)).unwrap();
        fs::write(files_path, "invalid JSON").unwrap();
        let second_session = restore_app_data(&root).unwrap();
        assert_eq!(second_session.tabs[1].text, "scratch");
        assert_eq!(fs::read(production.join(MANIFEST)).unwrap(), manifest);
    }

    #[test]
    fn failed_import_can_be_retried_and_an_existing_session_is_never_replaced() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let production = root.join(NATIVE_PROFILE);
        let files = root.join("openFiles.json");
        fs::write(&files, "invalid JSON").unwrap();
        assert!(restore_app_data(root).is_err());
        assert!(!production.join(MANIFEST).exists());
        fs::write(
            &files,
            r#"{"draft":{"name":"Draft","content":"Recovered"}}"#,
        )
        .unwrap();
        let imported = restore_app_data(root).unwrap();
        assert_eq!(imported.tabs[0].text, "Recovered");

        persist_session(&production, &Session::default(), true).unwrap();
        assert_eq!(restore_app_data(root).unwrap().tabs[0].text, "Recovered");
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn session_preserves_names_outside_unicode() {
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStringExt;
            PathBuf::from(std::ffi::OsString::from_vec(vec![b'f', 0xff]))
        };
        #[cfg(windows)]
        let path = {
            use std::os::windows::ffi::OsStringExt;
            PathBuf::from(std::ffi::OsString::from_wide(&[b'f' as u16, 0xd800]))
        };
        let directory = tempfile::tempdir().unwrap();
        let session = Session {
            tabs: vec![Record {
                id: 1,
                path: Some(path.clone()),
                ..Record::default()
            }],
            selected: 1,
            ..Session::default()
        };
        persist_at(directory.path(), &session).unwrap();
        let restored = restore_native(directory.path()).unwrap().unwrap();
        assert_eq!(restored.tabs[0].path.as_deref(), Some(path.as_path()));
    }
}
