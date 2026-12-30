//! Masaüstü uygulamalarının listesi: ne işe yaradıkları ve paket adları.

use super::Text;
use crate::machine::System;
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Desktop {
    kinds: Vec<Kind>,
    apps: Vec<DesktopApp>,
}

/// Aynı işi yapan uygulamalar.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kind {
    pub id: String,
    pub title: Text,
    pub note: Text,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopApp {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub site: String,
    pub about: Text,
    debian: Option<Package>,
    ubuntu: Option<Package>,
    fedora: Option<Package>,
    arch: Option<Package>,
    /// Yapanın kendi deposundan kurulan paketin adları.
    #[serde(default)]
    vendor: Vec<String>,
    /// Ubuntu'nun snap olarak verdiği.
    pub snap: Option<String>,
    /// Flathub kimliği.
    pub flatpak: Option<String>,
    /// Homebrew adı.
    pub cask: Option<String>,
    /// Mac'te Uygulamalar klasöründeki adı, `.app` olmadan.
    pub app: Option<String>,
    pub winget: Option<String>,
    /// Yalnızca GitHub'daki sürüm sayfasında dağıtılıyorsa.
    pub release: Option<Release>,
    /// Aramada bulduran öbür sözcükler, virgülle ayrılmış.
    #[serde(default)]
    pub words: String,
    /// ARM işlemcili Linux'ta yoktur.
    #[serde(default)]
    pub no_arm: bool,
    /// Kurulmaz; `site` tarayıcıda açılır.
    #[serde(default)]
    pub web: bool,
}

/// Dağıtımın paketi.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Package {
    Same(String),
    /// Kurulan paket öbürünü getirir; menüdeki uygulama öbüründedir.
    Pair {
        install: String,
        has: String,
    },
}

/// GitHub'daki sürüm sayfasında duran paketler. Dosya adındaki `*` sürümdür;
/// gerçek ad ve özet aynı sayfadaki `SHA256SUMS`ta yazar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub repo: String,
    /// Daha sürümü çıkmadıysa önizlemenin durduğu sayfanın etiketi.
    pub preview: Option<String>,
    /// Dağıtımın paket yöneticisindeki adı.
    pub package: String,
    pub flatpak_id: Option<String>,
    pub deb: Option<String>,
    pub rpm: Option<String>,
    pub pacman: Option<String>,
    pub flatpak: Option<String>,
    pub appimage: Option<String>,
    pub exe: Option<String>,
    pub dmg_arm: Option<String>,
    pub dmg_intel: Option<String>,
}

impl Package {
    /// Kurarken yazılacak ad.
    pub fn install(&self) -> &str {
        match self {
            Self::Same(name) | Self::Pair { install: name, .. } => name,
        }
    }

    /// Kurulu bu paket, uygulamanın kendisi mi?
    pub fn is(&self, package: &str) -> bool {
        match self {
            Self::Same(name) => name == package,
            Self::Pair { install, has } => install == package || has == package,
        }
    }
}

impl Desktop {
    pub fn kinds(&self) -> &[Kind] {
        &self.kinds
    }

    pub fn apps(&self) -> &[DesktopApp] {
        &self.apps
    }

    pub fn app(&self, id: &str) -> Option<&DesktopApp> {
        self.apps.iter().find(|app| app.id == id)
    }
}

impl DesktopApp {
    /// Daha asıl sürümü çıkmamış mı?
    pub fn is_preview(&self) -> bool {
        let release = self.release.as_ref();
        release.is_some_and(|release| release.preview.is_some())
    }

    /// Bu dağıtımın kendi paketi.
    pub fn package(&self, system: System) -> Option<&Package> {
        match system {
            System::Debian => self.debian.as_ref(),
            System::Ubuntu => self.ubuntu.as_ref(),
            System::Fedora => self.fedora.as_ref(),
            System::Arch => self.arch.as_ref(),
            _ => None,
        }
    }

