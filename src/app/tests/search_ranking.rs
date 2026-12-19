//! Arama sonuçlarının sırası: en iyi eşleşme üstte.
//!
//! Sıra: ad ya da komut aynen sorgu, adla başlayan, adın bir kelimesiyle
//! başlayan, adın içinde geçen; sonra kategori, açıklama ve (Mağaza'da)
//! kaynak deposu. Aynı düzeydekiler katalog sırasını korur.

use super::*;
use crate::config::ToolEntry;

/// Verilen alanlarla bir katalog girdisi.
fn tool(id: &str, name: &str, category: &str, description: &str) -> ToolEntry {
    ToolEntry {
        id: id.into(),
        name: name.into(),
        executable: id.into(),
        category: category.into(),
        description: description.into(),
        ..ToolEntry::default()
    }
}

/// Yalnızca verilen araçları içeren, hepsi kurulu görünen uygulama.
fn app_with_tools(tools: &[ToolEntry]) -> App {
    let entries = tools
        .iter()
        .map(crate::catalog::catalog_entry_from_tool)
        .collect::<Result<Vec<_>, _>>()
        .expect("giriş dönüştürülemedi");
    let catalog = Catalog::from_entries(entries).expect("katalog oluşturulamadı");
    let mut app = App::new(catalog);
    app.update_provider = fake_nova_provider_no_release();
    // Bu makinede kurulu mağaza uygulamaları kataloğa kendiliğinden eklenir;
    // sonuçlar ortama göre değişmesin diye yalnızca verilen araçlar kalır.
    app.catalog
        .entries_mut()
        .retain(|e| tools.iter().any(|t| t.id == e.id));
    mark_all_installed(&mut app);
    app
}

fn tool_ids(app: &App) -> Vec<String> {
    app.filtered_tools().iter().map(|e| e.id.clone()).collect()
}

fn store_ids(app: &App) -> Vec<String> {
    app.filtered_store_apps()
        .iter()
        .map(|e| e.id.clone())
        .collect()
}

#[test]
fn tool_search_lists_name_matches_before_category_and_description() {
    // Katalog sırası bilerek ters: sıralama olmasa sonuç bu sırada gelirdi.
    let mut app = app_with_tools(&[
        tool(
            "delta",
            "delta",
            "Günlük Terminal Yardımcıları",
            "Git diff'lerini renkli gösterir.",
        ),
        tool(
            "tig",
            "tig",
            "Git ve Geliştirici Araçları",
            "Metin kipinde depo arayüzü.",
        ),
        tool(
            "lazygit",
            "lazygit",
            "Git ve Geliştirici Araçları",
            "Klavye odaklı arayüz.",
        ),
        tool(
            "glab",
            "GitLab CLI",
            "Günlük Terminal Yardımcıları",
            "Depolar için komut satırı.",
        ),
        tool(
            "git",
            "Git",
            "Git ve Geliştirici Araçları",
            "Sürüm denetimi.",
        ),
        tool(
            "htop",
            "htop",
            "Sistem ve Kaynak Kullanımı",
            "Süreç izleyici.",
        ),
    ]);
    app.search_query = "git".into();
    // git: ad aynen sorgu · glab: ad "Git" ile başlıyor · lazygit: adın
    // içinde · tig: kategori · delta: yalnızca açıklama · htop: eşleşmez.
    assert_eq!(tool_ids(&app), ["git", "glab", "lazygit", "tig", "delta"]);
}

#[test]
fn tool_search_prefers_a_word_start_over_a_match_inside_a_word() {
    let mut app = app_with_tools(&[
        tool("eclipse", "Eclipse", "Özel Araçlar", "Geliştirme ortamı."),
        tool(
            "gh",
            "GitHub CLI (gh)",
            "Özel Araçlar",
            "Depolar için komut satırı.",
        ),
    ]);
    // "cli" iki adda da geçer; GitHub CLI'da bir kelimenin başı.
    app.search_query = "cli".into();
    assert_eq!(tool_ids(&app), ["gh", "eclipse"]);
    // Komut adı aynen sorguysa ad bir kelimenin ortasında olsa bile en üstte.
    app.search_query = "gh".into();
    assert_eq!(tool_ids(&app), ["gh"]);
}

#[test]
fn tool_search_selection_starts_on_the_best_match() {
    let mut app = app_with_tools(&[
        tool(
            "delta",
            "delta",
            "Özel Araçlar",
            "Git diff'lerini renkli gösterir.",
        ),
        tool(
            "lazygit",
            "lazygit",
            "Özel Araçlar",
            "Klavye odaklı arayüz.",
        ),
    ]);
    app.handle_key(typed('/')).unwrap();
    for c in "git".chars() {
        app.handle_key(typed(c)).unwrap();
    }
    app.handle_key(key(crossterm::event::KeyCode::Enter))
        .unwrap();
    let selected = app.selected_tool().map(|e| e.id.clone());
    assert_eq!(selected.as_deref(), Some("lazygit"));
}

#[test]
fn store_search_puts_the_exact_command_first_even_when_sorted_by_popularity() {
    let mut app = sample_app();
    // "rg" llama.cpp'nin deposunda da geçer (ggml-org) ve llama.cpp daha
    // popülerdir; komutu aynen `rg` olan ripgrep yine de en üstte olmalı.
    app.search_query = "rg".into();
    for popular in [false, true] {
        app.store_sort_popular = popular;
        let ids = store_ids(&app);
        assert_eq!(
            ids.first().map(String::as_str),
            Some("ripgrep"),
            "popüler={popular}: {ids:?}"
        );
        assert!(
            ids.iter().any(|id| id == "llama-cpp"),
            "depo yolu da aranır: {ids:?}"
        );
    }
}

#[test]
fn store_search_sorts_each_relevance_level_by_popularity() {
    let mut app = sample_app();
    // "git" ile başlayan adlar (gitui, GitHub CLI…) önce gelir; o grubun
    // içinde popülerlik sıralar, sonra adın içinde geçenler (lazygit) gelir.
    app.search_query = "git".into();
    app.store_sort_popular = true;
    let apps = app.filtered_store_apps();
    let pos = |id: &str| {
        apps.iter()
            .position(|e| e.id == id)
            .unwrap_or_else(|| panic!("{id} sonuçlarda yok"))
    };
    assert!(pos("gitui") < pos("lazygit"), "ad başı, içerikten önce");
    assert!(pos("lazygit") < pos("tig"), "ad, kategoriden önce");
    // lazygit tig'den çok daha popüler; yine de ad eşleşmesi önce.
    let prefix: Vec<&StoreEntry> = apps
        .iter()
        .copied()
        .filter(|e| e.name.to_lowercase().starts_with("git"))
        .collect();
    assert!(prefix.len() >= 2, "{prefix:?}");
    assert!(
        prefix
            .windows(2)
            .all(|w| w[0].popularity() >= w[1].popularity()),
        "aynı düzeyde popüler olan önce: {:?}",
        prefix.iter().map(|e| &e.id).collect::<Vec<_>>()
    );
}
