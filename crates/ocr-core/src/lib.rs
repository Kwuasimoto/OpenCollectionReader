//! OpenCollectionReader core: `capture → detect → ocr → parse → store`.
//!
//! No UI knowledge lives here. The Tauri shell drives [`pipeline::start`]
//! and forwards [`pipeline::Event`]s to the frontend.

pub mod capture;
pub mod detect;
pub mod layout;
pub mod model;
pub mod ocr;
pub mod parse;
pub mod pipeline;
pub mod store;
pub mod vocab;

pub use model::{Artifact, GoodFile, Substat};
