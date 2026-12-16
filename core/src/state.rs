//! Estado que sobrevive entre sesiones: donde quedaste en cada documento,
//! los recientes, las preferencias y las pestanas abiertas.
//!
//! Vive en `$XDG_STATE_HOME/mdreader-rs/state.json` (por defecto
//! `~/.local/state`): es estado, no configuracion, y borrarlo solo pierde
//! historial. Se escribe a un temporal y se renombra, asi un corte a mitad de
//! escritura nunca deja el archivo a medias. Si al leerlo esta roto se aparta
//! como `.roto` y se empieza de cero, en vez de impedir que el lector abra.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Documentos que se recuerdan; los mas viejos se olvidan.
const MAX_DOCUMENTS: usize = 300;
/// Recientes que se muestran.
pub const MAX_RECENTS: usize = 30;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// "system", "dark" o "light".
    pub theme: String,
    pub zoom: f64,
    pub full_width: bool,
    pub sidebar: bool,
    /// Fraccion del ancho que ocupa la fuente en la vista dividida de edicion.
    pub edit_split: f64,
    /// Ancho del panel lateral en pixeles.
    pub sidebar_width: f64,
    /// Ancho maximo de la hoja del documento en pixeles.
    pub content_width: f64,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: "system".into(),
            zoom: 1.0,
            full_width: false,
            sidebar: true,
            edit_split: 0.5,
            sidebar_width: 272.0,
            content_width: 760.0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DocState {
    /// Posicion de lectura, de 0 a 1.
    pub progress: f64,
    /// Ultima vez que se abrio, en segundos Unix.
    pub opened: u64,
    /// Permiso de imagenes remotas concedido a mano para este documento.
    pub allow_remote: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<PathBuf>,
    pub active: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub prefs: Prefs,
    pub documents: HashMap<PathBuf, DocState>,
    pub session: Session,
}

/// Un reciente tal como lo muestra la interfaz.
#[derive(Debug, Clone, Serialize)]
pub struct Recent {
    pub path: PathBuf,
    pub name: String,
    pub dir: PathBuf,
    pub progress: f64,
    pub opened: u64,
    pub exists: bool,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Ruta del archivo de estado segun XDG.
pub fn default_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"));
            home.join(".local/state")
        });
    base.join("mdreader-rs").join("state.json")
}

