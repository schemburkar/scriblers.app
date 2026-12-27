use std::{
    fs::{self, File},
    path::PathBuf,
    sync::{Arc, OnceLock, mpsc},
    thread,
    time::Duration,
};

type Instance = (File, mpsc::Receiver<Vec<PathBuf>>);

// A profile lock protects the draft manifest. A second launch publishes its
// absolute paths by atomic rename and exits, including launches with no paths.
pub fn start(
    files: Vec<PathBuf>,
    wake: Arc<OnceLock<eframe::egui::Context>>,
) -> Result<Option<Instance>, String> {
    let dir = crate::storage::root()?.join("inbox");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("instance.lock"))
        .map_err(|e| e.to_string())?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            let mut request = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
            serde_json::to_writer(&mut request, &files).map_err(|e| e.to_string())?;
            let name = request.path().with_extension("request");
            request.persist_noclobber(name).map_err(|e| e.to_string())?;
            return Ok(None);
        }
        Err(e) => return Err(e.to_string()),
    }
    let (tx, rx) = mpsc::channel();
    if !files.is_empty() {
        let _ = tx.send(files);
    }
    thread::spawn(move || {
        loop {
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().is_some_and(|s| s == "request")
                        && let Ok(bytes) = fs::read(&p)
                        && let Ok(paths) = serde_json::from_slice::<Vec<PathBuf>>(&bytes)
                        && fs::remove_file(p).is_ok()
                    {
                        if tx.send(paths).is_err() {
                            return;
                        }
                        if let Some(ctx) = wake.get() {
                            ctx.request_repaint();
                        }
                    }
                }
            }
            thread::sleep(Duration::from_millis(300));
        }
    });
    Ok(Some((lock, rx)))
}
