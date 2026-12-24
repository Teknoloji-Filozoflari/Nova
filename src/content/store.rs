//! Mağaza sayfalarının sade metinleri ve sıraları.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::Text;
use crate::machine::Role;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoreText {
    #[serde(default)]
    apps: BTreeMap<String, Text>,
    #[serde(default)]
    kinds: BTreeMap<String, Text>,
    #[serde(default)]
    sets: BTreeMap<String, Text>,
    #[serde(default)]
    set_names: BTreeMap<String, Text>,
    #[serde(default)]
    server: Order,
    #[serde(default)]
    desktop: Order,
}

/// Makinenin işine göre sıralar.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Order {
    kinds: Vec<String>,
    suggested: Vec<String>,
    sets_first: Vec<String>,
}

impl StoreText {
    /// Uygulama ne işe yarar, tek cümle.
    pub fn app(&self, id: &str) -> Option<&Text> {
        self.apps.get(id)
    }

    /// Türün içinde ne var?
    pub fn kind(&self, category: &str) -> Option<&Text> {
        self.kinds.get(category)
    }

    /// Türlerin sırası: sunucuda önce sistem, masaüstünde önce günlük işler.
    pub fn kinds(&self, role: Role) -> &[String] {
        &self.order(role).kinds
    }

    /// Nova'nın bu makine için seçtikleri.
    pub fn suggested(&self, role: Role) -> &[String] {
        &self.order(role).suggested
    }

    /// Hazır set ne işe yarar?
    pub fn set(&self, id: &str) -> Option<&Text> {
        self.sets.get(id)
    }

    /// Hazır setin adı.
    pub fn set_name(&self, id: &str) -> Option<&Text> {
        self.set_names.get(id)
    }

    /// Hazır setlerden bu makinede başa alınanlar.
    pub fn sets_first(&self, role: Role) -> &[String] {
        &self.order(role).sets_first
    }

    fn order(&self, role: Role) -> &Order {
        match role {
            Role::Server => &self.server,
            Role::Desktop => &self.desktop,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{assert_plain, store};
    use crate::store::loader::load_builtin_store;
    use crate::store::STORE_CATEGORIES;

    #[test]
    fn every_app_is_explained_in_plain_words() {
        let catalogue = load_builtin_store().unwrap();
        let missing: Vec<&str> = catalogue
            .entries()
            .iter()
            .map(|entry| entry.id.as_str())
            .filter(|id| store().app(id).is_none())
            .collect();
        assert!(
            missing.is_empty(),
            "{} uygulamanın assets/content/store.toml içinde metni yok: {missing:?}",
            missing.len()
        );
    }

    #[test]
    fn every_app_text_belongs_to_a_catalogue_entry() {
        let catalogue = load_builtin_store().unwrap();
        for (id, text) in &store().apps {
            assert!(catalogue.get_by_id(id).is_some(), "katalogda yok: {id}");
            assert_plain(id, text);
        }
    }

    #[test]
    fn every_kind_is_explained_and_listed_once_in_each_order() {
        for kind in STORE_CATEGORIES {
            assert_plain(kind, store().kind(kind).expect(kind));
        }
        for role in [Role::Server, Role::Desktop] {
            let mut order: Vec<&str> = store().kinds(role).iter().map(String::as_str).collect();
            order.sort_unstable();
            let mut all = STORE_CATEGORIES.to_vec();
            all.sort_unstable();
            assert_eq!(order, all);
        }
        assert_eq!(store().kinds(Role::Server)[0], "Sistem");
        assert_eq!(store().kinds(Role::Desktop)[0], "Günlük");
    }

    #[test]
    fn suggested_apps_exist_and_have_a_text() {
        let catalogue = load_builtin_store().unwrap();
        for role in [Role::Server, Role::Desktop] {
            assert_eq!(store().suggested(role).len(), 6);
            for id in store().suggested(role) {
                assert!(catalogue.get_by_id(id).is_some(), "katalogda yok: {id}");
                assert!(store().app(id).is_some(), "metni yok: {id}");
            }
        }
        assert!(store().suggested(Role::Server).contains(&"fail2ban".into()));
    }

    #[test]
    fn every_set_is_explained() {
        let catalogue = load_builtin_store().unwrap();
        for set in catalogue.profiles() {
            assert_plain(&set.id, store().set(&set.id).expect(&set.id));
            let name = store().set_name(&set.id).expect(&set.id);
            assert_plain(&set.id, name);
            assert_eq!(name.pick("tr"), set.name);
        }
        for role in [Role::Server, Role::Desktop] {
            for id in store().sets_first(role) {
                assert!(catalogue.profiles().iter().any(|set| &set.id == id));
            }
        }
        assert_eq!(store().sets_first(Role::Server)[0], "sistem");
    }

    #[test]
    fn an_unknown_app_has_no_text() {
        assert!(store().app("katalogda-olmayan").is_none());
        assert_eq!(
            store().app("htop").unwrap().pick("tr"),
            "Çalışan programları izle, durdur"
        );
        assert_eq!(
            store().app("htop").unwrap().pick("ru"),
            store().app("htop").unwrap().pick("en")
        );
    }
}
