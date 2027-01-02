//! Yedekleme ve taşıma: `nova export` / `nova import`.
//!
//! Dışa aktarılan dosya, başka bir makinede (ya da bir dotfiles deposunda)
//! saklanmak için yazılır: insan okunur TOML, kararlı sıra, makineye özgü
//! olmayan içerik. Ev dizini altındaki yollar `~/…` olarak yazılır ve içe
//! aktarırken yeni makinenin ev dizinine açılır.
//!
//! **Taşınanlar:** kurulu uygulamaların kimlikleri ve sürümü sabit olanlar,
//! favori araçlar ve banka komutları, kopya kâğıdı, gizlenen
//! araçlar, proje dizinleri, Nova içinde eklenen özel araçlar ve tercihler
//! (terminal, çalışma dizini, tema, dil, varsayılan uygulamalar, geçmiş
//! sınırı, taslak gizleme, Komut Rehberi seviyesi).
//!
//! **Taşınmayanlar:** başlatma geçmişi ve Nova'nın yaptığı değişiklikler
//! (makinenin günlüğüdür), sunucu güvenlik checklist ilerlemesi (o makinenin
//! durumudur), panel boyutları (ekrana özgüdür) ve `config.toml` (kullanıcının kendi dosyasıdır; olduğu
//! gibi kopyalanabilir).
//!
//! İçe aktarma **birleştirir**: favoriler, gizlenenler ve proje dizinleri
//! eklenir, hiçbiri silinmez. Aynı kimlikli özel araç ve dosyada bulunan
//! tercihler dosyadakiyle değişir; dosyada olmayan tercihe dokunulmaz.
//! Yazmadan önce mevcut `state.toml` yanına yedeklenir.
//!
//! İçe aktarma uygulama **kurmaz**: eksikler bekleyenler listesine eklenir,
//! kullanıcı onları Uygulamalarım'daki "Uygulama listeni taşı" sayfasından
//! komutları görerek kurar.

use super::state::{save_state, StateFile};
use super::ToolEntry;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Bu sürümün yazdığı ve okuyabildiği dosya biçimi.
pub const EXPORT_FORMAT: u32 = 1;

/// Dosyanın başına yazılan açıklama.
const HEADER: &str = "# Nova yedeği. Başka bir makinede `nova import <dosya>` ile geri yükle.\n\
# Ev dizini altındaki yollar ~/ ile yazılır; içe aktarırken o makinenin ev\n\
# dizinine açılır. Başlatma geçmişi ve checklist ilerlemesi bu dosyada yok.\n\
# Uygulamalar: Nova'yı aç, Uygulamalarım → Uygulama listeni taşı.\n\n";

/// Dışa aktarılan dosyanın kök yapısı.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NovaExport {
    /// Dosya biçimi ([`EXPORT_FORMAT`]).
    pub format: u32,
    /// Dosyayı yazan Nova sürümü (bilgi amaçlı).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nova_version: Option<String>,
    /// Kopya kâğıdındaki banka komutları (eklenme sırasıyla).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cheat_sheet: Vec<String>,
    /// `config.toml`'da duran ama Nova'da silinen araçlar.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden_tools: BTreeSet<String>,
    /// Favori proje dizinleri (`~/…` biçiminde taşınabilir).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub project_dirs: Vec<String>,
    /// Kurulu uygulamalar: Mağaza kimliği ya da `desktop:<kimlik>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<String>,
    /// Sürümü sabitlenmiş uygulamalar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held_apps: Vec<String>,
    /// Favoriler.
    #[serde(default)]
    pub favorites: ExportFavorites,
    /// Tercihler.
    #[serde(default)]
    pub settings: ExportSettings,
    /// Nova içinde eklenen özel araçlar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_tools: Vec<ToolEntry>,
}

/// Bir makinede kurulu olan uygulamalar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppList {
    pub apps: Vec<String>,
    /// İçlerinden sürümü sabit olanlar.
    pub held: Vec<String>,
}

impl AppList {
    /// Liste elle düzenlenmiş ya da internetten inmiş olabilir: kimliğe
    /// benzemeyen ve tekrarlanan satırlar atılır.
    fn clean(ids: Vec<String>) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let fits = |id: &String| {
            let plain = |c: char| c.is_ascii_alphanumeric() || "-_.:+".contains(c);
            (1..=100).contains(&id.len()) && id.chars().all(plain)
        };
        let ids = ids.into_iter().filter(fits);
        ids.filter(|id| seen.insert(id.clone())).collect()
    }
}

impl NovaExport {
    /// Dosyadaki uygulama listesi.
    pub fn app_list(&mut self) -> AppList {
        AppList {
            apps: AppList::clean(std::mem::take(&mut self.apps)),
            held: AppList::clean(std::mem::take(&mut self.held_apps)),
        }
    }
}

