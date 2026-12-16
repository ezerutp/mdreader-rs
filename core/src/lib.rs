//! Nucleo de mdreader: todo lo que no necesita interfaz.
//!
//! Se mantiene sin dependencias de Tauri ni WebKit para que `cargo test` corra
//! sin levantar una ventana, igual que el nucleo de la version Python.

pub mod folder;
pub mod highlight;
pub mod images;
pub mod links;
pub mod render;
pub mod sanitize;
pub mod state;
pub mod toc;

pub use render::{render, render_with, RenderResult};
