//! OpenCollectionReader core: `capture → detect → ocr → parse → store`.
//!
//! No UI knowledge lives here. The Tauri shell drives [`pipeline::start`]
//! and forwards [`pipeline::Event`]s to the frontend.

pub mod layout;
pub mod model;
pub mod ocr;
pub mod vocab;

pub use model::{Artifact, GoodFile, Substat};
