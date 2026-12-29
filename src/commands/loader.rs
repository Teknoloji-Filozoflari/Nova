//! Nova-Commands artifact yükleyici.
//!
//! Öncelik: gömülü `assets/commands/{manifest,catalog,search-index}.json`
//! (NOVA_INTEGRATION.md). İsteğe bağlı dosya yolu override testler içindir.

use crate::commands::bank::{
    validate_bank_schema_version, CommandBank, LocalizedString, BANK_KIND,
};
use serde::Deserialize;
use std::path::Path;

pub const MANIFEST_KIND: &str = "nova-commands-manifest";
pub const SEARCH_INDEX_KIND: &str = "nova-commands-search-index";

const EMBEDDED_CATALOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/commands/catalog.json"
));
const EMBEDDED_MANIFEST: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/commands/manifest.json"
));
const EMBEDDED_SEARCH_INDEX: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/commands/search-index.json"
));

#[derive(Debug, Clone, Deserialize)]
pub struct CommandsManifest {
    pub schema_version: u32,
    pub kind: String,
    #[serde(default)]
    pub generated_at: Option<String>,
    pub content_sha256: String,
    #[serde(default)]
    pub command_count: Option<usize>,
    #[serde(default)]
    pub concept_count: Option<usize>,
    #[serde(default)]
    pub task_count: Option<usize>,
    #[serde(default)]
    pub profile_count: Option<usize>,
}

