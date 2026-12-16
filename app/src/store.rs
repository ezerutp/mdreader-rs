//! Estado persistente de la app, compartido entre comandos.
//!
//! Los comandos solo cambian la copia en memoria y la marcan sucia; un hilo
//! la escribe cada dos segundos si cambio, y una vez mas al salir. Asi el
//! scroll puede reportar la posicion seguido sin escribir el disco en cada
//! evento.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use mdreader_core::state::{self, Prefs, Recent, Session, State};
use serde::Serialize;

const FLUSH_EVERY: Duration = Duration::from_secs(2);

pub struct Store {
    path: PathBuf,
    state: Mutex<State>,
    dirty: AtomicBool,
}

impl Store {
    pub fn open() -> Arc<Store> {
        let path = state::default_path();
        let store = Arc::new(Store {
            state: Mutex::new(State::load(&path)),
            path,
            dirty: AtomicBool::new(false),
        });
        let flusher = Arc::clone(&store);
        thread::spawn(move || loop {
            thread::sleep(FLUSH_EVERY);
            flusher.flush();
        });
        store
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Un panico con el lock tomado no deberia dejar al lector sin estado.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Aplica un cambio y marca el estado para escribirlo.
    pub fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let out = change(&mut self.lock());
        self.dirty.store(true, Ordering::Release);
        out
    }

    pub fn read<T>(&self, read: impl FnOnce(&State) -> T) -> T {
        read(&self.lock())
    }

    pub fn flush(&self) {
        if !self.dirty.swap(false, Ordering::AcqRel) {
            return;
        }
        let snapshot = self.lock().clone();
        if let Err(err) = snapshot.save(&self.path) {
            eprintln!("mdreader: no se pudo guardar el estado en {}: {err}", self.path.display());
            self.dirty.store(true, Ordering::Release);
        }
    }
}

#[derive(Serialize)]
pub struct StartupState {
    pub prefs: Prefs,
    pub session: Session,
    pub recents: Vec<Recent>,
}

pub fn startup(store: &Store) -> StartupState {
    store.read(|s| StartupState {
        prefs: s.prefs.clone(),
        session: s.session.clone(),
        recents: s.recents(),
    })
}

pub fn record_open(store: &Store, path: &Path) -> f64 {
    store.update(|s| {
        s.record_open(path, state::now());
        s.progress(path)
    })
}