impl State {
    /// Lee el estado. Nunca falla: sin archivo o con uno roto, devuelve el inicial.
    pub fn load(path: &Path) -> State {
        let Ok(text) = fs::read_to_string(path) else {
            return State::default();
        };
        match serde_json::from_str::<State>(&text) {
            Ok(mut state) => {
                state.sanitize();
                state
            }
            Err(_) => {
                let _ = fs::rename(path, path.with_extension("json.roto"));
                State::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, path)
    }

    /// Corrige valores que no deberian estar, por si el archivo se edito a mano.
    fn sanitize(&mut self) {
        if !["system", "dark", "light"].contains(&self.prefs.theme.as_str()) {
            self.prefs.theme = "system".into();
        }
        if !(0.5..=2.5).contains(&self.prefs.zoom) {
            self.prefs.zoom = 1.0;
        }
        if !(0.25..=0.75).contains(&self.prefs.edit_split) {
            self.prefs.edit_split = 0.5;
        }
        if !(200.0..=480.0).contains(&self.prefs.sidebar_width) {
            self.prefs.sidebar_width = 272.0;
        }
        if !(360.0..=2000.0).contains(&self.prefs.content_width) {
            self.prefs.content_width = 760.0;
        }
        for doc in self.documents.values_mut() {
            doc.progress = doc.progress.clamp(0.0, 1.0);
        }
        if self.session.active >= self.session.tabs.len() {
            self.session.active = 0;
        }
    }

    /// Marca un documento como abierto ahora.
    pub fn record_open(&mut self, path: &Path, at: u64) {
        self.documents.entry(path.to_path_buf()).or_default().opened = at;
        self.prune();
    }

    pub fn set_progress(&mut self, path: &Path, progress: f64) {
        if let Some(doc) = self.documents.get_mut(path) {
            doc.progress = progress.clamp(0.0, 1.0);
        }
    }

    pub fn progress(&self, path: &Path) -> f64 {
        self.documents.get(path).map_or(0.0, |d| d.progress)
    }

    pub fn remote_allowed(&self, path: &Path) -> bool {
        self.documents.get(path).is_some_and(|d| d.allow_remote)
    }

    pub fn set_remote_allowed(&mut self, path: &Path, allowed: bool) {
        self.documents.entry(path.to_path_buf()).or_default().allow_remote = allowed;
    }

    pub fn forget(&mut self, path: &Path) {
        self.documents.remove(path);
    }

    pub fn clear_recents(&mut self) {
        self.documents.clear();
    }

    /// Los mas recientes primero.
    pub fn recents(&self) -> Vec<Recent> {
        let mut docs: Vec<_> = self
            .documents
            .iter()
            .filter(|(_, d)| d.opened > 0)
            .collect();
        docs.sort_by(|a, b| b.1.opened.cmp(&a.1.opened).then_with(|| a.0.cmp(b.0)));
        docs.into_iter()
            .take(MAX_RECENTS)
            .map(|(path, doc)| Recent {
                path: path.clone(),
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                dir: path.parent().map(Path::to_path_buf).unwrap_or_default(),
                progress: doc.progress,
                opened: doc.opened,
                exists: path.is_file(),
            })
            .collect()
    }

    fn prune(&mut self) {
        if self.documents.len() <= MAX_DOCUMENTS {
            return;
        }
        let mut by_age: Vec<_> = self
            .documents
            .iter()
            .map(|(p, d)| (d.opened, p.clone()))
            .collect();
        by_age.sort();
        let excess = self.documents.len() - MAX_DOCUMENTS;
        for (_, path) in by_age.into_iter().take(excess) {
            self.documents.remove(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mdreader-state-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ida_y_vuelta_por_disco() {
        let dir = temp("ida");
        let file = dir.join("sub/state.json");
        let mut state = State::default();
        state.prefs.theme = "light".into();
        state.record_open(Path::new("/a.md"), 10);
        state.set_progress(Path::new("/a.md"), 0.42);
        state.session = Session {
            tabs: vec!["/a.md".into()],
            active: 0,
        };
        state.save(&file).unwrap();

        assert_eq!(State::load(&file), state);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn archivo_roto_se_aparta_y_no_impide_abrir() {
        let dir = temp("roto");
        let file = dir.join("state.json");
        fs::write(&file, "{ no es json").unwrap();
        assert_eq!(State::load(&file), State::default());
        assert!(dir.join("state.json.roto").exists());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn valores_fuera_de_rango_se_corrigen() {
        let dir = temp("rango");
        let file = dir.join("state.json");
        fs::write(
            &file,
            r#"{"prefs":{"theme":"rosa","zoom":40,"edit_split":9,"sidebar_width":10,"content_width":5},"session":{"tabs":[],"active":3},
            "documents":{"/a.md":{"progress":7,"opened":1}}}"#,
        )
        .unwrap();
        let state = State::load(&file);
        assert_eq!(state.prefs.theme, "system");
        assert_eq!(state.prefs.zoom, 1.0);
        assert_eq!(state.prefs.edit_split, 0.5);
        assert_eq!(state.prefs.sidebar_width, 272.0);
        assert_eq!(state.prefs.content_width, 760.0);
        assert_eq!(state.session.active, 0);
        assert_eq!(state.progress(Path::new("/a.md")), 1.0);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn recientes_ordenados_y_con_tope() {
        let mut state = State::default();
        for i in 0..(MAX_DOCUMENTS as u64 + 5) {
            state.record_open(Path::new(&format!("/d/{i}.md")), i + 1);
        }
        assert_eq!(state.documents.len(), MAX_DOCUMENTS);
        let recents = state.recents();
        assert_eq!(recents.len(), MAX_RECENTS);
        assert_eq!(recents[0].name, format!("{}.md", MAX_DOCUMENTS + 4));
        assert!(!recents[0].exists);
        // Los mas viejos se olvidaron.
        assert!(!state.documents.contains_key(Path::new("/d/0.md")));
    }

    #[test]
    fn el_progreso_solo_se_guarda_para_documentos_abiertos() {
        let mut state = State::default();
        state.set_progress(Path::new("/nunca.md"), 0.5);
        assert!(state.documents.is_empty());
    }

    #[test]
    fn el_permiso_de_imagenes_remotas_sobrevive_por_documento() {
        let mut state = State::default();
        state.record_open(Path::new("/a.md"), 10);
        state.set_remote_allowed(Path::new("/a.md"), true);
        assert!(state.remote_allowed(Path::new("/a.md")));
        assert!(!state.remote_allowed(Path::new("/b.md")));
        let json = serde_json::to_string(&state).unwrap();
        let loaded: State = serde_json::from_str(&json).unwrap();
        assert!(loaded.remote_allowed(Path::new("/a.md")));
    }
}
