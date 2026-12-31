//! Nova — TUI terminal uygulama başlatıcısı.
//!
//! Modül yapısı:
//! - `app`: uygulama durumu ve ana döngü
//! - `ui`: Ratatui tabanlı arayüz çizimi
//! - `event`: klavye ve terminal olayları
//! - `error`: hata türleri ve raporlama
//! - `config`: TOML tabanlı kullanıcı yapılandırması
//! - `catalog`: Araç kataloğu (UI'dan ayrı)
//! - `content`: Mağaza ve komutlar için sade metinler
//! - `desktop`: Masaüstü uygulamaları (kurulu olanlar, kurma, kaldırma)
//! - `search`: Arama metni sadeleştirme ve alaka sıralaması
//! - `launcher`: Seçilen uygulamayı terminalde başlatma
//! - `command_line`: Yazılan komutu programına ve argümanlarına ayırma
//! - `detection`: Kurulu komutları tespit etme
//! - `machine`: Nova'nın açık olduğu makine (sistem, sunucu mu, ölçümler)
//! - `terminal_guard`: Çıkışta ve panikte terminalin geri yüklenmesi

pub mod app;
pub mod browser;
pub mod catalog;
pub mod cli;
pub mod clipboard;
pub mod command_line;
pub mod commands;
pub mod config;
pub mod content;
pub mod desktop;
pub mod detection;
pub mod diagnosis;
pub mod error;
pub mod event;
pub mod file_picker;
pub mod i18n;
pub mod launcher;
pub mod machine;
pub mod media_launcher;
pub mod process;
pub mod progress;
pub mod search;
pub mod settings;
pub mod startup;
pub mod store;
pub mod terminal_guard;
#[cfg(test)]
pub mod test_env;
pub mod ui;
pub mod update;
