//! Nucleo de mdreader: todo lo que no necesita interfaz.
//!
//! Se mantiene sin dependencias de Tauri ni WebKit para que `cargo test` corra
//! sin levantar una ventana, igual que el nucleo de la version Python.

pub mod toc;
