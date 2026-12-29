//! Bilgisayarla birlikte başlayanlar: masaüstü programları ve servisler.
//!
//! Hiçbir şey silinmez; kapatılan her şey aynı yerden yeniden açılır.

pub mod autostart;
mod mac;
mod services;
mod windows;

use crate::machine::System;
use crate::settings::Eyes;
use crate::store::step::{Order, Step};
use autostart::Autostart;

/// Bir makinede başlayanlar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Startup {
    /// Oturum açılınca başlayan programlar.
    pub programs: Vec<Starter>,
    /// Kullanıcının servisleri.
    pub services: Vec<Starter>,
    /// Sistemin başlattığı servislerin adları; bunlar kapatılamaz.
    pub parts: Vec<String>,
    /// Güvenlik programlarının adları; bunlar da kapatılamaz.
    pub guards: Vec<String>,
}

/// Açılıp kapatılabilen bir program ya da servis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Starter {
    /// Türüyle birlikte değişmeyen kimliği.
    pub id: String,
    pub name: String,
    /// Bilgisayarla başlıyor mu?
    pub on: bool,
    /// Servis şu anda ne yapıyor?
    pub state: Option<State>,
    /// Çalıştırdığı komut ya da kendi dilinde ne olduğu.
    pub about: String,
    pub switch: Switch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Failed,
    Running,
    /// Kendisi durur; biri bağlanınca başlar.
    Waiting,
    Stopped,
}

/// Nasıl açılıp kapatılır?
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// Linux'ta oturumun başlattığı `.desktop` dosyası.
    Desktop { path: String, from: Option<String> },
    /// systemd birimleri: kapatılacaklar ve açılacaklar.
    Units { on: Vec<String>, off: Vec<String> },
    /// Windows'ta Görev Yöneticisi'nin yazdığı değer.
    Registry { key: String, name: String },
    /// Mac'te launchd'nin işi: "gui/501/com.ornek".
    Agent(String),
}

impl Starter {
    /// Yalnızca yönetici mi değiştirebilir?
    pub fn needs_root(&self) -> bool {
        match &self.switch {
            Switch::Desktop { .. } => false,
            Switch::Units { .. } => true,
            Switch::Registry { key, .. } => key.starts_with("HKLM"),
            Switch::Agent(target) => target.starts_with("system/"),
        }
    }

    /// Açan ya da kapatan adım. `sudo`, komutun başına yazılacaksa.
    pub fn step(&self, on: bool, sudo: bool) -> Step {
        let words: Vec<String> = match &self.switch {
            Switch::Desktop { path, from } => {
                return Step::Autostart(Autostart {
                    path: path.clone(),
                    from: from.clone(),
                    on,
                })
            }
            Switch::Units { on: opened, off } => {
                let (verb, units) = if on {
                    ("enable", opened)
                } else {
                    ("disable", off)
                };
                let words = ["systemctl", verb].map(str::to_string).into_iter();
                words.chain(units.iter().cloned()).collect()
            }
            // İlk baytın son biti "kapalı" demektir; gerisi kapatıldığı andır.
            Switch::Registry { key, name } => {
                let value = if on { "02" } else { "03" };
                let value = format!("{value}{}", "0".repeat(22));
                let words = [
                    "reg",
                    "add",
                    key,
                    "/v",
                    name,
                    "/t",
                    "REG_BINARY",
                    "/d",
                    &value,
                ];
                words
                    .into_iter()
                    .chain(["/f"])
                    .map(str::to_string)
                    .collect()
            }
            Switch::Agent(target) => {
                let verb = if on { "enable" } else { "disable" };
                ["launchctl", verb, target].map(str::to_string).into()
            }
        };
        let root = self.needs_root();
        // Windows'ta yetki komutun değil, terminalin kendisinindir.
        let sudo = sudo && root && !matches!(self.switch, Switch::Registry { .. });
        let sudo = sudo.then(|| "sudo".to_string());
        Step::Order(Order {
            argv: sudo.into_iter().chain(words).collect(),
            root,
            ..Order::default()
        })
    }

    /// Servis mi, oturumla başlayan program mı?
    pub fn is_service(&self) -> bool {
        matches!(self.switch, Switch::Units { .. })
    }
}

/// Bu sistemde açılışta başlayanlara bakılabilir mi?
pub fn is_known(system: System) -> bool {
    system != System::Android
}

/// Adında bunlar geçen program bilgisayarı korur.
const GUARDS: [&str; 22] = [
    "securityhealth",
    "windows security",
    "windows defender",
    "avast",
    "avg antivirus",
    "avgui",
    "avira",
    "bitdefender",
    "bdagent",
    "clamav",
    "crowdstrike",
    "eset",
    "egui",
    "kaspersky",
    "malwarebytes",
    "mbamtray",
    "mcafee",
    "norton",
    "panda security",
    "sentinelone",
    "sophos",
    "trend micro",
];

/// Bu adlardan biri güvenlik programının mı? Sözcüğün başında aranır:
/// "Resetter" içinde "eset" geçer.
fn is_guard(names: &[&str]) -> bool {
    names.iter().any(|name| {
        let name = name.to_lowercase();
        GUARDS.iter().any(|guard| {
            let mut found = name.match_indices(guard);
            found.any(|(at, _)| !name[..at].ends_with(char::is_alphanumeric))
        })
    })
}

/// Makinede açılışta başlayanlar, ada göre sıralı. `language` adların dilidir.
pub fn startup(eyes: &dyn Eyes, system: System, language: &str) -> Startup {
    let mut found = match system {
        System::Android => Startup::default(),
        System::Windows => windows::startup(eyes),
        System::MacOs => mac::startup(eyes),
        _ => Startup {
            programs: autostart::programs(eyes, language),
            ..services::startup(eyes, language)
        },
    };
    for list in [&mut found.programs, &mut found.services] {
        list.sort_by_cached_key(|starter| (starter.name.to_lowercase(), starter.id.clone()));
    }
    for list in [&mut found.parts, &mut found.guards] {
        list.sort();
        list.dedup();
    }
    found
}

#[cfg(test)]
mod tests;
