//! Recarga en vivo: avisa a la interfaz cuando cambia un documento abierto.
//!
//! Se vigilan las carpetas y no los archivos: casi todos los editores guardan
//! escribiendo un temporal y renombrandolo encima, y eso cambia el inodo; un
//! vigilante puesto sobre el archivo deja de recibir eventos despues del
//! primer guardado.
//!
//! Los eventos llegan en rafagas (escritura, cambio de atributos, renombre),
//! asi que se juntan durante un momento y se avisa una sola vez por archivo.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use mdreader_core::links::is_markdown;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};
use tauri::{AppHandle, Emitter};

const SETTLE: Duration = Duration::from_millis(120);

pub struct Watcher {
    inner: Mutex<Inner>,
}

struct Inner {
    watcher: Option<RecommendedWatcher>,
    docs: HashSet<PathBuf>,
    dirs: HashSet<PathBuf>,
}

impl Watcher {
    pub fn new(app: AppHandle) -> Watcher {
        let (tx, rx) = mpsc::channel::<Event>();
        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                let _ = tx.send(event);
            }
        })
        .map_err(|e| eprintln!("mdreader: sin recarga en vivo: {e}"))
        .ok();

        let watcher = Watcher { inner: Mutex::new(Inner { watcher, docs: HashSet::new(), dirs: HashSet::new() }) };
        let handle = app.clone();
        thread::spawn(move || dispatch(rx, handle));
        watcher
    }

    /// Reemplaza el conjunto de documentos vigilados por `docs`.
    pub fn set(&self, docs: Vec<PathBuf>) -> bool {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let dirs: HashSet<PathBuf> = docs.iter().filter_map(|p| p.parent().map(Path::to_path_buf)).collect();
        let Inner { watcher, docs: watched_docs, dirs: watched_dirs } = &mut *inner;
        let Some(watcher) = watcher.as_mut() else { return false };

        for dir in watched_dirs.difference(&dirs) {
            let _ = watcher.unwatch(dir);
        }
        let mut ok = HashSet::new();
        for dir in &dirs {
            if watched_dirs.contains(dir) || watcher.watch(dir, RecursiveMode::NonRecursive).is_ok() {
                ok.insert(dir.clone());
            }
        }
        *watched_dirs = ok;
        *watched_docs = docs.into_iter().collect();
        true
    }

    fn is_watched(&self, path: &Path) -> bool {
        self.inner.lock().map(|i| i.docs.contains(path)).unwrap_or(false)
    }

    fn is_watched_dir(&self, path: &Path) -> bool {
        self.inner.lock().map(|i| i.dirs.contains(path)).unwrap_or(false)
    }
}

fn dispatch(rx: Receiver<Event>, app: AppHandle) {
    use tauri::Manager;
    loop {
        let Ok(first) = rx.recv() else { return };
        let mut events = vec![first];
        // Junta la rafaga hasta que haya un momento sin eventos.
        loop {
            match rx.recv_timeout(SETTLE) {
                Ok(event) => events.push(event),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }

        let watcher = app.state::<Watcher>();
        let mut changed = HashSet::new();
        let mut folders = HashSet::new();
        for event in events {
            if matches!(event.kind, EventKind::Access(_)) {
                continue;
            }
            let structural = matches!(event.kind, EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(notify::event::ModifyKind::Name(_)));
            for path in event.paths {
                let watched = watcher.is_watched(&path);
                if let Some(dir) = path.parent() {
                    /* Cualquier archivo nuevo o renombrado en la carpeta abierta
                     * la refresca, aunque el editor lo haya guardado por partes. */
                    if watcher.is_watched_dir(dir) && (structural || !watched) {
                        folders.insert(dir.to_path_buf());
                    }
                    if structural && is_markdown(&path) {
                        folders.insert(dir.to_path_buf());
                    }
                }
                if watched {
                    changed.insert(path);
                }
            }
        }
        for path in changed {
            let _ = app.emit("document-changed", path);
        }
        for dir in folders {
            let _ = app.emit("folder-changed", dir);
        }
    }
}
