//! Makinenin ayarları: bakar, durumlarını söyler, değiştirecek adımları kurar.
//!
//! İşlerin metinleri ve komutları `crate::content::settings`'tedir. Buradaki
//! kod ekranı bilmez; `app::setup` onu arka planda çalıştırır.

pub mod answer;
pub mod choices;
pub mod dns;
pub mod eyes;
pub mod files;
mod fill;
pub mod plan;
pub mod section;
pub mod seen;
pub mod state;
pub mod sweep;

pub use eyes::{Eyes, Here};
pub use plan::{Ground, Job, Plan};
pub use seen::Seen;
pub use state::{state, State, Verdict};
