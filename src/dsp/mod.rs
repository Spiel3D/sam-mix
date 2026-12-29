pub mod aec;
pub mod dynamics;
pub mod eq;
pub mod fx;
pub mod howl;
pub mod resample;
pub mod ring;
pub mod shift;
pub mod voice;
pub mod voicefx;

#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    (db * 0.115_129_255).exp()
}
#[inline]
pub fn lin_to_db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}
/// Coefficient d'un lissage exponentiel d'ordre 1.
#[inline]
pub fn coef(ms: f32, rate: f32) -> f32 {
    1.0 - (-1.0 / (ms.max(0.01) * 0.001 * rate)).exp()
}