/// Listeyi bekleyenlere ekler; kaç yeni uygulama ve kaç yeni sabitleme
/// geldiğini döndürür.
pub fn wait_for(state: &mut StateFile, list: AppList) -> (usize, usize) {
    let add = |known: &mut Vec<String>, new: Vec<String>| {
        let before = known.len();
        for id in new {
            if !known.contains(&id) {
                known.push(id);
            }
        }
        known.len() - before
    };
    let apps = add(&mut state.waiting_apps, list.apps);
    (apps, add(&mut state.waiting_holds, list.held))
}

/// Favori araçlar ve banka komutları.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExportFavorites {
    /// Favori araç kimlikleri.
    #[serde(default)]
    pub tools: BTreeSet<String>,
    /// Favori banka komutu kimlikleri.
    #[serde(default)]
    pub commands: BTreeSet<String>,
}

/// Taşınan tercihler; yalnızca ayarlanmış olanlar yazılır.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExportSettings {
    /// Tercih edilen terminal emülatörü.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_terminal: Option<String>,
    /// Varsayılan çalışma dizini (`~/…` biçiminde taşınabilir).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_working_dir: Option<String>,
    /// Başlatma geçmişi sınırı.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recent_limit: Option<usize>,
    /// Arayüz teması.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// Arayüz dili.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Varsayılan AI aracı.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_ai_tool: Option<String>,
    /// Resimler için varsayılan uygulama.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_image_app: Option<String>,
    /// Videolar için varsayılan uygulama.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_video_app: Option<String>,
    /// Komut Rehberi'nde taslak kayıtlar gizlensin mi?
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_command_drafts: Option<bool>,
    /// İlk açılış seviye sorusunun yanıtı (0 yeni, 1 orta, 2 ileri).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands_level: Option<u8>,
}

/// Ev dizini altındaki yolu `~/…` biçimine çevirir; değilse olduğu gibi.
fn portable_path(path: &str, home: Option<&Path>) -> String {
    let Some(home) = home else {
        return path.to_string();
    };
    match Path::new(path).strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.to_string_lossy()),
        Err(_) => path.to_string(),
    }
}

/// `~` ve `~/…` yollarını bu makinenin ev dizinine açar.
fn local_path(path: &str, home: Option<&Path>) -> Option<PathBuf> {
    if path == "~" {
        return home.map(Path::to_path_buf);
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return home.map(|h| h.join(rest));
    }
    Some(PathBuf::from(path))
}

/// Durumdan dışa aktarılacak içeriği çıkarır.
pub fn export_from_state(state: &StateFile, list: AppList, home: Option<&Path>) -> NovaExport {
    let prefs = &state.prefs;
    NovaExport {
        format: EXPORT_FORMAT,
        nova_version: Some(env!("CARGO_PKG_VERSION").to_string()),
        cheat_sheet: state.cheat_sheet.clone(),
        hidden_tools: state.hidden_tools.clone(),
        project_dirs: state
            .project_dirs
            .iter()
            .map(|p| portable_path(p, home))
            .collect(),
        apps: list.apps,
        held_apps: list.held,
        favorites: ExportFavorites {
            tools: state.favorites.clone(),
            commands: state.command_favorites.clone(),
        },
        settings: ExportSettings {
            preferred_terminal: prefs.preferred_terminal.clone(),
            default_working_dir: prefs
                .default_working_dir
                .as_deref()
                .map(|p| portable_path(p, home)),
            recent_limit: prefs.recent_limit_value,
            theme: prefs.theme.clone(),
            language: prefs.language.clone(),
            default_ai_tool: prefs.default_ai_tool.clone(),
            default_image_app: prefs.default_image_app.clone(),
            default_video_app: prefs.default_video_app.clone(),
            hide_command_drafts: prefs.hide_command_drafts.then_some(true),
            commands_level: state.commands_level,
        },
        custom_tools: state.custom_tools.clone(),
    }
}

/// Dışa aktarılacak içeriği açıklamalı TOML metnine çevirir.
pub fn export_to_toml(export: &NovaExport) -> Result<String, String> {
    let body =
        toml::to_string_pretty(export).map_err(|e| format!("Yedek TOML'a çevrilemedi: {e}"))?;
    Ok(format!("{HEADER}{body}"))
}

/// Yedek dosyasının metnini okur ve biçimini denetler.
pub fn parse_export(text: &str) -> Result<NovaExport, String> {
    let export: NovaExport =
        toml::from_str(text).map_err(|e| format!("Yedek dosyası okunamadı: {e}"))?;
    if export.format == 0 {
        return Err("Bu bir Nova yedeği değil: 'format' alanı yok.".into());
    }
    if export.format > EXPORT_FORMAT {
        return Err(format!(
            "Bu yedek daha yeni bir Nova ile yazılmış (biçim {}; bu sürüm {}'e kadar okur). \
             Önce Nova'yı güncelle.",
            export.format, EXPORT_FORMAT
        ));
    }
    Ok(export)
}