    /// Kurulu bu paket, hangi dağıtımda olursa olsun, bu uygulama mı?
    pub fn is_package(&self, package: &str) -> bool {
        let packages = [&self.debian, &self.ubuntu, &self.fedora, &self.arch];
        let release = self.release.as_ref().map(|release| &release.package);
        packages.into_iter().flatten().any(|own| own.is(package))
            || self.vendor.iter().chain(release).any(|own| own == package)
    }

    /// Kurulu bu Flatpak, bu uygulama mı?
    pub fn is_flatpak(&self, id: &str) -> bool {
        let release = self.release.as_ref();
        let release = release.and_then(|release| release.flatpak_id.as_deref());
        self.flatpak.as_deref() == Some(id) || release == Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{assert_plain, desktop};
    use std::collections::BTreeSet;

    #[test]
    fn every_app_is_complete_and_named_once() {
        let desktop = desktop();
        assert!(desktop.apps.len() >= 60, "{}", desktop.apps.len());
        let mut ids = BTreeSet::new();
        for app in &desktop.apps {
            assert!(ids.insert(&app.id), "{} iki kez var", app.id);
            assert_plain(&app.id, &app.about);
            let kind = desktop.kinds.iter().any(|kind| kind.id == app.kind);
            assert!(kind, "{}: {} türü yok", app.id, app.kind);
            let on_mac = match &app.release {
                Some(release) => release.dmg_arm.is_some(),
                None => app.cask.is_some(),
            };
            assert_eq!(on_mac, app.app.is_some(), "{}", app.id);
            assert!(!app.site.contains("://"), "{}", app.id);
        }
        for kind in &desktop.kinds {
            assert_plain(&kind.id, &kind.title);
            assert_plain(&kind.id, &kind.note);
            let apps = desktop.apps.iter().filter(|app| app.kind == kind.id);
            assert!(apps.count() >= 3, "{} boş gibi", kind.id);
        }
    }

    /// Adlar komuta yazılır: boşluk ya da seçenek gibi okunacak ad olamaz.
    #[test]
    fn names_are_single_words() {
        let safe = |name: &str| {
            let mut letters = name.chars();
            letters.next().is_some_and(|c| c.is_ascii_alphanumeric())
                && letters.all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
        };
        for app in desktop().apps() {
            let packages = [&app.debian, &app.ubuntu, &app.fedora, &app.arch];
            let packages = packages.into_iter().flatten().map(Package::install);
            let others = [&app.snap, &app.flatpak, &app.cask, &app.winget];
            let others = others.into_iter().flatten().map(String::as_str);
            for name in packages.chain(others) {
                assert!(safe(name), "{}: {name}", app.id);
            }
            // Adın yalnızca sürümü değişir.
            if let Some(release) = &app.release {
                assert!(safe(&release.package), "{}", app.id);
                assert!(release.repo.split('/').all(safe), "{}", app.id);
                assert!(release.preview.iter().all(|tag| safe(tag)), "{}", app.id);
                let files = [
                    &release.deb,
                    &release.rpm,
                    &release.pacman,
                    &release.flatpak,
                    &release.appimage,
                ];
                let others = [&release.exe, &release.dmg_arm, &release.dmg_intel];
                for file in files.into_iter().chain(others).flatten() {
                    assert!(file.matches('*').count() <= 1, "{file}");
                    assert!(safe(&file.replace('*', "1")), "{file}");
                }
            }
            for id in app.flatpak.iter().chain(&app.winget) {
                assert!(id.contains('.'), "{}: {id}", app.id);
            }
        }
    }

    #[test]
    fn a_package_may_be_kept_in_another_one() {
        let office = desktop().app("libreoffice").unwrap();
        let package = office.package(System::Debian).unwrap();
        assert_eq!(package.install(), "libreoffice");
        assert!(package.is("libreoffice-common") && package.is("libreoffice"));
        assert!(!package.is("libreoffice-calc"));
        assert_eq!(office.package(System::OpenSuse), None);
    }
}
