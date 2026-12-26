//! ReSafe97: an engine that plays Safecracker (1997) from its original files.
//!
//! - Formats: [`director`], [`mov`], [`video`], [`cinepak`], [`smc`], [`pano`], [`audio`], [`ima4`]
//! - Language: [`lingo`] (parsing and values)
//! - Player: [`player`] (script execution, sprites, events and drawing)
//!
//! See `docs/ARCHITECTURE.md` for the full explanation.
pub mod audio;
pub mod cinepak;
pub mod director;
pub mod ima4;
pub mod lingo;
pub mod mov;
pub mod pano;
pub mod player;
pub mod rooms;
pub mod smc;
pub mod video;