/// İçe aktarmanın sonucu: ne eklendi, ne değişti, ne atlandı.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Kurulmayı bekleyenlere eklenen uygulama sayısı.
    pub apps: usize,
    /// Kurulunca sürümü sabitlenecek yeni uygulama sayısı.
    pub holds: usize,
    /// Yeni eklenen favori araç sayısı.
    pub favorite_tools: usize,
    /// Yeni eklenen favori komut sayısı.
    pub favorite_commands: usize,
    /// Kopya kâğıdına eklenen komut sayısı.
    pub cheat_sheet: usize,
    /// Yeni gizlenen araç sayısı.
    pub hidden_tools: usize,
    /// Eklenen proje dizinleri.
    pub project_dirs: Vec<String>,
    /// Eklenen özel araçlar (kimlik, komut).
    pub tools_added: Vec<(String, String)>,
    /// Dosyadakiyle değiştirilen özel araçlar (kimlik, komut).
    pub tools_replaced: Vec<(String, String)>,
    /// Değişen tercihlerin adları.
    pub settings: Vec<&'static str>,
    /// Atlananlar ve nedenleri.
    pub skipped: Vec<String>,
}

impl ImportReport {
    /// Hiçbir şey değişmedi mi?
    pub fn is_empty(&self) -> bool {
        self.apps == 0
            && self.holds == 0
            && self.favorite_tools == 0
            && self.favorite_commands == 0
            && self.cheat_sheet == 0
            && self.hidden_tools == 0
            && self.project_dirs.is_empty()
            && self.tools_added.is_empty()
            && self.tools_replaced.is_empty()
            && self.settings.is_empty()
    }

    /// Kullanıcıya basılacak satırlar.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let count = |n: usize, what: &str, lines: &mut Vec<String>| {
            if n > 0 {
                lines.push(format!("+ {n} {what}"));
            }
        };
        count(self.apps, "uygulama listeye alındı", &mut lines);
        count(self.holds, "sürümü sabitlenecek uygulama", &mut lines);
        count(self.favorite_tools, "favori araç", &mut lines);
        count(self.favorite_commands, "favori komut", &mut lines);
        count(self.cheat_sheet, "kopya kâğıdı komutu", &mut lines);
        count(self.hidden_tools, "gizlenen araç", &mut lines);
        for dir in &self.project_dirs {
            lines.push(format!("+ proje dizini: {dir}"));
        }
        for (id, cmd) in &self.tools_added {
            lines.push(format!("+ özel araç: {id} ({cmd})"));
        }
        for (id, cmd) in &self.tools_replaced {
            lines.push(format!("~ özel araç değişti: {id} ({cmd})"));
        }
        if !self.settings.is_empty() {
            lines.push(format!("~ tercihler: {}", self.settings.join(", ")));
        }
        for skip in &self.skipped {
            lines.push(format!("- atlandı: {skip}"));
        }
        lines
    }
}

/// Dosyadaki bir tercihi durumdakiyle karşılaştırıp yazar.
fn set_pref<T: PartialEq>(
    target: &mut Option<T>,
    value: Option<T>,
    name: &'static str,
    changed: &mut Vec<&'static str>,
) {
    if let Some(value) = value {
        if target.as_ref() != Some(&value) {
            *target = Some(value);
            changed.push(name);
        }
    }
}

