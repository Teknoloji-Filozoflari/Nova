//! Mağaza uygulamalarının winget ve Termux paketleri.

use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Packages {
    winget: BTreeMap<String, String>,
    pkg: BTreeMap<String, String>,
}

impl Packages {
    /// Uygulamanın winget kimliği.
    pub fn winget(&self, app: &str) -> Option<&str> {
        self.winget.get(app).map(String::as_str)
    }

    /// Uygulamanın Termux paketi.
    pub fn pkg(&self, app: &str) -> Option<&str> {
        self.pkg.get(app).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use crate::content::packages;
    use crate::store::loader::load_builtin_store;

    #[test]
    fn every_name_belongs_to_an_app() {
        let store = load_builtin_store().unwrap();
        let packages = packages();
        assert!(!packages.winget.is_empty() && !packages.pkg.is_empty());
        for id in packages.winget.keys().chain(packages.pkg.keys()) {
            assert!(store.get_by_id(id).is_some(), "{id} mağazada yok");
        }
    }

    /// Adlar komuta yazılır: boşluk ya da seçenek gibi okunacak ad olamaz.
    #[test]
    fn names_are_single_words() {
        let packages = packages();
        let safe = |name: &str| {
            let mut letters = name.chars();
            letters.next().is_some_and(|c| c.is_ascii_alphanumeric())
                && letters.all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
        };
        for name in packages.winget.values() {
            assert!(safe(name) && name.contains('.'), "{name}");
        }
        for name in packages.pkg.values() {
            assert!(safe(name) && *name == name.to_lowercase(), "{name}");
        }
    }
}
