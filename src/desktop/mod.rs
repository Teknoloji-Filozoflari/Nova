//! Masaüstü uygulamaları: bu bilgisayarda hangileri kurulu, nasıl kurulur ve
//! kaldırılır?
//!
//! Terminal programlarının tersine pencereli uygulamalar `PATH`te aranmaz;
//! işletim sisteminin kendi kaydına bakılır: Linux'ta menüdeki dosyalar,
//! Mac'te Uygulamalar klasörü, Windows'ta kaldırma listesi. Buradaki kod
//! ekranı bilmez.

pub mod appimage;
pub mod download;
mod linux;
mod mac;
mod ways;
mod windows;

pub use ways::{install, removal};

use crate::content;
use crate::content::desktop::DesktopApp;
use crate::machine::System;
use crate::settings::Eyes;

/// Uygulamayı kuran ve kaldıran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    Apt,
    Dnf,
    Pacman,
    Zypper,
    /// Yalnızca bu hesaba kurulu Flatpak.
    Flatpak,
    /// Bütün hesaplara kurulu Flatpak.
    SystemFlatpak,
    Snap,
    Brew,
    /// Mac'te elle Uygulamalar klasörüne konmuş.
    Folder,
    Winget,
    /// Windows'un kaldırma listesinde.
    Registry,
    /// Microsoft Store'dan.
    Appx,
    /// Nova'nın bu hesaba koyduğu tek dosya.
    AppImage,
    /// GitHub'daki sürüm sayfasından; kurulunca dağıtımın paketi olur.
    Release,
}

/// Bilgisayarda kurulu bir uygulama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// Menüde yazan ad.
    pub name: String,
    pub source: Source,
    /// Kaldırırken yazılacak ad: paket, kimlik ya da yol.
    pub package: String,
    /// Nova'nın listesindeki kimliği.
    pub app: Option<String>,
}

/// Nova'nın listesindeki uygulamanın işlerde kullanılan kimliği.
const OURS: &str = "desktop:";

/// Bu kimlik bir masaüstü uygulamasının mı? Mağaza kimliklerinde iki nokta
/// yoktur.
pub fn owns(id: &str) -> bool {
    id.contains(':')
}

/// Listedeki uygulamanın kurulurken kullanılan kimliği.
pub fn work_id(app: &DesktopApp) -> String {
    format!("{OURS}{}", app.id)
}

/// [`work_id`]nin gösterdiği uygulama.
pub fn app_of(id: &str) -> Option<&'static DesktopApp> {
    content::desktop().app(id.strip_prefix(OURS)?)
}

impl Program {
    /// Sayfasının ve kaldırma işinin kimliği.
    pub fn id(&self) -> String {
        let source = match self.source {
            Source::Apt => "apt",
            Source::Dnf => "dnf",
            Source::Pacman => "pacman",
            Source::Zypper => "zypper",
            Source::Flatpak => "flatpak",
            Source::SystemFlatpak => "system-flatpak",
            Source::Snap => "snap",
            Source::Brew => "brew",
            Source::Folder => "folder",
            Source::Winget => "winget",
            Source::Registry => "registry",
            Source::Appx => "appx",
            Source::AppImage => "appimage",
            Source::Release => "release",
        };
        format!("{source}:{}", self.package)
    }

    /// Nova'nın listesindeki karşılığı.
    pub fn listed(&self) -> Option<&'static DesktopApp> {
        content::desktop().app(self.app.as_deref()?)
    }
}

/// Bu sistemde pencereli uygulamalar tanınır mı?
pub fn is_known(system: System) -> bool {
    system != System::Android
}

/// Bilgisayardaki uygulamalar, ada göre sıralı. Sistemin kendi parçaları
/// yoktur: yanlışlıkla kaldırılan ayarlar ya da dosya yöneticisi masaüstünü
/// bozar. `language` menüdeki adın dilidir.
pub fn programs(eyes: &dyn Eyes, system: System, language: &str) -> Vec<Program> {
    let mut found = match system {
        System::Android => Vec::new(),
        System::MacOs => mac::programs(eyes),
        System::Windows => windows::programs(eyes),
        _ => linux::programs(eyes, system, language),
    };
    found.sort_by_cached_key(|program| (program.name.to_lowercase(), program.id()));
    found.dedup_by_key(|program| program.id());
    found
}