/// Komutun gösterim biçimi (rapor için).
fn tool_command(tool: &ToolEntry) -> String {
    std::iter::once(tool.executable.as_str())
        .chain(tool.args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Yedeği duruma birleştirir; neyin değiştiğini döndürür.
pub fn apply_import(
    state: &mut StateFile,
    mut export: NovaExport,
    home: Option<&Path>,
) -> ImportReport {
    let (apps, holds) = wait_for(state, export.app_list());
    let mut report = ImportReport {
        apps,
        holds,
        ..Default::default()
    };

    for id in export.favorites.tools {
        if state.favorites.insert(id) {
            report.favorite_tools += 1;
        }
    }
    for id in export.favorites.commands {
        if state.command_favorites.insert(id) {
            report.favorite_commands += 1;
        }
    }
    for id in export.cheat_sheet {
        if !state.cheat_sheet.contains(&id) {
            state.cheat_sheet.push(id);
            report.cheat_sheet += 1;
        }
    }
    for id in export.hidden_tools {
        if state.hidden_tools.insert(id) {
            report.hidden_tools += 1;
        }
    }
    for raw in export.project_dirs {
        let Some(path) = local_path(&raw, home) else {
            report
                .skipped
                .push(format!("proje dizini {raw} (ev dizini bulunamadı)"));
            continue;
        };
        if !path.is_dir() {
            report
                .skipped
                .push(format!("proje dizini {} (bu makinede yok)", path.display()));
            continue;
        }
        let path = path.to_string_lossy().to_string();
        if !state.project_dirs.contains(&path) {
            state.project_dirs.push(path.clone());
            report.project_dirs.push(path);
        }
    }

    for tool in export.custom_tools {
        if tool.id.trim().is_empty() || tool.executable.trim().is_empty() {
            report.skipped.push(format!(
                "özel araç '{}' (kimlik ya da komut boş)",
                if tool.id.is_empty() { "?" } else { &tool.id }
            ));
            continue;
        }
        let cmd = tool_command(&tool);
        match state.custom_tools.iter_mut().find(|t| t.id == tool.id) {
            Some(existing) if *existing == tool => {}
            Some(existing) => {
                report.tools_replaced.push((tool.id.clone(), cmd));
                *existing = tool;
            }
            None => {
                report.tools_added.push((tool.id.clone(), cmd));
                state.custom_tools.push(tool);
            }
        }
    }

    let s = export.settings;
    let prefs = &mut state.prefs;
    let changed = &mut report.settings;
    set_pref(
        &mut prefs.preferred_terminal,
        s.preferred_terminal,
        "terminal",
        changed,
    );
    if let Some(raw) = s.default_working_dir {
        match local_path(&raw, home).filter(|p| p.is_dir()) {
            Some(path) => set_pref(
                &mut prefs.default_working_dir,
                Some(path.to_string_lossy().to_string()),
                "çalışma dizini",
                changed,
            ),
            None => report
                .skipped
                .push(format!("varsayılan çalışma dizini {raw} (bu makinede yok)")),
        }
    }
    set_pref(
        &mut prefs.recent_limit_value,
        s.recent_limit,
        "geçmiş sınırı",
        changed,
    );
    set_pref(&mut prefs.theme, s.theme, "tema", changed);
    set_pref(&mut prefs.language, s.language, "dil", changed);
    set_pref(
        &mut prefs.default_ai_tool,
        s.default_ai_tool,
        "varsayılan AI",
        changed,
    );
    set_pref(
        &mut prefs.default_image_app,
        s.default_image_app,
        "resim uygulaması",
        changed,
    );
    set_pref(
        &mut prefs.default_video_app,
        s.default_video_app,
        "video uygulaması",
        changed,
    );
    if let Some(hide) = s.hide_command_drafts {
        if prefs.hide_command_drafts != hide {
            prefs.hide_command_drafts = hide;
            changed.push("taslak gizleme");
        }
    }
    if s.commands_level.is_some() {
        set_pref(
            &mut state.commands_level,
            s.commands_level,
            "Komut Rehberi seviyesi",
            changed,
        );
        // Seviye bilindiğine göre ilk açılış sorusu yeniden sorulmaz.
        state.onboarding_done = true;
    }
    report
}

/// `state.toml`'u okur; yoksa boş durum. Bozuksa dosyaya **dokunmadan**
/// hata döner (Nova'nın kendisi açılışta bozuk dosyayı yedekleyip boş
/// başlar; dışa/içe aktarma bunu kullanıcının haberi olmadan yapmamalı).
pub fn read_state(path: &Path) -> Result<(StateFile, bool), String> {
    match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map(|s| (s, true)).map_err(|e| {
            format!(
                "'{}' okunamadı ({e}). Dosyayı düzelt ya da Nova'yı bir kez açıp \
                 yedeklemesine izin ver; hiçbir şey yazılmadı.",
                path.display()
            )
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((StateFile::default(), false)),
        Err(e) => Err(format!("'{}' okunamadı: {e}", path.display())),
    }
}

/// `nova export`: durumu okur, yedeği `output`a (yoksa standart çıktıya)
/// yazar. Var olan dosyanın üzerine yalnızca `force` ile yazılır. `list`,
/// kurulu uygulamalara bakar; yalnızca yedek gerçekten yazılacaksa çağrılır.
pub fn run_export(
    state_path: &Path,
    output: Option<&Path>,
    force: bool,
    home: Option<&Path>,
    list: &mut dyn FnMut() -> AppList,
) -> Result<Option<String>, String> {
    let (state, _) = read_state(state_path)?;
    if let Some(output) = output.filter(|output| output.exists() && !force) {
        return Err(format!(
            "'{}' zaten var; üzerine yazmak için --force ekle.",
            output.display()
        ));
    }
    let text = export_to_toml(&export_from_state(&state, list(), home))?;
    let Some(output) = output else {
        return Ok(Some(text));
    };
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .map_err(|e| format!("'{}' dizini oluşturulamadı: {e}", parent.display()))?;
    }
    fs::write(output, text).map_err(|e| format!("'{}' yazılamadı: {e}", output.display()))?;
    Ok(None)
}

/// `nova import` sonucu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOutcome {
    /// Ne değişti.
    pub report: ImportReport,
    /// Yazmadan önce alınan yedeğin yolu (dosya yoksa ya da değişiklik
    /// yoksa `None`).
    pub backup: Option<PathBuf>,
    /// Durum yazıldı mı? (`dry_run` ya da değişiklik yoksa `false`).
    pub written: bool,
}

/// `nova import`: yedeği okur, duruma birleştirir ve yazar.
///
/// `dry_run` ise hiçbir dosyaya dokunulmaz; yalnızca rapor döner. Yazmadan
/// önce mevcut `state.toml` `state.toml.import-yedek-<saniye>` olarak
/// kopyalanır.
pub fn run_import(
    state_path: &Path,
    input: &Path,
    dry_run: bool,
    home: Option<&Path>,
) -> Result<ImportOutcome, String> {
    let text =
        fs::read_to_string(input).map_err(|e| format!("'{}' okunamadı: {e}", input.display()))?;
    let export = parse_export(&text)?;
    let (mut state, existed) = read_state(state_path)?;
    let report = apply_import(&mut state, export, home);
    if dry_run || report.is_empty() {
        return Ok(ImportOutcome {
            report,
            backup: None,
            written: false,
        });
    }
    let backup = if existed {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut name = state_path.as_os_str().to_os_string();
        name.push(format!(".import-yedek-{stamp}"));
        let backup = PathBuf::from(name);
        fs::copy(state_path, &backup)
            .map_err(|e| format!("Mevcut durum yedeklenemedi ({e}); hiçbir şey yazılmadı."))?;
        Some(backup)
    } else {
        None
    };
    save_state(state_path, &state)?;
    Ok(ImportOutcome {
        report,
        backup,
        written: true,
    })
}

/// `nova export` / `nova import` kullanımı.
pub const USAGE: &str = "Kullanım:
  nova export [--force] [DOSYA]   Uygulama listesini, favorileri, özel araçları ve
                                  tercihleri DOSYA'ya yazar (DOSYA yoksa ya da '-'
                                  ise standart çıktıya).
  nova import [--dry-run] DOSYA   DOSYA'daki yedeği birleştirir; --dry-run yalnızca
                                  neyin değişeceğini gösterir. Uygulama kurmaz:
                                  onları Nova'da, Uygulamalarım sayfasından kurarsın.";

