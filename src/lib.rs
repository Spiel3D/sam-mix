//! Sam Mix : table de mixage logicielle pour Windows.
pub mod app;
pub mod apps;
pub mod backend;
pub mod capture;
pub mod config;
pub mod dsp;
pub mod engine;
pub mod net;
pub mod pack;
pub mod player;
pub mod preview;
pub mod recorder;
pub mod render;
pub mod server;
pub mod shared;
pub mod sounds;
pub mod store;
pub mod vban;
pub mod voices;
#[cfg(windows)]
pub mod win;
#[cfg(not(windows))]
pub mod sim;

/// Fréquence interne du moteur.
pub const RATE: f64 = 48_000.0;
/// Taille d'un bloc de calcul : 120 échantillons = 2,5 ms.
pub const BLOCK: usize = 120;
pub const MAX_STRIPS: usize = 16;
pub const MAX_BUSES: usize = 14;
pub const MAX_BANDS: usize = 16;
