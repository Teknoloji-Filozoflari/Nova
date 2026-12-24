//! Nova'nın kendi araç listesinin sayfalarda görünen metinleri.
//!
//! `assets/catalog/` Türkçedir ve kullanıcı oradaki her alanı
//! `config.toml` ile değiştirebilir. Bu yüzden İngilizcesi kimlikle değil,
//! Türkçe metnin kendisiyle bulunur: kullanıcının yazdığı metne dokunulmaz.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::Text;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolText {
    #[serde(default)]
    notes: BTreeMap<String, Text>,
    #[serde(default)]
    texts: Vec<Text>,
}

impl ToolText {
    /// Mağazada olmayan araç ne işe yarar? Listedeki açıklamasının sadesi.
    pub fn note(&self, description: &str) -> Option<&Text> {
        self.notes.get(description)
    }

    /// Listedeki Türkçe metnin öbür dildeki karşılığı; yoksa metnin kendisi.
    pub fn pick<'a>(&'a self, text: &'a str, lang: &str) -> &'a str {
        match self.known(text) {
            Some(known) if lang != "tr" => known.pick(lang),
            _ => text,
        }
    }

    fn known(&self, text: &str) -> Option<&Text> {
        let texts = &mut self.texts.iter();
        texts.find(|known| known.tr.as_deref().map(str::trim) == Some(text.trim()))
    }
}

#[cfg(test)]
mod tests {
    use crate::catalog::loader::builtin_catalog;
    use crate::config::LaunchKind;
    use crate::content::{assert_plain, tools};

    /// Sayfada arayüzün kendi diliyle yazılan açılış yolları.
    const SHARED_WAYS: [&str; 3] = ["resume", "logout", "help"];

    #[test]
    fn every_text_of_the_own_tools_has_an_english_one() {
        let store = crate::store::loader::load_builtin_store().unwrap();
        let mut missing = Vec::new();
        for tool in builtin_catalog().unwrap() {
            let mut texts = vec![tool.help_text.as_deref(), tool.info_text.as_deref()];
            for way in &tool.actions {
                let shared = SHARED_WAYS.contains(&way.id.as_str())
                    || (way.id == "open" && way.label == "Aç");
                texts.push((!shared).then_some(way.label.as_str()));
            }
            let own_line = tool.launch_kind == LaunchKind::CustomCommand;
            let in_store = store
                .entries()
                .iter()
                .any(|app| app.id == tool.id || (app.executable == tool.executable && !own_line));
            if !in_store {
                let own_name = !tool.name.is_ascii();
                texts.push(own_name.then_some(tool.name.as_str()));
                if tools().note(&tool.description).is_none() {
                    missing.push(tool.description.clone());
                }
            }
            let texts = texts.into_iter().flatten();
            missing.extend(
                texts
                    .filter(|text| tools().known(text).is_none())
                    .map(String::from),
            );
        }
        assert!(missing.is_empty(), "{}", missing.join("\n---\n"));
    }

    #[test]
    fn notes_are_plain_and_short() {
        for (id, note) in &tools().notes {
            assert_plain(id, note);
        }
    }

    #[test]
    fn a_text_of_the_user_is_left_alone() {
        assert_eq!(tools().pick("Dallar", "en"), "Branches");
        assert_eq!(tools().pick("Dallar", "tr"), "Dallar");
        assert_eq!(tools().pick("Benim dallarım", "en"), "Benim dallarım");
    }
}