impl CommandsManifest {
    pub fn validate_contract(&self) -> Result<(), String> {
        if self.kind != MANIFEST_KIND {
            return Err(format!(
                "beklenen kind={MANIFEST_KIND}, gelen={}",
                self.kind
            ));
        }
        validate_bank_schema_version(self.schema_version)?;
        if self.content_sha256.len() != 64 {
            return Err("content_sha256 64 hex olmalı".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SearchIndex {
    pub schema_version: u32,
    pub kind: String,
    #[serde(default)]
    pub entry_count: Option<usize>,
    #[serde(default)]
    pub content_sha256: Option<String>,
    #[serde(default)]
    pub entries: Vec<SearchEntry>,
}

/// `search-index` `name`: komutlarda düz string; task/profile'da lokalize map (Faz 9).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum SearchName {
    Text(String),
    Localized(LocalizedString),
}

impl SearchName {
    /// Arama eşleşmesi — düz ad veya `tr`/`en` lokalize metin.
    pub fn matches_query(&self, q: &str, lang: &str) -> bool {
        match self {
            Self::Text(s) => s.to_ascii_lowercase().contains(q),
            Self::Localized(loc) => {
                loc.pick(lang).to_ascii_lowercase().contains(q)
                    || loc
                        .tr
                        .as_ref()
                        .is_some_and(|s| s.to_ascii_lowercase().contains(q))
                    || loc
                        .en
                        .as_ref()
                        .is_some_and(|s| s.to_ascii_lowercase().contains(q))
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SearchEntry {
    #[serde(rename = "type")]
    pub entry_type: String,
    pub id: String,
    #[serde(default)]
    pub name: Option<SearchName>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub risk: Option<String>,
    #[serde(default)]
    pub verification: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl SearchIndex {
    pub fn validate_contract(&self) -> Result<(), String> {
        if self.kind != SEARCH_INDEX_KIND {
            return Err(format!(
                "beklenen kind={SEARCH_INDEX_KIND}, gelen={}",
                self.kind
            ));
        }
        validate_bank_schema_version(self.schema_version)?;
        Ok(())
    }
}

/// Gömülü bankayı yükler ve sözleşme + manifest SHA ile doğrular.
pub fn load_bank() -> Result<CommandBank, String> {
    load_bank_from_str(EMBEDDED_CATALOG, Some(EMBEDDED_MANIFEST))
}

/// Test / dış dosya için.
pub fn load_bank_from_path(catalog: &Path, manifest: Option<&Path>) -> Result<CommandBank, String> {
    let cat = std::fs::read_to_string(catalog)
        .map_err(|e| format!("{} okunamadı: {e}", catalog.display()))?;
    let man = match manifest {
        Some(p) => Some(
            std::fs::read_to_string(p).map_err(|e| format!("{} okunamadı: {e}", p.display()))?,
        ),
        None => None,
    };
    load_bank_from_str(&cat, man.as_deref())
}

pub fn load_bank_from_str(
    catalog_json: &str,
    manifest_json: Option<&str>,
) -> Result<CommandBank, String> {
    let bank: CommandBank =
        serde_json::from_str(catalog_json).map_err(|e| format!("catalog.json parse: {e}"))?;
    bank.validate_contract()?;

    if let Some(mjson) = manifest_json {
        let man = load_manifest_from_str(mjson)?;
        if let Some(ref sha) = bank.content_sha256 {
            if *sha != man.content_sha256 {
                return Err(format!(
                    "catalog content_sha256 ({sha}) ≠ manifest ({})",
                    man.content_sha256
                ));
            }
        }
    }

    // Mağaza kind'ı sızmasın.
    if bank.kind.contains("store") {
        return Err("bank kind mağaza ile karışmış".into());
    }
    debug_assert_eq!(bank.kind, BANK_KIND);
    Ok(bank)
}

pub fn load_manifest() -> Result<CommandsManifest, String> {
    load_manifest_from_str(EMBEDDED_MANIFEST)
}

pub fn load_manifest_from_str(json: &str) -> Result<CommandsManifest, String> {
    let m: CommandsManifest =
        serde_json::from_str(json).map_err(|e| format!("manifest.json parse: {e}"))?;
    m.validate_contract()?;
    Ok(m)
}

pub fn load_search_index() -> Result<SearchIndex, String> {
    load_search_index_from_str(EMBEDDED_SEARCH_INDEX)
}

pub fn load_search_index_from_str(json: &str) -> Result<SearchIndex, String> {
    let idx: SearchIndex =
        serde_json::from_str(json).map_err(|e| format!("search-index.json parse: {e}"))?;
    idx.validate_contract()?;
    Ok(idx)
}

/// Gömülü bankanın `content_sha256` değeri (yoksa `None`).
pub fn embedded_content_sha256() -> Option<String> {
    load_manifest().ok().map(|m| m.content_sha256)
}

/// Açılış yüklemesi: indirilmiş banka (imzalı güvenilen, yoksa imzasız
/// önbellek), ama Nova ile gelen daha yeniyse o. Yoksa Nova güncellendiği
/// hâlde eski bir kopya kullanılır ve yeni konular görünmez.
///
/// Ağ çağrısı **yapmaz**. Uzak yenileme için [`crate::commands::remote`] /
/// [`crate::commands::repo_sync`].
pub fn load_bank_preferring_cache() -> Result<(CommandBank, SearchIndex, String), String> {
    let built_in = load_manifest()?.generated_at;
    let is_current = |bank: &CommandBank| !is_older(&bank.generated_at, &built_in);
    let trusted = crate::commands::remote::load_trusted_bank();
    if let Some(trusted) = trusted.filter(|trusted| is_current(&trusted.bank)) {
        return Ok((
            trusted.bank,
            trusted.search_index,
            format!("imzalı güvenilen ({})", trusted.source),
        ));
    }
    let cached = crate::commands::repo_sync::load_cached_commands_bank().ok();
    if let Some(cached) = cached.filter(|cached| is_current(&cached.bank)) {
        return Ok((
            cached.bank,
            cached.search_index,
            format!("önbellek imzasız ({})", cached.source),
        ));
    }
    let bank = load_bank()?;
    let idx = load_search_index()?;
    Ok((bank, idx, "gömülü assets/commands".into()))
}

/// Bankanın tarihi (`2026-12-09T13:17:27Z`) öbürününkinden eski mi? Tarihi
/// yazmayan banka, yazanlardan eskidir.
fn is_older(saved: &Option<String>, built_in: &Option<String>) -> bool {
    saved < built_in
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::bank::BANK_KIND;

    /// İndirilmiş bankayı bu tarihle saklar, açılışta seçilenin tarihini döner.
    fn chosen_over(date: &str) -> (String, String) {
        let _guard = crate::test_env::lock();
        let dir = std::env::temp_dir().join(format!("nova-banka-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let built_in = load_manifest().unwrap().generated_at.unwrap();
        for (name, text) in [
            ("catalog.json", EMBEDDED_CATALOG),
            ("manifest.json", EMBEDDED_MANIFEST),
            ("search-index.json", EMBEDDED_SEARCH_INDEX),
        ] {
            let text = text.replace(&built_in, date);
            std::fs::write(dir.join(name), text).unwrap();
        }
        let before = std::env::var_os("NOVA_COMMANDS_DIR");
        std::env::set_var("NOVA_COMMANDS_DIR", &dir);
        let chosen = load_bank_preferring_cache();
        match before {
            Some(before) => std::env::set_var("NOVA_COMMANDS_DIR", before),
            None => std::env::remove_var("NOVA_COMMANDS_DIR"),
        }
        let _ = std::fs::remove_dir_all(&dir);
        (chosen.unwrap().0.generated_at.unwrap(), built_in)
    }

    #[test]
    fn an_old_download_does_not_hide_the_bank_that_came_with_nova() {
        let (chosen, built_in) = chosen_over("2026-01-01T00:00:00Z");
        assert_eq!(chosen, built_in);
        let (chosen, _) = chosen_over("2099-01-01T00:00:00Z");
        assert_eq!(chosen, "2099-01-01T00:00:00Z", "yeni indirilen geçerlidir");
    }

    #[test]
    fn embedded_bank_loads_and_matches_manifest() {
        let bank = load_bank().expect("bank");
        let man = load_manifest().expect("manifest");
        assert_eq!(bank.kind, BANK_KIND);
        assert!(
            crate::commands::bank::SUPPORTED_BANK_SCHEMA_VERSIONS.contains(&bank.schema_version),
            "schema {}",
            bank.schema_version
        );
        assert_eq!(bank.schema_version, man.schema_version);
        assert_eq!(
            bank.content_sha256.as_deref(),
            Some(man.content_sha256.as_str())
        );
        assert!(!bank.commands.is_empty());
        assert_eq!(
            bank.command_count.unwrap_or(bank.commands.len()),
            bank.commands.len()
        );
        // Canlı banka schema v2 + beklenen digest (Nova-Commands: 74 günlük Linux komutu (tldr boşluk listesi) @ 92f5356e…).
        assert_eq!(bank.schema_version, 2);
        assert_eq!(
            man.content_sha256,
            "92f5356ee8b6844b489f27268de35a4d69e38318384cce613bbfa5ae0aa0f0da"
        );
        assert_eq!(bank.command_count, Some(422));
        assert_eq!(bank.concept_count, Some(31));
        assert!(
            bank.concepts.iter().any(|c| !c.learning_path.is_empty()
                || !c.command_table.is_empty()
                || !c.safe_exercises.is_empty()),
            "NV-123 topic-guide alanları beklenirdi"
        );
        let software = bank
            .concepts
            .iter()
            .find(|c| c.id == "software")
            .expect("software topic-guide concept");
        assert_eq!(software.format.as_deref(), Some("topic-guide"));
        assert!(!software.subtopics.is_empty());
        assert!(!software.command_table.is_empty());
        assert!(!software.learning_path.is_empty());
        let with_refs = bank
            .commands
            .iter()
            .filter(|c| !c.package_refs.is_empty())
            .count();
        assert!(with_refs > 0, "package_refs beklenirdi");
        // Prefer a multi-distro sample (e.g. git); apk-only rows also carry package_refs.
        let sample = bank
            .commands
            .iter()
            .find(|c| {
                c.package_refs
                    .iter()
                    .any(|r| matches!(r.manager.as_str(), "pacman" | "apt" | "dnf"))
            })
            .expect("pacman/apt/dnf ref");
        let pairs = sample.package_labeled_pairs(true);
        assert!(!pairs.is_empty());
        assert!(
            pairs
                .iter()
                .any(|(l, _)| l.starts_with("arch") || l == "pacman" || l == "apt" || l == "dnf"),
            "{pairs:?}"
        );
        // Faz 8/9: tasks + profiles katalogda; UI bunları tüketir.
        assert_eq!(
            bank.task_count.unwrap_or(bank.tasks.len()),
            bank.tasks.len()
        );
        assert_eq!(
            bank.profile_count.unwrap_or(bank.profiles.len()),
            bank.profiles.len()
        );
        assert!(!bank.tasks.is_empty(), "tasks wire beklenirdi");
        assert!(!bank.profiles.is_empty(), "profiles wire beklenirdi");
        assert!(bank.find_task("show-local-ip").is_some());
        assert!(bank.find_profile("arch-server").is_some());
    }

    #[test]
    fn search_index_is_distinct_kind() {
        let idx = load_search_index().expect("search-index");
        assert_eq!(idx.kind, SEARCH_INDEX_KIND);
        assert_ne!(idx.kind, BANK_KIND);
        assert_ne!(idx.kind, MANIFEST_KIND);
        assert!(!idx.entries.is_empty());
        assert_eq!(idx.schema_version, 2);
        let tasks = idx
            .entries
            .iter()
            .filter(|e| e.entry_type == "task")
            .count();
        let profiles = idx
            .entries
            .iter()
            .filter(|e| e.entry_type == "profile")
            .count();
        assert!(tasks > 0, "Faz 9 task entries beklenirdi");
        assert!(profiles > 0, "Faz 9 profile entries beklenirdi");
        let man = load_manifest().expect("manifest");
        assert_eq!(man.task_count, Some(tasks));
        assert_eq!(man.profile_count, Some(profiles));
        assert!(
            idx.entries.iter().any(|e| {
                e.entry_type == "task" && matches!(e.name, Some(SearchName::Localized(_)))
            }),
            "task name lokalize map olmalı"
        );
    }

    #[test]
    fn rejects_wrong_kind() {
        let bad = r#"{"schema_version":2,"kind":"nova-store-catalog","commands":[]}"#;
        let err = load_bank_from_str(bad, None).unwrap_err();
        assert!(err.contains("nova-commands-bank"), "{err}");
    }

    #[test]
    fn accepts_schema_v1_and_v2_rejects_other() {
        let v1 = r#"{"schema_version":1,"kind":"nova-commands-bank","commands":[],"concepts":[]}"#;
        load_bank_from_str(v1, None).expect("v1 ok");
        let v2 = r#"{"schema_version":2,"kind":"nova-commands-bank","commands":[],"concepts":[]}"#;
        load_bank_from_str(v2, None).expect("v2 ok");
        let v3 = r#"{"schema_version":3,"kind":"nova-commands-bank","commands":[],"concepts":[]}"#;
        let err = load_bank_from_str(v3, None).unwrap_err();
        assert!(err.contains("schema_version"), "{err}");
    }

    #[test]
    fn prefers_package_refs_over_legacy_packages() {
        let json = r#"{
            "schema_version": 2,
            "kind": "nova-commands-bank",
            "commands": [{
                "id": "demo",
                "name": "demo",
                "packages": {"arch": "legacy-pkg", "debian": "legacy-deb"},
                "package_refs": [
                    {"manager": "apt", "package": "ref-apt", "distributions": ["debian"]},
                    {"manager": "pacman", "package": "ref-pacman", "distributions": ["arch"]}
                ]
            }],
            "concepts": []
        }"#;
        let bank = load_bank_from_str(json, None).expect("bank");
        let cmd = &bank.commands[0];
        let pairs = cmd.package_labeled_pairs(true);
        assert_eq!(pairs[0].0, "arch/pacman");
        assert_eq!(pairs[0].1, "ref-pacman");
        assert!(pairs.iter().any(|(l, p)| l == "apt" && p == "ref-apt"));
        assert!(!pairs.iter().any(|(_, p)| p.starts_with("legacy")));
    }
}
