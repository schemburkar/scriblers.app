use notify::{RecursiveMode, Watcher};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

pub struct Primary {
    _watcher: notify::RecommendedWatcher,
    _lock: File,
    worker: Option<thread::JoinHandle<()>>,
    stopped: Arc<AtomicBool>,
    signal: mpsc::SyncSender<()>,
}

impl Drop for Primary {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = self.signal.try_send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

type Instance = (Primary, mpsc::Receiver<Vec<PathBuf>>);

// A profile lock protects the draft manifest. A second launch publishes its
// absolute paths by atomic rename and exits, including launches with no paths.
pub fn start(
    files: Vec<PathBuf>,
    wake: Arc<OnceLock<eframe::egui::Context>>,
) -> Result<Option<Instance>, String> {
    let dir = crate::storage::root()?.join("inbox");
    start_in(dir, files, wake)
}

fn start_in(
    dir: PathBuf,
    files: Vec<PathBuf>,
    wake: Arc<OnceLock<eframe::egui::Context>>,
) -> Result<Option<Instance>, String> {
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
            request
                .into_temp_path()
                .persist_noclobber(name)
                .map_err(|e| e.to_string())?;
            return Ok(None);
        }
        Err(e) => return Err(e.to_string()),
    }
    let (tx, rx) = mpsc::channel();
    if !files.is_empty() {
        let _ = tx.send(files);
    }
    let (signal, changed) = mpsc::sync_channel(1);
    let event_signal = signal.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let scan = match event {
            Ok(event) => {
                event.need_rescan()
                    || (!event.kind.is_access()
                        && (event.paths.is_empty()
                            || event.paths.iter().any(|path| is_request(path))))
            }
            Err(_) => true,
        };
        if scan {
            let _ = event_signal.try_send(());
        }
    })
    .map_err(|e| e.to_string())?;
    watcher
        .watch(&dir, RecursiveMode::NonRecursive)
        .map_err(|e| e.to_string())?;
    // Register the watch before scanning so requests published during startup
    // are either already on disk or followed by a wake.
    let _ = signal.try_send(());
    let stopped = Arc::new(AtomicBool::new(false));
    let worker_stopped = stopped.clone();
    let worker = thread::spawn(move || {
        while changed.recv().is_ok() && !worker_stopped.load(Ordering::Acquire) {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if worker_stopped.load(Ordering::Acquire) {
                    return;
                }
                let path = entry.path();
                if is_request(&path)
                    && let Ok(bytes) = fs::read(&path)
                    && let Ok(paths) = serde_json::from_slice::<Vec<PathBuf>>(&bytes)
                    && fs::remove_file(path).is_ok()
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
    });
    Ok(Some((
        Primary {
            _watcher: watcher,
            _lock: lock,
            worker: Some(worker),
            stopped,
            signal,
        },
        rx,
    )))
}

fn is_request(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "request")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn scans_existing_requests_and_delivers_new_launches() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().to_owned();
        let wake = Arc::new(OnceLock::new());
        let existing = vec![dir.join("existing.txt")];
        fs::write(
            dir.join("existing.request"),
            serde_json::to_vec(&existing).unwrap(),
        )
        .unwrap();
        let (primary, inbox) = start_in(dir.clone(), vec![], wake.clone())
            .unwrap()
            .unwrap();
        let timeout = Duration::from_secs(5);
        assert_eq!(inbox.recv_timeout(timeout).unwrap(), existing);

        let mut expected = vec![vec![]];
        expected.extend((0..12).map(|n| vec![dir.join(format!("{n}.txt"))]));
        for paths in &expected {
            assert!(
                start_in(dir.clone(), paths.clone(), wake.clone())
                    .unwrap()
                    .is_none()
            );
        }
        let mut received: Vec<_> = (0..expected.len())
            .map(|_| inbox.recv_timeout(timeout).unwrap())
            .collect();
        expected.sort();
        received.sort();
        assert_eq!(received, expected);
        assert!(inbox.try_recv().is_err());

        drop(primary);
        assert!(start_in(dir, vec![], wake).unwrap().is_some());
    }
}
