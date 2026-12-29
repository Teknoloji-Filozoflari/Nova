//! Açılışta başlayanların kısa açıklamaları.

use super::Text;
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Startup {
    services: Vec<Service>,
    apps: Vec<App>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Service {
    names: Vec<String>,
    about: Text,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct App {
    names: Vec<String>,
    off: Text,
}

impl Startup {
    /// Servisin ne işe yaradığı. Adında sürümü de yazabilir: "php8.5-fpm".
    pub fn service(&self, name: &str) -> Option<&Text> {
        let named = |name: &str| {
            let mut services = self.services.iter();
            let found = services.find(|service| service.names.iter().any(|known| known == name));
            found.map(|service| &service.about)
        };
        let plain = name.replace(|letter: char| letter.is_ascii_digit() || letter == '.', "");
        named(name).or_else(|| named(plain.trim_end_matches('-')))
    }

    /// Bu program kapanınca ne olur?
    pub fn when_off(&self, name: &str) -> Option<&Text> {
        let name = name.to_lowercase();
        let mut apps = self.apps.iter();
        let found = apps.find(|app| app.names.iter().any(|known| name.contains(known.as_str())));
        found.map(|app| &app.off)
    }
}

#[cfg(test)]
mod tests {
    use crate::content::startup;
    use std::collections::BTreeSet;

    #[test]
    fn texts_are_short_and_in_two_languages() {
        let all = startup();
        let mut seen = BTreeSet::new();
        for service in &all.services {
            for name in &service.names {
                assert!(seen.insert(name), "{name} iki kez");
            }
        }
        let abouts = all
            .services
            .iter()
            .map(|service| (&service.about, 44, false));
        let offs = all.apps.iter().map(|app| (&app.off, 120, true));
        for (text, most, sentence) in abouts.chain(offs) {
            for said in [text.tr.as_deref(), text.en.as_deref()] {
                let said = said.unwrap_or_else(|| panic!("{text:?}: çevirisi yok"));
                assert!(said.chars().count() <= most, "{said}");
                assert_eq!(said.ends_with('.'), sentence, "{said}");
                assert!(!said.contains('\''), "{said}");
            }
        }
        for name in all.apps.iter().flat_map(|app| &app.names) {
            assert_eq!(*name, name.to_lowercase());
        }
        assert!(all.when_off("Microsoft OneDrive").is_some());
        assert!(all.service("nginx").is_some() && all.service("ssh").is_none());
        // Dağıtım sürümü adın içine yazar.
        for name in [
            "php8.5-fpm",
            "php-fpm",
            "postgresql-17",
            "tomcat10",
            "fail2ban",
        ] {
            assert!(all.service(name).is_some(), "{name}");
        }
        for name in ["lvm2-monitor", "udisks2", "grub2-common", "8"] {
            assert!(all.service(name).is_none(), "{name}");
        }
    }
}
