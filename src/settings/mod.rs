//! Makinenin ayarları: bakar, durumlarını söyler, değiştirecek adımları kurar.
//!
//! İşlerin metinleri ve komutları `crate::content::settings`'tedir. Buradaki
//! kod ekranı bilmez; `app::setup` onu arka planda çalıştırır.

pub mod eyes;
pub mod seen;

pub use eyes::{Eyes, Here};
pub use seen::Seen;