/// Komut satırından okunan yedekleme komutu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferCommand {
    /// `nova export`.
    Export {
        /// Hedef dosya; `None` standart çıktı.
        output: Option<PathBuf>,
        /// Var olan dosyanın üzerine yaz.
        force: bool,
    },
    /// `nova import`.
    Import {
        /// Okunacak yedek.
        input: PathBuf,
        /// Yalnızca göster, yazma.
        dry_run: bool,
    },
    /// `--help`.
    Help,
}

/// Argümanlar (`nova`'dan sonrakiler) bir yedekleme komutu mu?
///
/// İlk argüman `export` ya da `import` değilse `None`: Nova arayüzü açılır.
pub fn parse_args(args: &[std::ffi::OsString]) -> Option<Result<TransferCommand, String>> {
    let (first, rest) = args.split_first()?;
    let is_export = match first.to_str() {
        Some("export") => true,
        Some("import") => false,
        _ => return None,
    };
    let mut flag = false;
    let mut path: Option<PathBuf> = None;
    for arg in rest {
        match arg.to_str() {
            Some("-h" | "--help") => return Some(Ok(TransferCommand::Help)),
            Some("--force") if is_export => flag = true,
            Some("--dry-run") if !is_export => flag = true,
            Some(a) if a.starts_with("--") => {
                return Some(Err(format!("Bilinmeyen seçenek: {a}\n\n{USAGE}")));
            }
            _ if path.is_some() => {
                return Some(Err(format!("Fazla argüman.\n\n{USAGE}")));
            }
            _ => path = Some(PathBuf::from(arg)),
        }
    }
    Some(if is_export {
        Ok(TransferCommand::Export {
            output: path.filter(|p| p.as_os_str() != "-"),
            force: flag,
        })
    } else {
        match path {
            Some(input) => Ok(TransferCommand::Import {
                input,
                dry_run: flag,
            }),
            None => Err(format!("İçe aktarılacak dosyayı belirt.\n\n{USAGE}")),
        }
    })
}

