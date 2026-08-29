//! OpenCollectionReader core: `capture → detect → read → parse → store`.
//!
//! No UI knowledge lives here. The Tauri shell picks a [`GameProfile`],
//! drives [`pipeline::start`] and forwards [`pipeline::Event`]s to the
//! frontend.

pub mod capture;
#[cfg(feature = "crnn")]
pub mod crnn;
pub mod detect;
pub mod games;
pub mod layout;
pub mod model;
pub mod ocr;
pub mod pipeline;
pub mod profile;
pub mod store;

pub use games::GENSHIN;
pub use games::genshin::{character, parse, vocab, weapon};
pub use model::{Artifact, Character, GoodFile, Substat, Talent, Weapon};
pub use profile::{GameProfile, Kind, Tab};