/// Komutu çalıştırır; kullanıcıya gidecek metni ve başarıyı döndürür.
///
/// `stdout`, dışa aktarılan TOML ya da içe aktarma özetidir; `Err` metni
/// standart hataya yazılır.
pub fn run_command(
    command: TransferCommand,
    state_path: Option<&Path>,
    home: Option<&Path>,
    list: &mut dyn FnMut() -> AppList,
) -> Result<String, String> {
    let need_state = || {
        state_path
            .ok_or_else(|| "Durum dosyasının yeri belirlenemedi (HOME bulunamadı).".to_string())
    };
    match command {
        TransferCommand::Help => Ok(format!("{USAGE}\n")),
        TransferCommand::Export { output, force } => {
            match run_export(need_state()?, output.as_deref(), force, home, list)? {
                Some(text) => Ok(text),
                None => Ok(format!(
                    "Yedek yazıldı: {}\n",
                    output.as_deref().unwrap_or(Path::new("-")).display()
                )),
            }
        }
        TransferCommand::Import { input, dry_run } => {
            let outcome = run_import(need_state()?, &input, dry_run, home)?;
            let mut out = String::new();
            if outcome.report.is_empty() {
                out.push_str("Değişecek bir şey yok; durum zaten bu yedeği içeriyor.\n");
            }
            for line in outcome.report.lines() {
                out.push_str(&line);
                out.push('\n');
            }
            if dry_run {
                out.push_str("Deneme: hiçbir dosya yazılmadı.\n");
            } else if outcome.written {
                if let Some(backup) = &outcome.backup {
                    out.push_str(&format!("Önceki durum yedeği: {}\n", backup.display()));
                }
                out.push_str(
                    "Durum güncellendi. Nova açıksa kapatıp yeniden aç; açık oturum kapanırken \
                     kendi durumunu yazar.\n",
                );
                if outcome.report.apps > 0 {
                    out.push_str(
                        "Uygulamaları kurmak için: nova → Uygulamalarım → Uygulama listeni taşı\n",
                    );
                } else if outcome.report.holds > 0 {
                    out.push_str(
                        "Sürümleri sabitlemek için: nova → Uygulamalarım → Uygulama listeni taşı\n",
                    );
                }
            }
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::state::{load_state, RecentEntry};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nova-transfer-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn custom_tool(id: &str, exe: &str) -> ToolEntry {
        ToolEntry {
            id: id.into(),
            name: id.into(),
            executable: exe.into(),
            category: "Günlük Terminal Yardımcıları".into(),
            ..ToolEntry::default()
        }
    }

    /// Ev dizini `home` olan, dolu bir durum.
    fn full_state(home: &Path) -> StateFile {
        let mut s = StateFile::default();
        s.favorites.insert("lazygit".into());
        s.command_favorites.insert("tar".into());
        s.cheat_sheet.push("grep".into());
        s.hidden_tools.insert("eski-arac".into());
        s.project_dirs
            .push(home.join("kod/nova").to_string_lossy().to_string());
        s.project_dirs.push("/srv/ortak".into());
        s.custom_tools.push(custom_tool("benim-betik", "betik.sh"));
        s.prefs.theme = Some("karanlık".into());
        s.prefs.language = Some("en".into());
        s.prefs.preferred_terminal = Some("kitty".into());
        s.prefs.default_working_dir = Some(home.join("kod").to_string_lossy().to_string());
        s.prefs.hide_command_drafts = true;
        s.commands_level = Some(2);
        s.onboarding_done = true;
        // Taşınmaması gerekenler.
        s.recents.push(RecentEntry {
            id: "lazygit".into(),
            name: "lazygit".into(),
            at: 1_700_000_000,
            status: Default::default(),
        });
        s.command_checklist
            .insert("server-security-check::local::ssh".into(), "ok".into());
        s
    }

    #[test]
    fn export_carries_preferences_but_not_machine_history() {
        let home = Path::new("/home/eski");
        let text = export_to_toml(&export_from_state(
            &full_state(home),
            AppList::default(),
            Some(home),
        ))
        .unwrap();
        assert!(text.starts_with("# Nova yedeği"), "{text}");
        assert!(text.contains("format = 1"), "{text}");
        assert!(text.contains("lazygit"));
        assert!(text.contains("benim-betik"));
        assert!(text.contains("karanlık"));
        assert!(!text.contains("1700000000"), "geçmiş taşınmamalı:\n{text}");
        assert!(!text.contains("server-security-check"), "{text}");
        assert!(!text.contains("pane_"), "{text}");
    }

    #[test]
    fn export_writes_home_paths_portably() {
        let home = Path::new("/home/eski");
        let export = export_from_state(&full_state(home), AppList::default(), Some(home));
        assert_eq!(export.project_dirs, vec!["~/kod/nova", "/srv/ortak"]);
        assert_eq!(
            export.settings.default_working_dir.as_deref(),
            Some("~/kod")
        );
    }

    #[test]
    fn export_of_empty_state_is_small_and_parses_back() {
        let text = export_to_toml(&export_from_state(
            &StateFile::default(),
            AppList::default(),
            None,
        ))
        .unwrap();
        let parsed = parse_export(&text).unwrap();
        assert_eq!(parsed.format, EXPORT_FORMAT);
        assert!(parsed.custom_tools.is_empty());
        // Ayarlanmamış tercihler dosyaya boş satır olarak bile yazılmaz.
        assert!(!text.contains("theme"), "{text}");
    }

    #[test]
    fn round_trip_restores_everything_exported_on_a_new_machine() {
        let old_home = Path::new("/home/eski");
        let new_home = temp_dir("yeni-ev");
        fs::create_dir_all(new_home.join("kod/nova")).unwrap();
        let text = export_to_toml(&export_from_state(
            &full_state(old_home),
            AppList::default(),
            Some(old_home),
        ))
        .unwrap();

        let mut fresh = StateFile::default();
        let report = apply_import(&mut fresh, parse_export(&text).unwrap(), Some(&new_home));

        assert!(fresh.favorites.contains("lazygit"));
        assert!(fresh.command_favorites.contains("tar"));
        assert_eq!(fresh.cheat_sheet, vec!["grep".to_string()]);
        assert!(fresh.hidden_tools.contains("eski-arac"));
        assert_eq!(
            fresh.project_dirs,
            vec![new_home.join("kod/nova").to_string_lossy().to_string()]
        );
        assert_eq!(
            fresh.custom_tools,
            vec![custom_tool("benim-betik", "betik.sh")]
        );
        assert_eq!(fresh.prefs.theme.as_deref(), Some("karanlık"));
        assert_eq!(fresh.prefs.language.as_deref(), Some("en"));
        assert_eq!(fresh.prefs.preferred_terminal.as_deref(), Some("kitty"));
        assert_eq!(
            fresh.prefs.default_working_dir.as_deref(),
            Some(new_home.join("kod").to_string_lossy().as_ref())
        );
        assert!(fresh.prefs.hide_command_drafts);
        assert_eq!(fresh.commands_level, Some(2));
        assert!(fresh.onboarding_done);
        assert!(fresh.recents.is_empty());
        assert!(fresh.command_checklist.is_empty());
        // Yeni makinede olmayan dizin atlanır ve söylenir.
        assert!(
            report.skipped.iter().any(|s| s.contains("/srv/ortak")),
            "{:?}",
            report.skipped
        );
        let _ = fs::remove_dir_all(&new_home);
    }

    #[test]
    fn import_merges_and_never_removes() {
        let mut state = StateFile::default();
        state.favorites.insert("mevcut".into());
        state.custom_tools.push(custom_tool("yerel", "yerel.sh"));
        let mut export = NovaExport {
            format: 1,
            ..Default::default()
        };
        export.favorites.tools.insert("yeni".into());
        export.favorites.tools.insert("mevcut".into());
        let report = apply_import(&mut state, export, None);
        assert_eq!(report.favorite_tools, 1);
        assert!(state.favorites.contains("mevcut") && state.favorites.contains("yeni"));
        assert_eq!(state.custom_tools.len(), 1, "yerel araç silinmemeli");
    }

    #[test]
    fn import_replaces_same_id_tool_and_reports_its_command() {
        let mut state = StateFile::default();
        state.custom_tools.push(custom_tool("betik", "eski.sh"));
        let export = NovaExport {
            format: 1,
            custom_tools: vec![
                custom_tool("betik", "yeni.sh"),
                custom_tool("ikinci", "iki"),
            ],
            ..Default::default()
        };
        let report = apply_import(&mut state, export, None);
        assert_eq!(state.custom_tools[0].executable, "yeni.sh");
        assert_eq!(
            report.tools_replaced,
            vec![("betik".into(), "yeni.sh".into())]
        );
        assert_eq!(report.tools_added, vec![("ikinci".into(), "iki".into())]);
        let lines = report.lines().join("\n");
        assert!(
            lines.contains("yeni.sh") && lines.contains("iki"),
            "{lines}"
        );
    }

    #[test]
    fn import_skips_tools_without_id_or_command() {
        let mut state = StateFile::default();
        let export = NovaExport {
            format: 1,
            custom_tools: vec![custom_tool("", "x"), custom_tool("bos-komut", " ")],
            ..Default::default()
        };
        let report = apply_import(&mut state, export, None);
        assert!(state.custom_tools.is_empty());
        assert_eq!(report.skipped.len(), 2, "{:?}", report.skipped);
    }

    #[test]
    fn settings_missing_from_file_are_left_alone() {
        let mut state = StateFile::default();
        state.prefs.theme = Some("açık".into());
        state.prefs.language = Some("tr".into());
        let export = NovaExport {
            format: 1,
            settings: ExportSettings {
                language: Some("en".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let report = apply_import(&mut state, export, None);
        assert_eq!(state.prefs.theme.as_deref(), Some("açık"));
        assert_eq!(state.prefs.language.as_deref(), Some("en"));
        assert_eq!(report.settings, vec!["dil"]);
    }

    #[test]
    fn parse_rejects_files_that_are_not_nova_exports() {
        assert!(parse_export("theme = \"x\"\n")
            .unwrap_err()
            .contains("format"));
        assert!(parse_export("bu { toml değil").is_err());
    }

    #[test]
    fn parse_rejects_newer_formats_with_a_hint_to_update() {
        let err = parse_export("format = 99\n").unwrap_err();
        assert!(err.contains("güncelle"), "{err}");
    }

    #[test]
    fn parse_ignores_unknown_fields_from_newer_minor_versions() {
        let parsed = parse_export("format = 1\ngelecek_alan = true\n").unwrap();
        assert_eq!(parsed.format, 1);
    }

    #[test]
    fn run_export_refuses_to_overwrite_without_force() {
        let dir = temp_dir("export");
        let state = dir.join("state.toml");
        save_state(&state, &full_state(&dir)).unwrap();
        let out = dir.join("yedek/nova.toml");

        assert_eq!(
            run_export(&state, Some(&out), false, Some(&dir), &mut AppList::default),
            Ok(None)
        );
        let first = fs::read_to_string(&out).unwrap();
        assert!(first.contains("lazygit"));
        let err =
            run_export(&state, Some(&out), false, Some(&dir), &mut AppList::default).unwrap_err();
        assert!(err.contains("--force"), "{err}");
        assert_eq!(
            run_export(&state, Some(&out), true, Some(&dir), &mut AppList::default),
            Ok(None)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_export_without_output_returns_text() {
        let dir = temp_dir("stdout");
        let text = run_export(
            &dir.join("yok.toml"),
            None,
            false,
            None,
            &mut AppList::default,
        )
        .unwrap()
        .unwrap();
        assert!(text.contains("format = 1"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_import_backs_up_then_writes() {
        let dir = temp_dir("import");
        let state_path = dir.join("state.toml");
        let mut before = StateFile::default();
        before.favorites.insert("mevcut".into());
        save_state(&state_path, &before).unwrap();
        let input = dir.join("nova.toml");
        fs::write(&input, "format = 1\n[favorites]\ntools = [\"yeni\"]\n").unwrap();

        let outcome = run_import(&state_path, &input, false, None).unwrap();
        assert!(outcome.written);
        let backup = outcome.backup.expect("yedek alınmalı");
        assert_eq!(
            load_state(&backup).state.favorites,
            before.favorites,
            "yedek eski durumu taşımalı"
        );
        let after = load_state(&state_path).state;
        assert!(after.favorites.contains("yeni") && after.favorites.contains("mevcut"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_import_dry_run_touches_nothing() {
        let dir = temp_dir("kuru");
        let state_path = dir.join("state.toml");
        save_state(&state_path, &StateFile::default()).unwrap();
        let before = fs::read_to_string(&state_path).unwrap();
        let input = dir.join("nova.toml");
        fs::write(&input, "format = 1\n[favorites]\ntools = [\"yeni\"]\n").unwrap();

        let outcome = run_import(&state_path, &input, true, None).unwrap();
        assert!(!outcome.written && outcome.backup.is_none());
        assert_eq!(outcome.report.favorite_tools, 1);
        assert_eq!(fs::read_to_string(&state_path).unwrap(), before);
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            2,
            "yedek dosyası oluşmamalı"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_import_with_no_changes_writes_nothing() {
        let dir = temp_dir("aynı");
        let state_path = dir.join("state.toml");
        let mut s = StateFile::default();
        s.favorites.insert("a".into());
        save_state(&state_path, &s).unwrap();
        let input = dir.join("nova.toml");
        fs::write(&input, "format = 1\n[favorites]\ntools = [\"a\"]\n").unwrap();
        let outcome = run_import(&state_path, &input, false, None).unwrap();
        assert!(outcome.report.is_empty());
        assert!(!outcome.written && outcome.backup.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_import_refuses_broken_state_instead_of_overwriting_it() {
        let dir = temp_dir("bozuk");
        let state_path = dir.join("state.toml");
        fs::write(&state_path, "bu { bozuk").unwrap();
        let input = dir.join("nova.toml");
        fs::write(&input, "format = 1\n").unwrap();
        assert!(run_import(&state_path, &input, false, None).is_err());
        assert_eq!(
            fs::read_to_string(&state_path).unwrap(),
            "bu { bozuk",
            "bozuk dosya yerinde kalmalı"
        );
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    fn os(args: &[&str]) -> Vec<std::ffi::OsString> {
        args.iter().map(std::ffi::OsString::from).collect()
    }

    #[test]
    fn other_arguments_open_the_interface() {
        assert_eq!(parse_args(&os(&[])), None);
        assert_eq!(parse_args(&os(&["--surum"])), None);
        assert_eq!(parse_args(&os(&["exportx"])), None);
    }

    #[test]
    fn parses_export_and_import_forms() {
        assert_eq!(
            parse_args(&os(&["export"])),
            Some(Ok(TransferCommand::Export {
                output: None,
                force: false
            }))
        );
        assert_eq!(
            parse_args(&os(&["export", "-"])),
            Some(Ok(TransferCommand::Export {
                output: None,
                force: false
            }))
        );
        assert_eq!(
            parse_args(&os(&["export", "--force", "a.toml"])),
            Some(Ok(TransferCommand::Export {
                output: Some("a.toml".into()),
                force: true
            }))
        );
        assert_eq!(
            parse_args(&os(&["import", "a.toml", "--dry-run"])),
            Some(Ok(TransferCommand::Import {
                input: "a.toml".into(),
                dry_run: true
            }))
        );
        assert_eq!(
            parse_args(&os(&["import", "--help"])),
            Some(Ok(TransferCommand::Help))
        );
    }

    #[test]
    fn rejects_missing_file_unknown_flags_and_extra_arguments() {
        assert!(parse_args(&os(&["import"])).unwrap().is_err());
        // Seçenekler komuta özgüdür: içe aktarmada --force yok.
        assert!(parse_args(&os(&["import", "--force", "a"]))
            .unwrap()
            .is_err());
        assert!(parse_args(&os(&["export", "--dry-run"])).unwrap().is_err());
        assert!(parse_args(&os(&["export", "a", "b"])).unwrap().is_err());
    }
}
