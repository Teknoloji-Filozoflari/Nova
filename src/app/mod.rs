//! Uygulama durumu ve ana döngü modülü.
//! `App` yapısı uygulamanın tüm durumunu tutar ve `run` metodu ile
//! terminal arayüzünün ana döngüsünü sürdürür.

use crate::catalog::{Catalog, CATEGORIES};
use crate::commands::{
    self, bank_categories, CommandBank, CommandsBrowseMode, CommandsSource, LocalCommandsSnapshot,
    SearchIndex,
};
use crate::error::NovaError;
use crate::event::{Event, EventReader};
use crate::file_picker::FilePickerState;
use crate::media_launcher::MediaLauncher;
use crate::store::host::{self, PmUpdatePlan};
use crate::store::manifest::{
    self, ConditionalRelease, ReleaseProvider, ReleaseSource, ResolvedRelease,
};
use crate::store::{Store, StoreEntry, STORE_CATEGORIES};
use crate::ui;
use crate::update::{UpdateCheck, UpdateProvider};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::collections::BTreeMap;
use std::io::Stdout;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

pub mod form;
pub mod hub;
mod learn;
pub mod modal;
pub mod state;

/// Başlatma eyleminin imzası. Testler gerçek terminal açmadan bastırabilir.
pub type LaunchFn = fn(
    &crate::catalog::CatalogEntry,
    &std::path::Path,
    &crate::launcher::LaunchOptions,
) -> Result<crate::launcher::LaunchOutcome, NovaError>;

/// Yapılandırılmış gerçek başlatıcı.
fn real_launch(
    entry: &crate::catalog::CatalogEntry,
    home: &std::path::Path,
    options: &crate::launcher::LaunchOptions,
) -> Result<crate::launcher::LaunchOutcome, NovaError> {
    crate::launcher::launch_with_options(entry, home, options, &crate::launcher::CommandSpawner)
}

/// Ana ekran sekmesi (sol paneldeki sıra ile).
///
/// Sol panelde görünür araç kategorileri, ardından Komut Rehberi, Mağaza ve
/// en altta Ayarlar gelir. Tek bir değer olduğu için iki sekmenin aynı anda
/// açık kalması mümkün değildir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// Araçlarım: kurulu araçların kategorileri.
    #[default]
    Tools,
    /// Komut Rehberi: Nova-Commands bankası + yerel PATH keşfi; Mağaza ile
    /// karışmaz.
    Commands,
    /// Mağaza: ayrı bir modal değil, ana ekran sekmesi.
    Store,
    /// Ayarlar (Mağaza'nın altındaki satır).
    Settings,
}

/// Ayarlar sekmesinin yan paneli: tema ya da dil seçici.
///
/// Tek değer olduğu için iki seçici aynı anda açık olamaz; Ayarlar'dan
/// çıkınca [`App::set_tab`] seçiciyi kapatır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPicker {
    /// Tema seçici.
    Theme,
    /// Dil seçici.
    Language,
}

/// Arayüzde odaklı panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelFocus {
    /// Sekme (kategori) paneli odaklı.
    Category,
    /// Araç paneli odaklı.
    Tool,
    /// Kurulu araç detay paneli (yan veya alt şerit).
    ToolDetail,
    /// AI araç eylemleri listesi (alt dikey panel) odaklı.
    ToolActions,
    /// Mağaza kategorileri paneli odaklı.
    StoreCategory,
    /// Mağaza uygulamaları paneli odaklı.
    StoreApp,
    /// Mağaza detay paneli odaklı (yan veya alt; Enter → tarayıcı).
    StoreDetail,
    /// Komut Rehberi: gezinme modu (Başlangıç…Sistemde bulunanlar).
    CommandsSource,
    /// Komut Rehberi: grup sütunu (görev kat. / profil / teknik kat.).
    CommandsCategory,
    /// Komut Rehberi: görev / komut / yerel PATH listesi.
    CommandsList,
    /// Komut Rehberi detay paneli (yan veya alt şerit).
    CommandsDetail,
    /// Ayarlar → Tema seçici paneli odaklı.
    ThemePicker,
    /// Ayarlar → Dil seçici paneli odaklı.
    LanguagePicker,
}

/// Uygulama durumu.
#[derive(Debug, Clone)]
/// `handle_form_key`ün sonucu.
#[allow(clippy::large_enum_variant)]
enum FormOutcome {
    /// Form düzenlenmeye devam ediyor.
    Editing,
    /// Kullanıcı formu kapattı (Esc).
    Closed,
    /// Form doğrulandı; inceleme ekranına geçilir.
    Review(modal::Modal),
}

/// Arka plan iş sonucu (mağaza veya Nova self-update).
#[derive(Debug)]
pub enum JobResult {
    /// Mağaza kurulum / güncelleme / kaldırma.
    Store(Result<crate::store::install::InstallOutcome, String>),
    /// Nova Releases veya `cargo install --git`.
    Nova(Result<crate::update::UpdateOutcome, String>),
}

/// Arka planda süren kurulum / güncelleme işi.
///
/// Ağ ve derleme ana döngüyü kilitlememek için ayrı iş parçacığında yürür.
/// Canlı satırlar [`crate::progress::ProgressEvent`] ile TUI modalına akar;
/// sonuç [`App::poll_install`] ile alınır.
#[derive(Debug)]
pub struct InstallJob {
    /// İş türü (ilerleme modalı / sonuç yolu).
    pub kind: crate::progress::JobKind,
    /// Kurulan uygulamanın kimliği (Nova için `"nova"`).
    pub app_id: String,
    /// Kurulan uygulamanın adı.
    pub app_name: String,
    /// Çalışan komutun gösterim metni.
    pub command: String,
    /// Kaldırma işi mi? (sonuç işleme yolu değişir).
    pub is_uninstall: bool,
    /// İşin sonucunu taşıyan kanal.
    receiver: Receiver<JobResult>,
    /// Canlı ilerleme olayları.
    progress_rx: Receiver<crate::progress::ProgressEvent>,
}

/// sudo parola isteyen apt/dnf planı — ana döngüde TUI askıya alınarak çalışır.
#[derive(Debug, Clone)]
pub struct PendingTtyPm {
    pub entry: crate::store::StoreEntry,
    pub plan: host::InstallPlan,
    pub operation: crate::store::install::PmOperation,
}

/// Arka planda süren mağaza canlı sürüm / PM güncelleme denetimi.
///
/// GitHub Releases sorgusu + (kurulu) paket yöneticisi outdated taraması.
/// Release sonuçları [`crate::store::manifest::ManifestCache`] içinde
/// önbelleklenir.
#[derive(Debug)]
pub struct StoreCheckJob {
    /// İşin sonucunu taşıyan kanal.
    receiver: Receiver<StoreCheckOutcome>,
}

/// `U` denetiminin arka plan sonucu.
#[derive(Debug, Default)]
pub struct StoreCheckOutcome {
    /// GitHub Releases çözümleri.
    pub releases: BTreeMap<String, Result<ResolvedRelease, String>>,
    /// Paket yöneticisi güncelleme planları (kurulu + outdated / iyimser).
    pub pm_updates: BTreeMap<String, PmUpdatePlan>,
    /// İmzası doğrulanmış uzak Nova-Store kataloğu (yoksa mevcut korunur).
    pub signed_catalog: Option<Store>,
    /// Katalog yenileme durumu (durum satırı için).
    pub catalog_note: Option<String>,
}

pub struct App {
    /// Uygulamanın çalışıp çalışmadığını belirler.
    pub running: bool,
    /// Kök panelde ilk `Esc` basıldı; ikinci `Esc` uygulamadan çıkar.
    pub esc_quit_armed: bool,
    /// Mağaza kartında teknik ayrıntılar (`i`) açık mı?
    pub store_details_expanded: bool,
    /// Mağaza listesi popülerliğe (yıldız, sonra kurulum) göre mi sıralı? (`y`)
    pub store_sort_popular: bool,
    /// Araç takımı kurulumunda sırada bekleyen mağaza kimlikleri.
    pub store_install_queue: std::collections::VecDeque<String>,
    /// Takım kurulumunda kurulamayan araçların adları (özet için).
    pub store_queue_failed: Vec<String>,
    /// Komut kartında tüm bölümler (`e`) açık mı? Kapalıyken kart kısadır.
    pub commands_card_expanded: bool,
    /// Bu bilgisayarın dağıtımı (`arch`, `ubuntu`, `nixos`, `macos`…); bilinmiyorsa `None`.
    pub host_distro: Option<String>,
    /// Komut adı → PATH'te var mı? (kart çiziminde tekrar tekrar aranmasın).
    pub command_on_path_cache: std::cell::RefCell<std::collections::HashMap<String, bool>>,
    /// Araç kataloğu.
    pub catalog: Catalog,
    /// Şu anda odaklı panel.
    pub focus: PanelFocus,
    /// Seçili kategorinin indeksi.
    pub category_index: usize,
    /// Etkin ana ekran sekmesi. Aynı anda tek sekme açıktır; bkz. [`Tab`].
    /// [`App::set_tab`] ile değiştirilir (Ayarlar seçicisini o kapatır).
    pub tab: Tab,
    /// Ayarlar sekmesinde seçili eylem:
    /// 0 = Nova güncelle, 1 = Mağaza kataloğu, 2 = Komut bankası,
    /// 3 = Özel araç, 4 = Tema, 5 = Dil.
    pub settings_action_index: usize,
    /// Ayarlar'da açık yan panel (tema / dil seçici); yalnız Ayarlar
    /// sekmesinde `Some` olabilir.
    pub settings_picker: Option<SettingsPicker>,
    /// Tema seçici listesindeki seçili indeks.
    pub theme_picker_index: usize,
    /// Dil seçici listesindeki seçili indeks.
    pub language_picker_index: usize,
    /// Seçili mağaza kategorisinin indeksi.
    pub store_category_index: usize,
    /// Seçili mağaza uygulamasının indeksi (filtrelenmiş liste üzerinden).
    pub store_app_index: usize,
    /// Mağaza detayındaki seçili bağlantı indeksi ([`crate::ui::store_detail_links`]).
    pub store_detail_link_index: usize,
    /// Kurulu detayındaki seçili odak: bağlantılar + isteğe bağlı Güncelle satırı.
    pub tool_detail_link_index: usize,
    /// Komut Rehberi gezinme modu (görev odaklı IA).
    pub commands_mode: CommandsBrowseMode,
    /// Grup sütunu indeksi (görev kategorisi / profil / teknik kategori).
    pub commands_category_index: usize,
    /// Seçili liste satırı indeksi (görev / komut / PATH).
    pub commands_entry_index: usize,
    /// Kullanım bağlamı: çoklu seçili profil id'leri.
    pub commands_selected_profiles: std::collections::BTreeSet<String>,
    /// Göreve göre: seçilen görevden komutlara drill-down.
    pub commands_task_drill: Option<String>,
    /// Gruplu modlarda gezinme paneli breadcrumb'a alındı mı? (max 3 panel).
    ///
    /// `false`: Mod + Grup + Liste (yan detay yok). `true`: Grup + Liste + Detay;
    /// Esc ile geri. Başlangıç / PATH her zaman içerik gösterir (commit gerekmez).
    pub commands_guide_committed: bool,
    /// Banka süzgeçleri (OS/distro/shell/profil/seviye/risk) — PATH’e uygulanmaz.
    pub commands_filters: commands::CommandsFilters,
    /// Hızlı referans bölüm süzgeci (`None` = tümü).
    ///
    /// Hızlı referans modunda grup sütunu yoktur; bölüm süzgeci kendi
    /// alanında tutulur ve `b` tuşuyla döngülenir.
    pub commands_quick_category: Option<String>,
    /// Hızlı referansta komut kartı alt şeridi açık mı?
    ///
    /// Varsayılan kapalı: tablo tüm içerik alanını kaplar. `Enter` kartı
    /// açar/kapatır (tasarım-1 kartı tasarım-2 tablosunun üstüne gelir).
    pub commands_quick_card: bool,
    /// Host OS/distro varsayılanı bir kez uygulandı mı? (kullanıcı `x` ile temizleyebilir).
    pub commands_host_filter_seeded: bool,
    /// Kayıtlı seviye (`state.commands_level`) bu oturumda Komutlar'a
    /// uygulandı mı? Yalnızca ilk açılışta uygulanır, sonra kullanıcı serbest.
    pub commands_level_applied: bool,
    /// Sunucu güvenlik checklist ilerleme hedefi (`local`, host etiketi, …).
    ///
    /// Durum anahtarları hedefe göre ayrılır; varsayılan
    /// [`commands::CHECKLIST_DEFAULT_TARGET`].
    pub checklist_target: String,
    /// Detay paneli dikey kaydırma (satır ofseti).
    pub commands_detail_scroll: u16,
    /// Son çizimde ölçülen en büyük kaydırma (içerik sonu); çizim günceller.
    pub commands_detail_scroll_max: std::cell::Cell<u16>,
    /// Gömülü Nova-Commands bankası (`nova-commands-bank`).
    pub commands_bank: CommandBank,
    /// Gömülü arama indeksi (`nova-commands-search-index`) — banka ile ayrı kind.
    pub commands_search_index: SearchIndex,
    /// Yerel PATH keşfi anlık görüntüsü (`nova-local-commands`).
    pub commands_local: LocalCommandsSnapshot,
    /// Seçili aracın indeksi (filtrelenmiş liste üzerinden).
    pub tool_index: usize,
    /// Seçili AI araç eyleminin indeksi (detay yanı aksiyon listesi).
    pub tool_action_index: usize,
    /// Arama sorgusu.
    pub search_query: String,
    /// Arama modu aktif mi.
    pub search_active: bool,
    /// Sadece favoriler gösterilsin mi (araç listesi).
    pub favorite_only: bool,
    /// Komut Rehberi bankasında yalnızca favori komutlar (araç/Mağaza favorisinden ayrı).
    pub command_favorite_only: bool,
    /// Klavye yardımı gösterilsin mi.
    pub show_help: bool,
    /// Terminal dar mı (tek panel gösteriliyor)? UI her karede günceller.
    pub narrow_mode: bool,
    /// Kullanıcıya gösterilecek durum mesajı.
    pub status_message: String,
    /// Başlatma işlemi. Üretimde [`real_launch`], testlerde sahte.
    pub launcher: LaunchFn,
    /// Çalışma dizinlerini çözerken kullanılacak ev dizini (başlangıçta
    /// sabitlenir; `HOME` çalışma sırasında değişse bile tutarlı kalır).
    pub home_dir: PathBuf,
    /// Kalıcı kullanıcı durumu (favoriler, geçmiş, proje dizinleri, tercihler).
    pub state: state::AppState,
    /// İlk çalıştırma tohumu: `state.toml` yokken katalogdaki favori alanı
    /// uygulanır. Bir kez kullanılır.
    first_run_seed: bool,
    /// Kullanıcının `config.toml`'dan sildiği (Nova'da gizlenen) araçların
    /// kimlikleri; liste süzülürken kullanılır.
    hidden: std::collections::BTreeSet<String>,
    /// Açık modal (form, seçici, onay). Açıkken ana ekran tuşları çalışmaz.
    pub modal: modal::Modal,
    /// `config.toml`'dan gelen araçların kimlikleri; silme davranışı bu
    /// ayrıma göre değişir (dosya yeniden yazılmaz, yalnızca gizlenir).
    config_tool_ids: std::collections::BTreeSet<String>,
    /// Yardım ekranında gösterilecek yapılandırma yolu.
    pub config_path_display: String,
    /// Yardım ekranında gösterilecek durum dosyası yolu.
    pub state_path_display: String,
    /// Son bilinen terminal boyutu (fare tıklama alanı hesaplaması için).
    pub terminal_size: Option<(u16, u16)>,
    /// Mağaza kataloğu (uygulama kataloğundan ayrı).
    pub store: Store,
    /// Mağaza uygulamalarının kurulum durumu (mağaza kimliği → durum).
    ///
    /// Her karede `which` çağrısı yapmamak için durum önbellekte tutulur.
    /// Kurulum sonrasında [`App::refresh_detection`] ile tazelenir.
    pub store_status: BTreeMap<String, crate::detection::InstalledStatus>,
    /// Medya dosyalarını ayarlarda belirlenen uygulamayla açan başlatıcı.
    pub media_launcher: MediaLauncher,
    /// Güncelleme denetimi sağlayıcısı.
    pub update_provider: Box<dyn UpdateProvider + Send + Sync>,
    /// Arka planda süren mağaza kurulum işi (varsa).
    pub install_job: Option<InstallJob>,
    /// sudo TTY gerektiren PM kurulum/güncelleme (ana döngüde işlenir).
    pub pending_tty_pm: Option<PendingTtyPm>,
    /// Pratik modunda Enter: TUI askıdayken deneme klasöründe açılacak kabuk.
    pub pending_practice_shell: Option<modal::PracticeSession>,
    /// Arka planda süren canlı sürüm denetimi (varsa).
    pub store_check_job: Option<StoreCheckJob>,
    /// Canlı denetimle çözülen sürümler (uygulama kimliği → sürüm).
    pub store_updates: BTreeMap<String, ResolvedRelease>,
    /// `U` sonrası paket yöneticisi güncelleme planları.
    pub store_pm_updates: BTreeMap<String, PmUpdatePlan>,
    /// Denetlenemeyen uygulamalar ve hataları.
    pub store_check_errors: BTreeMap<String, String>,
    /// En az bir güncelleme denetimi tamamlandı mı (güncelleme merkezi).
    pub update_check_ran: bool,
    /// Favoriler ve geçmiş panelinde seçili satır.
    pub quick_access_index: usize,
    /// Canlı sürüm çözümleyicisi (testlerde sahte olanı verilebilir).
    pub store_release_provider: Arc<dyn ReleaseProvider + Send + Sync>,
    /// Canlı sürüm önbelleğinin dosya yolu.
    ///
    /// `None` ise varsayılan konum kullanılır
    /// (`<store>/manifest-cache.toml`). Testler her teste ayrı bir yol verir.
    pub store_cache_path: Option<PathBuf>,
    /// Testlerde PM outdated taramasını sabitlemek için.
    ///
    /// `Some` ise host komutları çalıştırılmaz; verilen küme kullanılır.
    pub store_outdated_override: Option<host::OutdatedPackages>,
    /// Testlerde host PM varlığını sabitlemek için (`None` → gerçek `which`).
    pub store_host_tools_override: Option<host::HostTools>,
    /// Nova self-update başarılıysa: TUI çıktıktan sonra bu ikili `exec` edilir.
    ///
    /// Doğrulama poll anında yapılır; geçersizse alan `None` kalır ve oturum
    /// bozulmadan devam eder.
    pub pending_self_restart: Option<PathBuf>,
    /// Oturum boyunca GitHub yıldız önbelleği (`owner/repo` → sayı / kalıcı hata).
    ///
    /// Yalnızca doğrulanmış `release.repo` / `repository_url` için doldurulur.
    /// Token veya ham API gövdesi tutulmaz.
    pub github_stars_cache: BTreeMap<String, crate::store::stars::StarsCacheEntry>,
    /// Arka planda süren tek yıldız sorgusu (hız sınırı dostu; sırayla).
    pub github_stars_job: Option<GithubStarsJob>,
}

/// Arka plan GitHub yıldız sorgusu.
pub struct GithubStarsJob {
    /// Sorgulanmakta olan `owner/repo`.
    pub key: String,
    receiver: Receiver<crate::store::stars::StarsFetchOutcome>,
}

impl App {
    /// Yeni bir `App` örneği oluşturur (kalıcılık yok).
    pub fn new(catalog: Catalog) -> Self {
        Self::with_state(catalog, state::AppState::in_memory(), true)
    }

    /// Kalıcı durumla bir `App` oluşturur.
    ///
    /// - `state.file.favorites` katalogdaki girişlere uygulanır.
    /// - `seed_favorites_from_catalog` yalnızca dosya hiç yokken `true`
    ///   olmalıdır: gömülü katalogdaki `favorite = true` alanları tohumlanır.
    pub fn with_state(
        mut catalog: Catalog,
        mut state: state::AppState,
        seed_favorites_from_catalog: bool,
    ) -> Self {
        if seed_favorites_from_catalog {
            for entry in catalog.entries() {
                if entry.favorite {
                    state.file.favorites.insert(entry.id.clone());
                }
            }
        }
        // Eski `guide::step` / çıplak adım anahtarlarını hedef-kapsamlı forma taşı.
        let _ = commands::migrate_checklist_progress(&mut state.file.command_checklist);
        // Varsayılan “Bu cihaz” hedefi + son seçili id.
        let lang_hint = state
            .file
            .prefs
            .language
            .clone()
            .unwrap_or_else(|| "tr".into());
        state.ensure_checklist_targets(&lang_hint);
        let checklist_target = state.resolve_checklist_target_id();
        // Nova içinde eklenen araçlar katalogda hazır değildir; durum
        // dosyasından geri yüklenir. Zaten katalogda olan bir kimlik (ör.
        // kullanıcı sonradan aynı aracı `config.toml`'a da yazdıysa)
        // yeniden eklenmez.
        for entry in state.file.custom_tools.clone() {
            if catalog.entries().iter().any(|e| e.id == entry.id) {
                continue;
            }
            if let Err(e) = catalog.insert_entry(entry.clone()) {
                state
                    .restore_warnings
                    .push(format!("'{}' özel aracı yüklenemedi: {e}", entry.id));
            }
        }
        let hidden = state.file.hidden_tools.clone();
        let state_path_display = state.path_display();
        for entry in catalog.entries_mut() {
            entry.favorite = state.file.favorites.contains(&entry.id);
        }
        let (commands_bank, commands_search_index) = match commands::load_bank_preferring_cache() {
            Ok((bank, idx, _)) => (bank, idx),
            Err(e) => {
                eprintln!("Nova-Commands bankası yüklenemedi: {e}");
                (
                    CommandBank {
                        schema_version: 2,
                        kind: commands::BANK_KIND.to_string(),
                        generated_at: None,
                        content_sha256: None,
                        command_count: Some(0),
                        concept_count: Some(0),
                        task_count: Some(0),
                        profile_count: Some(0),
                        commands: Vec::new(),
                        concepts: Vec::new(),
                        tasks: Vec::new(),
                        profiles: Vec::new(),
                        guides: Vec::new(),
                    },
                    SearchIndex {
                        schema_version: 2,
                        kind: commands::loader::SEARCH_INDEX_KIND.to_string(),
                        entry_count: Some(0),
                        content_sha256: None,
                        entries: Vec::new(),
                    },
                )
            }
        };
        let mut app = Self {
            running: true,
            esc_quit_armed: false,
            store_details_expanded: false,
            store_sort_popular: false,
            store_install_queue: Default::default(),
            store_queue_failed: Vec::new(),
            commands_card_expanded: false,
            host_distro: commands::install_line::detect_host_distro(),
            command_on_path_cache: Default::default(),
            catalog,
            focus: PanelFocus::Category,
            category_index: 0,
            tab: Tab::Tools,
            settings_action_index: 0,
            settings_picker: None,
            theme_picker_index: 0,
            language_picker_index: 0,
            store_category_index: 0,
            store_app_index: 0,
            store_detail_link_index: 0,
            tool_detail_link_index: 0,
            commands_mode: CommandsBrowseMode::Start,
            commands_category_index: 0,
            commands_entry_index: 0,
            commands_selected_profiles: std::collections::BTreeSet::new(),
            commands_task_drill: None,
            commands_guide_committed: false,
            commands_filters: commands::CommandsFilters::default(),
            commands_quick_category: None,
            commands_quick_card: false,
            commands_host_filter_seeded: false,
            commands_level_applied: false,
            checklist_target,
            commands_detail_scroll: 0,
            commands_detail_scroll_max: std::cell::Cell::new(u16::MAX),
            commands_bank,
            commands_search_index,
            commands_local: LocalCommandsSnapshot::empty_stub(),
            tool_index: 0,
            tool_action_index: 0,
            search_query: String::new(),
            search_active: false,
            favorite_only: false,
            command_favorite_only: false,
            show_help: false,
            narrow_mode: false,
            status_message: String::new(),
            launcher: real_launch,
            home_dir: default_home_dir(),
            media_launcher: MediaLauncher::new(
                state.file.prefs.default_image_app.clone(),
                state.file.prefs.default_video_app.clone(),
            ),
            state,
            first_run_seed: seed_favorites_from_catalog,
            hidden,
            modal: modal::Modal::None,
            config_tool_ids: std::collections::BTreeSet::new(),
            config_path_display: crate::config::user_config_path()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "bulunamadı (HOME yok)".into()),
            state_path_display,
            terminal_size: None,
            store: crate::store::loader::load_store(),
            store_status: BTreeMap::new(),
            update_provider: Box::new(crate::update::DefaultUpdateProvider),
            install_job: None,
            pending_tty_pm: None,
            pending_practice_shell: None,
            store_check_job: None,
            store_updates: BTreeMap::new(),
            store_pm_updates: BTreeMap::new(),
            store_check_errors: BTreeMap::new(),
            update_check_ran: false,
            quick_access_index: 0,
            store_release_provider: Arc::new(crate::store::github::GitHubReleaseProvider::new()),
            store_cache_path: None,
            store_outdated_override: None,
            store_host_tools_override: None,
            pending_self_restart: None,
            github_stars_cache: BTreeMap::new(),
            github_stars_job: None,
        };
        // Mağaza uygulamalarının kurulum durumu başlangıçta bir kez hesaplanır;
        // liste her karede bu önbellekten okur. Kurulu mağaza uygulamaları
        // ana katalogda yoksa (ör. gemini-cli) AI vb. kategoriye eklenir.
        app.refresh_store_status();
        app.sync_installed_store_apps_to_catalog();
        app
    }

    /// `config.toml`'dan gelen araç kimliklerini bildirir.
    ///
    /// Bu kimliklerdeki araçlar silindiğinde kullanıcının elle yazdığı dosya
    /// **yeniden yazılmaz**; araç yalnızca Nova görünümünde gizlenir.
    pub fn set_config_tool_ids<I: IntoIterator<Item = String>>(&mut self, ids: I) {
        self.config_tool_ids = ids.into_iter().collect();
    }

    /// Ana TUI döngüsünü çalıştırır. Her karede ekran çizilir ve bir terminal
    /// olayı okunur. `running` false olduğunda döngü biter.
    pub fn run(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        let tick_rate = Duration::from_millis(100);

        while self.running {
            terminal.draw(|f| ui::draw(f, self))?;

            if let Some(event) = EventReader::next_event(tick_rate)? {
                self.handle_event(event, terminal)?;
            }

            // Arka plandaki kurulum ve sürüm denetimi işlerini kontrol et.
            self.poll_install();
            self.advance_store_install_queue();
            self.poll_store_check();
            self.poll_github_stars();
            self.ensure_github_stars_for_visible_detail();
            // sudo parola isteyen apt/dnf: TUI’yi bırakıp gerçek TTY ile çalıştır.
            self.run_pending_tty_pm(terminal)?;
            // Pratik modu: deneme klasöründe kabuk.
            self.run_pending_practice_shell(terminal)?;
        }

        Ok(())
    }

    /// Bir olayı işler ve uygulama durumunu günceller.
    fn handle_event(
        &mut self,
        event: Event,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        match event {
            Event::Quit => {
                self.running = false;
            }
            Event::Key(key) => self.handle_key(key)?,
            Event::Mouse(mouse) => self.handle_mouse(mouse)?,
            Event::Resize(w, h) => {
                self.apply_resize(w, h);
                terminal.resize(ratatui::layout::Rect::new(0, 0, w, h))?;
            }
            Event::Ignored => {}
        }
        Ok(())
    }

    /// Fare olayını işler: kategori/araç tıklaması ve kaydırma. Tıklama
    /// alanları mevcut terminal boyutundan yeniden hesaplanır; liste
    /// panellerinde `Borders::ALL` ve seçime bağlı kaydırma penceresi
    /// hesaba katılır.
    /// Geçerli düzenin fare tıklama alanları (`ui` çizimiyle aynı hesap).
    /// Terminal boyutu henüz bilinmiyorsa `None`.
    fn click_areas(&self) -> Option<crate::ui::ClickAreas> {
        let size = self.terminal_size?;
        let tools_tab = self.tab == Tab::Tools;
        let panes = self.pane_widths();
        let tool_detail_side = tools_tab
            && crate::ui::tool_detail_side_layout(
                size.0 >= crate::ui::WIDE_MIN_WIDTH,
                size.0,
                panes.tabs,
            );
        let actions_count = if tools_tab {
            self.selected_tool()
                .map(|e| if e.has_actions() { e.actions.len() } else { 0 })
                .unwrap_or(0)
        } else {
            0
        };
        Some(crate::ui::click_areas_ex(crate::ui::ClickAreasInput {
            size,
            show_help: self.show_help,
            store_tab: self.tab == Tab::Store,
            commands_tab: self.tab == Tab::Commands,
            tool_detail_side,
            actions_count,
            panes,
            secondary_cols: self.pane_secondary_cols(),
            commands_quick: self.tab == Tab::Commands && self.commands_mode.is_quick_reference(),
            commands_quick_card: self.commands_quick_card,
            commands_grouped: self.commands_mode.needs_group_column(),
        }))
    }

    fn handle_mouse(&mut self, mouse: crossterm::event::MouseEvent) -> Result<(), NovaError> {
        use crossterm::event::{MouseButton, MouseEventKind};

        // Modal açıkken ana ekran fare olayları yoksayılır (klavye gibi).
        if self.modal.is_open() {
            return Ok(());
        }

        let Some(areas) = self.click_areas() else {
            return Ok(());
        };

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.handle_mouse_click(mouse.column, mouse.row, areas);
            }
            MouseEventKind::ScrollUp => {
                self.status_message.clear();
                self.move_up();
            }
            MouseEventKind::ScrollDown => {
                self.status_message.clear();
                self.move_down();
            }
            _ => {}
        }
        Ok(())
    }

    /// Sol tık: kenarlıklı liste satırına isabet eden öğeyi seçer.
    fn handle_mouse_click(&mut self, x: u16, y: u16, areas: crate::ui::ClickAreas) {
        use crate::ui::list_index_at_y;

        // Dikey aksiyon paneli içerik alanının altında; önce onu dene.
        if !matches!(self.tab, Tab::Store | Tab::Settings)
            && areas.actions_height > 0
            && y >= areas.actions_top
            && y < areas.actions_top.saturating_add(areas.actions_height)
        {
            let panel = ratatui::layout::Rect {
                x: 0,
                y: areas.actions_top,
                width: areas.tools_end_x.max(1),
                height: areas.actions_height,
            };
            if let Some(action_index) = crate::ui::action_index_at_y(self, y, panel) {
                self.tool_action_index = action_index;
                self.focus = PanelFocus::ToolActions;
            }
            return;
        }

        // Komut Rehberi rota satırı (başlığın altındaki satır).
        if self.tab == Tab::Commands && areas.wide && y + 1 == areas.content_top {
            if let Some(index) = crate::ui::commands_route_at_x(self, x) {
                self.select_commands_route(index);
            }
            return;
        }

        if y < areas.content_top || y >= areas.content_top.saturating_add(areas.content_height) {
            return;
        }

        let panel_top = areas.content_top;
        let panel_h = areas.content_height;

        if areas.wide && x < areas.category_end_x {
            let tab_len = self.visible_category_indices().len() + 3; // +Komut Rehberi +Mağaza +Ayarlar
            if let Some(row) =
                list_index_at_y(y, panel_top, panel_h, self.selected_tab_index(), tab_len)
            {
                self.set_tab_index(row);
                self.focus = PanelFocus::Category;
                self.tool_index = 0;
                self.reset_tool_action_index();
            }
            return;
        }

        if self.tab == Tab::Commands {
            self.handle_commands_mouse_click(x, y, areas);
            return;
        }

        if self.tab == Tab::Store {
            self.handle_store_mouse_click(x, y, areas);
            return;
        }

        if self.tab == Tab::Settings {
            self.handle_settings_mouse_click(x, y, areas);
            return;
        }

        // Araç paneli (genişte orta/sağ sütun; darda tüm içerik).
        if areas.wide && x >= areas.tools_end_x {
            return;
        }
        let hits = crate::ui::tool_list_hits(self);
        let selected_visual = crate::ui::tool_list_selected_visual(self).unwrap_or(0);
        if let Some(row) = list_index_at_y(y, panel_top, panel_h, selected_visual, hits.len()) {
            let crate::ui::ToolListHit::Tool(idx) = hits[row];
            if idx != self.tool_index {
                self.tool_index = idx;
                self.reset_tool_action_index();
            } else {
                self.tool_index = idx;
            }
            self.focus = PanelFocus::Tool;
        }
    }

    /// Komut Rehberi fare tıklaması (mod / grup / liste / yan detay).
    fn handle_commands_mouse_click(&mut self, x: u16, y: u16, areas: crate::ui::ClickAreas) {
        use crate::ui::list_index_at_y;

        let panel_top = areas.content_top;
        let panel_h = areas.content_height;
        // Geniş: [grup] | liste [| yan detay] — rotalar üst satırda.
        if areas.wide {
            let grouped = self.commands_mode.needs_group_column();
            let mut cursor = 0u16;
            let list_end = if areas.commands_detail_side {
                areas.commands_list_end_x
            } else {
                u16::MAX
            };

            if grouped && areas.commands_group_w > 0 {
                let group_end = cursor.saturating_add(areas.commands_group_w);
                if x < group_end {
                    let n = self.commands_group_len();
                    if let Some(row) =
                        list_index_at_y(y, panel_top, panel_h, self.commands_category_index, n)
                    {
                        self.commands_category_index = row;
                        self.commands_entry_index = 0;
                        self.commands_task_drill = None;
                        self.focus = PanelFocus::CommandsCategory;
                    }
                    return;
                }
                cursor = group_end;
            }

            if x < list_end || x >= cursor {
                let n = self.commands_list_len();
                let row = if self.commands_mode.is_quick_reference() {
                    // Hızlı referans: tablo kenarlıksız ve kendi penceresini
                    // kaydırır — genel liste eşlemesi kullanılmaz. Tablo
                    // yerleşimi çizimle aynı hesaptan gelir.
                    crate::ui::quick_reference::row_index_at_y(
                        y,
                        areas.commands_quick_top,
                        areas.commands_quick_height,
                        self.commands_entry_index,
                        n,
                    )
                } else {
                    list_index_at_y(y, panel_top, panel_h, self.commands_entry_index, n)
                };
                if let Some(row) = row {
                    self.commit_commands_guide();
                    self.commands_entry_index = row;
                    self.focus = PanelFocus::CommandsList;
                    self.show_selected_command_info();
                }
            }
            // Sağ detay tıklaması: yalnızca odak (bağlantı yok).
        } else {
            let n = self.commands_list_len();
            let row = if self.commands_mode.is_quick_reference() {
                crate::ui::quick_reference::row_index_at_y(
                    y,
                    areas.commands_quick_top,
                    areas.commands_quick_height,
                    self.commands_entry_index,
                    n,
                )
            } else {
                list_index_at_y(y, panel_top, panel_h, self.commands_entry_index, n)
            };
            if let Some(row) = row {
                self.commands_entry_index = row;
                self.focus = PanelFocus::CommandsList;
            }
        }
    }

    /// Mağaza sekmesi fare tıklaması (geniş: üç sütun; dar: dikey iki panel).
    fn handle_store_mouse_click(&mut self, x: u16, y: u16, areas: crate::ui::ClickAreas) {
        use crate::ui::list_index_at_y;

        let panel_top = areas.content_top;
        let panel_h = areas.content_height;

        if areas.wide {
            if x < areas.store_category_end_x {
                if let Some(row) = list_index_at_y(
                    y,
                    panel_top,
                    panel_h,
                    self.store_category_index,
                    STORE_CATEGORIES.len(),
                ) {
                    self.store_category_index = row;
                    self.store_app_index = 0;
                    self.focus = PanelFocus::StoreCategory;
                }
            } else if x < areas.store_apps_end_x {
                let apps = self.filtered_store_apps();
                if let Some(row) =
                    list_index_at_y(y, panel_top, panel_h, self.store_app_index, apps.len())
                {
                    self.store_app_index = row;
                    self.store_detail_link_index = 0;
                    self.focus = PanelFocus::StoreApp;
                }
            } else if areas.store_detail_side {
                // Sağ detay: tıklama kaynak/depo URL'sini tarayıcıda açar.
                self.focus = PanelFocus::StoreDetail;
                let links = crate::ui::store_detail_links(self);
                if links.is_empty() {
                    self.status_message = "Bu uygulama için açılabilir https kaynağı yok.".into();
                } else {
                    // Birden fazla bağlantı varsa tıklama satırına göre seç;
                    // aksi hâlde (veya satır eşleşmezse) ilk bağlantıyı aç.
                    let rel_y = y.saturating_sub(panel_top);
                    if links.len() > 1 && rel_y > 8 {
                        self.store_detail_link_index = 1.min(links.len() - 1);
                    } else {
                        self.store_detail_link_index = 0;
                    }
                    self.open_selected_store_detail_link();
                }
            }
            return;
        }

        // Dar: kategoriler üstte, uygulamalar altta.
        let cat_h = areas.store_category_end_y.saturating_sub(areas.content_top);
        if y < areas.store_category_end_y {
            if let Some(row) = list_index_at_y(
                y,
                panel_top,
                cat_h,
                self.store_category_index,
                STORE_CATEGORIES.len(),
            ) {
                self.store_category_index = row;
                self.store_app_index = 0;
                self.focus = PanelFocus::StoreCategory;
            }
        } else {
            let apps = self.filtered_store_apps();
            let apps_h = panel_h.saturating_sub(cat_h);
            if let Some(row) = list_index_at_y(
                y,
                areas.store_category_end_y,
                apps_h,
                self.store_app_index,
                apps.len(),
            ) {
                self.store_app_index = row;
                self.focus = PanelFocus::StoreApp;
            }
        }
    }

    /// Ayarlar sekmesi fare tıklaması (tema/dil paneli açık/kapalı, geniş/dar).
    fn handle_settings_mouse_click(&mut self, x: u16, y: u16, areas: crate::ui::ClickAreas) {
        use crate::ui::list_index_at_y;

        let panel_top = areas.content_top;
        let panel_h = areas.content_height;
        const SETTINGS_ACTIONS: usize = 7;

        // Alanlar `draw_content` ile aynı: geniş ekranda seçici eylemlerin
        // sağında, dar ekranda alt yarıda. `picker_hit`: (seçici, üst, yükseklik).
        let (actions_h, picker_hit) = match self.settings_picker {
            Some(picker) if areas.wide => {
                let side_start = areas.category_end_x.saturating_add(areas.secondary_width);
                let hit = x >= side_start;
                (panel_h, hit.then_some((picker, panel_top, panel_h)))
            }
            Some(picker) => {
                let half = (panel_h / 2).max(3);
                let picker_top = panel_top.saturating_add(half);
                let hit = y >= picker_top;
                (
                    half,
                    hit.then_some((picker, picker_top, panel_h.saturating_sub(half))),
                )
            }
            None => (panel_h, None),
        };

        if let Some((picker, top, height)) = picker_hit {
            self.click_settings_picker(picker, y, top, height);
        } else if let Some(row) = list_index_at_y(
            y,
            panel_top,
            actions_h,
            self.settings_action_index,
            SETTINGS_ACTIONS,
        ) {
            self.apply_settings_action_click(row);
        }
    }

    /// Ayarlar seçicisinde tıklanan satırı seçer ve odağı seçiciye verir.
    fn click_settings_picker(&mut self, picker: SettingsPicker, y: u16, top: u16, height: u16) {
        let (index, len, focus) = match picker {
            SettingsPicker::Theme => (
                &mut self.theme_picker_index,
                crate::ui::UiTheme::all().len(),
                PanelFocus::ThemePicker,
            ),
            SettingsPicker::Language => (
                &mut self.language_picker_index,
                crate::i18n::Language::all().len(),
                PanelFocus::LanguagePicker,
            ),
        };
        if let Some(row) = crate::ui::list_index_at_y(y, top, height, *index, len) {
            *index = row;
            self.focus = focus;
        }
    }

    /// Ayarlar listesinde tıklanan eylemi uygular (Tema / Dil → paneli aç).
    fn apply_settings_action_click(&mut self, index: usize) {
        self.settings_action_index = index.min(6);
        self.focus = PanelFocus::Tool;
        match self.settings_action_index {
            4 => self.open_theme_picker(),
            5 => self.open_language_picker(),
            3 => {
                self.settings_picker = None;
                self.modal = modal::Modal::ToolForm(Box::default());
            }
            6 => {
                self.settings_picker = None;
                let _ = self.toggle_hide_command_drafts();
            }
            _ => {
                self.settings_picker = None;
            }
        }
    }

    /// Terminal yeniden boyutlandığında dar/geniş modu, odak ve fare
    /// tıklama alanı boyutunu günceller. Terminalin yeniden çizilmesi
    /// çağrıcıya bırakılır.
    fn apply_resize(&mut self, w: u16, h: u16) {
        // Dar terminale geçildiğinde kategori paneli gizlenir; odak
        // görünmeyen panelde kalmasın.
        self.narrow_mode = w < crate::ui::WIDE_MIN_WIDTH;
        if self.narrow_mode {
            self.focus = PanelFocus::Tool;
        }
        self.terminal_size = Some((w, h));
    }

    /// Klavye tuşlarını işler.
    ///
    /// Genel API'dir: ana döngü bu metodu çağırır ve entegrasyon testleri de
    /// aynı yolu kullanarak davranışı sınar.
    pub fn handle_key(&mut self, key: crossterm::event::KeyEvent) -> Result<(), NovaError> {
        use crossterm::event::KeyCode;

        if self.search_active {
            return self.handle_search_key(key);
        }

        // Modal açıkken yalnızca modal tuşları işlenir: ana ekranın `q`,
        // `N`, `D` gibi kısayolları yanlışlıkla tetiklenemez.
        if self.modal.is_open() {
            return self.handle_modal_key(key.code);
        }

        if key.code != KeyCode::Esc {
            self.esc_quit_armed = false;
        }

        match key.code {
            KeyCode::Esc => self.handle_esc(),
            KeyCode::Char('i') | KeyCode::Char('I') if self.tab == Tab::Store => {
                self.store_details_expanded = !self.store_details_expanded;
            }
            KeyCode::Char('x') | KeyCode::Char('X') if self.tab == Tab::Store => {
                self.request_store_uninstall();
            }
            KeyCode::Char('y') | KeyCode::Char('Y') if self.tab == Tab::Store => {
                self.toggle_store_popular_sort();
            }
            KeyCode::Char('t') | KeyCode::Char('T') if self.tab == Tab::Store => {
                self.open_store_profiles();
            }
            KeyCode::Char('w') | KeyCode::Char('W') if self.tab == Tab::Store => {
                self.store_detail_link_index = 0;
                self.open_selected_store_detail_link();
            }
            KeyCode::Char(c @ '1'..='7') if self.tab == Tab::Commands => {
                // Rota satırı: 1 Başlangıç … 7 Hızlı referans.
                let index = (c as usize) - ('1' as usize);
                self.select_commands_route(index);
            }
            KeyCode::Char(c @ '1'..='9') if self.tab == Tab::Store => {
                let index = (c as usize) - ('1' as usize);
                self.launch_store_extra_action(index);
            }
            KeyCode::Char(' ') if self.tab == Tab::Commands => {
                if self.commands_mode == CommandsBrowseMode::ServerSecurity {
                    self.cycle_selected_checklist_state();
                } else if self.commands_mode == CommandsBrowseMode::Context
                    && self.focus == PanelFocus::CommandsCategory
                {
                    self.toggle_commands_profile_or_noop();
                } else {
                    // Seçili komutu kopya kâğıdına ekle / çıkar.
                    self.toggle_cheat_sheet_selected();
                }
            }
            KeyCode::Char('t') | KeyCode::Char('T')
                if self.tab == Tab::Commands
                    && self.commands_mode == CommandsBrowseMode::ServerSecurity =>
            {
                self.open_checklist_target_picker();
            }
            KeyCode::PageUp
                if self.tab == Tab::Commands && self.focus == PanelFocus::CommandsDetail =>
            {
                self.commands_detail_scroll = self
                    .commands_detail_scroll
                    .min(self.commands_detail_scroll_max.get())
                    .saturating_sub(3);
            }
            KeyCode::PageDown
                if self.tab == Tab::Commands && self.focus == PanelFocus::CommandsDetail =>
            {
                self.scroll_commands_detail_down(3);
            }
            KeyCode::Char('e') | KeyCode::Char('E') if self.tab == Tab::Commands => {
                // Kısa kart ↔ tüm bölümler (sözdizimi, seçenekler, platform…).
                self.commands_card_expanded = !self.commands_card_expanded;
                self.commands_detail_scroll = 0;
            }
            KeyCode::Char('o') | KeyCode::Char('O') if self.tab == Tab::Commands => {
                self.cycle_commands_os_filter();
            }
            // Pratik modu: seçili komutu geçici klasörde dene.
            KeyCode::Char('d') | KeyCode::Char('D') if self.tab == Tab::Commands => {
                self.open_practice();
            }
            // Kopya kâğıdı: Space ekle/çıkar (aşağıda), `w` dışa aktar.
            KeyCode::Char('w') | KeyCode::Char('W') if self.tab == Tab::Commands => {
                self.modal = modal::Modal::CheatSheet { message: None };
            }
            KeyCode::Char('i') | KeyCode::Char('I') if self.tab == Tab::Commands => {
                self.cycle_commands_distro_filter();
            }
            KeyCode::Char('s') | KeyCode::Char('S') if self.tab == Tab::Commands => {
                self.cycle_commands_shell_filter();
            }
            KeyCode::Char('y') | KeyCode::Char('Y') if self.tab == Tab::Commands => {
                self.cycle_commands_learning_filter();
            }
            KeyCode::Char('r') | KeyCode::Char('R') if self.tab == Tab::Commands => {
                self.cycle_commands_risk_filter();
            }
            // Hızlı referans: bölüm süzgeci (`b`).
            KeyCode::Char('b') | KeyCode::Char('B')
                if self.tab == Tab::Commands
                    && self.commands_mode == CommandsBrowseMode::QuickReference =>
            {
                self.cycle_quick_reference_category();
            }
            KeyCode::Char('p') | KeyCode::Char('P')
                if self.tab == Tab::Commands
                    && self.commands_mode != CommandsBrowseMode::Context =>
            {
                self.cycle_commands_profile_filter();
            }
            KeyCode::Char('x') | KeyCode::Char('X') if self.tab == Tab::Commands => {
                self.commands_filters.clear();
                // Hızlı referans bölüm süzgeci de temizlenir.
                self.commands_quick_category = None;
                // Host varsayılanı yeniden dayatılmaz; kullanıcı bilerek temizledi.
                self.commands_host_filter_seeded = true;
                self.commands_entry_index = 0;
                self.commands_detail_scroll = 0;
                self.status_message = self
                    .ui_lang()
                    .t(crate::i18n::Msg::CommandsFilterCleared)
                    .to_string();
            }
            KeyCode::Char('q') => {
                self.running = false;
            }
            KeyCode::Char('?') => {
                self.show_help = !self.show_help;
            }
            KeyCode::Char('/') => {
                self.search_active = true;
                self.search_query.clear();
                self.focus = self.search_target_focus();
            }
            KeyCode::Char('f') | KeyCode::Char('F') => {
                if self.tab == Tab::Store {
                    self.status_message =
                        "Favoriler Mağaza'da yok — araç listesi veya Komut Rehberi bankası.".into();
                } else if self.tab == Tab::Commands {
                    // Banka favorileri (command_favorites); PATH / Mağaza ile karışmaz.
                    self.toggle_selected_command_favorite();
                } else {
                    self.toggle_selected_favorite();
                }
            }
            KeyCode::Char('K') => self.jump_between_tool_and_command(),
            KeyCode::Char('j') | KeyCode::Down => {
                self.status_message.clear();
                self.move_down();
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.status_message.clear();
                self.move_up();
            }
            KeyCode::Char('h') | KeyCode::Left => {
                // Dikey aksiyon panelinde ← araç listesine döner (↑↓ seçer).
                if self.focus == PanelFocus::ToolActions {
                    self.focus = PanelFocus::Tool;
                } else if self.narrow_mode && self.tab != Tab::Store {
                    // Dar terminalde araç kategorisi paneli gizli olduğundan odak
                    // listede kalır; yön tuşları yanıltıcı olmasın.
                    self.status_message =
                        "Kategori paneli bu genişlikte gizli; terminali genişlet.".into();
                } else {
                    self.focus = self.prev_focus();
                }
            }
            KeyCode::Char('l') | KeyCode::Right => {
                // Aksiyon paneli dikey listedir; → odak taşır (seçim ↑↓ ile).
                self.focus = self.next_focus();
                self.maybe_commit_commands_guide_on_focus();
            }
            KeyCode::Tab => {
                self.focus = self.next_focus_wrapping();
                self.maybe_commit_commands_guide_on_focus();
            }
            KeyCode::BackTab => {
                self.focus = self.prev_focus_wrapping();
            }
            KeyCode::Enter => match self.focus {
                PanelFocus::Category => {
                    self.focus = self.next_focus();
                }
                PanelFocus::Tool => self.select_tool(),
                PanelFocus::ToolDetail => self.activate_tool_detail_focus(),
                PanelFocus::ToolActions => self.select_tool_action(),
                PanelFocus::StoreCategory => {
                    self.focus = PanelFocus::StoreApp;
                }
                PanelFocus::StoreApp => self.select_store_app(),
                PanelFocus::StoreDetail => {
                    self.open_selected_store_detail_link();
                }
                PanelFocus::CommandsSource => {
                    self.focus = if self.commands_mode.needs_group_column() {
                        PanelFocus::CommandsCategory
                    } else {
                        PanelFocus::CommandsList
                    };
                }
                PanelFocus::CommandsCategory => {
                    if self.commands_mode == CommandsBrowseMode::Context {
                        self.toggle_selected_profile();
                    } else {
                        self.commit_commands_guide();
                        self.focus = PanelFocus::CommandsList;
                    }
                }
                PanelFocus::CommandsList => {
                    self.activate_commands_list_item();
                }
                PanelFocus::CommandsDetail => {}
                PanelFocus::ThemePicker => {
                    let _ = self.apply_theme_at_picker_index();
                }
                PanelFocus::LanguagePicker => {
                    let _ = self.apply_language_at_picker_index();
                }
            },
            KeyCode::Char('r') | KeyCode::Char('R') => {
                self.open_quick_access();
            }
            KeyCode::Char('v') | KeyCode::Char('V') => {
                self.open_update_center();
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                self.modal = modal::Modal::ProjectPicker {
                    index: self.project_cursor(),
                };
            }
            KeyCode::Char('s') | KeyCode::Char('S') => {
                // Sol paneldeki Ayarlar sekmesine gider (Güncelle + Tema).
                // Gelişmiş tercihler (terminal, medya…) Ayarlar içinde
                // "Gelişmiş" ile veya Esc sonrası eski modal ile açılabilir.
                self.select_settings_tab();
            }
            KeyCode::Char('g') | KeyCode::Char('G') => {
                // Komut Rehberi: Nova-Commands bankası + yerel PATH keşfi.
                self.select_commands_tab();
            }
            KeyCode::Char('m') | KeyCode::Char('M') => {
                // Mağaza artık ayrı bir modal değil, sol paneldeki "Mağaza"
                // sekmesidir. Bu tuş yalnızca o sekmeye kısayoldur.
                self.select_store_tab();
            }
            KeyCode::Char('u') | KeyCode::Char('U') => {
                // Mağaza sekmesindeyken bu tuş Nova'nın kendi güncellemesini
                // değil, mağaza uygulamalarının canlı sürüm denetimini yapar.
                if self.tab == Tab::Store {
                    self.check_store_updates();
                } else {
                    self.start_nova_update_check();
                }
            }
            KeyCode::Char('o') | KeyCode::Char('O') => {
                self.modal = modal::Modal::FilePicker {
                    state: FilePickerState::new(&self.home_dir),
                };
            }
            KeyCode::Char('a') | KeyCode::Char('A') => {
                self.launch_default_ai_tool();
            }
            KeyCode::Char('n') | KeyCode::Char('N') => {
                self.modal = modal::Modal::ToolForm(Box::default());
            }
            KeyCode::Char('d') | KeyCode::Char('D') => {
                if self.tab == Tab::Store {
                    self.request_store_try();
                } else {
                    self.request_delete_selected();
                }
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                if self.tab == Tab::Store {
                    self.status_message =
                        "Favori filtresi Mağaza'da yok — araç veya Komut Rehberi.".into();
                } else if self.tab == Tab::Commands {
                    if self.commands_mode == CommandsBrowseMode::SystemPath {
                        self.status_message =
                            "Favori filtresi yalnız katalog komutlarında (PATH değil).".into();
                    } else {
                        self.command_favorite_only = !self.command_favorite_only;
                        self.commands_entry_index = 0;
                        if self.command_favorite_only {
                            self.status_message =
                                "Sadece banka favori komutları (Mağaza/araç favorisi değil)."
                                    .into();
                        } else {
                            self.status_message = "Tüm banka komutları gösteriliyor.".into();
                        }
                    }
                } else {
                    self.favorite_only = !self.favorite_only;
                    if self.favorite_only {
                        self.status_message = "Sadece favoriler gösteriliyor.".into();
                    } else {
                        self.status_message = "Tüm araçlar gösteriliyor.".into();
                    }
                }
            }
            // Odaklı panel boyutu: yalnızca `-` / `+` (ve `=` = `+`).
            // `[` / `]` artık boyutlandırmaz; yardımda `-`/`+` gösterilir.
            KeyCode::Char('-') => {
                self.resize_focused_panel(-1);
            }
            KeyCode::Char('=') | KeyCode::Char('+') => {
                self.resize_focused_panel(1);
            }
            _ => {}
        }
        Ok(())
    }

    /// Esc: en içteki açık şeyi kapatır, yoksa bir adım geri gider.
    ///
    /// Sıra: Ayarlar seçicisi → klavye yardımı → Komut Rehberi'nde bir seviye
    /// yukarı → odak bir panel geri → Araçlarım → çıkış onayı. Uygulama yalnız
    /// Araçlarım'da art arda iki Esc ile kapanır.
    fn handle_esc(&mut self) {
        if self.settings_picker.is_some() {
            self.close_settings_picker();
            return;
        }
        if self.show_help {
            self.show_help = false;
            return;
        }
        if self.tab == Tab::Commands && self.commands_esc_back() {
            return;
        }
        if self.prev_focus() != self.focus && self.focus != PanelFocus::Category {
            // Esc bir adım geri gider (detay → liste → kategoriler);
            // uygulamadan yanlışlıkla çıkılmaz.
            self.focus = if self.focus == PanelFocus::ToolActions {
                PanelFocus::Tool
            } else {
                self.prev_focus()
            };
            self.esc_quit_armed = false;
        } else if self.tab != Tab::Tools {
            // Geri gidilecek adım kalmadı: uygulamadan çıkmak yerine
            // Araçlarım'a dön. Çıkış yalnızca Araçlarım'dan (Esc Esc / q).
            self.select_tools_tab();
        } else if self.esc_quit_armed {
            self.running = false;
        } else {
            self.esc_quit_armed = true;
            self.status_message = "Çıkmak için tekrar Esc'ye veya q'ya bas.".into();
        }
    }

    /// Komut Rehberi'nde Esc: bir seviye yukarı çıkar. Gidilecek seviye
    /// yoksa `false` döner (Esc ortak geri adımlarla sürer).
    fn commands_esc_back(&mut self) -> bool {
        if self.commands_task_drill.is_some() {
            // Görev drill-down'dan komut listesine çık — çalıştırma yok.
            self.commands_task_drill = None;
            self.commands_entry_index = 0;
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsStatusTaskBack)
                .to_string();
        } else if self.commands_quick_card {
            // Hızlı referans: kart şeridini kapat, tabloya dön.
            self.close_quick_reference_card();
        } else if self.commands_guide_committed {
            // Progressive breadcrumb: grup/liste seviyesinden moda geri.
            self.commands_guide_committed = false;
            self.focus = PanelFocus::CommandsSource;
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsStatusNavBack)
                .to_string();
        } else {
            return false;
        }
        true
    }

    /// Arama modundaki tuşları işler.
    fn handle_search_key(&mut self, key: crossterm::event::KeyEvent) -> Result<(), NovaError> {
        use crossterm::event::KeyCode;

        match key.code {
            KeyCode::Esc => {
                // İlk Esc aramayı kapatır; uygulama açık kalır.
                self.search_active = false;
                self.search_query.clear();
                self.status_message = "Arama iptal edildi.".into();
            }
            KeyCode::Enter => {
                // Enter aramayı kapatır ve sonuçlara odaklanır.
                self.search_active = false;
                self.focus = self.search_target_focus();
                if self.search_query.is_empty() {
                    self.status_message = "Arama temizlendi.".into();
                } else {
                    let count = self.search_result_count();
                    self.status_message = format!("'{}' için {} sonuç", self.search_query, count);
                }
            }
            KeyCode::Backspace => {
                self.search_query.pop();
                self.reset_tool_selection();
            }
            KeyCode::Down => {
                self.focus = self.search_target_focus();
                self.move_down();
            }
            KeyCode::Up => {
                self.focus = self.search_target_focus();
                self.move_up();
            }
            KeyCode::Char(c) => {
                self.search_query.push(c);
                self.reset_tool_selection();
            }
            _ => {}
        }
        Ok(())
    }

    /// Arama değiştiğinde seçim ilk sonuca döner.
    fn reset_tool_selection(&mut self) {
        self.tool_index = 0;
        self.store_app_index = 0;
        self.commands_entry_index = 0;
        self.reset_tool_action_index();
    }

    /// Seçili banka komutunun favorisini değiştirir (PATH / Mağaza / görev değil).
    fn toggle_selected_command_favorite(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message =
                "Favori yalnız katalog komutlarında (Sistemimde Bulunan değil).".into();
            return;
        }
        if self.commands_list_shows_tasks() {
            self.status_message = "Favori görev satırında değil; önce komuta gir (Enter).".into();
            return;
        }
        let cmds = self.filtered_bank_commands();
        if cmds.is_empty() {
            self.status_message = "Favorilenecek banka komutu yok.".into();
            return;
        }
        let idx = self.commands_entry_index.min(cmds.len() - 1);
        let id = cmds[idx].id.clone();
        let name = cmds[idx].name.clone();
        let now_fav = if self.state.file.command_favorites.contains(&id) {
            self.state.file.command_favorites.remove(&id);
            false
        } else {
            self.state.file.command_favorites.insert(id.clone());
            true
        };
        if let Err(msg) = self.persist_state() {
            self.status_message = format!("Hata: komut favorisi kaydedilemedi ({msg})");
            return;
        }
        self.status_message = if now_fav {
            format!("★ Banka favorisi: {name} (araç/Mağaza favorisi değil)")
        } else {
            format!("☆ Banka favorisi kaldırıldı: {name}")
        };
    }

    /// Banka komutu favori mi?
    pub fn is_command_favorite(&self, id: &str) -> bool {
        self.state.file.command_favorites.contains(id)
    }

    /// Seçili aracın favorisini değiştirir.
    fn toggle_selected_favorite(&mut self) {
        let tools = self.filtered_tools();
        if tools.is_empty() {
            return;
        }
        let idx = self.tool_index.min(tools.len() - 1);
        let entry_id = tools[idx].id.clone();
        let entry_name = tools[idx].name.clone();
        let new_fav = self.catalog.toggle_favorite(&entry_id);
        if new_fav {
            self.state.file.favorites.insert(entry_id.clone());
        } else {
            self.state.file.favorites.remove(&entry_id);
        }
        let saved = self.persist_state();
        let tail = match saved {
            Ok(()) => "",
            Err(msg) => {
                self.status_message = format!("Hata: favori kaydedilemedi ({msg})");
                return;
            }
        };
        if new_fav {
            self.status_message = format!("'{}' favorilere eklendi.{tail}", entry_name);
        } else {
            self.status_message = format!("'{}' favorilerden çıkarıldı.{tail}", entry_name);
        }
    }

    /// Durumu `state.toml`'a yazar.
    ///
    /// İlk çalıştırmada gömülü favorilerin tohumlanması da burada
    /// kalıcılaşır; böylece dosya yokluğu (kullanıcı tüm favorileri
    /// kaldırdığında) yeniden tohumlamaya yol açmaz.
    pub fn persist_state(&mut self) -> Result<(), String> {
        let Some(path) = self.state.path.clone() else {
            return Ok(());
        };
        crate::config::state::save_state(&path, &self.state.file)
    }

    /// Kullanıcıya gösterilecek, zamana göre göreli bir etiket üretir.
    pub fn time_label(&self, at: u64) -> String {
        state::relative_time(now_secs(), at)
    }

    /// İlk çalıştırma tohumunun (gömülü favoriler) diske yazılması gerekiyor
    /// mu? Uygulama açıldığında, tek bir başarılı yazma beklenmeden
    /// çağrılır: kullanıcı hiçbir şey yapmadan çıksa bile durum dosyası
    /// oluşur ve tohum "yokluk" olarak yeniden uygulanmaz.
    pub fn persist_first_run(&mut self) {
        if self.first_run_seed && self.persist_state().is_ok() {
            self.first_run_seed = false;
        }
    }

    /// Aşağı doğru hareket eder.
    fn move_down(&mut self) {
        match self.focus {
            PanelFocus::Category => self.move_tab_down(),
            PanelFocus::Tool => {
                if self.tab == Tab::Settings {
                    self.settings_action_index = (self.settings_action_index + 1).min(6);
                    return;
                }
                let tools = self.filtered_tools();
                if tools.is_empty() {
                    return;
                }
                let max = tools.len().saturating_sub(1);
                let next = (self.tool_index + 1).min(max);
                if next != self.tool_index {
                    self.tool_index = next;
                    self.reset_tool_action_index();
                }
            }
            PanelFocus::ToolDetail => self.move_tool_detail_focus(1),
            PanelFocus::CommandsDetail => {
                self.scroll_commands_detail_down(1);
            }
            PanelFocus::ToolActions => {
                let max = self.selected_tool_actions_len().saturating_sub(1);
                self.tool_action_index = (self.tool_action_index + 1).min(max);
            }
            PanelFocus::StoreCategory => {
                let max = STORE_CATEGORIES.len().saturating_sub(1);
                self.store_category_index = (self.store_category_index + 1).min(max);
                // Kategori değişince uygulama seçimi başa döner.
                self.store_app_index = 0;
            }
            PanelFocus::StoreApp => {
                let apps = self.filtered_store_apps();
                if apps.is_empty() {
                    return;
                }
                let max = apps.len().saturating_sub(1);
                self.store_app_index = (self.store_app_index + 1).min(max);
                self.store_detail_link_index = 0;
            }
            PanelFocus::StoreDetail => {
                let n = crate::ui::store_detail_links(self).len();
                if n == 0 {
                    return;
                }
                self.store_detail_link_index = (self.store_detail_link_index + 1).min(n - 1);
            }
            PanelFocus::CommandsSource => {
                self.set_commands_mode(self.commands_mode.next());
            }
            PanelFocus::CommandsCategory => {
                let max = self.commands_group_len().saturating_sub(1);
                self.commands_category_index = (self.commands_category_index + 1).min(max);
                self.commands_entry_index = 0;
                self.commands_task_drill = None;
                self.commands_detail_scroll = 0;
            }
            PanelFocus::CommandsList => {
                let n = self.commands_list_len();
                if n == 0 {
                    return;
                }
                self.commands_entry_index =
                    (self.commands_entry_index + 1).min(n.saturating_sub(1));
                self.commands_detail_scroll = 0;
            }
            PanelFocus::ThemePicker => {
                let max = crate::ui::UiTheme::all().len().saturating_sub(1);
                self.theme_picker_index = (self.theme_picker_index + 1).min(max);
            }
            PanelFocus::LanguagePicker => {
                let max = crate::i18n::Language::all().len().saturating_sub(1);
                self.language_picker_index = (self.language_picker_index + 1).min(max);
            }
        }
    }

    /// Yukarı doğru hareket eder.
    fn move_up(&mut self) {
        match self.focus {
            PanelFocus::Category => self.move_tab_up(),
            PanelFocus::Tool => {
                if self.tab == Tab::Settings {
                    self.settings_action_index = self.settings_action_index.saturating_sub(1);
                    return;
                }
                let prev = self.tool_index.saturating_sub(1);
                if prev != self.tool_index {
                    self.tool_index = prev;
                    self.reset_tool_action_index();
                }
            }
            PanelFocus::ToolDetail => self.move_tool_detail_focus(-1),
            PanelFocus::CommandsDetail => {
                self.commands_detail_scroll = self
                    .commands_detail_scroll
                    .min(self.commands_detail_scroll_max.get())
                    .saturating_sub(1);
            }
            PanelFocus::ToolActions => {
                // ↑ ilk aksiyondayken araç listesine döner.
                if self.tool_action_index == 0 {
                    self.focus = PanelFocus::Tool;
                } else {
                    self.tool_action_index = self.tool_action_index.saturating_sub(1);
                }
            }
            PanelFocus::StoreCategory => {
                self.store_category_index = self.store_category_index.saturating_sub(1);
                self.store_app_index = 0;
            }
            PanelFocus::StoreApp => {
                self.store_app_index = self.store_app_index.saturating_sub(1);
                self.store_detail_link_index = 0;
            }
            PanelFocus::StoreDetail => {
                self.store_detail_link_index = self.store_detail_link_index.saturating_sub(1);
            }
            PanelFocus::CommandsSource => {
                self.set_commands_mode(self.commands_mode.prev());
            }
            PanelFocus::CommandsCategory => {
                self.commands_category_index = self.commands_category_index.saturating_sub(1);
                self.commands_entry_index = 0;
                self.commands_task_drill = None;
                self.commands_detail_scroll = 0;
            }
            PanelFocus::CommandsList => {
                self.commands_entry_index = self.commands_entry_index.saturating_sub(1);
                self.commands_detail_scroll = 0;
            }
            PanelFocus::ThemePicker => {
                self.theme_picker_index = self.theme_picker_index.saturating_sub(1);
            }
            PanelFocus::LanguagePicker => {
                self.language_picker_index = self.language_picker_index.saturating_sub(1);
            }
        }
    }

    /// Sekme listesinde aşağı hareket eder.
    ///
    /// Görünür (kurulu araçlı) kategoriler → Komut Rehberi → Mağaza → Ayarlar.
    /// Odak Category panelinde kalır (`m` / `select_store_tab` odak değiştirir).
    fn move_tab_down(&mut self) {
        match self.tab {
            Tab::Settings => return,
            Tab::Store => {
                self.set_tab(Tab::Settings);
                self.settings_action_index = 0;
                return;
            }
            Tab::Commands => {
                self.set_tab(Tab::Store);
                self.store_category_index = 0;
                self.store_app_index = 0;
                return;
            }
            Tab::Tools => {}
        }
        let visible = self.visible_category_indices();
        if visible.is_empty() {
            self.select_commands_tab();
            self.focus = PanelFocus::Category;
            return;
        }
        if let Some(pos) = visible.iter().position(|&i| i == self.category_index) {
            if pos + 1 < visible.len() {
                self.category_index = visible[pos + 1];
                self.tool_index = 0;
                self.reset_tool_action_index();
            } else {
                self.select_commands_tab();
                self.focus = PanelFocus::Category;
            }
        } else {
            self.category_index = visible[0];
            self.tool_index = 0;
            self.reset_tool_action_index();
        }
    }

    /// Sekme listesinde yukarı hareket eder.
    fn move_tab_up(&mut self) {
        match self.tab {
            Tab::Settings => {
                // select_store_tab tema/dil seçicilerini de kapatır.
                self.select_store_tab();
                self.focus = PanelFocus::Category;
                return;
            }
            Tab::Store => {
                self.select_commands_tab();
                self.focus = PanelFocus::Category;
                return;
            }
            Tab::Commands => {
                self.set_tab(Tab::Tools);
                let visible = self.visible_category_indices();
                self.category_index = visible.last().copied().unwrap_or(0);
                self.tool_index = 0;
                self.reset_tool_action_index();
                return;
            }
            Tab::Tools => {}
        }
        let visible = self.visible_category_indices();
        if let Some(pos) = visible.iter().position(|&i| i == self.category_index) {
            if pos > 0 {
                self.category_index = visible[pos - 1];
                self.tool_index = 0;
                self.reset_tool_action_index();
            }
        } else if let Some(&first) = visible.first() {
            self.category_index = first;
            self.tool_index = 0;
            self.reset_tool_action_index();
        }
    }

    /// Etkin sekmeyi değiştirir. Sekme yalnız buradan değişir: Ayarlar'dan
    /// çıkınca tema/dil seçicisi kapanır, böylece başka bir sekmede açık
    /// kalamaz.
    pub fn set_tab(&mut self, tab: Tab) {
        if tab != Tab::Settings {
            self.settings_picker = None;
        }
        self.tab = tab;
    }

    /// Araçlarım ekranına döner (Komutlar / Mağaza / Ayarlar'dan Esc).
    pub fn select_tools_tab(&mut self) {
        self.set_tab(Tab::Tools);
        self.esc_quit_armed = false;
        let visible = self.visible_category_indices();
        if !visible.contains(&self.category_index) {
            self.category_index = visible.first().copied().unwrap_or(0);
            self.tool_index = 0;
        }
        self.reset_tool_action_index();
        self.focus = if self.narrow_mode {
            PanelFocus::Tool
        } else {
            PanelFocus::Category
        };
        self.status_message = "Araçlarım. Çıkmak için Esc'ye iki kez veya q'ya bas.".into();
    }

    /// Komut Rehberi sekmesine geçer (`g` kısayolu).
    ///
    /// Görev odaklı IA: Başlangıç → görev → bağlam → tüm komutlar → PATH.
    /// Mağaza kataloğu buraya karışmaz; komutlar otomatik çalıştırılmaz.
    pub fn select_commands_tab(&mut self) {
        self.set_tab(Tab::Commands);
        self.commands_mode = CommandsBrowseMode::Start;
        self.commands_category_index = 0;
        self.commands_entry_index = 0;
        self.commands_task_drill = None;
        self.commands_guide_committed = false;
        self.seed_commands_host_filters_if_needed();
        self.refresh_local_commands_stub();
        self.focus = PanelFocus::CommandsList;
        self.apply_saved_commands_level();
        let chips = self.commands_filters.summary_chips();
        if chips.is_empty() {
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsStatusOpened)
                .to_string();
        } else {
            self.status_message = format!(
                "{} · {} · {}",
                self.ui_lang().t(crate::i18n::Msg::CommandsStatusOpened),
                self.ui_lang()
                    .t(crate::i18n::Msg::CommandsHostFilterDefault),
                chips.join(" ")
            );
        }
    }

    /// Güvenilir host OS/distro’yu düzenlenebilir süzgeç varsayılanı yap (bir kez).
    fn seed_commands_host_filters_if_needed(&mut self) {
        if self.commands_host_filter_seeded {
            return;
        }
        self.commands_host_filter_seeded = true;
        let distros = commands::bank_distro_values(&self.commands_bank.commands);
        let (os, distro) = commands::host_filter_defaults(&distros);
        // Yalnız boş süzgeçte uygula — kullanıcının önceki seçimini ezme.
        if self.commands_filters.os.is_none() {
            self.commands_filters.os = os;
        }
        if self.commands_filters.distro.is_none() {
            self.commands_filters.distro = distro;
        }
    }

    /// Mağaza sekmesine geçer.
    ///
    /// `m` kısayolu da budur. Odağı doğrudan uygulama listesine götürür:
    /// kullanıcı kurulum eylemini hemen görebilsin diye.
    pub fn select_store_tab(&mut self) {
        self.set_tab(Tab::Store);
        self.store_category_index = 0;
        self.store_app_index = 0;
        self.focus = PanelFocus::StoreApp;
        self.status_message =
            "Mağaza: solda mağaza kategorileri, sağda o kategorideki uygulamalar.".into();
    }

    /// Ayarlar sekmesine geçer (Mağaza'nın altı).
    pub fn select_settings_tab(&mut self) {
        self.set_tab(Tab::Settings);
        self.settings_picker = None;
        self.settings_action_index = 0;
        self.focus = PanelFocus::Tool;
        self.status_message = "Ayarlar: Nova güncelle / Mağaza kataloğu / Komut bankası / Özel araç / Tema / Dil. Enter uygular."
            .into();
    }

    /// Sol panelde seçili sekmenin satır indeksi (çizilen liste üzerinden).
    ///
    /// Satırlar: görünür kategoriler + Komut Rehberi + Mağaza + Ayarlar.
    pub fn selected_tab_index(&self) -> usize {
        let visible = self.visible_category_indices();
        let n = visible.len();
        match self.tab {
            Tab::Settings => n + 2,
            Tab::Store => n + 1,
            Tab::Commands => n,
            Tab::Tools => visible
                .iter()
                .position(|&i| i == self.category_index)
                .unwrap_or(0),
        }
    }

    /// Sol paneldeki satıra göre sekmeyi seçer.
    ///
    /// Görünür kategori satırlarından sonra Komut Rehberi, Mağaza, en sonda Ayarlar.
    pub fn set_tab_index(&mut self, row: usize) {
        let visible = self.visible_category_indices();
        if row < visible.len() {
            self.set_tab(Tab::Tools);
            self.category_index = visible[row];
            self.tool_index = 0;
            self.store_app_index = 0;
            self.reset_tool_action_index();
        } else if row == visible.len() {
            self.select_commands_tab();
        } else if row == visible.len() + 1 {
            self.select_store_tab();
        } else {
            self.select_settings_tab();
        }
    }

    /// Yerel PATH keşfini yeniler (bank eşleşmesi yalnız `bank_id`).
    pub fn refresh_local_commands(&mut self) {
        self.commands_local = commands::local::discover_path(
            Some(&self.commands_bank),
            commands::local::DEFAULT_PATH_DISCOVERY_LIMIT,
        );
    }

    /// Eski ad — [`Self::refresh_local_commands`].
    pub fn refresh_local_commands_stub(&mut self) {
        self.refresh_local_commands();
    }

    /// Dual-concept kaynak (PATH keşfi ↔ banka).
    pub fn commands_source(&self) -> CommandsSource {
        self.commands_mode.source()
    }

    /// Banka kategorileri (sıralı, tekil) — Tüm komutlar modu.
    pub fn commands_bank_categories(&self) -> Vec<&str> {
        bank_categories(&self.commands_bank)
    }

    /// Gezinme modunu değiştirir; liste/grup seçimini sıfırlar.
    pub fn set_commands_mode(&mut self, mode: CommandsBrowseMode) {
        self.commands_mode = mode;
        self.commands_category_index = 0;
        self.commands_entry_index = 0;
        self.commands_task_drill = None;
        self.commands_guide_committed = false;
        self.commands_detail_scroll = 0;
        // Kart şeridi yalnız hızlı referansta geçerli.
        if mode != CommandsBrowseMode::QuickReference {
            self.commands_quick_card = false;
        }
        if mode == CommandsBrowseMode::SystemPath {
            self.refresh_local_commands_stub();
        }
    }

    /// Rota satırından bir rota seçer ve odağı içeriğe taşır.
    pub fn select_commands_route(&mut self, index: usize) {
        if index >= CommandsBrowseMode::ALL.len() {
            return;
        }
        self.set_commands_mode(CommandsBrowseMode::from_index(index));
        self.commands_guide_committed = false;
        self.focus = if self.commands_mode.needs_group_column() {
            PanelFocus::CommandsCategory
        } else {
            PanelFocus::CommandsList
        };
    }

    /// İlk açılış seviye sorusu henüz yanıtlanmadıysa gösterir.
    ///
    /// Yalnızca `main` çağırır; testler ve başka modallar etkilenmez.
    pub fn open_onboarding_if_needed(&mut self) {
        if !self.state.file.onboarding_done && matches!(self.modal, modal::Modal::None) {
            self.modal = modal::Modal::Onboarding { index: 0 };
        }
    }

    /// Seviye sorusunu kapatır ve yanıtı kalıcı olarak kaydeder.
    ///
    /// Ekran değişmez: Nova her zaman Araçlarım'da açılır. Kayıtlı seviye,
    /// Komutlar ilk açıldığında uygulanır (bkz. [`Self::apply_saved_commands_level`]).
    /// 0 → Başlangıç rotası, 1 → Tüm komutlar + orta seviye,
    /// 2 → Tüm komutlar + ileri seviye. `None` (Esc) yalnızca geçer.
    pub fn finish_onboarding(&mut self, choice: Option<usize>) {
        self.modal = modal::Modal::None;
        self.state.file.onboarding_done = true;
        if let Some(choice) = choice {
            self.state.file.commands_level = Some(choice.min(2) as u8);
        }
        let saved = self.persist_state();
        self.status_message = match (choice, saved) {
            (_, Err(e)) => e,
            (Some(_), Ok(())) => {
                "Seviyen kaydedildi. Komutlar (G) bu seviyeden başlayacak; soru bir daha sorulmayacak."
                    .into()
            }
            (None, Ok(())) => "Seviye sorusu geçildi; bir daha sorulmayacak.".into(),
        };
    }

    /// Kayıtlı seviyeyi Komutlar'a uygular (oturumda bir kez).
    fn apply_saved_commands_level(&mut self) {
        if self.commands_level_applied {
            return;
        }
        self.commands_level_applied = true;
        let Some(level) = self.state.file.commands_level else {
            return;
        };
        self.commands_filters.learning = commands::LearningLevelFilter::All;
        match level {
            0 => self.select_commands_route(0),
            _ => {
                let idx = CommandsBrowseMode::ALL
                    .iter()
                    .position(|m| *m == CommandsBrowseMode::AllCommands)
                    .unwrap_or(0);
                self.select_commands_route(idx);
                self.commands_filters.learning = if level == 1 {
                    commands::LearningLevelFilter::Intermediate
                } else {
                    commands::LearningLevelFilter::Advanced
                };
                // Seviye süzgecinde boş kalmayan ilk kategoriyi seç.
                for i in 0..self.commands_group_len() {
                    self.commands_category_index = i;
                    self.commands_entry_index = 0;
                    if self.commands_list_len() > 0 {
                        break;
                    }
                }
                self.focus = PanelFocus::CommandsList;
            }
        }
    }

    /// Araç kartından komut kartına: aracın programıyla eşleşen banka komutu.
    pub fn bank_command_for_tool(
        &self,
        entry: &crate::catalog::CatalogEntry,
    ) -> Option<&commands::CommandEntry> {
        let exe = std::path::Path::new(entry.executable.trim())
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        [exe, entry.id.as_str()]
            .into_iter()
            .filter(|n| !n.is_empty())
            .find_map(|n| self.commands_bank.find_by_id_or_name(n))
    }

    /// Komut kartından araç kartına: bu komutu çalıştıran kurulu araç.
    pub fn launcher_tool_for_command(
        &self,
        cmd: &commands::CommandEntry,
    ) -> Option<&crate::catalog::CatalogEntry> {
        self.catalog.entries().iter().find(|e| {
            e.status == crate::detection::InstalledStatus::Installed
                && !self.hidden.contains(&e.id)
                && self
                    .bank_command_for_tool(e)
                    .is_some_and(|c| c.id == cmd.id)
        })
    }

    /// Komut sekmesinde seçili banka komutu (görev / kavram satırı değilse).
    pub fn selected_bank_command(&self) -> Option<&commands::CommandEntry> {
        if self.tab != Tab::Commands
            || self.commands_mode == CommandsBrowseMode::SystemPath
            || self.commands_list_shows_tasks()
            || self.commands_list_shows_concepts()
        {
            return None;
        }
        let cmds = self.filtered_bank_commands();
        cmds.get(self.commands_entry_index.min(cmds.len().saturating_sub(1)))
            .copied()
    }

    /// Banka komutunun kartını açar: Tüm komutlar → kategorisi → komut.
    pub fn open_command_card(&mut self, id: &str) -> bool {
        let Some(category) = self
            .commands_bank
            .find_by_id_or_name(id)
            .map(|c| (c.id.clone(), c.category.clone()))
        else {
            return false;
        };
        let (cmd_id, cat) = category;
        self.search_query.clear();
        self.search_active = false;
        self.select_commands_tab();
        self.command_favorite_only = false;
        let idx = CommandsBrowseMode::ALL
            .iter()
            .position(|m| *m == CommandsBrowseMode::AllCommands)
            .unwrap_or(0);
        self.select_commands_route(idx);
        if let Some(ci) = self
            .commands_bank_categories()
            .iter()
            .position(|c| *c == cat)
        {
            self.commands_category_index = ci;
        }
        let find = |app: &Self| {
            app.filtered_bank_commands()
                .iter()
                .position(|c| c.id == cmd_id)
        };
        // Süzgeç komutu gizliyorsa süzgeçleri temizle (kart yine açılsın).
        let found = find(self).or_else(|| {
            self.commands_filters.clear();
            find(self)
        });
        if let Some(ei) = found {
            self.commands_entry_index = ei;
        }
        self.commands_detail_scroll = 0;
        self.focus = PanelFocus::CommandsList;
        true
    }

    /// Kurulu aracı Araçlarım listesinde seçer.
    pub fn open_tool_in_launcher(&mut self, tool_id: &str) -> bool {
        let Some(category) = self.catalog.get_by_id(tool_id).map(|e| e.category.clone()) else {
            return false;
        };
        let Some(cat_idx) = CATEGORIES.iter().position(|c| *c == category) else {
            return false;
        };
        self.search_query.clear();
        self.search_active = false;
        self.favorite_only = false;
        self.set_tab(Tab::Tools);
        self.category_index = cat_idx;
        let Some(ti) = self.filtered_tools().iter().position(|e| e.id == tool_id) else {
            return false;
        };
        self.tool_index = ti;
        self.reset_tool_action_index();
        self.focus = PanelFocus::Tool;
        true
    }

    /// `K`: araç kartı ↔ komut kartı arasında geçiş.
    fn jump_between_tool_and_command(&mut self) {
        if self.tab == Tab::Commands {
            let target = self
                .selected_bank_command()
                .and_then(|c| self.launcher_tool_for_command(c))
                .map(|e| e.id.clone());
            match target {
                Some(id) => {
                    self.open_tool_in_launcher(&id);
                }
                None => {
                    self.status_message = "Bu komut Araçlarım'da kurulu bir araç değil.".into();
                }
            }
        } else if !matches!(self.tab, Tab::Store | Tab::Settings) {
            let target = self
                .selected_tool()
                .and_then(|e| self.bank_command_for_tool(e))
                .map(|c| c.id.clone());
            match target {
                Some(id) => {
                    self.open_command_card(&id);
                }
                None => {
                    self.status_message = "Bu araç için Komut Rehberi'nde kart yok.".into();
                }
            }
        }
    }

    /// Komut PATH'te var mı? Sonuç önbelleğe alınır (çizim her karede sorar).
    pub fn command_on_path(&self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\', ' ']) {
            return false;
        }
        if let Some(v) = self.command_on_path_cache.borrow().get(name) {
            return *v;
        }
        let found = which::which(name).is_ok();
        self.command_on_path_cache
            .borrow_mut()
            .insert(name.to_string(), found);
        found
    }

    /// Bu bilgisayarın dağıtımına uyan kurulum komutu (yoksa `None`).
    pub fn command_install_line(&self, cmd: &crate::commands::CommandEntry) -> Option<String> {
        let distro = self.host_distro.as_deref()?;
        commands::install_line::install_line_for(cmd, distro)
    }

    /// Gezinme (mod) sütunu çizilsin mi? Commit sonrası breadcrumb'a alınır.
    ///
    /// Geniş ekranda gezinme sütunu yoktur: rotalar başlık altındaki satırdadır.
    pub fn commands_mode_panel_visible(&self) -> bool {
        self.narrow_mode
            && (!self.commands_mode.needs_group_column() || !self.commands_guide_committed)
    }

    /// Gruplu modda liste/detaya inince mod panelini breadcrumb'a alır (max 3 panel).
    pub fn commit_commands_guide(&mut self) {
        if self.commands_mode.needs_group_column() {
            self.commands_guide_committed = true;
            if self.focus == PanelFocus::CommandsSource {
                self.focus = PanelFocus::CommandsCategory;
            }
        }
    }

    fn maybe_commit_commands_guide_on_focus(&mut self) {
        if self.tab != Tab::Commands {
            return;
        }
        if matches!(
            self.focus,
            PanelFocus::CommandsList | PanelFocus::CommandsDetail
        ) {
            self.commit_commands_guide();
        }
    }

    /// Progressive breadcrumb (mod › grup › görev).
    pub fn commands_breadcrumb(&self) -> String {
        use crate::i18n::Msg;
        let lang = self.ui_lang();
        let sep = lang.t(Msg::CommandsBreadcrumbSep);
        let mut parts =
            vec![crate::i18n::commands_mode_label(self.commands_mode, lang).to_string()];
        if self.commands_mode.needs_group_column() {
            let group = match self.commands_mode {
                CommandsBrowseMode::ByTask => self
                    .commands_bank
                    .task_categories()
                    .get(self.commands_category_index)
                    .map(|c| lang.bank_category(c).to_string()),
                CommandsBrowseMode::Context => self
                    .commands_bank
                    .profiles
                    .get(self.commands_category_index)
                    .map(|p| p.name.pick(lang.id()).to_string()),
                CommandsBrowseMode::AllCommands => self
                    .commands_bank_categories()
                    .get(self.commands_category_index)
                    .copied()
                    .map(|c| lang.bank_category(c).to_string()),
                _ => None,
            };
            if let Some(g) = group {
                parts.push(g);
            }
        }
        if let Some(ref tid) = self.commands_task_drill {
            if let Some(task) = self.commands_bank.find_task(tid) {
                parts.push(task.name.pick(lang.id()).to_string());
            }
        }
        parts.join(sep)
    }

    /// Grup sütunu satır sayısı.
    pub fn commands_group_len(&self) -> usize {
        match self.commands_mode {
            CommandsBrowseMode::ByTask => self.commands_bank.task_categories().len(),
            CommandsBrowseMode::Context => self.commands_bank.profiles.len(),
            CommandsBrowseMode::AllCommands => self.commands_bank_categories().len(),
            _ => 0,
        }
    }

    /// Liste satır sayısı (görev / komut / checklist / PATH).
    pub fn commands_list_len(&self) -> usize {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.filtered_local_commands().len()
        } else if self.commands_mode == CommandsBrowseMode::ServerSecurity {
            self.filtered_checklist_steps().len()
        } else if self.commands_list_shows_tasks() {
            self.filtered_tasks().len()
        } else if self.commands_list_shows_concepts() {
            self.filtered_concepts().len()
        } else {
            self.filtered_bank_commands().len()
        }
    }

    /// Liste şu an görev satırları mı gösteriyor?
    pub fn commands_list_shows_tasks(&self) -> bool {
        self.commands_mode == CommandsBrowseMode::ByTask && self.commands_task_drill.is_none()
    }

    /// Başlangıç: konu (konsept) listesi — arama yokken.
    pub fn commands_list_shows_concepts(&self) -> bool {
        self.commands_mode == CommandsBrowseMode::Start && self.search_query.is_empty()
    }

    /// Başlangıç konuları (konseptler); arama/süzgeç dürüstçe boş bırakabilir.
    pub fn filtered_concepts(&self) -> Vec<&commands::ConceptEntry> {
        let mut concepts: Vec<&commands::ConceptEntry> = self
            .commands_bank
            .concepts
            .iter()
            .filter(|c| {
                !self.hide_command_drafts()
                    || c.verification.status != commands::VerificationStatus::Draft
            })
            .collect();
        if !self.search_query.is_empty() {
            let q = self.search_query.to_ascii_lowercase();
            let lang = self.ui_lang().id();
            concepts.retain(|c| {
                c.id.to_ascii_lowercase().contains(&q)
                    || c.title.pick(lang).to_ascii_lowercase().contains(&q)
                    || c.summary.pick(lang).to_ascii_lowercase().contains(&q)
                    || c.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
                    || c.related_commands
                        .iter()
                        .any(|id| id.to_ascii_lowercase().contains(&q))
            });
        }
        // Öğrenme yolu sırası (start_learning ile aynı PATH_ORDER önceliği).
        const PATH_ORDER: &[&str] = &[
            "terminal-basics",
            "path",
            "shell-pipes-redirection",
            "permissions",
            "networking-basics",
            "json-data",
            "package-managers",
            "storage",
            "systemd",
            "debugging",
        ];
        concepts.sort_by_key(|c| {
            PATH_ORDER
                .iter()
                .position(|id| *id == c.id)
                .unwrap_or(usize::MAX)
        });
        concepts
    }

    /// Sunucu güvenlik kontrol listesi adımları.
    pub fn filtered_checklist_steps(&self) -> Vec<commands::ChecklistStepView> {
        let mut steps = commands::server_security_steps(&self.commands_bank);
        if self.search_query.is_empty() {
            return steps;
        }
        let q = self.search_query.to_ascii_lowercase();
        let lang = self.ui_lang().id();
        steps.retain(|s| {
            s.id.to_ascii_lowercase().contains(&q)
                || s.title.pick(lang).to_ascii_lowercase().contains(&q)
                || s.summary.pick(lang).to_ascii_lowercase().contains(&q)
                || s.related_commands
                    .iter()
                    .any(|c| c.to_ascii_lowercase().contains(&q))
        });
        steps
    }

    /// Checklist adım durumu (yerel state; yoksa unchecked).
    pub fn checklist_step_state(
        &self,
        step: &commands::ChecklistStepView,
    ) -> commands::ChecklistStepState {
        use commands::ChecklistStepState;
        match self
            .state
            .file
            .command_checklist
            .get(&step.state_key_for(&self.checklist_target))
            .map(|s| s.as_str())
        {
            Some("ok") => ChecklistStepState::Ok,
            Some("review") => ChecklistStepState::Review,
            Some("na") => ChecklistStepState::Na,
            _ => ChecklistStepState::Unchecked,
        }
    }

    fn cycle_selected_checklist_state(&mut self) {
        let steps = self.filtered_checklist_steps();
        let Some(step) = steps
            .get(self.commands_entry_index.min(steps.len().saturating_sub(1)))
            .cloned()
        else {
            self.status_message = "Kontrol listesi boş.".into();
            return;
        };
        let next = self.checklist_step_state(&step).next();
        let key = step.state_key_for(&self.checklist_target);
        if next == commands::ChecklistStepState::Unchecked {
            self.state.file.command_checklist.remove(&key);
        } else {
            self.state
                .file
                .command_checklist
                .insert(key, next.as_str().to_string());
        }
        let lang = self.ui_lang().id();
        let _ = self.persist_state();
        self.status_message = format!(
            "{}: {} → {}",
            self.ui_lang().t(crate::i18n::Msg::CommandsChecklistStatus),
            step.title.pick(lang),
            next.label(lang)
        );
    }

    /// Etkin checklist hedefinin görünen adı (varsayılan dil ile yerelleşir).
    pub fn checklist_target_display_name(&self) -> String {
        let lang = self.ui_lang();
        match self.state.checklist_target_by_id(&self.checklist_target) {
            Some(t)
                if t.id == commands::CHECKLIST_DEFAULT_TARGET
                    && commands::is_default_checklist_target_name(&t.name) =>
            {
                lang.t(crate::i18n::Msg::CommandsChecklistTargetThisDevice)
                    .to_string()
            }
            Some(t) => t.name.clone(),
            None if self.checklist_target == commands::CHECKLIST_DEFAULT_TARGET => lang
                .t(crate::i18n::Msg::CommandsChecklistTargetThisDevice)
                .to_string(),
            None => self.checklist_target.clone(),
        }
    }

    fn checklist_target_cursor(&self) -> usize {
        self.state
            .checklist_targets()
            .iter()
            .position(|t| t.id == self.checklist_target)
            .unwrap_or(0)
    }

    fn open_checklist_target_picker(&mut self) {
        self.state.ensure_checklist_targets(self.ui_lang().id());
        self.modal = modal::Modal::ChecklistTargetPicker {
            index: self.checklist_target_cursor(),
        };
    }

    fn activate_checklist_target_at(&mut self, index: usize) {
        let Some(target) = self.state.checklist_targets().get(index).cloned() else {
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsChecklistTargetEmpty)
                .to_string();
            return;
        };
        self.checklist_target = target.id.clone();
        self.state.set_prefs_checklist_target(&target.id);
        let _ = self.persist_state();
        self.status_message = format!(
            "{}: {}",
            self.ui_lang()
                .t(crate::i18n::Msg::CommandsChecklistTargetActive),
            self.checklist_target_display_name()
        );
    }

    fn cycle_commands_os_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "OS süzgeci yalnız bankada (PATH değil).".into();
            return;
        }
        let values = commands::bank_os_values(&self.commands_bank.commands);
        self.commands_filters.os = commands::cycle_optional(&self.commands_filters.os, &values);
        self.after_commands_filter_change();
    }

    fn cycle_commands_distro_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "Distro süzgeci yalnız bankada.".into();
            return;
        }
        let values = commands::bank_distro_values(&self.commands_bank.commands);
        self.commands_filters.distro =
            commands::cycle_optional(&self.commands_filters.distro, &values);
        self.after_commands_filter_change();
    }

    fn cycle_commands_shell_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "Shell süzgeci yalnız bankada.".into();
            return;
        }
        let values = commands::bank_shell_values(&self.commands_bank.commands);
        self.commands_filters.shell =
            commands::cycle_optional(&self.commands_filters.shell, &values);
        self.after_commands_filter_change();
    }

    fn cycle_commands_learning_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "Seviye süzgeci yalnız bankada.".into();
            return;
        }
        self.commands_filters.learning = self.commands_filters.learning.next();
        self.after_commands_filter_change();
    }

    fn cycle_commands_risk_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "Risk süzgeci yalnız bankada.".into();
            return;
        }
        self.commands_filters.risk = commands::cycle_risk(self.commands_filters.risk);
        self.after_commands_filter_change();
    }

    fn cycle_commands_profile_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "Profil süzgeci yalnız bankada.".into();
            return;
        }
        let values: Vec<String> = self
            .commands_bank
            .profiles
            .iter()
            .map(|p| p.id.clone())
            .collect();
        self.commands_filters.profile =
            commands::cycle_optional(&self.commands_filters.profile, &values);
        self.after_commands_filter_change();
    }

    fn after_commands_filter_change(&mut self) {
        self.commands_entry_index = 0;
        self.commands_detail_scroll = 0;
        let chips = self.commands_filters.summary_chips();
        if chips.is_empty() {
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsFilterCleared)
                .to_string();
        } else {
            self.status_message = format!(
                "{} · {}",
                self.ui_lang().t(crate::i18n::Msg::CommandsFilterHint),
                chips.join(" ")
            );
        }
    }

    /// Banka komutları — moda göre süzülür; Local ile birleştirilmez.
    ///
    /// Arama doluyken Tüm komutlar / Başlangıç / bağlamda geniş tarama;
    /// boşken moda özgü küme. Favori süzgeci yalnız komut listelerinde.
    pub fn filtered_bank_commands(&self) -> Vec<&commands::CommandEntry> {
        let searching = !self.search_query.is_empty();
        let mode = self.commands_mode;
        let start_order = if mode == CommandsBrowseMode::Start && !searching {
            commands::start_learning_command_ids(&self.commands_bank)
        } else {
            Vec::new()
        };
        let start_ids: std::collections::BTreeSet<&str> =
            start_order.iter().map(|s| s.as_str()).collect();
        let profile_cmd_ids = if mode == CommandsBrowseMode::Context && !searching {
            self.context_related_command_ids()
        } else {
            std::collections::BTreeSet::new()
        };
        let drill_ids: std::collections::BTreeSet<&str> =
            if let Some(ref tid) = self.commands_task_drill {
                self.commands_bank
                    .find_task(tid)
                    .map(|t| t.related_commands.iter().map(|s| s.as_str()).collect())
                    .unwrap_or_default()
            } else {
                std::collections::BTreeSet::new()
            };
        let cats = self.commands_bank_categories();
        let cat = cats
            .get(self.commands_category_index)
            .copied()
            .unwrap_or("");

        let profile_filter_ids: std::collections::BTreeSet<&str> =
            if let Some(ref pid) = self.commands_filters.profile {
                self.commands_bank
                    .find_profile(pid)
                    .map(|p| p.related_commands.iter().map(|s| s.as_str()).collect())
                    .unwrap_or_default()
            } else {
                std::collections::BTreeSet::new()
            };

        // Niyetle arama: "dosya nasıl sıkıştırılır" gibi cümleler için puan.
        let intent_scores: std::collections::HashMap<&str, u32> = if searching {
            self.commands_bank
                .commands
                .iter()
                .map(|c| (c.id.as_str(), commands::intent_score(c, &self.search_query)))
                .collect()
        } else {
            std::collections::HashMap::new()
        };
        let intent_of = |c: &commands::CommandEntry| -> u32 {
            intent_scores.get(c.id.as_str()).copied().unwrap_or(0)
        };
        // Yalnız niyetle eşleşenler için eşik: en iyi puanın yarısı — "dosya"
        // gibi tek ortak kelime tüm dosya komutlarını listeye dökmesin.
        let intent_floor = intent_scores
            .values()
            .copied()
            .max()
            .map(|best| (best / 2).max(commands::MIN_INTENT_SCORE))
            .unwrap_or(commands::MIN_INTENT_SCORE);

        let mut cmds: Vec<&commands::CommandEntry> = self
            .commands_bank
            .commands
            .iter()
            .filter(|c| {
                if mode == CommandsBrowseMode::ServerSecurity
                    || mode == CommandsBrowseMode::SystemPath
                {
                    return false;
                }
                if !self.bank_command_passes_filters(c) {
                    return false;
                }
                if !profile_filter_ids.is_empty()
                    && !profile_filter_ids.contains(c.id.as_str())
                    && !profile_filter_ids.contains(c.name.as_str())
                {
                    return false;
                }
                if !self.matches_command_search(c) && intent_of(c) < intent_floor {
                    return false;
                }
                if mode == CommandsBrowseMode::QuickReference {
                    // Hızlı referans: tüm banka + bölüm süzgeci (arama zaten uygulandı).
                    return match &self.commands_quick_category {
                        Some(cat) => c.category.eq_ignore_ascii_case(cat),
                        None => true,
                    };
                }
                if searching {
                    // Arama: katalog genelinde (PATH / checklist değil).
                    return true;
                }
                match mode {
                    CommandsBrowseMode::Start => {
                        start_ids.contains(c.id.as_str()) || start_ids.contains(c.name.as_str())
                    }
                    CommandsBrowseMode::ByTask => {
                        !drill_ids.is_empty()
                            && (drill_ids.contains(c.id.as_str())
                                || drill_ids.contains(c.name.as_str()))
                    }
                    CommandsBrowseMode::Context => {
                        profile_cmd_ids.contains(c.id.as_str())
                            || profile_cmd_ids.contains(c.name.as_str())
                    }
                    CommandsBrowseMode::AllCommands => c.category == cat,
                    CommandsBrowseMode::ServerSecurity | CommandsBrowseMode::SystemPath => false,
                    CommandsBrowseMode::QuickReference => true,
                }
            })
            .collect();

        // Başlangıç: öğrenme sırasını koru.
        if mode == CommandsBrowseMode::Start && !searching {
            cmds.sort_by_key(|c| {
                start_order
                    .iter()
                    .position(|id| id == &c.id || id == &c.name)
                    .unwrap_or(usize::MAX)
            });
        }
        // Hızlı referans: alfabetik — tablo okunabilirliği (komut adı).
        if mode == CommandsBrowseMode::QuickReference {
            cmds.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        }
        // Aramada en iyi eşleşme üste: tam ad, sonra adla başlayan, sonra diğerleri.
        if searching {
            let q = self.search_query.trim().to_lowercase();
            let rank = |c: &commands::CommandEntry| {
                let name = c.name.to_lowercase();
                if name == q || c.aliases.iter().any(|a| a.to_lowercase() == q) {
                    0u8
                } else if name.starts_with(&q) {
                    1
                } else if name.contains(&q) {
                    2
                } else {
                    3
                }
            };
            // Aynı kovada niyet puanı yüksek olan üste (cümle sorguları).
            cmds.sort_by_key(|c| (rank(c), std::cmp::Reverse(intent_of(c))));
        }
        cmds
    }

    /// Hızlı referans tablosunun bölüm süzgeç değerleri (`Tümü` + banka kategorileri).
    pub fn quick_reference_categories(&self) -> Vec<Option<String>> {
        let mut out: Vec<Option<String>> = vec![None];
        for cat in self.commands_bank_categories() {
            out.push(Some(cat.to_string()));
        }
        out
    }

    /// Bölüm süzgecini döngüle (`Tümü` → ilk kategori → … → `Tümü`).
    pub fn cycle_quick_reference_category(&mut self) {
        let values = self.quick_reference_categories();
        let current = self.commands_quick_category.clone();
        let next = values
            .iter()
            .position(|v| *v == current)
            .map(|i| values[(i + 1) % values.len()].clone())
            .unwrap_or(None);
        self.commands_quick_category = next;
        self.commands_entry_index = 0;
        self.commands_detail_scroll = 0;
        let lang = self.ui_lang();
        let label = match &self.commands_quick_category {
            Some(cat) => lang.bank_category(cat).to_string(),
            None => lang.t(crate::i18n::Msg::CommandsQuickFilterAll).to_string(),
        };
        self.status_message = format!(
            "{}: {label}",
            lang.t(crate::i18n::Msg::CommandsQuickFilterSection)
        );
    }

    /// Hızlı referans kart şeridini aç/kapat (Enter).
    ///
    /// Tablo birincil görünümdür; kart açılınca tablo küçülür, komutun
    /// tam kartı (sözdizimi · seçenekler · örnekler · ipucu) alt şeritte
    /// çizilir.
    pub fn toggle_quick_reference_card(&mut self) {
        if self.commands_quick_card {
            self.close_quick_reference_card();
        } else {
            self.commands_quick_card = true;
            self.commands_detail_scroll = 0;
            self.focus = PanelFocus::CommandsDetail;
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsQuickCardOpen)
                .to_string();
        }
    }

    /// Hızlı referans kart şeridini kapat (Esc) — tabloya dön.
    pub fn close_quick_reference_card(&mut self) {
        self.commands_quick_card = false;
        self.commands_detail_scroll = 0;
        self.focus = PanelFocus::CommandsList;
        self.status_message = self
            .ui_lang()
            .t(crate::i18n::Msg::CommandsQuickCardClose)
            .to_string();
    }

    /// Seçili görev kategorisindeki görevler (arama: tüm görevler).
    pub fn filtered_tasks(&self) -> Vec<&commands::TaskEntry> {
        let cats = self.commands_bank.task_categories();
        let cat = cats
            .get(self.commands_category_index)
            .copied()
            .unwrap_or("");
        let searching = !self.search_query.is_empty();
        let lang = self.ui_lang().id();
        let q = self.search_query.to_ascii_lowercase();
        self.commands_bank
            .tasks
            .iter()
            .filter(|t| {
                if self.hide_command_drafts()
                    && t.verification.status == commands::VerificationStatus::Draft
                {
                    return false;
                }
                if !searching && t.category != cat {
                    return false;
                }
                if !searching {
                    return true;
                }
                t.id.to_ascii_lowercase().contains(&q)
                    || t.name.pick(lang).to_ascii_lowercase().contains(&q)
                    || t.summary.pick(lang).to_ascii_lowercase().contains(&q)
                    || t.category.to_ascii_lowercase().contains(&q)
                    || t.tags
                        .iter()
                        .any(|tag| tag.to_ascii_lowercase().contains(&q))
                    || t.intent
                        .all_for_lang(lang)
                        .iter()
                        .any(|p| p.to_ascii_lowercase().contains(&q))
                    || self.commands_search_index.entries.iter().any(|e| {
                        e.entry_type == "task"
                            && e.id == t.id
                            && (e.name.as_ref().is_some_and(|n| n.matches_query(&q, lang))
                                || e.tags
                                    .iter()
                                    .any(|tag| tag.to_ascii_lowercase().contains(&q)))
                    })
            })
            .collect()
    }

    /// Seçili profillerin birleşik ilgili komut id'leri (hiç seçili değilse tüm profiller).
    fn context_related_command_ids(&self) -> std::collections::BTreeSet<&str> {
        let mut ids = std::collections::BTreeSet::new();
        let selected = &self.commands_selected_profiles;
        for p in &self.commands_bank.profiles {
            if !selected.is_empty() && !selected.contains(&p.id) {
                continue;
            }
            for c in &p.related_commands {
                ids.insert(c.as_str());
            }
        }
        ids
    }

    /// Yerel PATH girişleri (arama süzgeçli) — bank verification süzgeci yok.
    pub fn filtered_local_commands(&self) -> Vec<&commands::LocalEntry> {
        self.commands_local
            .entries
            .iter()
            .filter(|e| {
                if self.search_query.is_empty() {
                    return true;
                }
                let q = self.search_query.to_ascii_lowercase();
                e.name.to_ascii_lowercase().contains(&q)
                    || e.path.to_ascii_lowercase().contains(&q)
                    || e.bank_id
                        .as_ref()
                        .map(|id| id.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false)
            })
            .collect()
    }

    fn matches_command_search(&self, cmd: &commands::CommandEntry) -> bool {
        if self.search_query.is_empty() {
            return true;
        }
        let q = self.search_query.to_ascii_lowercase();
        let lang = self.ui_lang().id();
        if cmd.id.to_ascii_lowercase().contains(&q)
            || cmd.name.to_ascii_lowercase().contains(&q)
            || cmd.category.to_ascii_lowercase().contains(&q)
            || cmd.summary.pick(lang).to_ascii_lowercase().contains(&q)
            || cmd.description.pick(lang).to_ascii_lowercase().contains(&q)
            || cmd.risk.as_str().contains(&q)
            || cmd.learning_level.as_str().contains(&q)
            || cmd.learning_level.label(lang).contains(&q)
            || cmd.verification.status.as_str().contains(&q)
            || cmd.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
            || cmd
                .aliases
                .iter()
                .any(|a| a.to_ascii_lowercase().contains(&q))
            || cmd.flags.iter().any(|f| {
                f.flag.to_ascii_lowercase().contains(&q)
                    || f.meaning.pick(lang).to_ascii_lowercase().contains(&q)
            })
            || cmd
                .nova
                .concepts
                .iter()
                .any(|c| c.to_ascii_lowercase().contains(&q))
            || cmd
                .intent
                .all_for_lang(lang)
                .iter()
                .any(|p| p.to_ascii_lowercase().contains(&q))
            || cmd.examples.iter().any(|ex| {
                ex.command.to_ascii_lowercase().contains(&q)
                    || ex.title.pick(lang).to_ascii_lowercase().contains(&q)
                    || ex.explanation.pick(lang).to_ascii_lowercase().contains(&q)
            })
            || self.commands_bank.tasks.iter().any(|t| {
                t.related_commands
                    .iter()
                    .any(|id| id == &cmd.id || id == &cmd.name)
                    && (t.id.to_ascii_lowercase().contains(&q)
                        || t.name.pick(lang).to_ascii_lowercase().contains(&q)
                        || t.intent
                            .all_for_lang(lang)
                            .iter()
                            .any(|p| p.to_ascii_lowercase().contains(&q)))
            })
            || self.commands_bank.concepts.iter().any(|c| {
                c.related_commands
                    .iter()
                    .any(|id| id == &cmd.id || id == &cmd.name)
                    && (c.id.to_ascii_lowercase().contains(&q)
                        || c.title.pick(lang).to_ascii_lowercase().contains(&q)
                        || c.summary.pick(lang).to_ascii_lowercase().contains(&q))
            })
        {
            return true;
        }
        // search-index.json (ayrı kind) — intent/tag UI araması.
        self.commands_search_index.entries.iter().any(|e| {
            e.entry_type == "command"
                && e.id == cmd.id
                && (e.name.as_ref().is_some_and(|n| n.matches_query(&q, lang))
                    || e.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
                    || e.category
                        .as_ref()
                        .map(|c| c.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false)
                    || e.risk
                        .as_ref()
                        .map(|r| r.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false)
                    || e.verification
                        .as_ref()
                        .map(|v| v.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false))
        })
    }

    /// Etkin ekranın sütun / yükseklik tercihleri (`state.toml` → kırpılmış).
    pub fn pane_widths(&self) -> crate::ui::PaneWidths {
        crate::ui::PaneWidths::for_screen(self.ui_screen(), &self.state.file.prefs)
    }

    /// Aktif ana sekme (boyut kalıcılığı anahtarı).
    pub fn ui_screen(&self) -> crate::config::state::UiScreen {
        use crate::config::state::UiScreen;
        if self.tab == Tab::Store {
            UiScreen::Store
        } else if self.tab == Tab::Commands {
            UiScreen::Commands
        } else if self.tab == Tab::Settings {
            UiScreen::Settings
        } else {
            UiScreen::Tools
        }
    }

    /// Yan-detay eşiği için ikincil sütun sayısı.
    ///
    /// Gruplu + mod görünür: 2 (Mod+Grup). Commit sonrası veya Başlangıç/PATH: 1.
    /// Pane-resize davranışı aynı kalır: yalnızca Commands ekranı `secondary_cols` kullanır.
    pub fn pane_secondary_cols(&self) -> u16 {
        if self.tab == Tab::Commands
            && self.commands_mode.needs_group_column()
            && self.commands_mode_panel_visible()
        {
            2
        } else {
            1
        }
    }

    /// Detay paneli (yan veya alt) şu an görünür mü?
    pub fn detail_panel_visible(&self) -> bool {
        let Some((w, h)) = self.terminal_size else {
            // Boyut bilinmiyorsa (birim test) alt detayı zincire alma;
            // yan detay ayrı `*_side_active` kontrolleriyle eklenir.
            return false;
        };
        // Hızlı referansta kart şeridi yalnız açıkken görünür.
        if self.tab == Tab::Commands
            && self.commands_mode.is_quick_reference()
            && !self.commands_quick_card
        {
            return false;
        }
        w >= crate::ui::MEDIUM_MIN_WIDTH && h >= 10
    }

    /// Odaklı paneli `-` / `+` ile bir adım boyutlandırır; yalnızca bu ekrana yazar.
    fn resize_focused_panel(&mut self, delta: i16) {
        let screen = self.ui_screen();
        let panes = self.pane_widths();
        let focus = self.focus;

        let is_vertical = match focus {
            PanelFocus::ToolActions => true,
            PanelFocus::ToolDetail => !self.tool_detail_side_layout_active(),
            PanelFocus::StoreDetail => !self.store_detail_side_active(),
            PanelFocus::CommandsDetail => !self.commands_detail_side_active(),
            PanelFocus::StoreCategory if self.narrow_mode && self.tab == Tab::Store => true,
            PanelFocus::CommandsSource if self.narrow_mode && self.tab == Tab::Commands => true,
            _ => false,
        };

        let slot = match focus {
            PanelFocus::Category => "tabs",
            PanelFocus::StoreCategory
            | PanelFocus::CommandsSource
            | PanelFocus::CommandsCategory => {
                if is_vertical {
                    "secondary_height"
                } else {
                    "secondary"
                }
            }
            PanelFocus::Tool
            | PanelFocus::StoreApp
            | PanelFocus::CommandsList
            | PanelFocus::ThemePicker
            | PanelFocus::LanguagePicker => {
                // Ayarlar: picker açıkken ayar paneli `secondary`, liste `list`.
                if self.tab == Tab::Settings
                    && focus == PanelFocus::Tool
                    && self.settings_side_picker_open()
                {
                    "secondary"
                } else {
                    "list"
                }
            }
            PanelFocus::ToolDetail | PanelFocus::StoreDetail | PanelFocus::CommandsDetail => {
                if is_vertical {
                    "detail_height"
                } else {
                    "detail_width"
                }
            }
            PanelFocus::ToolActions => "actions_height",
        };

        let (cur, min_v, max_v, label) = match slot {
            "tabs" => (
                panes.tabs,
                crate::ui::TABS_PANEL_WIDTH_MIN,
                crate::ui::TABS_PANEL_WIDTH_MAX,
                "genişlik",
            ),
            "secondary" => (
                panes.secondary,
                crate::ui::SECONDARY_PANEL_WIDTH_MIN,
                crate::ui::SECONDARY_PANEL_WIDTH_MAX,
                "genişlik",
            ),
            "list" => (
                panes.list,
                crate::ui::LIST_PANEL_WIDTH_MIN,
                crate::ui::LIST_PANEL_WIDTH_MAX,
                "genişlik",
            ),
            "detail_width" => (
                panes.detail_width,
                crate::ui::STORE_DETAIL_PANEL_WIDTH.min(crate::ui::TOOL_DETAIL_PANEL_WIDTH),
                crate::ui::DETAIL_PANEL_WIDTH_MAX,
                "genişlik",
            ),
            "detail_height" => (
                panes.detail_height,
                crate::ui::DETAIL_HEIGHT_MIN,
                crate::ui::DETAIL_HEIGHT_MAX,
                "yükseklik",
            ),
            "actions_height" => {
                let needed = crate::ui::actions_panel_rows(self.selected_tool_actions_len());
                let cur = if panes.actions_height > 0 {
                    panes.actions_height.max(needed)
                } else {
                    needed
                };
                (
                    cur,
                    needed.max(crate::ui::ACTIONS_PANEL_BORDER_ROWS + 1),
                    crate::ui::ACTIONS_HEIGHT_MAX,
                    "yükseklik",
                )
            }
            "secondary_height" => (
                panes.secondary_height,
                crate::ui::STORE_CAT_HEIGHT_MIN,
                crate::ui::STORE_CAT_HEIGHT_MAX,
                "yükseklik",
            ),
            _ => unreachable!(),
        };

        let next_i = cur as i16 + delta;
        if next_i < min_v as i16 {
            self.status_message =
                format!("{}: en küçük {label} ({min_v})", self.focus_panel_name());
            return;
        }
        if next_i > max_v as i16 {
            self.status_message =
                format!("{}: en büyük {label} ({max_v})", self.focus_panel_name());
            return;
        }
        let next = next_i as u16;

        // Kardeşten yer çal: yatayda list↔detail veya tabs↔list.
        let sizes = self.state.file.prefs.pane_sizes.get_mut(screen);
        match slot {
            "tabs" => sizes.tabs = Some(next),
            "secondary" => sizes.secondary = Some(next),
            "list" => {
                sizes.list = Some(next);
                // Detay yan paneldeyken listeden çalınan/eklenen yer detaya yansır.
            }
            "detail_width" => {
                sizes.detail_width = Some(next);
                // Detay büyürken listeden çal (kardeş).
                if delta > 0 {
                    let list_cur = panes.list;
                    if list_cur > crate::ui::LIST_PANEL_WIDTH_MIN {
                        sizes.list = Some(list_cur - 1);
                    }
                } else {
                    let list_cur = panes.list;
                    if list_cur < crate::ui::LIST_PANEL_WIDTH_MAX {
                        sizes.list = Some(list_cur + 1);
                    }
                }
            }
            "detail_height" => sizes.detail_height = Some(next),
            "actions_height" => sizes.actions_height = Some(next),
            "secondary_height" => sizes.secondary_height = Some(next),
            _ => {}
        }

        // tabs/secondary/list büyürken mümkünse listeden veya secondary'den çal.
        if matches!(slot, "tabs" | "secondary") && delta > 0 {
            let list_cur = self.pane_widths().list;
            if list_cur > crate::ui::LIST_PANEL_WIDTH_MIN {
                self.state.file.prefs.pane_sizes.get_mut(screen).list = Some(list_cur - 1);
            }
        } else if slot == "list" && delta > 0 {
            // Liste büyürken detay genişlik tercihini daralt (yan düzen).
            let d = self.pane_widths().detail_width;
            let dmin = crate::ui::STORE_DETAIL_PANEL_WIDTH.min(crate::ui::TOOL_DETAIL_PANEL_WIDTH);
            if d > dmin {
                self.state
                    .file
                    .prefs
                    .pane_sizes
                    .get_mut(screen)
                    .detail_width = Some(d - 1);
            }
        }

        match self.persist_state() {
            Ok(()) => {
                self.status_message = format!(
                    "{} {label}: {next}  (−/+ boyut · Tab panel)",
                    self.focus_panel_name()
                );
            }
            Err(e) => {
                self.status_message = format!("Panel boyutu kaydedilemedi: {e}");
            }
        }
    }

    /// Odaklı panelin durum çubuğu adı.
    pub fn focus_panel_name(&self) -> &'static str {
        match self.focus {
            PanelFocus::Category => "Sekmeler",
            PanelFocus::Tool if self.tab == Tab::Settings => "Ayarlar",
            PanelFocus::Tool => "Araçlar",
            PanelFocus::ToolDetail => "Detay",
            PanelFocus::ToolActions => "Aksiyonlar",
            PanelFocus::StoreCategory => "Mağaza kategorileri",
            PanelFocus::StoreApp => "Uygulamalar",
            PanelFocus::StoreDetail => "Mağaza detay",
            PanelFocus::CommandsSource => "Komut kaynağı",
            PanelFocus::CommandsCategory => "Banka kategorileri",
            PanelFocus::CommandsList => "Komut listesi",
            PanelFocus::CommandsDetail => "Komut detay",
            PanelFocus::ThemePicker => "Tema",
            PanelFocus::LanguagePicker => "Dil",
        }
    }

    /// Kurulu yan-detay düzeni etkin mi?
    pub fn tool_detail_side_layout_active(&self) -> bool {
        let Some((w, _)) = self.terminal_size else {
            return false;
        };
        let tools_tab = self.tab == Tab::Tools;
        tools_tab && crate::ui::tool_detail_side_layout(true, w, self.pane_widths().tabs)
    }

    /// Komut Rehberi yan detay etkin mi?
    ///
    /// Gruplu + mod paneli açıkken yan detay 4. içerik paneli olur — kapalı
    /// (max 3); detay alt şeritte kalır. Commit sonrası Grup+Liste+Detay.
    pub fn commands_detail_side_active(&self) -> bool {
        let Some((w, _)) = self.terminal_size else {
            return false;
        };
        let panes = self.pane_widths();
        self.tab == Tab::Commands
            && w >= crate::ui::WIDE_MIN_WIDTH
            && crate::ui::commands_wide_cols(
                w,
                &panes,
                self.commands_mode.needs_group_column(),
                self.commands_mode.is_quick_reference(),
            )
            .detail_side
    }

    /// Etkin odak zinciri (görsel sıra: soldan sağa, sonra yukarıdan aşağı).
    ///
    /// Dar terminalde gizlenen paneller zincirden çıkarılır. Detay ve alt
    /// aksiyon paneli görünürken zincire eklenir.
    fn focus_chain(&self) -> Vec<PanelFocus> {
        let detail_vis = self.detail_panel_visible();
        if self.tab == Tab::Commands {
            let mut v = Vec::with_capacity(6);
            // Geniş: rota satırı (CommandsSource) her zaman ilk durak; sol
            // kategori sütunu Komutlar ekranında yok.
            if !self.narrow_mode || self.commands_mode_panel_visible() {
                v.push(PanelFocus::CommandsSource);
            }
            if self.commands_mode.needs_group_column() {
                v.push(PanelFocus::CommandsCategory);
            }
            v.push(PanelFocus::CommandsList);
            if detail_vis {
                v.push(PanelFocus::CommandsDetail);
            }
            return v;
        }
        if self.tab == Tab::Store {
            let mut v = Vec::with_capacity(5);
            if !self.narrow_mode {
                v.push(PanelFocus::Category);
            }
            v.push(PanelFocus::StoreCategory);
            v.push(PanelFocus::StoreApp);
            if detail_vis {
                v.push(PanelFocus::StoreDetail);
            }
            return v;
        }
        if self.tab == Tab::Settings {
            let mut v = Vec::with_capacity(3);
            if !self.narrow_mode {
                v.push(PanelFocus::Category);
            }
            v.push(PanelFocus::Tool);
            match self.settings_picker {
                Some(SettingsPicker::Theme) => v.push(PanelFocus::ThemePicker),
                Some(SettingsPicker::Language) => v.push(PanelFocus::LanguagePicker),
                None => {}
            }
            return v;
        }
        // Kurulu araçlar
        let mut v = Vec::with_capacity(4);
        if !self.narrow_mode {
            v.push(PanelFocus::Category);
        }
        v.push(PanelFocus::Tool);
        if self.tool_detail_side_layout_active() {
            v.push(PanelFocus::ToolDetail);
        }
        // AI aksiyonları alt panel değil; Enter → ToolActionsMenu modal.
        if detail_vis && !self.tool_detail_side_layout_active() && self.tab != Tab::Settings {
            v.push(PanelFocus::ToolDetail);
        }
        v
    }

    /// Ayarlar yan paneli (tema veya dil) açık mı?
    pub fn settings_side_picker_open(&self) -> bool {
        self.settings_picker.is_some()
    }

    /// Geniş mağazada sağ detay paneli etkin mi?
    pub fn store_detail_side_active(&self) -> bool {
        let Some((w, _)) = self.terminal_size else {
            return false;
        };
        let panes = self.pane_widths();
        self.tab == Tab::Store
            && w >= crate::ui::WIDE_MIN_WIDTH
            && w >= crate::ui::detail_side_min_width(panes.tabs, panes.secondary, 1)
    }

    /// Seçili mağaza detay bağlantısını sistem tarayıcısında açar.
    pub fn open_selected_store_detail_link(&mut self) {
        let links = crate::ui::store_detail_links(self);
        if links.is_empty() {
            self.status_message = "Açılacak https kaynak/depo bağlantısı yok.".into();
            return;
        }
        let idx = self.store_detail_link_index.min(links.len() - 1);
        self.store_detail_link_index = idx;
        let link = &links[idx];
        match crate::browser::open_https_url(&link.url) {
            Ok(()) => {
                self.status_message = format!("{} tarayıcıda açılıyor: {}", link.label, link.url);
            }
            Err(e) => {
                self.status_message = format!("Bağlantı açılamadı: {e}");
            }
        }
    }

    /// Kurulu detay odak satırı sayısı: bağlantılar + (varsa) Güncelle.
    pub fn tool_detail_focus_len(&self) -> usize {
        let links = crate::ui::tool_detail_links(self).len();
        let update = usize::from(self.selected_tool_update_offer().is_some());
        links + update
    }

    /// Odak bir bağlantı satırında mı?
    pub fn tool_detail_focus_is_link(&self, link_index: usize) -> bool {
        self.tool_detail_link_index == link_index
            && link_index < crate::ui::tool_detail_links(self).len()
    }

    /// Odak Güncelle satırında mı?
    pub fn tool_detail_focus_is_update(&self) -> bool {
        let n_links = crate::ui::tool_detail_links(self).len();
        self.selected_tool_update_offer().is_some() && self.tool_detail_link_index == n_links
    }

    fn move_tool_detail_focus(&mut self, delta: i32) {
        let n = self.tool_detail_focus_len();
        if n == 0 {
            return;
        }
        if delta > 0 {
            self.tool_detail_link_index = (self.tool_detail_link_index + 1).min(n - 1);
        } else {
            self.tool_detail_link_index = self.tool_detail_link_index.saturating_sub(1);
        }
    }

    /// Kurulu detay Enter: bağlantı aç veya güncelleme onay modalı.
    pub fn activate_tool_detail_focus(&mut self) {
        if self.tool_detail_focus_is_update() {
            self.confirm_selected_tool_update();
            return;
        }
        self.open_selected_tool_detail_link();
    }

    /// Seçili kurulu detay bağlantısını tarayıcıda açar.
    pub fn open_selected_tool_detail_link(&mut self) {
        let links = crate::ui::tool_detail_links(self);
        if links.is_empty() {
            self.status_message = "Açılacak https proje bağlantısı yok.".into();
            return;
        }
        let idx = self
            .tool_detail_link_index
            .min(links.len().saturating_sub(1));
        self.tool_detail_link_index = idx;
        let link = &links[idx];
        match crate::browser::open_https_url(&link.url) {
            Ok(()) => {
                self.status_message = format!("{} tarayıcıda açılıyor: {}", link.label, link.url);
            }
            Err(e) => {
                self.status_message = format!("Bağlantı açılamadı: {e}");
            }
        }
    }

    /// Seçili kurulu araç için güvenilir güncelleme teklifi (probe yok).
    pub fn selected_tool_update_offer(&self) -> Option<crate::store::sync::ToolUpdateOffer> {
        let entry = self.selected_tool()?;
        let host = self
            .store_host_tools_override
            .unwrap_or_else(host::HostTools::detect);
        let os = host::detect_host_os();
        let store = crate::store::sync::find_store_for_catalog_tool(
            self.store.entries(),
            &entry.id,
            &entry.executable,
            &entry.args,
        );
        let managed_id = entry
            .resolved_path
            .as_ref()
            .and_then(|p| crate::store::sync::nova_managed_store_id(p));
        let store_id = managed_id
            .as_deref()
            .or_else(|| store.map(|s| s.id.as_str()))
            .unwrap_or(entry.id.as_str());

        crate::store::sync::tool_update_offer(
            self.store.entries(),
            &entry.id,
            &entry.executable,
            &entry.args,
            entry.resolved_path.as_deref(),
            self.store_updates.get(store_id),
            self.store_pm_updates.get(store_id),
            &host,
            os,
        )
    }

    /// Kurulu detay Güncelle → onay modalı (tam komut).
    pub fn confirm_selected_tool_update(&mut self) {
        let Some(offer) = self.selected_tool_update_offer() else {
            self.status_message =
                "Bu araç için güvenilir güncelleme yolu yok (kurulum kaynağı bilinmiyor).".into();
            return;
        };
        // PM planını start_store_update bulabilsin diye önbelleğe koy.
        if let crate::store::sync::ToolUpdateOffer::PackageManager { store_id, plan, .. } = &offer {
            self.store_pm_updates.insert(store_id.clone(), plan.clone());
        }
        let version = match &offer {
            crate::store::sync::ToolUpdateOffer::Archive { to_version, .. } => to_version.clone(),
            crate::store::sync::ToolUpdateOffer::PackageManager { plan, .. } => {
                format!("pm:{}", plan.hint)
            }
        };
        self.modal = modal::Modal::Confirm {
            question: offer.confirm_question(),
            action: modal::ConfirmAction::UpdateStoreApp {
                id: offer.store_id().to_string(),
                name: offer.name().to_string(),
                version,
            },
        };
    }

    /// Odak zincirinde bir sonraki panele geçer (son panelde kalır; ←→ için).
    fn next_focus(&self) -> PanelFocus {
        let chain = self.focus_chain();
        let idx = chain.iter().position(|f| *f == self.focus).unwrap_or(0);
        chain
            .get(idx + 1)
            .copied()
            .unwrap_or_else(|| *chain.last().expect("odak zinciri boş olamaz"))
    }

    /// Odak zincirinde bir önceki panele geçer (ilk panelde kalır; ←→ için).
    fn prev_focus(&self) -> PanelFocus {
        let chain = self.focus_chain();
        let idx = chain.iter().position(|f| *f == self.focus).unwrap_or(0);
        chain
            .get(idx.saturating_sub(1))
            .copied()
            .unwrap_or(chain[0])
    }

    /// Tab: sonraki panel; sonda başa sarar.
    fn next_focus_wrapping(&self) -> PanelFocus {
        let chain = self.focus_chain();
        let idx = chain.iter().position(|f| *f == self.focus).unwrap_or(0);
        chain[(idx + 1) % chain.len()]
    }

    /// Shift+Tab: önceki panel; başta sona sarar.
    fn prev_focus_wrapping(&self) -> PanelFocus {
        let chain = self.focus_chain();
        let idx = chain.iter().position(|f| *f == self.focus).unwrap_or(0);
        chain[(idx + chain.len() - 1) % chain.len()]
    }

    /// Aramadan sonra odaklanılacak panel.
    fn search_target_focus(&self) -> PanelFocus {
        if self.tab == Tab::Commands {
            PanelFocus::CommandsList
        } else if self.tab == Tab::Store {
            PanelFocus::StoreApp
        } else {
            PanelFocus::Tool
        }
    }

    /// Arama sonuç sayısı (etkin panele göre).
    fn search_result_count(&self) -> usize {
        if self.tab == Tab::Commands {
            self.commands_list_len()
        } else if self.tab == Tab::Store {
            self.filtered_store_apps().len()
        } else {
            self.filtered_tools().len()
        }
    }

    /// Liste satırında Enter: görev drill veya bilgi (asla çalıştırmaz).
    fn activate_commands_list_item(&mut self) {
        if self.commands_mode == CommandsBrowseMode::QuickReference {
            // Hızlı referansta Enter kart şeridini açar/kapatır (tasarım-1).
            self.toggle_quick_reference_card();
            return;
        }
        if self.commands_mode == CommandsBrowseMode::ServerSecurity {
            let steps = self.filtered_checklist_steps();
            let Some(step) =
                steps.get(self.commands_entry_index.min(steps.len().saturating_sub(1)))
            else {
                self.status_message = "Kontrol listesi boş.".into();
                return;
            };
            let lang = self.ui_lang().id();
            let st = self.checklist_step_state(step);
            self.status_message = format!(
                "{} · {} · {} — {}",
                step.title.pick(lang),
                st.label(lang),
                step.risk.label(lang),
                self.ui_lang()
                    .t(crate::i18n::Msg::CommandsChecklistNeverScan)
            );
            return;
        }
        if self.commands_list_shows_tasks() {
            let (task_id, task_name) = {
                let tasks = self.filtered_tasks();
                let Some(task) = tasks
                    .get(self.commands_entry_index.min(tasks.len().saturating_sub(1)))
                    .copied()
                else {
                    self.status_message = "Seçili görev yok.".into();
                    return;
                };
                let lang = self.ui_lang().id();
                (task.id.clone(), task.name.pick(lang).to_string())
            };
            self.commands_task_drill = Some(task_id);
            self.commands_entry_index = 0;
            self.commit_commands_guide();
            self.status_message = format!(
                "{}: {task_name}",
                self.ui_lang().t(crate::i18n::Msg::CommandsStatusTaskDrill)
            );
            return;
        }
        self.show_selected_command_info();
    }

    /// Space / Enter ile profil çoklu seçim (Kullanım bağlamı).
    fn toggle_commands_profile_or_noop(&mut self) {
        if self.commands_mode != CommandsBrowseMode::Context {
            return;
        }
        if self.focus == PanelFocus::CommandsCategory || self.focus == PanelFocus::CommandsList {
            // Liste odaktayken Space yine seçili profil satırını (grup) değiştirmez;
            // grup panelindeyken profili aç/kapa.
            if self.focus == PanelFocus::CommandsCategory {
                self.toggle_selected_profile();
            }
        }
    }

    fn toggle_selected_profile(&mut self) {
        if self.commands_mode != CommandsBrowseMode::Context {
            return;
        }
        let Some(p) = self
            .commands_bank
            .profiles
            .get(self.commands_category_index)
        else {
            return;
        };
        let id = p.id.clone();
        let lang = self.ui_lang().id();
        let name = p.name.pick(lang).to_string();
        let draft = p.verification.status == commands::VerificationStatus::Draft;
        if self.commands_selected_profiles.contains(&id) {
            self.commands_selected_profiles.remove(&id);
            self.status_message = format!("Profil kaldırıldı: {name}");
        } else {
            self.commands_selected_profiles.insert(id);
            let draft_note = if draft {
                " · draft/doğrulanmamış"
            } else {
                ""
            };
            self.status_message = format!("Profil eklendi: {name}{draft_note}");
        }
        self.commands_entry_index = 0;
    }

    /// Seçili banka / yerel / görev hakkında durum satırı bilgisi (çalıştırmaz).
    pub fn show_selected_command_info(&mut self) {
        if self.commands_list_shows_tasks() {
            let tasks = self.filtered_tasks();
            let Some(task) = tasks
                .get(self.commands_entry_index.min(tasks.len().saturating_sub(1)))
                .copied()
            else {
                self.status_message = "Seçili görev yok.".into();
                return;
            };
            let lang = self.ui_lang().id();
            self.status_message = format!(
                "Görev [{}] {} · {} · Enter: ilgili komutlar (çalıştırılmaz)",
                task.category,
                task.name.pick(lang),
                task.verification.status.as_str()
            );
            return;
        }
        if self.commands_list_shows_concepts() {
            let concepts = self.filtered_concepts();
            let Some(concept) = concepts
                .get(
                    self.commands_entry_index
                        .min(concepts.len().saturating_sub(1)),
                )
                .copied()
            else {
                self.status_message = self
                    .ui_lang()
                    .t(crate::i18n::Msg::CommandsNoTopicSelected)
                    .to_string();
                return;
            };
            let lang = self.ui_lang().id();
            self.status_message = format!(
                "Konu {} · {} komut · Bank · {} (çalıştırılmaz)",
                concept.title.pick(lang),
                concept.related_commands.len(),
                concept.verification.status.as_str()
            );
            return;
        }
        match self.commands_source() {
            CommandsSource::Bank => {
                let cmds = self.filtered_bank_commands();
                let Some(cmd) =
                    cmds.get(self.commands_entry_index.min(cmds.len().saturating_sub(1)))
                else {
                    self.status_message = "Bilgi bankasında seçili komut yok.".into();
                    return;
                };
                let lang = self.ui_lang().id();
                self.status_message = format!(
                    "Bank [{}] {} · risk={} · doğrulama={} · {}",
                    cmd.category,
                    cmd.name,
                    cmd.risk.as_str(),
                    cmd.verification.status.as_str(),
                    cmd.summary.pick(lang)
                );
            }
            CommandsSource::Local => {
                let ents = self.filtered_local_commands();
                let Some(ent) =
                    ents.get(self.commands_entry_index.min(ents.len().saturating_sub(1)))
                else {
                    self.status_message =
                        "Bu cihazda (PATH) eşleşen giriş yok — bank doğrulaması değil.".into();
                    return;
                };
                let bank_note = match &ent.bank_id {
                    Some(id) => format!("bank_id={id} (eşleşme; verified miras yok)"),
                    None => "bank eşleşmesi yok".into(),
                };
                self.status_message = format!(
                    "Cihazda bulundu: {} → {} · {} · kind={}",
                    ent.name,
                    ent.path,
                    bank_note,
                    commands::LOCAL_KIND
                );
            }
        }
    }

    /// Seçili aracı yeni bir terminal sekmesinde başlatmayı ister.
    ///
    /// Hata olsa bile Nova çalışmaya devam eder: başlatma hatası TUI'yi
    /// bozmaz, yalnızca durum satırında görünür. Başarı mesajı bilinçli
    /// olarak "istendi" der; aracın gerçekten çalıştığını Nova doğrulayamaz.
    ///
    /// AI aksiyonları olan araçlarda Enter Mağaza kurulu menüsü gibi
    /// ortalanmış aksiyon modalını açar; diğerlerinde doğrudan başlatır.
    pub fn select_tool(&mut self) {
        if self.tab == Tab::Settings {
            self.activate_settings_action();
            return;
        }
        let tools = self.filtered_tools();
        let Some(entry) = tools
            .get(self.tool_index.min(tools.len().saturating_sub(1)))
            .map(|entry| (**entry).clone())
        else {
            self.status_message = "Başlatılacak araç yok.".into();
            return;
        };
        if entry.has_actions() {
            self.open_tool_actions_menu(&entry);
            return;
        }
        self.launch_catalog_entry(entry);
    }

    /// Kurulu AI aracı için Mağaza tarzı aksiyon modalını açar.
    pub fn open_tool_actions_menu(&mut self, entry: &crate::catalog::CatalogEntry) {
        if !entry.has_actions() {
            self.status_message = "Bu araç için aksiyon yok.".into();
            return;
        }
        self.tool_action_index = 0;
        self.modal = modal::Modal::ToolActionsMenu {
            tool_id: entry.id.clone(),
            name: entry.name.clone(),
            index: 0,
        };
    }

    /// Modal / eski odak yolu: seçili AI eylemini başlatır.
    pub fn select_tool_action(&mut self) {
        let Some(entry) = self.selected_tool().cloned() else {
            self.status_message = "Başlatılacak araç yok.".into();
            return;
        };
        if !entry.has_actions() {
            self.focus = PanelFocus::Tool;
            self.status_message = "Bu araç için aksiyon yok.".into();
            return;
        }
        let idx = self
            .tool_action_index
            .min(entry.actions.len().saturating_sub(1));
        let Some(action) = entry.actions.get(idx).cloned() else {
            self.status_message = "Başlatılacak aksiyon yok.".into();
            return;
        };
        self.launch_catalog_entry(entry.with_action(&action));
    }

    /// Verilen araç kimliği ve aksiyon indeksinden başlatır (modal Enter).
    fn launch_tool_action_by_id(&mut self, tool_id: &str, index: usize) {
        let Some(entry) = self.catalog.get_by_id(tool_id).cloned() else {
            self.status_message = format!("Araç '{tool_id}' katalogda yok.");
            return;
        };
        if entry.actions.is_empty() {
            self.status_message = "Bu araç için aksiyon yok.".into();
            return;
        }
        let idx = index.min(entry.actions.len().saturating_sub(1));
        let Some(action) = entry.actions.get(idx).cloned() else {
            self.status_message = "Başlatılacak aksiyon yok.".into();
            return;
        };
        self.tool_action_index = idx;
        self.launch_catalog_entry(entry.with_action(&action));
    }

    /// Seçili araç AI aksiyonları taşıyor mu?
    pub fn selected_tool_has_actions(&self) -> bool {
        self.selected_tool()
            .map(|e| e.has_actions())
            .unwrap_or(false)
    }

    fn selected_tool_actions_len(&self) -> usize {
        self.selected_tool().map(|e| e.actions.len()).unwrap_or(0)
    }

    fn reset_tool_action_index(&mut self) {
        self.tool_action_index = 0;
        self.tool_detail_link_index = 0;
        if self.focus == PanelFocus::ToolActions && !self.selected_tool_has_actions() {
            self.focus = PanelFocus::Tool;
        }
    }

    /// Ayarlardaki varsayılan AI CLI aracını başlatır (`a` kısayolu).
    ///
    /// Tercih yoksa veya araç artık uygun değilse başlatıcı çağrılmaz; durum
    /// satırında ne yapılacağı söylenir.
    pub fn launch_default_ai_tool(&mut self) {
        let Some(id) = self.state.file.prefs.default_ai_tool.clone() else {
            self.status_message =
                "Varsayılan AI aracı seçilmedi. Ayarlar → Gelişmiş'ten ayarla.".into();
            return;
        };
        let Some(entry) = self.catalog.get_by_id(&id).cloned() else {
            self.status_message =
                format!("Varsayılan AI '{id}' katalogda yok; Ayarlar → Gelişmiş'ten güncelle.");
            return;
        };
        if entry.category != "AI ve Kodlama" {
            self.status_message =
                format!("'{id}' AI kategorisinde değil; varsayılan AI başlatılmadı.");
            return;
        }
        self.launch_catalog_entry(entry);
    }

    /// Katalog girdisini kurulum durumuna göre başlatır (veya reddeder).
    fn launch_catalog_entry(&mut self, entry: crate::catalog::CatalogEntry) {
        // Kurulu olmayan araç için başlatıcı **hiç çağrılmaz**; eksik komut
        // adı kullanıcıya söylenir. Launcher da aynı kontrolü yapar
        // (savunma katmanı), ama kullanıcıya en yakın yerde reddetmek
        // gereksiz bir emülatör aramasını da önler.
        use crate::detection::InstalledStatus;
        match entry.status {
            InstalledStatus::Missing => {
                let history_error =
                    self.persist_attempt(&entry, crate::config::state::AttemptStatus::Rejected);
                self.status_message = format!(
                    "'{}' kurulu değil; '{}' komutu PATH üzerinde bulunamadı. \
                     Kurulumu senin onayınla yapılmalı.",
                    entry.name, entry.executable
                );
                if let Err(e) = history_error {
                    self.status_message
                        .push_str(&format!(" (geçmiş kaydedilemedi: {e})"));
                }
                return;
            }
            InstalledStatus::Unknown => {
                let history_error =
                    self.persist_attempt(&entry, crate::config::state::AttemptStatus::Rejected);
                self.status_message = format!(
                    "'{}' için kurulum durumu kontrol edilemedi; başlatılmadı.",
                    entry.name
                );
                if let Err(e) = history_error {
                    self.status_message
                        .push_str(&format!(" (geçmiş kaydedilemedi: {e})"));
                }
                return;
            }
            InstalledStatus::Installed => {}
        }

        match (self.launcher)(&entry, &self.home_dir, &self.launch_options()) {
            Ok(outcome) => {
                self.status_message = match self
                    .persist_attempt(&entry, crate::config::state::AttemptStatus::RequestSent)
                {
                    Ok(()) => outcome.message(),
                    Err(e) => format!("{} (geçmiş kaydedilemedi: {e})", outcome.message()),
                };
            }
            Err(err) => {
                let history_error = self
                    .persist_attempt(&entry, crate::config::state::AttemptStatus::Rejected)
                    .err();
                // Var olmayan bir dizin yüzünden başlatma reddedildiyse
                // hiçbir şey oluşturulmaz; yalnızca onay sorulur.
                use crate::catalog::WorkingDirectory;
                let missing = match &entry.working_directory {
                    WorkingDirectory::Project(path) => Some(path.clone()),
                    WorkingDirectory::Custom(path) => Some(path.clone()),
                    WorkingDirectory::Current | WorkingDirectory::Home => None,
                };
                if let Some(dir) = missing.filter(|p| !p.exists()) {
                    let id = entry.id.clone();
                    self.status_message = format!(
                        "{err} Dizini oluşturmak için onay isteniyor (Enter oluşturur, Esc vazgeçer)."
                    );
                    if let Some(e) = history_error {
                        self.status_message
                            .push_str(&format!(" (geçmiş kaydedilemedi: {e})"));
                    }
                    self.modal = modal::Modal::Confirm {
                        question: format!(
                            "'{}' dizini yok. Oluşturulsun mu? Enter onaylar, Esc vazgeçer.",
                            dir.display()
                        ),
                        action: modal::ConfirmAction::CreateDir {
                            path: dir,
                            tool_id: id,
                        },
                    };
                } else {
                    self.status_message = err.to_string();
                    if let Some(e) = history_error {
                        self.status_message
                            .push_str(&format!(" (geçmiş kaydedilemedi: {e})"));
                    }
                }
            }
        }
    }

    /// Başlatma denemesini günceller ve kalıcı durum varsa diske yazar.
    fn persist_attempt(
        &mut self,
        entry: &crate::catalog::CatalogEntry,
        status: crate::config::state::AttemptStatus,
    ) -> Result<(), String> {
        self.state
            .record_attempt(&entry.id, &entry.name, now_secs(), status);
        self.persist_state()
    }

    /// Bu sekmeye özgü başlatma seçenekleri.
    ///
    /// Proje dizini girdileri (`working_directory = "project"`) o an seçili
    /// proje dizinine taşınır; seçim yoksa girdinin kendi varsayılanına.
    pub fn launch_options(&self) -> crate::launcher::LaunchOptions {
        crate::launcher::LaunchOptions {
            project_dir: self.state.active_project.clone(),
            default_working_dir: self
                .state
                .file
                .prefs
                .default_working_dir
                .as_ref()
                .map(PathBuf::from),
            preferred_terminal: self.state.file.prefs.preferred_terminal.clone(),
        }
    }

    /// Başlatıcıyı test/entegrasyon için değiştirir.
    pub fn set_launcher(&mut self, launcher: LaunchFn) {
        self.launcher = launcher;
    }

    /// Bir girişin mevcut arama sorgusuyla eşleşip eşleşmediğini döner.
    /// Ad, komut, kategori ve açıklamaya bakar; büyük/küçük harfe duyarsızdır.
    pub fn matches_search(&self, entry: &crate::catalog::CatalogEntry) -> bool {
        if self.search_query.is_empty() {
            return true;
        }
        let q = crate::catalog::normalize(&self.search_query);
        crate::catalog::normalize(&entry.name).contains(&q)
            || crate::catalog::normalize(&entry.executable).contains(&q)
            || crate::catalog::normalize(&entry.category).contains(&q)
            || crate::catalog::short_category_name(&entry.category)
                .map(|s| crate::catalog::normalize(s).contains(&q))
                .unwrap_or(false)
            || crate::catalog::normalize(&entry.description).contains(&q)
    }

    /// Seçili kategoriyi döner.
    pub fn selected_category(&self) -> Option<&str> {
        CATEGORIES.get(self.category_index).copied()
    }

    /// Filtrelenmiş araç listesini döner (kategori, arama, favori filtresi uygulanmış).
    ///
    /// Ana başlatıcı **yalnızca kurulu** araçları gösterir. Kurulu olmayanlar
    /// Mağaza sekmesinde kalır (`filtered_store_apps` her iki durumu da listeler).
    pub fn filtered_tools(&self) -> Vec<&crate::catalog::CatalogEntry> {
        let category = self.selected_category().unwrap_or("");

        // Arama yapılırken seçili kategori filtresi uygulanmaz; aksi hâlde
        // kullanıcı başka kategorideki bir aracı asla bulamaz.
        let searching = !self.search_query.is_empty();

        let mut tools: Vec<&crate::catalog::CatalogEntry> = if self.favorite_only {
            self.catalog
                .favorites()
                .into_iter()
                .filter(|e| searching || category.is_empty() || e.category == category)
                .collect()
        } else if searching {
            self.catalog.entries().iter().collect()
        } else {
            self.catalog.by_category(category)
        };

        if searching {
            tools.retain(|e| self.matches_search(e));
        }
        if !self.hidden.is_empty() {
            tools.retain(|e| !self.hidden.contains(&e.id));
        }
        tools.retain(|e| e.status == crate::detection::InstalledStatus::Installed);

        tools
    }

    /// Ana listede (kurulu + gizlisiz + isteğe bağlı favori/arama) en az bir
    /// araç olan kategoriler. Boş kategoriler sol panelde gizlenir.
    pub fn visible_category_indices(&self) -> Vec<usize> {
        CATEGORIES
            .iter()
            .enumerate()
            .filter(|(_, cat)| self.category_has_launcher_tools(cat))
            .map(|(i, _)| i)
            .collect()
    }

    /// Kategoride ana başlatıcıda gösterilecek en az bir araç var mı?
    pub fn category_has_launcher_tools(&self, category: &str) -> bool {
        self.catalog.by_category(category).into_iter().any(|e| {
            e.status == crate::detection::InstalledStatus::Installed
                && !self.hidden.contains(&e.id)
                && (!self.favorite_only || e.favorite)
                && (self.search_query.is_empty() || self.matches_search(e))
        })
    }

    /// Etkin UI teması (`prefs.theme`).
    pub fn ui_theme(&self) -> crate::ui::UiTheme {
        crate::ui::UiTheme::parse(self.state.file.prefs.theme.as_deref().unwrap_or(""))
    }

    /// Etkin arayüz dili (`prefs.language`).
    pub fn ui_lang(&self) -> crate::i18n::Language {
        crate::i18n::Language::parse(self.state.file.prefs.language.as_deref().unwrap_or(""))
    }

    /// Temayı bir sonraki değere alır ve state.toml'a yazar (geriye dönük).
    pub fn cycle_theme(&mut self) -> Result<crate::ui::UiTheme, String> {
        self.set_theme(self.ui_theme().next())
    }

    /// Seçilen temayı uygular ve kalıcılaştırır.
    pub fn set_theme(&mut self, theme: crate::ui::UiTheme) -> Result<crate::ui::UiTheme, String> {
        self.state.file.prefs.theme = Some(theme.id().to_string());
        self.persist_state()
            .map_err(|e| format!("Tema kaydedilemedi: {e}"))?;
        Ok(theme)
    }

    /// Seçilen dili uygular ve kalıcılaştırır.
    pub fn set_language(
        &mut self,
        language: crate::i18n::Language,
    ) -> Result<crate::i18n::Language, String> {
        self.state.file.prefs.language = Some(language.id().to_string());
        self.persist_state()
            .map_err(|e| format!("Dil kaydedilemedi: {e}"))?;
        Ok(language)
    }

    /// Tema seçici yan panelini açar.
    pub fn open_theme_picker(&mut self) {
        self.settings_picker = Some(SettingsPicker::Theme);
        self.theme_picker_index = self.ui_theme().index();
        self.settings_action_index = 4;
        self.focus = PanelFocus::ThemePicker;
        self.status_message = self.ui_lang().t(crate::i18n::Msg::ThemePickHint).into();
    }

    /// Dil seçici yan panelini açar.
    pub fn open_language_picker(&mut self) {
        self.settings_picker = Some(SettingsPicker::Language);
        self.language_picker_index = self.ui_lang().index();
        self.settings_action_index = 5;
        self.focus = PanelFocus::LanguagePicker;
        self.status_message = self.ui_lang().t(crate::i18n::Msg::LanguagePickHint).into();
    }

    /// Açık tema/dil seçicisini kapatır (Ayarlar listesine döner).
    pub fn close_settings_picker(&mut self) {
        let Some(picker) = self.settings_picker.take() else {
            return;
        };
        let (picker_focus, closed) = match picker {
            SettingsPicker::Theme => (PanelFocus::ThemePicker, crate::i18n::Msg::ThemeClosed),
            SettingsPicker::Language => {
                (PanelFocus::LanguagePicker, crate::i18n::Msg::LanguageClosed)
            }
        };
        if self.focus == picker_focus {
            self.focus = PanelFocus::Tool;
        }
        self.status_message = self.ui_lang().t(closed).into();
    }

    /// Seçici satırındaki temayı uygular.
    pub fn apply_theme_at_picker_index(&mut self) -> Result<crate::ui::UiTheme, String> {
        let themes = crate::ui::UiTheme::all();
        let theme = themes
            .get(self.theme_picker_index.min(themes.len().saturating_sub(1)))
            .copied()
            .unwrap_or_default();
        match self.set_theme(theme) {
            Ok(theme) => {
                let lang = self.ui_lang();
                self.status_message = format!(
                    "{}: {} ({})",
                    lang.t(crate::i18n::Msg::ThemeSaved),
                    theme.label_for(lang),
                    theme.id()
                );
                Ok(theme)
            }
            Err(e) => {
                self.status_message =
                    format!("{} {e}", self.ui_lang().t(crate::i18n::Msg::ErrorPrefix));
                Err(e)
            }
        }
    }

    /// Seçici satırındaki dili uygular.
    pub fn apply_language_at_picker_index(&mut self) -> Result<crate::i18n::Language, String> {
        let languages = crate::i18n::Language::all();
        let language = languages
            .get(
                self.language_picker_index
                    .min(languages.len().saturating_sub(1)),
            )
            .copied()
            .unwrap_or_default();
        match self.set_language(language) {
            Ok(language) => {
                self.status_message = format!(
                    "{}: {} ({})",
                    language.t(crate::i18n::Msg::LanguageSaved),
                    language.native_name(),
                    language.id()
                );
                Ok(language)
            }
            Err(e) => {
                self.status_message =
                    format!("{} {e}", self.ui_lang().t(crate::i18n::Msg::ErrorPrefix));
                Err(e)
            }
        }
    }

    /// Nova güncelleme modalını açar ve denetimi hemen çalıştırır (Ayarlar / `U`).
    pub fn start_nova_update_check(&mut self) {
        self.modal = modal::Modal::UpdateCheck {
            status: modal::UpdateStatus::Idle,
            check: None,
            error: None,
        };
        self.run_nova_update_check();
    }

    /// GitHub Releases üzerinden Nova ikili self-update denetimini çalıştırır.
    ///
    /// Bu yol `cargo build` / kaynak güncellemesi değildir; yalnızca yayınlanmış
    /// ikili varsa `~/.local/bin/nova` kurulumunu önerir. Sonuç hem modalda hem
    /// durum satırında görünür (sessiz no-op yok).
    pub fn run_nova_update_check(&mut self) {
        if !matches!(self.modal, modal::Modal::UpdateCheck { .. }) {
            self.modal = modal::Modal::UpdateCheck {
                status: modal::UpdateStatus::Checking,
                check: None,
                error: None,
            };
        }
        if let modal::Modal::UpdateCheck {
            status,
            check,
            error,
        } = &mut self.modal
        {
            *status = modal::UpdateStatus::Checking;
            *check = None;
            *error = None;
        }
        self.status_message =
            "Nova güncellemesi: GitHub Releases denetleniyor (repo main için G)…".into();

        let provider = self.update_provider.as_ref();
        let current = provider.current_version();
        let fetched = provider.fetch_latest_release();

        let (result, status_msg) = match fetched {
            Ok(Some(release)) => {
                let latest = release.version.clone();
                if release.version > current {
                    let msg = format!(
                        "Yeni Nova sürümü: v{latest} (şu an v{current}). Enter ile kurulum onayı."
                    );
                    (
                        UpdateCheck::UpdateAvailable {
                            current,
                            latest,
                            release: Box::new(release),
                        },
                        msg,
                    )
                } else {
                    (
                        UpdateCheck::UpToDate { current: current.clone() },
                        format!(
                            "Nova Releases’a göre güncel (v{current}). Repo main için G: cargo install --git."
                        ),
                    )
                }
            }
            Ok(None) => (
                UpdateCheck::NoPublishedRelease {
                    current: current.clone(),
                },
                format!(
                    "GitHub’da Nova ikili yayını yok (v{current}). G: repo main’den cargo install --git (ağ+derleme)."
                ),
            ),
            Err(e) => {
                let msg = format!("Güncelleme denetimi başarısız: {e}");
                (UpdateCheck::Error(e), msg)
            }
        };

        if let modal::Modal::UpdateCheck {
            status,
            check,
            error,
        } = &mut self.modal
        {
            match &result {
                UpdateCheck::Error(e) => {
                    *error = Some(e.clone());
                    *check = Some(result);
                }
                other => {
                    *error = None;
                    *check = Some(other.clone());
                }
            }
            *status = modal::UpdateStatus::Done;
        }
        self.status_message = status_msg;
    }

    /// Ayarlar sekmesindeki seçili eylemi uygular.
    pub fn activate_settings_action(&mut self) {
        match self.settings_action_index {
            0 => self.start_nova_update_check(),
            1 => self.start_store_catalog_refresh(),
            2 => self.start_commands_bank_refresh(),
            3 => {
                self.modal = modal::Modal::ToolForm(Box::default());
                self.status_message =
                    "Özel araç: ad, program, kategori… Esc iptal, Enter gözden geçir.".into();
            }
            4 => self.open_theme_picker(),
            5 => self.open_language_picker(),
            _ => {
                let _ = self.toggle_hide_command_drafts();
            }
        }
    }

    /// Komut Rehberi’nde draft banka kayıtlarını gizleme tercihini çevirir.
    pub fn toggle_hide_command_drafts(&mut self) -> Result<bool, String> {
        let next = !self.state.file.prefs.hide_command_drafts;
        self.state.file.prefs.hide_command_drafts = next;
        self.persist_state()
            .map_err(|e| format!("Tercih kaydedilemedi: {e}"))?;
        let lang = self.ui_lang();
        let state = if next {
            lang.t(crate::i18n::Msg::HideCommandDraftsHintOn)
        } else {
            lang.t(crate::i18n::Msg::HideCommandDraftsHintOff)
        };
        self.status_message = format!(
            "{} {}",
            lang.t(crate::i18n::Msg::HideCommandDraftsToggled),
            state
        );
        // Liste indeksi geçersiz kalmasın.
        self.commands_entry_index = 0;
        Ok(next)
    }

    /// Draft banka kayıtları gizlensin mi?
    /// Favori / taslak / OS-distro-seviye süzgeçlerinden geçer mi?
    ///
    /// Tüm komutlar kategori sayıları ile liste aynı kuralı kullanır.
    pub fn bank_command_passes_filters(&self, c: &commands::CommandEntry) -> bool {
        if self.command_favorite_only && !self.is_command_favorite(&c.id) {
            return false;
        }
        if self.hide_command_drafts()
            && c.verification.status == commands::VerificationStatus::Draft
        {
            return false;
        }
        self.commands_filters.matches(c)
    }

    /// Detayı aşağı kaydırır; içerik bitince durur (son çizimdeki ölçüye göre).
    pub fn scroll_commands_detail_down(&mut self, step: u16) {
        let max = self.commands_detail_scroll_max.get();
        self.commands_detail_scroll = self.commands_detail_scroll.saturating_add(step).min(max);
    }

    pub fn hide_command_drafts(&self) -> bool {
        self.state.file.prefs.hide_command_drafts
    }

    /// Mağaza kataloğunu imzalı Releases + Nova-Store repo (main) ile yeniler.
    pub fn start_store_catalog_refresh(&mut self) {
        self.status_message = "Mağaza kataloğu yenileniyor (imzalı Releases + repo main)…".into();
        let (store, note) = crate::store::repo_sync::refresh_signed_then_repo(&self.store);
        self.store = store;
        self.refresh_store_status();
        self.status_message = note;
    }

    /// Komut bankasını imzalı Releases + Nova-Commands repo (main) ile yeniler.
    ///
    /// Mağaza kataloğundan ayrıdır; `kind: nova-commands-bank` korunur.
    /// İmzasız `main` yalnızca yedek yoldur — durum satırında açıkça etiketlenir.
    pub fn start_commands_bank_refresh(&mut self) {
        self.status_message = "Komut bankası yenileniyor (imzalı Releases + repo main)…".into();
        let current_sha = self
            .commands_bank
            .content_sha256
            .clone()
            .or_else(commands::loader::embedded_content_sha256);
        let (fetched, note) = commands::refresh_signed_then_repo(current_sha.as_deref());
        if let Some(fetched) = fetched {
            self.commands_bank = fetched.bank;
            self.commands_search_index = fetched.search_index;
            self.commands_category_index = 0;
            self.commands_entry_index = 0;
            self.refresh_local_commands_stub();
        }
        self.status_message = note;
    }

    /// Gelişmiş ayarlar modalını açar (terminal, medya varsayılanları…).
    pub fn open_advanced_settings_modal(&mut self) {
        self.modal = modal::Modal::Settings {
            preferred_terminal: self
                .state
                .file
                .prefs
                .preferred_terminal
                .clone()
                .unwrap_or_default(),
            default_working_dir: self
                .state
                .file
                .prefs
                .default_working_dir
                .clone()
                .unwrap_or_default(),
            theme: self.state.file.prefs.theme.clone().unwrap_or_default(),
            default_ai_tool: self
                .state
                .file
                .prefs
                .default_ai_tool
                .clone()
                .unwrap_or_default(),
            default_image_app: self
                .state
                .file
                .prefs
                .default_image_app
                .clone()
                .unwrap_or_default(),
            default_video_app: self
                .state
                .file
                .prefs
                .default_video_app
                .clone()
                .unwrap_or_default(),
            language: self.ui_lang().id().to_string(),
            focus: 0,
            error: None,
        };
    }

    /// Mağaza için filtrelenmiş uygulama listesi (kategori ve arama filtresi).
    ///
    /// Arama sırasında kategori filtresi uygulanmaz: kullanıcı bütün
    /// mağazada aradığını bulabilmelidir.
    pub fn filtered_store_apps(&self) -> Vec<&StoreEntry> {
        let category = self.selected_store_category();
        let searching = !self.search_query.is_empty();
        let host_arch = crate::store::CpuArch::host();
        let matches_arch = |e: &&StoreEntry| match host_arch {
            Some(arch) => e.supports_arch(arch),
            None => true,
        };
        let mut apps: Vec<&StoreEntry> = if searching {
            self.store
                .search(&self.search_query)
                .into_iter()
                .filter(matches_arch)
                .collect()
        } else {
            self.store
                .by_category(category)
                .into_iter()
                .filter(matches_arch)
                .collect()
        };
        if self.store_sort_popular {
            // Kararlı sıralama: eşit puanlılar katalog sırasını korur.
            apps.sort_by_key(|e| std::cmp::Reverse(e.popularity()));
        }
        apps
    }

    /// Mağaza listesini popülerlik ↔ katalog sırası arasında değiştirir.
    pub fn toggle_store_popular_sort(&mut self) {
        self.store_sort_popular = !self.store_sort_popular;
        self.store_app_index = 0;
        self.status_message = if self.store_sort_popular {
            "Sıralama: en popüler üstte (GitHub yıldızı, sonra Homebrew kurulumu). y ile geri al."
                .into()
        } else {
            "Sıralama: katalog sırası.".into()
        };
    }

    /// Hazır araç takımları penceresini açar.
    pub fn open_store_profiles(&mut self) {
        if self.store.profiles().is_empty() {
            self.status_message = "Mağaza kataloğunda hazır takım yok.".into();
            return;
        }
        self.modal = modal::Modal::StoreProfiles { index: 0 };
    }

    /// Takımdaki araçları üç gruba ayırır: kurulu, Nova'nın kurabileceği,
    /// elle kurulması gereken (manuel ya da bu mimaride desteklenmeyen).
    pub fn store_profile_plan(
        &self,
        profile: &crate::store::StoreProfile,
    ) -> (Vec<&StoreEntry>, Vec<&StoreEntry>, Vec<&StoreEntry>) {
        let host_arch = crate::store::CpuArch::host();
        let mut installed = Vec::new();
        let mut to_install = Vec::new();
        let mut manual = Vec::new();
        for id in &profile.apps {
            let Some(entry) = self.store.get_by_id(id) else {
                continue;
            };
            if self.store_status(&entry.id) == crate::detection::InstalledStatus::Installed {
                installed.push(entry);
            } else if entry.install_method.is_installable()
                && host_arch.is_none_or(|arch| entry.supports_arch(arch))
            {
                to_install.push(entry);
            } else {
                manual.push(entry);
            }
        }
        (installed, to_install, manual)
    }

    /// Seçilen takım için kurulum onayını açar.
    pub fn confirm_store_profile(&mut self, index: usize) {
        let Some(profile) = self.store.profiles().get(index).cloned() else {
            return;
        };
        let (installed, to_install, manual) = self.store_profile_plan(&profile);
        let names = |list: &[&StoreEntry]| {
            list.iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let installed_count = installed.len();
        let to_install_ids: Vec<String> = to_install.iter().map(|e| e.id.clone()).collect();
        let to_install_names = names(&to_install);
        let manual_names = names(&manual);
        let (installed, to_install, manual) = (installed_count, to_install_ids, manual_names);
        if to_install.is_empty() {
            self.modal = modal::Modal::None;
            self.status_message = if manual.is_empty() {
                format!(
                    "'{}' takımındaki araçların hepsi zaten kurulu.",
                    profile.name
                )
            } else {
                format!(
                    "'{}': Nova'nın kurabileceği eksik araç yok. Elle kurulacaklar: {manual}",
                    profile.name
                )
            };
            return;
        }
        let mut question = format!(
            "'{}' takımından {} araç sırayla kurulsun mu? {to_install_names}.",
            profile.name,
            to_install.len()
        );
        if installed > 0 {
            question.push_str(&format!(" Zaten kurulu: {installed}."));
        }
        if !manual.is_empty() {
            question.push_str(&format!(" Elle kurulacak (Nova atlar): {manual}."));
        }
        question.push_str(" Enter onaylar, Esc vazgeçer.");
        let apps = to_install;
        self.modal = modal::Modal::Confirm {
            question,
            action: modal::ConfirmAction::InstallStoreProfile {
                name: profile.name.clone(),
                apps,
            },
        };
    }

    /// Takım kuyruğundaki bir sonraki aracı, önceki iş bitince başlatır.
    pub fn advance_store_install_queue(&mut self) {
        if self.store_install_queue.is_empty()
            || self.install_job.is_some()
            || self.pending_tty_pm.is_some()
        {
            return;
        }
        match &self.modal {
            modal::Modal::None => {}
            modal::Modal::JobProgress {
                done: Some(result),
                title,
                ..
            } => {
                if result.is_err() {
                    self.store_queue_failed.push(title.clone());
                }
            }
            // Kullanıcı başka bir pencere açtıysa onu bölme.
            _ => return,
        }
        let Some(id) = self.store_install_queue.pop_front() else {
            return;
        };
        let left = self.store_install_queue.len();
        self.start_store_install(&id);
        if self.install_job.is_none() && self.pending_tty_pm.is_none() {
            // Başlayamadı (ör. desteklenmeyen mimari): adı kaydet, sıradakine geç.
            let name = self
                .store
                .get_by_id(&id)
                .map(|e| e.name.clone())
                .unwrap_or(id);
            self.store_queue_failed.push(name);
            if matches!(self.modal, modal::Modal::StoreManualMenu { .. }) {
                self.modal = modal::Modal::None;
            }
        } else if left > 0 {
            self.status_message = format!("{} — sırada {left} araç daha var.", self.status_message);
        }
        if self.store_install_queue.is_empty() && !self.store_queue_failed.is_empty() {
            let failed = std::mem::take(&mut self.store_queue_failed);
            self.status_message = format!(
                "{} · Takımda kurulamayanlar: {}",
                self.status_message,
                failed.join(", ")
            );
        }
    }

    /// Seçili mağaza kategorisinin adı.
    pub fn selected_store_category(&self) -> &str {
        STORE_CATEGORIES
            .get(self.store_category_index)
            .copied()
            .unwrap_or("")
    }

    /// Seçili mağaza uygulamasını döner (detay paneli için).
    pub fn selected_store_app(&self) -> Option<&StoreEntry> {
        let apps = self.filtered_store_apps();
        if apps.is_empty() {
            return None;
        }
        apps.get(self.store_app_index.min(apps.len() - 1)).copied()
    }

    /// Manuel / trust-D mağaza kaydı için kurulum seçenekleri modalını açar.
    ///
    /// Uzun `install_notes` metni durum satırına yazılmaz; Bun / Homebrew /
    /// curl / kaynak gibi satırlar seçilebilir listede sunulur. Nova bu
    /// komutları çalıştırmaz.
    pub fn open_store_manual_menu(&mut self, entry: &StoreEntry) {
        let open_lbl = self.ui_lang().t(crate::i18n::Msg::StoreManualOpenSource);
        let options = crate::store::manual_options::options_for_entry(entry, open_lbl);
        self.status_message = self
            .ui_lang()
            .t(crate::i18n::Msg::StoreManualStatusHint)
            .to_string();
        self.modal = modal::Modal::StoreManualMenu {
            id: entry.id.clone(),
            name: entry.name.clone(),
            index: 0,
            options,
        };
    }

    /// Seçili mağaza uygulamasına yönelik eylemi başlatır.
    ///
    /// Öncelik sırası:
    ///
    /// 1. Canlı denetimde bulunmuş **yeni sürüm** varsa güncelleme onayı
    ///    sorulur.
    /// 2. **Kurulu** uygulamada yeniden kurulum sorulmaz; kaldırma /
    ///    güncelleme denetimi menüsü açılır.
    /// 3. Doğrulanabilir özeti olmayan kayıtta Nova kurulum yapmaz; resmî
    ///    yönerge seçeneklerini modalda gösterir.
    /// 4. Diğer hâllerde kurulum onayı sorulur.
    pub fn select_store_app(&mut self) {
        let apps = self.filtered_store_apps();
        let Some(entry) = apps
            .get(self.store_app_index.min(apps.len().saturating_sub(1)))
            .cloned()
        else {
            self.status_message = "Seçili mağaza uygulaması yok.".into();
            return;
        };

        let update = self.store_update_for(&entry.id).cloned();
        let has_archive_update = update.as_ref().is_some_and(|r| {
            manifest::is_newer(&r.version, &entry.version.clone().unwrap_or_default())
        });
        let pm_update = self.store_pm_update_for(&entry.id).cloned();
        let installed =
            self.store_status(&entry.id) == crate::detection::InstalledStatus::Installed;

        if has_archive_update {
            let release = update.expect("güncelleme var");
            self.modal = modal::Modal::Confirm {
                question: format!(
                    "'{}' {} sürümünden {} sürümüne güncellensin mi? \
                     Enter onaylar, Esc vazgeçer.",
                    entry.name,
                    entry.version.clone().unwrap_or_default(),
                    release.version
                ),
                action: modal::ConfirmAction::UpdateStoreApp {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                    version: release.version.clone(),
                },
            };
        } else if let Some(pm) = pm_update {
            let cmd = pm.rendered();
            self.modal = modal::Modal::Confirm {
                question: format!(
                    "'{}' paket yöneticisiyle güncellensin mi? ({}) {cmd} \
                     Enter onaylar, Esc vazgeçer.",
                    entry.name,
                    pm.method.short_label()
                ),
                action: modal::ConfirmAction::UpdateStoreApp {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                    version: format!("pm:{}", pm.hint),
                },
            };
        } else if installed {
            // Kurulu: yeniden kurma yok — kaldır veya güncelleme denetle.
            self.modal = modal::Modal::StoreInstalledMenu {
                id: entry.id.clone(),
                name: entry.name.clone(),
                index: 0,
            };
        } else if !entry.install_method.is_installable() {
            // curl|bash vb. manual: uzun notları durum satırına dökme —
            // Kurulu menüsü gibi okunabilir seçenek modalı aç.
            // `apps` hâlâ `self.store` ödünçünü tuttuğu için yönteme
            // geçmeden önce kaydı sahiplenip bırak.
            let owned = entry.clone();
            drop(apps);
            self.open_store_manual_menu(&owned);
        } else {
            if let Some(arch) = crate::store::CpuArch::host() {
                if !entry.supports_arch(arch) {
                    self.status_message = format!(
                        "'{}' bu mimaride ({}) desteklenmiyor.",
                        entry.name,
                        arch.as_str()
                    );
                    return;
                }
            }
            let confirm = crate::store::install::prepare_confirmation(entry);
            self.modal = modal::Modal::Confirm {
                question: confirm.question_text(),
                action: modal::ConfirmAction::InstallStoreApp {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                },
            };
        }
    }

    /// Kullanıcıya gösterilmeyen (gizlenmiş) araç kimlikleri.
    pub fn hidden_tools(&self) -> &std::collections::BTreeSet<String> {
        &self.hidden
    }

    /// İlerleme modalını açar ve arka plan işi kaydını hazırlar.
    fn begin_job(
        &mut self,
        kind: crate::progress::JobKind,
        title: String,
        command: String,
        app_id: String,
        app_name: String,
        is_uninstall: bool,
    ) -> (
        mpsc::Sender<JobResult>,
        mpsc::Sender<crate::progress::ProgressEvent>,
    ) {
        let (result_tx, result_rx) = mpsc::channel();
        let (progress_tx, progress_rx) = crate::progress::progress_channel();
        self.modal = modal::Modal::JobProgress {
            kind,
            title: title.clone(),
            command: command.clone(),
            phase: "Başlıyor".into(),
            status_line: "hazırlanıyor…".into(),
            log: vec![format!("$ {command}")],
            log_scroll: 0,
            spinner: 0,
            done: None,
        };
        self.status_message = format!("{title}…");
        self.install_job = Some(InstallJob {
            kind,
            app_id,
            app_name,
            command,
            is_uninstall,
            receiver: result_rx,
            progress_rx,
        });
        (result_tx, progress_tx)
    }

    /// Mağazadaki bir uygulamanın kurulumunu başlatır.
    ///
    /// Kurulum arka planda yürütülür: indirme, SHA-256 doğrulama ve arşiv
    /// çıkarma ana döngüyü kilitlemez. Sonuç
    /// [`App::poll_install`] ile alınır.
    ///
    /// `download_archive` ve paket yöneticisi (`pipx`/`npm`/`cargo`/`brew`/
    /// `apt`/`dnf`/`uv`) kayıtları kurulabilir; `manual` kayıtlarda resmî
    /// talimat gösterilir. sudo parola isteyen apt/dnf planları
    /// [`App::run_pending_tty_pm`] ile TUI askıda çalışır.
    /// Kurulum her zaman önce onay modalından geçer.
    pub fn start_store_install(&mut self, id: &str) {
        if self.install_job.is_some() || self.pending_tty_pm.is_some() {
            self.status_message = "Zaten süren bir kurulum var; önce onun bitmesini bekle.".into();
            return;
        }
        let Some(entry) = self.store.get_by_id(id).cloned() else {
            self.status_message = format!("Mağazada '{}' bulunamadı.", id);
            return;
        };
        if !entry.install_method.is_installable() {
            self.open_store_manual_menu(&entry);
            return;
        }
        if let Some(arch) = crate::store::CpuArch::host() {
            if !entry.supports_arch(arch) {
                self.status_message = format!(
                    "'{}' bu mimaride ({}) desteklenmiyor.",
                    entry.name,
                    arch.as_str()
                );
                return;
            }
        }

        let app_name = entry.name.clone();

        if entry.install_method.is_package_manager() {
            if let Some(aur) = crate::store::install::entry_aur_only(&entry) {
                self.status_message = crate::store::host::aur_only_message(&app_name, &aur);
                return;
            }
            let plan = crate::store::install::resolve_entry_install_plan(&entry).unwrap_or(
                crate::store::host::InstallPlan {
                    method: entry.install_method,
                    argv: entry.install_command.clone().unwrap_or_default(),
                },
            );
            let cmd = plan.rendered();
            let method_label = plan.method.short_label().to_string();
            if plan.needs_tty_suspend() {
                self.pending_tty_pm = Some(PendingTtyPm {
                    entry,
                    plan,
                    operation: crate::store::install::PmOperation::Install,
                });
                self.status_message =
                    format!("'{app_name}' kuruluyor ({method_label}, sudo TTY): {cmd}...");
                return;
            }
            let plan_bg = plan.clone();
            let (tx, progress_tx) = self.begin_job(
                crate::progress::JobKind::StoreInstall,
                format!("'{app_name}' kuruluyor"),
                cmd,
                id.to_string(),
                app_name,
                false,
            );
            std::thread::spawn(move || {
                let _ = progress_tx.send(crate::progress::ProgressEvent::Phase(format!(
                    "{method_label} çalışıyor"
                )));
                let mut on_line = |line: &str| crate::progress::emit_line(&progress_tx, line);
                let result = crate::store::install::run_package_manager_argv_with_progress(
                    &entry,
                    &plan_bg,
                    crate::store::install::PmOperation::Install,
                    crate::store::install::PmIoMode::Captured,
                    &mut on_line,
                )
                .map_err(|e| e.to_string());
                let _ = tx.send(JobResult::Store(result));
            });
            return;
        }

        let Some(dest_dir) = crate::store::store_app_dir(&entry.id) else {
            self.status_message = "Kurulum dizini belirlenemedi ($HOME bulunamadı).".into();
            return;
        };

        let (tx, progress_tx) = self.begin_job(
            crate::progress::JobKind::StoreInstall,
            format!("'{app_name}' kuruluyor"),
            format!("archive → {}", dest_dir.display()),
            id.to_string(),
            app_name,
            false,
        );
        std::thread::spawn(move || {
            let _ = progress_tx.send(crate::progress::ProgressEvent::Phase("İndiriliyor".into()));
            let _ = progress_tx.send(crate::progress::ProgressEvent::Status(
                "SHA-256 doğrulamasıyla arşiv kurulumu…".into(),
            ));
            let downloader = crate::store::http::HttpDownloader::new();
            let result = crate::store::install::install_app(&entry, &dest_dir, &downloader)
                .map_err(|e| e.to_string());
            let _ = tx.send(JobResult::Store(result));
        });
    }

    /// Mağazadaki bir uygulamanın **yeni sürümle** güncellenmesini başlatır.
    ///
    /// İki yol:
    /// 1. Arşiv / GitHub Releases: canlı denetimde çözülen adres + SHA-256.
    /// 2. Paket yöneticisi: `U` ile bulunan upgrade argv
    ///    (pipx/npm/brew/apt/dnf/pacman/uv/cargo).
    pub fn start_store_update(&mut self, id: &str) {
        if self.install_job.is_some() || self.pending_tty_pm.is_some() {
            self.status_message = "Zaten süren bir kurulum var; önce onun bitmesini bekle.".into();
            return;
        }
        let Some(entry) = self.store.get_by_id(id).cloned() else {
            self.status_message = format!("Mağazada '{}' bulunamadı.", id);
            return;
        };

        // Önce bekleyen PM planı; yoksa paket-kapsamlı upgrade argv üret
        // (outdated probe yok — Kurulu detay / onaylı Güncelle yolu).
        let pm = self.store_pm_updates.get(id).cloned().or_else(|| {
            if !entry.install_method.is_package_manager() {
                return None;
            }
            let host = self
                .store_host_tools_override
                .unwrap_or_else(host::HostTools::detect);
            let os = host::detect_host_os();
            host::resolve_upgrade_plan(&entry, &host, os)
        });
        if let Some(pm) = pm {
            let app_name = entry.name.clone();
            let cmd = pm.rendered();
            let method_label = pm.method.short_label().to_string();
            let plan = pm.as_install_plan();
            if plan.needs_tty_suspend() {
                self.pending_tty_pm = Some(PendingTtyPm {
                    entry,
                    plan,
                    operation: crate::store::install::PmOperation::Upgrade,
                });
                self.status_message =
                    format!("'{app_name}' güncelleniyor ({method_label}, sudo TTY): {cmd}...");
                return;
            }
            let (tx, progress_tx) = self.begin_job(
                crate::progress::JobKind::StoreUpdate,
                format!("'{app_name}' güncelleniyor"),
                cmd,
                id.to_string(),
                app_name,
                false,
            );
            std::thread::spawn(move || {
                let _ = progress_tx.send(crate::progress::ProgressEvent::Phase(format!(
                    "{method_label} güncellemesi"
                )));
                let mut on_line = |line: &str| crate::progress::emit_line(&progress_tx, line);
                let result = crate::store::install::run_package_manager_argv_with_progress(
                    &entry,
                    &plan,
                    crate::store::install::PmOperation::Upgrade,
                    crate::store::install::PmIoMode::Captured,
                    &mut on_line,
                )
                .map_err(|e| e.to_string());
                let _ = tx.send(JobResult::Store(result));
            });
            return;
        }

        let Some(release) = self.store_updates.get(id).cloned() else {
            self.status_message = format!(
                "'{}' için çözülmüş bir sürüm yok; önce Mağaza’da U ile sürümleri denetle.",
                entry.name
            );
            return;
        };
        let Some(dest_dir) = crate::store::store_app_dir(&entry.id) else {
            self.status_message = "Kurulum dizini belirlenemedi ($HOME bulunamadı).".into();
            return;
        };

        let app_name = entry.name.clone();
        let version = release.version.clone();
        let (tx, progress_tx) = self.begin_job(
            crate::progress::JobKind::StoreUpdate,
            format!("'{app_name}' → {version}"),
            format!("release → {}", dest_dir.display()),
            id.to_string(),
            app_name,
            false,
        );
        std::thread::spawn(move || {
            let _ = progress_tx.send(crate::progress::ProgressEvent::Phase("İndiriliyor".into()));
            let _ = progress_tx.send(crate::progress::ProgressEvent::Status(format!(
                "{version} sürümü SHA-256 ile kuruluyor…"
            )));
            let downloader = crate::store::http::HttpDownloader::new();
            let result =
                crate::store::install::install_release(&entry, &dest_dir, &release, &downloader)
                    .map_err(|e| e.to_string());
            let _ = tx.send(JobResult::Store(result));
        });
    }

    /// Nova self-update başarısını işler: ikiliyi doğrular, durumu kaydeder,
    /// geçerliyse temiz çıkış + yeniden başlatmayı planlar.
    ///
    /// Doğrulama başarısızsa TUI açık kalır; kullanıcı elle yeniden açabilir.
    fn apply_nova_update_success(&mut self, outcome: crate::update::UpdateOutcome) {
        let summary = outcome.summary.clone();
        match crate::update::validate_restart_binary(&outcome.binary_path) {
            Ok(binary) => {
                let _ = self.persist_state();
                let restart_msg = format!("{summary} Yeniden başlatılıyor…");
                self.status_message = format!("✓ {restart_msg}");
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Yeniden başlatılıyor".into();
                    *status_line = restart_msg.clone();
                    *done = Some(Ok(restart_msg));
                }
                self.pending_self_restart = Some(binary);
                self.running = false;
            }
            Err(err) => {
                let msg = format!("{summary} Otomatik yeniden başlatma yapılamadı: {err}");
                self.status_message = format!("✓ {msg}");
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Tamamlandı".into();
                    *status_line = msg.clone();
                    *done = Some(Ok(msg));
                }
                self.pending_self_restart = None;
            }
        }
    }

    /// Arka plandaki kurulum işinin durumunu kontrol eder.
    ///
    /// İş tamamlandıysa sonucu durum satırına yazar ve katalogdaki tespit
    /// durumlarını tazeler (kurulan uygulama artık "kurulu" görünür).
    pub fn poll_install(&mut self) {
        let Some(job) = self.install_job.take() else {
            return;
        };

        // Canlı ilerleme olaylarını modağa aktar.
        while let Ok(ev) = job.progress_rx.try_recv() {
            if let modal::Modal::JobProgress {
                phase,
                status_line,
                log,
                spinner,
                ..
            } = &mut self.modal
            {
                match ev {
                    crate::progress::ProgressEvent::Phase(p) => *phase = p,
                    crate::progress::ProgressEvent::Status(s) => *status_line = s,
                    crate::progress::ProgressEvent::Log(line) => {
                        log.push(line);
                        if log.len() > crate::progress::JOB_LOG_CAP {
                            let drop_n = log.len() - crate::progress::JOB_LOG_CAP;
                            log.drain(0..drop_n);
                        }
                    }
                }
                *spinner = spinner.wrapping_add(1);
            }
        }

        // Spinner tick (olay olmasa da).
        if let modal::Modal::JobProgress {
            spinner,
            done: None,
            ..
        } = &mut self.modal
        {
            *spinner = spinner.wrapping_add(1);
        }

        match job.receiver.try_recv() {
            Ok(JobResult::Store(Ok(outcome))) => {
                let summary = outcome.summary.clone();
                if job.is_uninstall {
                    self.apply_uninstall_outcome(outcome);
                } else {
                    self.apply_install_outcome(outcome);
                }
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Tamamlandı".into();
                    *status_line = summary.clone();
                    *done = Some(Ok(summary));
                }
            }
            Ok(JobResult::Store(Err(message))) => {
                self.status_message = format!("Hata: {message}");
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Hata".into();
                    *status_line = message.clone();
                    *done = Some(Err(message));
                }
            }
            Ok(JobResult::Nova(Ok(outcome))) => {
                crate::store::path::ensure_local_bin_on_process_path();
                self.apply_nova_update_success(outcome);
            }
            Ok(JobResult::Nova(Err(message))) => {
                self.status_message = format!("Hata: {message}");
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Hata".into();
                    *status_line = message.clone();
                    *done = Some(Err(message));
                }
            }
            Err(TryRecvError::Empty) => {
                // İş hâlâ sürüyor.
                self.install_job.replace(job);
            }
            Err(TryRecvError::Disconnected) => {
                self.status_message = "Hata: kurulum işi beklenmedik şekilde sonlandı.".into();
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Hata".into();
                    *status_line = "iş beklenmedik şekilde sonlandı".into();
                    *done = Some(Err("iş beklenmedik şekilde sonlandı".into()));
                }
            }
        }
    }

    /// Kurulu mağaza uygulamasını kaldırır (arşiv dizini veya PM uninstall).
    /// Seçili Mağaza uygulamasının ekstra komutları (ör. `--resume`).
    ///
    /// Eylemler gömülü katalogdan gelir: aynı programı çalıştıran ve eylem
    /// listesi dolu olan ilk katalog girişi. Dönüş: (katalog kimliği, eylemler).
    pub fn store_extra_actions(&self) -> Option<(String, Vec<crate::config::ToolAction>)> {
        let entry = self.selected_store_app()?;
        let exe = entry.executable.trim();
        if exe.is_empty() {
            return None;
        }
        self.catalog
            .entries()
            .iter()
            .find(|c| c.executable == exe && !c.actions.is_empty())
            .map(|c| (c.id.clone(), c.actions.clone()))
    }

    /// Mağaza kartındaki `1`–`9` ekstra komutunu başlatır (yalnızca kuruluysa).
    fn launch_store_extra_action(&mut self, index: usize) {
        let Some(entry) = self.selected_store_app().cloned() else {
            return;
        };
        let Some((catalog_id, actions)) = self.store_extra_actions() else {
            self.status_message = format!("'{}' için ekstra komut yok.", entry.name);
            return;
        };
        if index >= actions.len() {
            self.status_message = format!("Bu araçta {} ekstra komut var.", actions.len());
            return;
        }
        if self.store_status(&entry.id) != crate::detection::InstalledStatus::Installed {
            self.status_message = format!("Önce '{}' kurulmalı (Enter).", entry.name);
            return;
        }
        self.launch_tool_action_by_id(&catalog_id, index);
    }

    /// Seçili Mağaza uygulaması için kurmadan çalıştırma argv'si (varsa).
    pub fn store_try_argv(&self) -> Option<Vec<String>> {
        let entry = self.selected_store_app()?;
        crate::store::try_run::try_argv(entry, |prog| {
            crate::detection::resolve(prog).0 == crate::detection::InstalledStatus::Installed
        })
    }

    /// `d`: kurmadan dene onayını açar (komut onayda görünür).
    fn request_store_try(&mut self) {
        let Some(entry) = self.selected_store_app().cloned() else {
            return;
        };
        let Some(argv) = self.store_try_argv() else {
            self.status_message = format!(
                "'{}' kurmadan denenemiyor (npm, pipx/uv veya nix ile gelen araçlarda; npx, uvx, pipx ya da nix kurulu olmalı).",
                entry.name
            );
            return;
        };
        let cmd = crate::store::format_install_command(&argv);
        self.modal = modal::Modal::Confirm {
            question: format!(
                "'{}' kurmadan denensin mi?\nKomut: {cmd}\nGeçici bir ortamda yeni sekmede açılır; kalıcı kurulum yapılmaz.\nEnter onaylar, Esc vazgeçer.",
                entry.name
            ),
            action: modal::ConfirmAction::TryStoreApp {
                id: entry.id.clone(),
                name: entry.name.clone(),
                argv,
            },
        };
    }

    /// Onaylanan deneme komutunu yeni terminal sekmesinde başlatır.
    fn launch_store_try(&mut self, id: &str, name: &str, argv: Vec<String>) {
        let Some((program, args)) = argv.split_first() else {
            return;
        };
        let mut entry = crate::catalog::CatalogEntry::new(
            format!("try-{id}"),
            format!("{name} (deneme)"),
            "Kurmadan deneme",
            "Mağaza",
            program.clone(),
            args.to_vec(),
            crate::catalog::LaunchMode::Terminal,
            crate::catalog::WorkingDirectory::Home,
            false,
        );
        entry.launch_kind = crate::config::LaunchKind::CustomCommand;
        self.launch_catalog_entry(entry);
    }

    /// `x`: seçili Mağaza uygulaması kuruluysa kaldırma onayını açar.
    fn request_store_uninstall(&mut self) {
        let Some(entry) = self.selected_store_app().cloned() else {
            return;
        };
        if self.store_status(&entry.id) != crate::detection::InstalledStatus::Installed {
            self.status_message = format!("'{}' kurulu değil; silinecek bir şey yok.", entry.name);
            return;
        }
        self.modal = modal::Modal::Confirm {
            question: self.uninstall_question(&entry.id, &entry.name),
            action: modal::ConfirmAction::UninstallStoreApp {
                id: entry.id.clone(),
                name: entry.name.clone(),
            },
        };
    }

    /// Kaldırma onayı metni: kullanıcı neyin çalışacağını onaydan önce görür.
    ///
    /// Paket yöneticisi yolunda tam komut, arşiv yolunda silinecek dizin
    /// gösterilir. Çok satırlı metin `draw_store_confirm` ile çizilir.
    fn uninstall_question(&self, id: &str, name: &str) -> String {
        let head = format!("'{name}' kaldırılsın mı?");
        let Some(entry) = self.store.get_by_id(id) else {
            return format!("{head} Enter onaylar, Esc vazgeçer.");
        };
        let detail = if entry.install_method.is_archive() {
            crate::store::store_app_dir(id).map(|dir| format!("Silinecek dizin: {}", dir.display()))
        } else if entry.install_method.is_package_manager() {
            let host = self
                .store_host_tools_override
                .unwrap_or_else(host::HostTools::detect);
            host::resolve_uninstall_plan(entry, &host, host::detect_host_os())
                .map(|plan| format!("Komut: {}", plan.rendered()))
        } else {
            None
        };
        match detail {
            Some(line) => format!("{head}\n{line}\nEnter onaylar, Esc vazgeçer."),
            None => format!("{head} Enter onaylar, Esc vazgeçer."),
        }
    }

    pub fn start_store_uninstall(&mut self, id: &str) {
        if self.install_job.is_some() || self.pending_tty_pm.is_some() {
            self.status_message = "Zaten süren bir işlem var; önce onun bitmesini bekle.".into();
            return;
        }
        let Some(entry) = self.store.get_by_id(id).cloned() else {
            self.status_message = format!("Mağazada '{}' bulunamadı.", id);
            return;
        };
        let app_name = entry.name.clone();

        if entry.install_method.is_archive() {
            let (tx, progress_tx) = self.begin_job(
                crate::progress::JobKind::StoreUninstall,
                format!("'{app_name}' kaldırılıyor"),
                format!("archive uninstall → {id}"),
                id.to_string(),
                app_name.clone(),
                true,
            );
            std::thread::spawn(move || {
                let _ =
                    progress_tx.send(crate::progress::ProgressEvent::Phase("Kaldırılıyor".into()));
                let result =
                    crate::store::install::uninstall_archive_app(&entry).map_err(|e| e.to_string());
                let _ = tx.send(JobResult::Store(result));
            });
            return;
        }

        if entry.install_method.is_package_manager() {
            let host = self
                .store_host_tools_override
                .unwrap_or_else(host::HostTools::detect);
            let os = host::detect_host_os();
            let Some(plan) = host::resolve_uninstall_plan(&entry, &host, os) else {
                self.status_message =
                    format!("'{app_name}' için kaldırma komutu üretilemedi; elle kaldırın.");
                return;
            };
            let cmd = plan.rendered();
            let method_label = plan.method.short_label().to_string();
            if plan.needs_tty_suspend() {
                self.pending_tty_pm = Some(PendingTtyPm {
                    entry,
                    plan,
                    operation: crate::store::install::PmOperation::Uninstall,
                });
                self.status_message =
                    format!("'{app_name}' kaldırılıyor ({method_label}, sudo TTY): {cmd}...");
                return;
            }
            let plan_bg = plan.clone();
            let (tx, progress_tx) = self.begin_job(
                crate::progress::JobKind::StoreUninstall,
                format!("'{app_name}' kaldırılıyor"),
                cmd.clone(),
                id.to_string(),
                app_name,
                true,
            );
            std::thread::spawn(move || {
                let _ = progress_tx.send(crate::progress::ProgressEvent::Phase(format!(
                    "{method_label} kaldırma"
                )));
                let mut on_line = |line: &str| crate::progress::emit_line(&progress_tx, line);
                let result = crate::store::install::run_package_manager_argv_with_progress(
                    &entry,
                    &plan_bg,
                    crate::store::install::PmOperation::Uninstall,
                    crate::store::install::PmIoMode::Captured,
                    &mut on_line,
                )
                .map_err(|e| e.to_string());
                let _ = tx.send(JobResult::Store(result));
            });
            return;
        }

        self.status_message =
            format!("'{app_name}' Nova ile kaldırılamaz (manual kayıt); resmi yönergeyi izleyin.");
    }

    /// Kurulum/güncelleme sonucunu mağaza durumuna işler.
    fn apply_install_outcome(&mut self, outcome: crate::store::install::InstallOutcome) {
        let resolved = self.store_updates.get(&outcome.app_id).cloned();
        let current = self.store.get_by_id(&outcome.app_id).cloned();
        let checksum = resolved
            .as_ref()
            .map(|r| r.checksum.clone())
            .or_else(|| current.as_ref().and_then(|e| e.checksum.clone()))
            .unwrap_or_default();
        let download_url = resolved
            .as_ref()
            .map(|r| r.download_url.clone())
            .or_else(|| current.as_ref().and_then(|e| e.download_url.clone()))
            .unwrap_or_default();
        self.store
            .mark_installed(&outcome.app_id, &outcome.version, &checksum, &download_url);
        self.store_pm_updates.remove(&outcome.app_id);
        // Mağaza ✓ → ana katalog (eşleşen araç veya otomatik ekleme).
        self.sync_store_app_to_catalog(&outcome.app_id);
        self.status_message = format!("✓ {}", outcome.summary);
        self.refresh_detection();
    }

    /// Kaldırma sonucunu mağaza / katalog durumuna işler.
    fn apply_uninstall_outcome(&mut self, outcome: crate::store::install::InstallOutcome) {
        self.store_updates.remove(&outcome.app_id);
        self.store_pm_updates.remove(&outcome.app_id);
        self.store_check_errors.remove(&outcome.app_id);
        // Mağazadan senkron eklenen özel araç kaydını temizle.
        let was_custom = self
            .state
            .file
            .custom_tools
            .iter()
            .any(|t| t.id == outcome.app_id);
        if was_custom {
            self.state
                .file
                .custom_tools
                .retain(|t| t.id != outcome.app_id);
            let _ = self.catalog.remove_entry(&outcome.app_id);
            let _ = self.persist_state();
        }
        self.status_message = format!("✓ {}", outcome.summary);
        self.refresh_detection();
    }

    /// Kurulu mağaza uygulamalarını ana katalogla senkronize eder.
    ///
    /// Başlangıçta yalnızca kullanıcı alanı PM / arşiv kurulumlarını
    /// (pipx/npm/cargo/brew/uv/archive) taşır — apt/dnf/pacman ile
    /// sistemde zaten var olan paketler kataloğu şişirmez. Enter ile
    /// kurulum sonrası [`Self::sync_store_app_to_catalog`] her yöntemi
    /// kapsar.
    ///
    /// - Katalogda aynı `id` veya `executable` varsa eklenmez.
    /// - Yoksa mağaza kaydı `custom_tools` + kategoriye eklenir
    ///   (ör. store `AI` → katalog `AI ve Kodlama`).
    /// - Gizlenmiş kimlikler yeniden eklenmez.
    pub fn sync_installed_store_apps_to_catalog(&mut self) {
        use crate::store::InstallMethod;
        let installed_ids: Vec<String> = self
            .store
            .entries()
            .iter()
            .filter(|e| {
                matches!(
                    e.install_method,
                    InstallMethod::Pipx
                        | InstallMethod::Npm
                        | InstallMethod::Cargo
                        | InstallMethod::Brew
                        | InstallMethod::Uv
                        | InstallMethod::Nix
                        | InstallMethod::DownloadArchive
                ) && self.store_status.get(&e.id).copied().unwrap_or_default()
                    == crate::detection::InstalledStatus::Installed
            })
            .map(|e| e.id.clone())
            .collect();
        for id in installed_ids {
            self.sync_store_app_to_catalog(&id);
        }
    }

    /// Tek bir mağaza uygulamasını ana kataloğa bağlar (eşleş veya ekle).
    pub fn sync_store_app_to_catalog(&mut self, store_id: &str) {
        let Some(store_entry) = self.store.get_by_id(store_id).cloned() else {
            return;
        };
        if self.hidden.contains(&store_entry.id) {
            return;
        }

        let already =
            self.catalog.entries().iter().any(|e| {
                crate::store::sync::catalog_matches_store(&e.id, &e.executable, &store_entry)
            });
        if already {
            return;
        }

        let tool = crate::store::sync::tool_entry_from_store(&store_entry);
        let id = tool.id.clone();
        if let Err(e) = self.catalog.insert_entry(tool.clone()) {
            // Kimlik çakışması vb. — sessizce atla; kurulum yine başarılı.
            self.status_message = format!(
                "Uyarı: '{}' kataloğa eklenemedi ({e}); Mağaza’dan çalıştırılabilir.",
                store_entry.name
            );
            return;
        }
        if !self.state.file.custom_tools.iter().any(|t| t.id == id) {
            self.state.file.custom_tools.push(tool);
            let _ = self.persist_state();
        }
    }

    /// sudo parola isteyen apt/dnf planını TUI askıda çalıştırır.
    ///
    /// Ham mod ve alt ekran bırakılır; komut `/dev/tty` ile çalışır; ardından
    /// TUI geri kurulur. Parola önbellekteyse bu yol seçilmez (arka plan).
    pub fn run_pending_tty_pm(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        let Some(pending) = self.pending_tty_pm.take() else {
            return Ok(());
        };
        let cmd = pending.plan.rendered();
        let name = pending.entry.name.clone();
        let verb = match pending.operation {
            crate::store::install::PmOperation::Upgrade => "güncelleniyor",
            crate::store::install::PmOperation::Uninstall => "kaldırılıyor",
            crate::store::install::PmOperation::Install => "kuruluyor",
        };

        crate::terminal_guard::suspend_tui()?;
        println!();
        println!("Nova — '{name}' {verb}");
        println!("Komut: {cmd}");
        println!("sudo parola sorulursa bu terminalde yanıtlayın.");
        println!();

        let result = crate::store::install::run_package_manager_argv(
            &pending.entry,
            &pending.plan,
            pending.operation,
            crate::store::install::PmIoMode::Inherited,
        );

        println!();
        match &result {
            Ok(outcome) => println!("✓ {}", outcome.summary),
            Err(err) => println!("Hata: {err}"),
        }
        println!("Devam etmek için Enter…");
        let _ = std::io::Write::flush(&mut std::io::stdout());
        let mut line = String::new();
        let _ = std::io::BufRead::read_line(&mut std::io::stdin().lock(), &mut line);

        crate::terminal_guard::resume_tui()?;
        terminal.clear()?;

        match result {
            Ok(outcome) => {
                if pending.operation == crate::store::install::PmOperation::Uninstall {
                    self.apply_uninstall_outcome(outcome);
                } else {
                    self.apply_install_outcome(outcome);
                }
            }
            Err(err) => self.status_message = format!("Hata: {err}"),
        }
        Ok(())
    }

    /// Katalogdaki tüm araçların kurulum durumunu yeniden belirler.
    pub fn refresh_detection(&mut self) {
        for entry in self.catalog.entries_mut().iter_mut() {
            entry.refresh_status();
        }
        self.refresh_store_status();
    }

    /// Mağazadaki tüm uygulamaların kurulum durumunu yeniden belirler.
    ///
    /// Durum her çizimde değil, yalnızca bu çağrıda hesaplanır; liste
    /// önbellekten okur.
    pub fn refresh_store_status(&mut self) {
        self.store_status.clear();
        for entry in self.store.entries() {
            let status = crate::detection::resolve(&entry.executable).0;
            self.store_status.insert(entry.id.clone(), status);
        }
    }

    /// Mağazadaki bir uygulamanın kurulum durumunu döner.
    pub fn store_status(&self, id: &str) -> crate::detection::InstalledStatus {
        self.store_status
            .get(id)
            .copied()
            .unwrap_or(crate::detection::InstalledStatus::Unknown)
    }

    /// Mağazadaki uygulamaların canlı sürümlerini ve PM güncellemelerini denetler.
    ///
    /// Denetim arka planda yürür: GitHub Releases + apt/brew/npm outdated
    /// (pipx/cargo için kuruluysa iyimser plan). Ana döngü kilitlenmez.
    pub fn check_store_updates(&mut self) {
        if self.store_check_job.is_some() {
            self.status_message = "Sürüm denetimi zaten sürüyor.".into();
            return;
        }
        let host_arch = crate::store::CpuArch::host();
        let sources: Vec<(String, ReleaseSource)> = self
            .store
            .entries()
            .iter()
            .filter(|e| host_arch.is_none_or(|a| e.supports_arch(a)))
            .filter_map(|e| {
                let src = match host_arch {
                    Some(arch) => e.release_source_for(arch),
                    None => e.release.clone(),
                }?;
                Some((e.id.clone(), src))
            })
            .collect();
        let pm_entries: Vec<StoreEntry> = self
            .store
            .entries()
            .iter()
            .filter(|e| e.install_method.is_package_manager())
            .filter(|e| host_arch.is_none_or(|a| e.supports_arch(a)))
            .cloned()
            .collect();
        let installed_ids: std::collections::BTreeSet<String> = self
            .store_status
            .iter()
            .filter(|(_, s)| **s == crate::detection::InstalledStatus::Installed)
            .map(|(id, _)| id.clone())
            .collect();
        let (tx, rx) = mpsc::channel();
        let provider = Arc::clone(&self.store_release_provider);
        let cache_path = self.store_cache_path.clone().or_else(manifest::cache_path);
        let outdated_override = self.store_outdated_override.clone();
        let host_override = self.store_host_tools_override;
        std::thread::spawn(move || {
            // İmzalı uzak katalog: doğrulanırsa uygulanır; aksi hâlde yok sayılır.
            let (signed_catalog, catalog_note) =
                match crate::store::remote::try_refresh_from_remote(None) {
                    Ok((store, crate::store::remote::CatalogRefresh::Updated { entries })) => (
                        Some(store),
                        Some(format!(
                            "Nova-Store kataloğu imzalı güncellendi ({entries} kayıt)."
                        )),
                    ),
                    Ok((_, crate::store::remote::CatalogRefresh::KeptTrusted { reason })) => {
                        (None, Some(format!("Katalog korundu: {reason}")))
                    }
                    Err(reason) => (None, Some(format!("Katalog: uzak yok/imza yok — {reason}"))),
                };

            let mut results: BTreeMap<String, Result<ResolvedRelease, String>> = BTreeMap::new();
            let mut cache = cache_path
                .as_ref()
                .map(|p| manifest::load_cache(p))
                .unwrap_or_default();
            let now = manifest::now_secs();
            for (id, source) in sources {
                // Taze önbellek kaydı ağa çıkmaz.
                let resolved = match cache.fresh(&id, now) {
                    Some(cached) => Ok(cached.release.clone()),
                    None => {
                        // Süresi dolmuş kayıt **koşullu** sorgulanır: sunucu
                        // değişiklik yoksa 304 döner ve API hız sınırı harcanmaz.
                        let etag = cache.get(&id).and_then(|c| c.etag.clone());
                        match provider.resolve(&source, etag.as_deref()) {
                            Ok(ConditionalRelease::NotModified) => cache
                                .get(&id)
                                .map(|c| c.release.clone())
                                .ok_or_else(|| "önbellek kaydı bulunamadı".to_string()),
                            Ok(ConditionalRelease::Fresh { release, etag }) => {
                                cache.put(&id, release.clone(), now, etag);
                                Ok(release)
                            }
                            Err(e) => Err(e),
                        }
                    }
                };
                results.insert(id, resolved);
            }
            if let Some(path) = cache_path {
                let _ = manifest::save_cache(&path, &cache);
            }

            let host = host_override.unwrap_or_else(host::HostTools::detect);
            let os = host::detect_host_os();
            let outdated =
                outdated_override.unwrap_or_else(|| host::OutdatedPackages::probe(&host));
            let pm_updates =
                host::collect_pm_updates(&pm_entries, &installed_ids, &host, os, &outdated);
            let _ = tx.send(StoreCheckOutcome {
                releases: results,
                pm_updates,
                signed_catalog,
                catalog_note,
            });
        });

        self.store_check_job = Some(StoreCheckJob { receiver: rx });
        self.status_message =
            "Mağaza kataloğu (imza), sürümler ve PM güncellemeleri denetleniyor...".into();
    }

    /// `u` denetiminin sonucunu kullanıcının anlayacağı tek cümleye çevirir.
    ///
    /// Sayı, Güncelleme merkezinin (`v`) gösterdiği listeyle aynıdır: yalnız
    /// **kurulu** uygulamalar. Adlar yazılır, nereye bakılacağı söylenir.
    pub fn update_check_summary(&self) -> String {
        let items = self.update_center_items();
        // Yalnız kurulu uygulamaların hataları: katalogdaki yüzlerce kurulmamış
        // uygulamanın GitHub sınırı kullanıcıyı ilgilendirmez.
        let failed = self
            .store_check_errors
            .keys()
            .filter(|id| self.store_status(id) == crate::detection::InstalledStatus::Installed)
            .count();
        let mut msg = if items.is_empty() {
            "Denetim bitti: kurulu Mağaza uygulamalarınızın tümü güncel.".to_string()
        } else {
            let names: Vec<String> = items
                .iter()
                .take(3)
                .map(|i| {
                    if i.via_pm {
                        format!("{}: paket yöneticisiyle", i.name)
                    } else if i.from.is_empty() {
                        format!("{} → {}", i.name, i.to)
                    } else {
                        format!("{} {} → {}", i.name, i.from, i.to)
                    }
                })
                .collect();
            let more = items.len().saturating_sub(names.len());
            let list = if more > 0 {
                format!("{} ve {more} tane daha", names.join(", "))
            } else {
                names.join(", ")
            };
            format!(
                "Denetim bitti: kurulu {} uygulamanın güncellemesi var ({list}). \
                 Görmek ve güncellemek için v (Güncelleme merkezi).",
                items.len()
            )
        };
        if failed > 0 {
            msg.push_str(&format!(
                " {failed} uygulamanın sürümü öğrenilemedi (ağ / GitHub sınırı)."
            ));
        }
        msg
    }

    /// Arka plandaki sürüm denetimini kontrol eder.
    ///
    /// Sonuç geldiğinde [`App::store_updates`] ve [`App::store_pm_updates`]
    /// doldurulur; yeni sürüm / PM güncellemesi sayı ile bildirilir.
    pub fn poll_store_check(&mut self) {
        let Some(job) = self.store_check_job.take() else {
            return;
        };
        match job.receiver.try_recv() {
            Ok(outcome) => {
                let mut updates = BTreeMap::new();
                let mut errors = BTreeMap::new();
                let mut newer = 0usize;
                for (id, result) in outcome.releases {
                    match result {
                        Ok(release) => {
                            let current = self
                                .store
                                .get_by_id(&id)
                                .and_then(|e| e.version.clone())
                                .unwrap_or_default();
                            if manifest::is_newer(&release.version, &current) {
                                newer += 1;
                            }
                            updates.insert(id, release);
                        }
                        Err(message) => {
                            errors.insert(id, message);
                        }
                    }
                }
                let pm_count = outcome.pm_updates.len();
                if let Some(store) = outcome.signed_catalog {
                    self.store = store;
                    self.refresh_store_status();
                    self.sync_installed_store_apps_to_catalog();
                    // Seçim indekslerini güvenli aralığa çek.
                    let cats = STORE_CATEGORIES.len();
                    if cats > 0 {
                        self.store_category_index = self.store_category_index.min(cats - 1);
                    }
                    let apps = self.filtered_store_apps().len();
                    if apps > 0 {
                        self.store_app_index = self.store_app_index.min(apps - 1);
                    } else {
                        self.store_app_index = 0;
                    }
                }
                self.store_updates = updates;
                self.store_pm_updates = outcome.pm_updates;
                self.store_check_errors = errors;
                self.update_check_ran = true;
                let _ = (newer, pm_count);
                let mut status = self.update_check_summary();
                if let Some(note) = outcome.catalog_note {
                    // Uzak katalog henüz yokken (404) gürültüyü kıs: yalnızca
                    // başarılı güncellemede veya açık hata dışı kısa not.
                    if note.contains("imzalı güncellendi") {
                        status = format!("{note} {status}");
                    }
                }
                self.status_message = status;
            }
            Err(TryRecvError::Empty) => {
                // Denetim hâlâ sürüyor.
                self.store_check_job = Some(job);
            }
            Err(TryRecvError::Disconnected) => {
                self.status_message = "Hata: sürüm denetimi beklenmedik şekilde sonlandı.".into();
            }
        }
    }

    /// Görünür Mağaza / Kurulu detayı için doğrulanmış GitHub deposu.
    ///
    /// Yalnızca `release.repo` veya `repository_url` (Kurulu’da özel `repo_url`).
    pub fn visible_detail_github_repo(&self) -> Option<crate::store::stars::VerifiedGithubRepo> {
        if self.tab == Tab::Store {
            let entry = self.selected_store_app()?;
            return crate::store::stars::verified_repo_for_store_entry(entry);
        }
        if matches!(self.tab, Tab::Settings | Tab::Commands) {
            return None;
        }
        let tool = self.selected_tool()?;
        let store = crate::store::sync::find_store_for_catalog_tool(
            self.store.entries(),
            &tool.id,
            &tool.executable,
            &tool.args,
        );
        crate::store::stars::verified_repo_for_tool(tool.repo_url.as_deref(), store)
    }

    /// Detay görünürken yıldız sayısını (gerekirse) arka planda ister.
    ///
    /// Oturum önbelleğinde varsa veya aynı depo zaten sorgulanıyorsa ağ yok.
    /// Aynı anda en fazla bir istek (hız sınırı dostu).
    pub fn ensure_github_stars_for_visible_detail(&mut self) {
        let Some(repo) = self.visible_detail_github_repo() else {
            return;
        };
        let key = repo.key();
        if self.github_stars_cache.contains_key(&key) {
            return;
        }
        if let Some(job) = &self.github_stars_job {
            if job.key == key {
                return;
            }
            // Başka bir depo sorgulanıyor; bitmesini bekle (sıralı).
            return;
        }
        let (tx, rx) = mpsc::channel();
        let owner = repo.owner.clone();
        let name = repo.name.clone();
        let key_for_thread = key.clone();
        std::thread::spawn(move || {
            let result = crate::store::stars::fetch_stargazers_count(&owner, &name);
            let _ = tx.send(crate::store::stars::StarsFetchOutcome {
                key: key_for_thread,
                result,
            });
        });
        self.github_stars_job = Some(GithubStarsJob { key, receiver: rx });
    }

    /// Arka plan yıldız sorgusunu kontrol eder; sonucu oturum önbelleğine yazar.
    pub fn poll_github_stars(&mut self) {
        let Some(job) = self.github_stars_job.take() else {
            return;
        };
        match job.receiver.try_recv() {
            Ok(outcome) => {
                crate::store::stars::cache_outcome(&mut self.github_stars_cache, outcome);
            }
            Err(TryRecvError::Empty) => {
                self.github_stars_job = Some(job);
            }
            Err(TryRecvError::Disconnected) => {
                // Sessiz: detayda "Yıldız: —" için Failed yaz.
                self.github_stars_cache
                    .insert(job.key, crate::store::stars::StarsCacheEntry::Failed);
            }
        }
    }

    /// Seçili mağaza uygulaması için bulunan yeni arşiv sürümü.
    pub fn store_update_for(&self, id: &str) -> Option<&ResolvedRelease> {
        self.store_updates.get(id)
    }

    /// `U` sonrası paket yöneticisi güncelleme planı.
    pub fn store_pm_update_for(&self, id: &str) -> Option<&PmUpdatePlan> {
        self.store_pm_updates.get(id)
    }

    /// Arşiv veya PM güncellemesi var mı (↑ işareti).
    pub fn store_has_pending_update(&self, id: &str) -> bool {
        if let Some(release) = self.store_update_for(id) {
            let current = self
                .store
                .get_by_id(id)
                .and_then(|e| e.version.clone())
                .unwrap_or_default();
            if manifest::is_newer(&release.version, &current) {
                return true;
            }
        }
        self.store_pm_updates.contains_key(id)
    }

    /// Bir aracı Nova görünümünden çıkarır.
    ///
    /// `state.toml`'da tanımlanmış araç için kayıt silinir; `config.toml`'dan
    /// gelen araç için dosya **değiştirilmez**, yalnızca `hidden_tools`'a
    /// eklenir (elle yazılmış yorumlar korunur).
    pub fn remove_tool(&mut self, id: &str) -> Result<bool, String> {
        let from_config = self.state.file.custom_tools.iter().all(|t| t.id != id);
        if from_config {
            self.hidden.insert(id.to_string());
            self.state.file.hidden_tools.insert(id.to_string());
        } else {
            self.state.file.custom_tools.retain(|t| t.id != id);
        }
        self.state.file.favorites.remove(id);
        if let Some(entry) = self.catalog.entries_mut().iter_mut().find(|e| e.id == id) {
            entry.favorite = false;
        }
        self.persist_state()?;
        Ok(from_config)
    }

    /// Seçili aracı döner.
    pub fn selected_tool(&self) -> Option<&crate::catalog::CatalogEntry> {
        let tools = self.filtered_tools();
        if tools.is_empty() {
            return None;
        }
        tools.get(self.tool_index.min(tools.len() - 1)).copied()
    }

    /// Seçili kategorideki araç sayısını döner.
    pub fn tool_count(&self) -> usize {
        self.filtered_tools().len()
    }

    // -----------------------------------------------------------------
    // Modallar
    // -----------------------------------------------------------------

    /// Etkin proje dizininin listedeki satırı (yoksa 0).
    fn project_cursor(&self) -> usize {
        let active = self.state.active_project.clone();
        active
            .and_then(|a| self.state.project_dirs().iter().position(|p| p == &a))
            .unwrap_or(0)
    }

    /// Modal açıkken gelen tuşları dağıtır.
    ///
    /// Yalnızca tuş kodu alınır: imzada `key.code` deseydik, `current`
    /// (modal) ödünçlüyken `self`i ödünç alan çağrılar
    /// (`state.add_project_dir` gibi) derlenemezdi.
    #[allow(unused_variables)]
    pub fn handle_modal_key(&mut self, code: crossterm::event::KeyCode) -> Result<(), NovaError> {
        match self.apply_modal_key(code) {
            Ok(Some(next)) => self.modal = next,
            Ok(None) => {}
            Err(e) => return Err(e),
        }
        Ok(())
    }

    /// `handle_modal_key`ün gövdesi: sonucu döndürür, `self.modal`e yazmaz.
    ///
    /// Modal, düğümlerini yerinde güncelleyebilmek için `self`ten dışarı
    /// alınır (`None` bırakılır). Çağıran yazımı tek noktada yaptığı için
    /// yürütme sırasında `self.modal`in ara değeri (alınma anındaki `None`
    /// dahil) hiçbir yoldan gözlenmez.
    fn apply_modal_key(
        &mut self,
        code: crossterm::event::KeyCode,
    ) -> Result<Option<modal::Modal>, NovaError> {
        use crossterm::event::KeyCode;

        let mut next = std::mem::replace(&mut self.modal, modal::Modal::None);
        // Dal içinden modal değiştirilirse (Esc, Enter, 'a' gibi) buraya yazılır.
        let mut decided: Option<modal::Modal> = None;
        let mut take = |m: modal::Modal| decided = Some(m);
        match &mut next {
            modal::Modal::None => {}
            modal::Modal::Confirm { action, .. } => match code {
                KeyCode::Enter => {
                    let action = action.clone();
                    self.confirm_action(action);
                    // `begin_job` ilerleme modalını `self.modal`e yazar; onu koru.
                    if matches!(self.modal, modal::Modal::JobProgress { .. }) {
                        take(std::mem::replace(&mut self.modal, modal::Modal::None));
                    } else {
                        take(modal::Modal::None);
                    }
                }
                KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                    self.status_message = "İşlem iptal edildi.".into();
                    take(modal::Modal::None);
                }
                _ => {
                    // Onay ekranında bilinmeyen tuş hiçbir şey yapmaz
                    // (yanlışlıkla onay oluşmasın).
                }
            },
            modal::Modal::ToolForm(form) => {
                // Form düğümü yerinde tutulur: doğrulama başarısız olursa
                // düzeltilmiş form geri konur, başarılıysa form zaten
                // `ToolReview` içine taşınmıştır.
                let mut taken = std::mem::replace(form, Box::new(form::ToolForm::default()));
                match self.handle_form_key(&mut taken, code) {
                    // Esc formu kapatır, Enter inceleme ekranını açar.
                    FormOutcome::Closed => take(modal::Modal::None),
                    FormOutcome::Review(review) => take(review),
                    FormOutcome::Editing => next = modal::Modal::ToolForm(taken),
                }
            }
            modal::Modal::ToolReview { form, valid } => match code {
                KeyCode::Enter => {
                    let valid = (**valid).clone();
                    let form = (**form).clone();
                    // Kayıt sonucu dönüş değerinden okunur; modal alınmışken
                    // `self.modal`e bakılmaz.
                    let persisted = self.save_new_tool(&form, &valid);
                    let review = modal::Modal::ToolReview {
                        form: Box::new(form),
                        valid: Box::new(valid),
                    };
                    if persisted {
                        take(modal::Modal::None);
                    } else {
                        // Kayıt kalıcı olmadı: inceleme ekranı açık kalır,
                        // kullanıcı hata mesajını görüp yeniden deneyebilir.
                        take(review);
                    }
                }
                KeyCode::Esc => take(modal::Modal::ToolForm(form.clone())),
                _ => {}
            },
            modal::Modal::ProjectPicker { index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = self.state.project_dirs().len().saturating_sub(1);
                    *index = (*index + 1).min(max);
                }
                KeyCode::Enter => {
                    let dirs = self.state.project_dirs();
                    if let Some(path) = dirs.get(*index) {
                        let path = path.clone();
                        self.state.set_active_project(Some(path.clone()));
                        self.status_message = format!(
                            "Etkin proje dizini: {} (yalnızca bu oturum).",
                            path.display()
                        );
                        // Tercih kalıcı değil; her açılışta varsayılan
                        // çalışma dizinine dönülür.
                    } else {
                        self.status_message = "Proje dizini listesi boş; 'A' ile ekle.".into();
                    }
                }
                KeyCode::Char('a') | KeyCode::Char('A') => take(modal::Modal::ProjectAdd {
                    input: String::new(),
                    error: None,
                }),
                KeyCode::Char('d') | KeyCode::Char('D') => {
                    let dirs = self.state.project_dirs();
                    if let Some(path) = dirs.get(*index) {
                        take(modal::Modal::Confirm {
                            question: format!(
                                "'{}' listeden çıkarılsın mı? Dizin diskten silinmez.",
                                path.display()
                            ),
                            action: modal::ConfirmAction::RemoveProject { path: path.clone() },
                        });
                    }
                }
                _ => {}
            },
            modal::Modal::ProjectAdd { input, error } => match code {
                KeyCode::Esc => take(modal::Modal::ProjectPicker { index: 0 }),
                KeyCode::Backspace => {
                    input.pop();
                    *error = None;
                }
                KeyCode::Enter => {
                    let dir = input.clone();
                    match self.state.add_project_dir(&dir) {
                        Ok(path) => {
                            self.status_message = format!(
                                "'{}' proje listesine eklendi (yeni dizin oluşturulmadı).",
                                path.display()
                            );
                            let index = self.project_cursor();
                            self.status_message
                                .push_str(" Enter ile etkin yapabilirsin.");
                            take(modal::Modal::ProjectPicker { index });
                        }
                        Err(e) => *error = Some(e),
                    }
                }
                KeyCode::Char(c) if !c.is_control() => input.push(c),
                _ => {}
            },
            modal::Modal::ChecklistTargetPicker { index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = self.state.checklist_targets().len().saturating_sub(1);
                    *index = (*index + 1).min(max);
                }
                KeyCode::Enter => {
                    let i = *index;
                    self.activate_checklist_target_at(i);
                    take(modal::Modal::None);
                }
                KeyCode::Char('a') | KeyCode::Char('A') => take(modal::Modal::ChecklistTargetAdd {
                    input: String::new(),
                    error: None,
                }),
                KeyCode::Char('d') | KeyCode::Char('D') => {
                    let targets = self.state.checklist_targets();
                    if let Some(t) = targets.get(*index) {
                        if t.id == commands::CHECKLIST_DEFAULT_TARGET {
                            self.status_message = self
                                .ui_lang()
                                .t(crate::i18n::Msg::CommandsChecklistTargetKeepDefault)
                                .to_string();
                        } else {
                            take(modal::Modal::Confirm {
                                question: format!(
                                    "'{}' listeden çıkarılsın mı? İlerleme kayıtları silinmez.",
                                    t.name
                                ),
                                action: modal::ConfirmAction::RemoveChecklistTarget {
                                    id: t.id.clone(),
                                    name: t.name.clone(),
                                },
                            });
                        }
                    }
                }
                _ => {}
            },
            modal::Modal::ChecklistTargetAdd { input, error } => match code {
                KeyCode::Esc => take(modal::Modal::ChecklistTargetPicker {
                    index: self.checklist_target_cursor(),
                }),
                KeyCode::Backspace => {
                    input.pop();
                    *error = None;
                }
                KeyCode::Enter => {
                    let name = input.clone();
                    match self.state.add_checklist_target(&name) {
                        Ok(entry) => {
                            let _ = self.persist_state();
                            self.status_message =
                                format!("'{}' eklendi — Enter ile etkin yap.", entry.name);
                            let index = self
                                .state
                                .checklist_targets()
                                .iter()
                                .position(|t| t.id == entry.id)
                                .unwrap_or(0);
                            take(modal::Modal::ChecklistTargetPicker { index });
                        }
                        Err(e) => *error = Some(e),
                    }
                }
                KeyCode::Char(c) if !c.is_control() => input.push(c),
                _ => {}
            },
            modal::Modal::History => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => {
                    self.quick_access_index = self.quick_access_index.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = self.quick_access_items().len().saturating_sub(1);
                    self.quick_access_index = (self.quick_access_index + 1).min(max);
                }
                KeyCode::Enter => {
                    self.activate_quick_access();
                    return Ok(Some(std::mem::replace(&mut self.modal, modal::Modal::None)));
                }
                KeyCode::Char('x') | KeyCode::Char('X') => take(modal::Modal::Confirm {
                    question: "Tüm başlatma geçmişi silinsin mi?".into(),
                    action: modal::ConfirmAction::ClearRecents,
                }),
                _ => {}
            },
            modal::Modal::Settings {
                preferred_terminal,
                default_working_dir,
                theme,
                default_ai_tool,
                default_image_app,
                default_video_app,
                language,
                focus,
                error,
            } => match code {
                KeyCode::Esc => {
                    self.status_message =
                        self.ui_lang().t(crate::i18n::Msg::SettingsUnchanged).into();
                    take(modal::Modal::None);
                }
                KeyCode::Tab | KeyCode::Down => *focus = (*focus + 1) % 7,
                KeyCode::BackTab | KeyCode::Up => *focus = (*focus + 6) % 7,
                KeyCode::Left if *focus == 6 => {
                    *language = crate::i18n::Language::parse(language).prev().id().into();
                    *error = None;
                }
                KeyCode::Right if *focus == 6 => {
                    *language = crate::i18n::Language::parse(language).next().id().into();
                    *error = None;
                }
                KeyCode::Backspace => {
                    match *focus {
                        0 => {
                            preferred_terminal.pop();
                        }
                        1 => {
                            default_working_dir.pop();
                        }
                        2 => {
                            theme.pop();
                        }
                        3 => {
                            default_ai_tool.pop();
                        }
                        4 => {
                            default_image_app.pop();
                        }
                        5 => {
                            default_video_app.pop();
                        }
                        6 => {
                            language.pop();
                        }
                        _ => {}
                    }
                    *error = None;
                }
                KeyCode::Enter => match self.save_settings(
                    preferred_terminal,
                    default_working_dir,
                    theme,
                    default_ai_tool,
                    default_image_app,
                    default_video_app,
                    language,
                ) {
                    Ok(()) => {
                        self.status_message =
                            self.ui_lang().t(crate::i18n::Msg::SettingsSaved).into();
                        take(modal::Modal::None);
                    }
                    Err(message) => {
                        self.status_message = format!(
                            "{} {message}",
                            self.ui_lang().t(crate::i18n::Msg::ErrorPrefix)
                        );
                        *error = Some(message);
                    }
                },
                KeyCode::Char(c) if !c.is_control() => {
                    match *focus {
                        0 => preferred_terminal.push(c),
                        1 => default_working_dir.push(c),
                        2 => theme.push(c),
                        3 => default_ai_tool.push(c),
                        4 => default_image_app.push(c),
                        5 => default_video_app.push(c),
                        6 => language.push(c),
                        _ => {}
                    }
                    *error = None;
                }
                _ => {}
            },
            modal::Modal::UpdateCheck { check, .. } => match code {
                KeyCode::Esc => {
                    self.status_message = "Güncelleme denetimi kapatıldı.".into();
                    take(modal::Modal::None);
                }
                KeyCode::Enter => {
                    // `next` alınmış durumda; sonucu `check` üzerinden oku
                    // (`self.modal` şu an None).
                    let available = match check {
                        Some(UpdateCheck::UpdateAvailable {
                            current,
                            latest,
                            release,
                        }) => Some((current.clone(), latest.clone(), release.as_ref().clone())),
                        _ => None,
                    };
                    if let Some((current, latest, release)) = available {
                        take(modal::Modal::UpdateConfirm {
                            current,
                            latest,
                            release,
                        });
                    } else {
                        // Idle / güncel / yayın yok / hata: Enter yeniden denetler.
                        self.run_nova_update_check();
                        take(std::mem::replace(&mut self.modal, modal::Modal::None));
                    }
                }
                KeyCode::Char('g') | KeyCode::Char('G') => {
                    let plan = crate::update::RepoUpdatePlan::for_nova_main();
                    take(modal::Modal::Confirm {
                        question: format!(
                            "Nova kaynak güncellemesi (repo {})?\n{}\nAğ + derleme gerekir. Enter onay, Esc vazgeç.",
                            plan.branch, plan.command_display
                        ),
                        action: modal::ConfirmAction::InstallRepoUpdate { plan },
                    });
                }
                KeyCode::Char('u') | KeyCode::Char('U') => {
                    self.run_nova_update_check();
                    take(std::mem::replace(&mut self.modal, modal::Modal::None));
                }
                _ => {}
            },
            modal::Modal::UpdateConfirm {
                current,
                latest,
                release,
            } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Enter => {
                    take(modal::Modal::Confirm {
                        question: format!(
                            "Nova v{} → v{} güncellensin mi? Enter onaylar, Esc vazgeçer.",
                            current, latest
                        ),
                        action: modal::ConfirmAction::InstallUpdate {
                            version: latest.to_string(),
                            release: Box::new(release.clone()),
                        },
                    });
                }
                _ => {}
            },
            modal::Modal::FilePicker { state } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Char('j') | KeyCode::Down => state.move_down(),
                KeyCode::Char('k') | KeyCode::Up => state.move_up(),
                KeyCode::Char('h') | KeyCode::Left => state.navigate_up(),
                KeyCode::Char('l') | KeyCode::Right => state.enter_dir(),
                KeyCode::Enter => {
                    if let Some(path) = state.confirm_selection() {
                        match self.media_launcher.launch_media(&path) {
                            Ok(pid) => {
                                self.status_message = format!(
                                    "'{}' PID {} ile açılıyor.",
                                    path.file_name().unwrap_or_default().to_string_lossy(),
                                    pid
                                );
                                take(modal::Modal::None);
                            }
                            Err(e) => {
                                self.status_message = format!("Hata: {e}");
                            }
                        }
                    }
                }
                _ => {}
            },
            modal::Modal::StoreInstalledMenu { id, name, index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => *index = (*index + 1).min(1),
                KeyCode::Enter => {
                    if *index == 0 {
                        take(modal::Modal::Confirm {
                            question: self.uninstall_question(id, name),
                            action: modal::ConfirmAction::UninstallStoreApp {
                                id: id.clone(),
                                name: name.clone(),
                            },
                        });
                    } else {
                        take(modal::Modal::None);
                        self.check_store_updates();
                    }
                }
                _ => {}
            },
            modal::Modal::StoreManualMenu {
                id,
                name,
                index,
                options,
            } => {
                let max = options.len().saturating_sub(1);
                match code {
                    KeyCode::Esc => take(modal::Modal::None),
                    KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => *index = (*index + 1).min(max),
                    KeyCode::Enter => {
                        if options.is_empty() {
                            take(modal::Modal::None);
                        } else {
                            let idx = (*index).min(max);
                            let opt = options[idx].clone();
                            let app_id = id.clone();
                            let app_name = name.clone();
                            match opt.kind {
                                crate::store::manual_options::ManualInstallKind::OpenUrl => {
                                    take(modal::Modal::None);
                                    match crate::browser::open_https_url(&opt.detail) {
                                        Ok(()) => {
                                            self.status_message = format!(
                                                "{} tarayıcıda açılıyor: {}",
                                                app_name, opt.detail
                                            );
                                        }
                                        Err(e) => {
                                            self.status_message =
                                                format!("'{app_name}' kaynağı açılamadı: {e}");
                                        }
                                    }
                                }
                                crate::store::manual_options::ManualInstallKind::Command => {
                                    let source_url = options
                                        .iter()
                                        .find(|o| {
                                            o.kind
                                                == crate::store::manual_options::ManualInstallKind::OpenUrl
                                        })
                                        .map(|o| o.detail.clone())
                                        .or_else(|| {
                                            self.store.get_by_id(&app_id).and_then(|e| {
                                                let s = e.source.trim();
                                                s.starts_with("https://").then(|| s.to_string())
                                            })
                                        });
                                    take(modal::Modal::StoreManualCommand {
                                        id: app_id,
                                        name: app_name,
                                        label: opt.label,
                                        command: opt.detail,
                                        source_url,
                                    });
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            modal::Modal::StoreManualCommand {
                id,
                name,
                source_url,
                ..
            } => match code {
                KeyCode::Esc => {
                    // Menüye geri dön (seçenekler yeniden üretilir).
                    // `open_store_manual_menu` `self.modal` yazar; JobProgress
                    // yolundaki gibi `take` ile korunur.
                    let app_id = id.clone();
                    if let Some(entry) = self.store.get_by_id(&app_id).cloned() {
                        self.open_store_manual_menu(&entry);
                        take(std::mem::replace(&mut self.modal, modal::Modal::None));
                    } else {
                        take(modal::Modal::None);
                    }
                }
                KeyCode::Enter => {
                    if let Some(url) = source_url.clone() {
                        let app_name = name.clone();
                        take(modal::Modal::None);
                        match crate::browser::open_https_url(&url) {
                            Ok(()) => {
                                self.status_message =
                                    format!("{} tarayıcıda açılıyor: {url}", app_name);
                            }
                            Err(e) => {
                                self.status_message =
                                    format!("'{app_name}' kaynağı açılamadı: {e}");
                            }
                        }
                    } else {
                        take(modal::Modal::None);
                        self.status_message = self
                            .ui_lang()
                            .t(crate::i18n::Msg::StoreManualNovaDoesNotInstall)
                            .to_string();
                    }
                }
                _ => {}
            },
            modal::Modal::ToolActionsMenu { tool_id, index, .. } => {
                let max = self
                    .catalog
                    .get_by_id(tool_id)
                    .map(|e| e.actions.len().saturating_sub(1))
                    .unwrap_or(0);
                match code {
                    KeyCode::Esc => take(modal::Modal::None),
                    KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => *index = (*index + 1).min(max),
                    KeyCode::Enter => {
                        let id = tool_id.clone();
                        let idx = *index;
                        take(modal::Modal::None);
                        self.launch_tool_action_by_id(&id, idx);
                    }
                    _ => {}
                }
            }
            modal::Modal::Practice(session) => {
                if let Some(m) = self.practice_key(session, code) {
                    take(m);
                }
            }
            modal::Modal::CheatSheet { message } => {
                if let Some(m) = self.cheat_sheet_key(message, code) {
                    take(m);
                }
            }
            modal::Modal::Onboarding { index } => match code {
                KeyCode::Esc => {
                    self.finish_onboarding(None);
                    return Ok(None);
                }
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => *index = (*index + 1).min(2),
                KeyCode::Char(c @ '1'..='3') => {
                    let i = (c as u8 - b'1') as usize;
                    self.finish_onboarding(Some(i));
                    return Ok(None);
                }
                KeyCode::Enter => {
                    let i = *index;
                    self.finish_onboarding(Some(i));
                    return Ok(None);
                }
                _ => {}
            },
            modal::Modal::StoreProfiles { index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = self.store.profiles().len().saturating_sub(1);
                    *index = (*index + 1).min(max);
                }
                KeyCode::Enter => {
                    let i = *index;
                    self.confirm_store_profile(i);
                    return Ok(None);
                }
                _ => {}
            },
            modal::Modal::Updates { index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = self.update_center_items().len().saturating_sub(1);
                    *index = (*index + 1).min(max);
                }
                KeyCode::Char('u') | KeyCode::Char('U') => {
                    self.check_store_updates();
                }
                KeyCode::Enter => {
                    let i = *index;
                    if !self.update_center_items().is_empty() {
                        self.confirm_update_center_item(i);
                        return Ok(Some(std::mem::replace(&mut self.modal, modal::Modal::None)));
                    }
                }
                _ => {}
            },
            modal::Modal::JobProgress {
                log_scroll,
                done,
                log,
                ..
            } => match code {
                KeyCode::Esc | KeyCode::Enter if done.is_some() => {
                    take(modal::Modal::None);
                }
                KeyCode::Esc if done.is_none() => {
                    // İş sürerken Esc paneli gizlemez; durum satırında sürer.
                    self.status_message =
                        "Güncelleme arka planda sürüyor — bitince durum satırına yazar.".into();
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    let max = log.len().saturating_sub(1) as u16;
                    *log_scroll = (*log_scroll + 1).min(max);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    *log_scroll = log_scroll.saturating_sub(1);
                }
                KeyCode::PageUp => {
                    let max = log.len().saturating_sub(1) as u16;
                    *log_scroll = (*log_scroll + 8).min(max);
                }
                KeyCode::PageDown => {
                    *log_scroll = log_scroll.saturating_sub(8);
                }
                _ => {}
            },
        }
        // Dal modal değiştirmediyse, yerinde güncellenmiş düğüm geri konur.
        Ok(decided.or(Some(next)))
    }

    /// Form tuşları.
    ///
    /// Formu (`form`) yerinde günceller ve ne olacağını döndürür; modala
    /// kendisi yazmaz.
    fn handle_form_key(
        &mut self,
        form: &mut form::ToolForm,
        code: crossterm::event::KeyCode,
    ) -> FormOutcome {
        use crossterm::event::KeyCode;

        match code {
            KeyCode::Esc => {
                self.status_message = "Yeni araç ekleme iptal edildi.".into();
                FormOutcome::Closed
            }
            KeyCode::Tab | KeyCode::Down => {
                form.next_field();
                FormOutcome::Editing
            }
            KeyCode::BackTab | KeyCode::Up => {
                form.prev_field();
                FormOutcome::Editing
            }
            KeyCode::Enter => {
                let mut validated = form.clone();
                match validated.validate() {
                    Ok(valid) => FormOutcome::Review(modal::Modal::ToolReview {
                        form: Box::new(validated),
                        valid: Box::new(valid),
                    }),
                    Err(errors) => {
                        // İlk hataya odaklan; kullanıcı nereyi düzelteceğini görsün.
                        if let Some(pos) = validated.errors.iter().position(|e| e.is_some()) {
                            validated.focus = pos;
                        }
                        self.status_message = format!(
                            "Hata: {} — kaydedilmedi.",
                            errors.first().cloned().unwrap_or_default()
                        );
                        *form = validated;
                        FormOutcome::Editing
                    }
                }
            }
            KeyCode::Left | KeyCode::Right => {
                match form.focused_field() {
                    form::Field::Category => form.cycle_category(code == KeyCode::Right),
                    form::Field::LaunchKind => form.cycle_launch_kind(),
                    _ => {}
                }
                FormOutcome::Editing
            }
            KeyCode::Char(' ')
                if matches!(
                    form.focused_field(),
                    form::Field::Category | form::Field::LaunchKind
                ) =>
            {
                match form.focused_field() {
                    form::Field::Category => form.cycle_category(true),
                    form::Field::LaunchKind => form.cycle_launch_kind(),
                    _ => unreachable!(),
                }
                FormOutcome::Editing
            }
            KeyCode::Backspace => {
                if let Some(text) = form.focused_text_mut() {
                    text.pop();
                    form.errors[form.focus] = None;
                }
                FormOutcome::Editing
            }
            KeyCode::Char(c) if !c.is_control() => {
                if let Some(text) = form.focused_text_mut() {
                    text.push(c);
                    // Hata metni yazmaya başlayınca kalkar; eski hata yeni
                    // girdiyle birlikte yanıltmasın.
                    form.errors[form.focus] = None;
                }
                FormOutcome::Editing
            }
            _ => FormOutcome::Editing,
        }
    }

    /// Tercihleri doğrular, kaydeder ve yazma başarısız olursa belleği geri
    /// alır. Eksik çalışma dizinini oluşturmaz.
    #[allow(clippy::too_many_arguments)]
    fn save_settings(
        &mut self,
        preferred_terminal: &str,
        default_working_dir: &str,
        theme: &str,
        default_ai_tool: &str,
        default_image_app: &str,
        default_video_app: &str,
        language: &str,
    ) -> Result<(), String> {
        let terminal = preferred_terminal.trim();
        let preferred_terminal = if terminal.is_empty() {
            None
        } else if let Some(adapter) = crate::launcher::find_adapter_by_name(terminal) {
            Some(adapter.executable().to_string())
        } else {
            return Err(format!(
                "Desteklenmeyen terminal '{terminal}' (desteklenen: {}; boş = otomatik).",
                crate::launcher::supported_executables_list()
            ));
        };

        let default_working_dir = if default_working_dir.trim().is_empty() {
            None
        } else {
            let path = state::normalize_project_path(default_working_dir)?;
            let metadata = std::fs::metadata(&path)
                .map_err(|e| format!("Varsayılan dizin '{}' okunamadı: {e}", path.display()))?;
            if !metadata.is_dir() {
                return Err(format!(
                    "Varsayılan çalışma yolu bir dizin değil: '{}'.",
                    path.display()
                ));
            }
            Some(path.to_string_lossy().into_owned())
        };

        // Varsayılan AI aracı: boş (seçim yok) veya kurulu bir AI kategorisindeki
        // araç olmalıdır.
        let default_ai_tool = if default_ai_tool.trim().is_empty() {
            None
        } else {
            let id = default_ai_tool.trim().to_string();
            let entry = self
                .catalog
                .get_by_id(&id)
                .ok_or_else(|| format!("'{id}' katalogda bulunamadı."))?;
            if entry.category != "AI ve Kodlama" {
                return Err(format!(
                    "'{id}' AI kategorisinde değil; yalnızca AI araçları varsayılan AI seçilebilir."
                ));
            }
            use crate::detection::InstalledStatus;
            if entry.status != InstalledStatus::Installed {
                return Err(format!(
                    "'{id}' kurulu değil; varsayılan AI olarak ayarlanamadı."
                ));
            }
            Some(id)
        };

        // Resim/video varsayılanları: boş (seçim yok) veya katalogda bulunan bir uygulama.
        let validate_app = |id: &str, kind: &str| -> Result<Option<String>, String> {
            if id.trim().is_empty() {
                return Ok(None);
            }
            let id = id.trim().to_string();
            let entry = self
                .catalog
                .get_by_id(&id)
                .ok_or_else(|| format!("'{id}' katalogda bulunamadı."))?;
            use crate::detection::InstalledStatus;
            if entry.status != InstalledStatus::Installed {
                return Err(format!(
                    "'{id}' kurulu değil; varsayılan {kind} uygulaması olarak ayarlanamadı."
                ));
            }
            Ok(Some(id))
        };
        let default_image_app = validate_app(default_image_app, "resim")?;
        let default_video_app = validate_app(default_video_app, "video")?;

        let language = crate::i18n::Language::parse(language).id().to_string();

        let old = self.state.file.prefs.clone();
        self.state.file.prefs.preferred_terminal = preferred_terminal;
        self.state.file.prefs.default_working_dir = default_working_dir;
        self.state.file.prefs.theme = Some(theme.trim().to_string());
        self.state.file.prefs.default_ai_tool = default_ai_tool;
        self.state.file.prefs.default_image_app = default_image_app;
        self.state.file.prefs.default_video_app = default_video_app;
        self.state.file.prefs.language = Some(language);
        if let Err(error) = self.persist_state() {
            self.state.file.prefs = old;
            return Err(format!("Ayarlar kaydedilemedi: {error}"));
        }
        Ok(())
    }

    /// Yeni aracı kaydeder (gözden geçirmeden sonra çağrılır).
    ///
    /// Kayıt kalıcı olduysa `true`, aksi halde `false` döner (hata
    /// `status_message` içinde bildirilir).
    pub fn save_new_tool(&mut self, form: &form::ToolForm, valid: &form::ValidTool) -> bool {
        let existing: Vec<String> = self
            .catalog
            .entries()
            .iter()
            .map(|e| e.id.clone())
            .chain(self.hidden.iter().cloned())
            .chain(self.state.file.custom_tools.iter().map(|t| t.id.clone()))
            .collect();
        let entry = form.to_entry(valid, &existing);
        let id = entry.id.clone();
        if let Err(e) = self.catalog.insert_entry(entry.clone()) {
            self.status_message = format!("Hata: araç kaydedilemedi: {e}");
            return false;
        }
        self.state.file.custom_tools.push(entry);
        // Yeni araç, kategori seçimi farklı olsa da görünsün.
        self.favorite_only = false;
        self.search_query.clear();
        self.status_message = match self.persist_state() {
            Ok(()) => {
                format!(
                    "✓ '{}' kaydedildi (id: {}). Kurulum durumu: {}. Programın elle \
                     kurulması gerekebilir; Nova kurulum yapmaz.",
                    valid.name,
                    id,
                    self.catalog
                        .entries()
                        .iter()
                        .find(|e| e.id == id)
                        .map(|e| e.status.label())
                        .unwrap_or("kontrol edilemedi")
                )
            }
            Err(e) => format!("Hata: araç kaydedilemedi (state.toml yazılamadı: {e})"),
        };
        let saved = !self.status_message.starts_with("Hata");
        if !saved {
            // Kayıt kalıcı olmadı: bellekteki katalogdan da geri al.
            self.catalog.remove_entry(&id);
            if let Some(pos) = self.state.file.custom_tools.iter().position(|t| t.id == id) {
                self.state.file.custom_tools.remove(pos);
            }
        }
        saved
    }

    /// Seçili araç için silme onayı ister.
    pub fn request_delete_selected(&mut self) {
        let tools = self.filtered_tools();
        let Some(entry) = tools.get(self.tool_index.min(tools.len().saturating_sub(1))) else {
            self.status_message = "Silinecek araç seçilmedi.".into();
            return;
        };
        let id = entry.id.clone();
        let name = entry.name.clone();
        let origin = entry.origin;
        if origin == crate::config::EntryOrigin::Builtin {
            self.status_message = format!(
                "Hata: '{}' uygulamayla gelen bir araç; silinemez (yalnızca özel araçlar silinir).",
                name
            );
            return;
        }
        let from_config = self.config_tool_ids.contains(&id);
        let detail = if from_config {
            "Araç config.toml'da tanımlı; dosya değiştirilmez, Nova'da gizlenir."
        } else {
            "Bu araç Nova'nın state.toml dosyasından kalıcı olarak silinir."
        };
        self.modal = modal::Modal::Confirm {
            question: format!("'{name}' silinsin mi? {detail} Enter onaylar, Esc vazgeçer."),
            action: modal::ConfirmAction::DeleteTool { id, name },
        };
    }

    /// Onaylanmış eylemi uygular.
    fn confirm_action(&mut self, action: modal::ConfirmAction) {
        match action {
            modal::ConfirmAction::DeleteTool { id, name } => {
                let from_config = self.config_tool_ids.contains(&id);
                match self.remove_tool(&id) {
                    Ok(_) => {
                        self.catalog.remove_entry(&id);
                        self.status_message = if from_config {
                            format!(
                                "✓ '{}' Nova'da gizlendi; tanım config.toml'da duruyor.",
                                name
                            )
                        } else {
                            format!("✓ '{}' silindi.", name)
                        };
                        let hidden = self.hidden_tools();
                        if hidden.contains(&id) {
                            self.status_message.push_str(
                                " (Geri almak için state.toml'dan 'hidden_tools' kaydını sil.)",
                            );
                        }
                    }
                    Err(e) => {
                        // Kalıcı yazma başarısız olduysa bellekteki gizleme
                        // geri alınır; kullanıcı yeniden başlatınca aracın
                        // sessizce geri gelmesi yanıltıcı olurdu.
                        self.hidden.remove(&id);
                        self.status_message = format!("Hata: araç silinemedi: {e}");
                    }
                }
            }
            modal::ConfirmAction::ClearRecents => {
                let n = self.state.clear_recents();
                self.status_message = match self.persist_state() {
                    Ok(()) => format!("✓ Geçmiş temizlendi ({n} kayıt silindi)."),
                    Err(e) => format!("Hata: geçmiş temizlendi ama kaydedilemedi: {e}"),
                };
            }
            modal::ConfirmAction::RemoveProject { path } => {
                let dirs = self.state.project_dirs();
                if let Some(pos) = dirs.iter().position(|p| p == &path) {
                    self.state.remove_project_dir(pos);
                    self.status_message = match self.persist_state() {
                        Ok(()) => format!(
                            "✓ '{}' proje listesinden çıkarıldı (dizin diskte duruyor).",
                            path.display()
                        ),
                        Err(e) => format!("Hata: liste kaydedilemedi: {e}"),
                    };
                }
            }
            modal::ConfirmAction::RemoveChecklistTarget { id, name } => {
                if let Some(pos) = self
                    .state
                    .checklist_targets()
                    .iter()
                    .position(|t| t.id == id)
                {
                    match self.state.remove_checklist_target(pos) {
                        Ok(_) => {
                            if self.checklist_target == id {
                                self.checklist_target =
                                    commands::CHECKLIST_DEFAULT_TARGET.to_string();
                                self.state
                                    .set_prefs_checklist_target(commands::CHECKLIST_DEFAULT_TARGET);
                            }
                            self.status_message = match self.persist_state() {
                                Ok(()) => format!(
                                    "✓ '{name}' listeden çıkarıldı (ilerleme kayıtları duruyor)."
                                ),
                                Err(e) => format!("Hata: liste kaydedilemedi: {e}"),
                            };
                        }
                        Err(e) => self.status_message = e,
                    }
                }
            }
            modal::ConfirmAction::CreateDir { path, tool_id } => {
                match std::fs::create_dir_all(&path) {
                    Ok(()) => {
                        self.status_message = format!("✓ '{}' oluşturuldu.", path.display());
                        // Aynı aracı yeniden dene (kullanıcının onayı bu
                        // adımı kapsar).
                        let tools = self.filtered_tools();
                        if let Some(pos) = tools.iter().position(|e| e.id == tool_id) {
                            self.tool_index = pos;
                            self.focus = PanelFocus::Tool;
                            self.select_tool();
                        }
                    }
                    Err(e) => {
                        self.status_message =
                            format!("Hata: '{}' oluşturulamadı: {e}", path.display());
                    }
                }
            }
            modal::ConfirmAction::InstallStoreApp { id, name } => {
                // Kurulumu başlat: indirme, SHA-256 doğrulama ve çıkarma
                // arka planda yürür, ana döngü kilitlenmez.
                self.status_message = format!("'{}' kurulumu başlatılıyor...", name);
                self.start_store_install(&id);
            }
            modal::ConfirmAction::UpdateStoreApp { id, name, version } => {
                self.status_message = format!("'{}' {} sürümüne güncelleniyor...", name, version);
                self.start_store_update(&id);
            }
            modal::ConfirmAction::InstallStoreProfile { name, apps } => {
                self.store_queue_failed.clear();
                self.store_install_queue = apps.into_iter().collect();
                self.status_message = format!("'{name}' takımı kuruluyor...");
                self.advance_store_install_queue();
            }
            modal::ConfirmAction::TryStoreApp { id, name, argv } => {
                self.launch_store_try(&id, &name, argv);
            }
            modal::ConfirmAction::UninstallStoreApp { id, name } => {
                self.status_message = format!("'{name}' kaldırılıyor...");
                self.start_store_uninstall(&id);
            }
            modal::ConfirmAction::InstallUpdate { version, release } => {
                match (
                    release.download_url.as_deref(),
                    release.asset_name.as_deref(),
                ) {
                    (Some(url), Some(asset)) => {
                        if self.install_job.is_some() || self.pending_tty_pm.is_some() {
                            self.status_message =
                                "Zaten süren bir kurulum var; önce onun bitmesini bekle.".into();
                            return;
                        }
                        let ver = release.version.clone();
                        let url = url.to_string();
                        let asset = asset.to_string();
                        let (tx, progress_tx) = self.begin_job(
                            crate::progress::JobKind::NovaRelease,
                            format!("Nova v{version} kuruluyor"),
                            format!("download {asset}"),
                            "nova".into(),
                            "Nova".into(),
                            false,
                        );
                        std::thread::spawn(move || {
                            let _ = progress_tx
                                .send(crate::progress::ProgressEvent::Phase("İndiriliyor".into()));
                            let _ = progress_tx.send(crate::progress::ProgressEvent::Log(format!(
                                "İndiriliyor: {url}"
                            )));
                            let result = crate::update::install_nova_from_url(&ver, &url, &asset);
                            let _ = tx.send(JobResult::Nova(result));
                        });
                    }
                    _ => {
                        self.status_message = format!(
                            "Hata: Nova v{version} yayında indirilebilir Linux ikilisi yok.                              G ile repo main’den cargo install deneyin."
                        );
                    }
                }
            }
            modal::ConfirmAction::InstallRepoUpdate { plan } => {
                if self.install_job.is_some() || self.pending_tty_pm.is_some() {
                    self.status_message =
                        "Zaten süren bir kurulum var; önce onun bitmesini bekle.".into();
                    return;
                }
                let cmd = plan.command_display.clone();
                let (tx, progress_tx) = self.begin_job(
                    crate::progress::JobKind::NovaRepo,
                    "Nova kaynak güncellemesi".into(),
                    cmd,
                    "nova".into(),
                    "Nova".into(),
                    false,
                );
                std::thread::spawn(move || {
                    let _ = progress_tx.send(crate::progress::ProgressEvent::Phase(
                        "Kaynak alınıyor".into(),
                    ));
                    let mut on_line = |line: &str| crate::progress::emit_line(&progress_tx, line);
                    let result =
                        crate::update::install_nova_from_git_with_progress(&plan, &mut on_line);
                    let _ = tx.send(JobResult::Nova(result));
                });
            }
        }
    }
}

/// Çalışma dizinlerini çözmek için güvenli varsayılan ev dizini.
///
/// `HOME` yoksa boş yol döner; `WorkingDirectory` çözümlemesi bunu açık bir
/// hata olarak bildirir (sessizce yanlış dizine düşmez).
fn default_home_dir() -> PathBuf {
    crate::config::home_dir().unwrap_or_default()
}

/// Şu anki UNIX zamanı (saniye).
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Default for App {
    fn default() -> Self {
        Self::new(Catalog::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detection::InstalledStatus;

    /// Test için kategori adını `CATEGORIES` indeksine çevirir.
    fn category_index(name: &str) -> usize {
        CATEGORIES
            .iter()
            .position(|c| *c == name)
            .unwrap_or_else(|| panic!("bilinmeyen kategori: {name}"))
    }

    /// Ana listede tüm araçları "kurulu" gösterir (filtre testleri için).
    fn mark_all_installed(app: &mut App) {
        for entry in app.catalog.entries_mut() {
            entry.status = InstalledStatus::Installed;
        }
    }

    /// Test Nova self-update sağlayıcısı (ağ yok).
    struct FakeNovaUpdateProvider {
        current: crate::update::Version,
        latest: Result<Option<crate::update::GitHubRelease>, String>,
    }

    impl crate::update::UpdateProvider for FakeNovaUpdateProvider {
        fn current_version(&self) -> crate::update::Version {
            self.current.clone()
        }
        fn fetch_latest_release(&self) -> Result<Option<crate::update::GitHubRelease>, String> {
            self.latest.clone()
        }
    }

    fn fake_nova_provider_no_release() -> Box<dyn crate::update::UpdateProvider + Send + Sync> {
        Box::new(FakeNovaUpdateProvider {
            current: crate::update::Version::parse("0.1.0").unwrap(),
            latest: Ok(None),
        })
    }

    /// Gerçek gömülü katalogla oluşturulmuş uygulama.
    ///
    /// Kullanıcının kendi `config.toml` dosyası okunmaz; testler makineye
    /// göre değişmemeli. Nova self-update ağına çıkmaz (sahte sağlayıcı).
    #[test]
    fn commands_detail_scroll_stops_at_content_end() {
        let mut app = sample_app();
        app.select_commands_tab();
        app.commands_detail_scroll_max.set(5);
        app.focus = PanelFocus::CommandsDetail;
        for _ in 0..20 {
            app.scroll_commands_detail_down(3);
        }
        assert_eq!(app.commands_detail_scroll, 5);
        // Yukarı ilk basışta hemen içerik görünür (boş ofset birikmez).
        app.commands_detail_scroll = 40;
        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::PageUp,
            crossterm::event::KeyModifiers::NONE,
        ))
        .ok();
        assert_eq!(app.commands_detail_scroll, 2);
    }

    #[test]
    fn update_summary_names_apps_and_points_to_update_center() {
        let app = sample_app();
        let msg = app.update_check_summary();
        assert!(msg.contains("güncel"), "{msg}");
    }

    fn sample_app() -> App {
        sample_app_with_category("Sistem ve Kaynak Kullanımı")
    }

    fn sample_app_with_category(category: &str) -> App {
        let catalog = crate::catalog::loader::builtin_catalog().expect("gömülü katalog okunmalı");
        let catalog = Catalog::from_entries(catalog).expect("katalog oluşturulamadı");
        let mut app = App::new(catalog);
        app.category_index = category_index(category);
        app.update_provider = fake_nova_provider_no_release();
        app
    }

    #[test]
    fn new_app_is_running_with_category_focus() {
        let app = sample_app();
        assert!(app.running);
        assert_eq!(app.focus, PanelFocus::Category);
        assert!(!app.search_active);
        assert!(!app.favorite_only);
        assert!(!app.show_help);
    }

    #[test]
    fn esc_twice_quits_app() {
        let mut app = sample_app();
        let esc = crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Esc,
            crossterm::event::KeyModifiers::empty(),
        );
        app.handle_key(esc).unwrap();
        assert!(app.running, "ilk Esc uygulamayı kapatmamalı");
        app.handle_key(esc).unwrap();
        assert!(!app.running);
    }

    #[test]
    fn esc_arm_resets_after_other_key() {
        let mut app = sample_app();
        let esc = crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Esc,
            crossterm::event::KeyModifiers::empty(),
        );
        app.handle_key(esc).unwrap();
        app.handle_key(key(crossterm::event::KeyCode::Down))
            .unwrap();
        app.handle_key(esc).unwrap();
        assert!(app.running);
    }

    #[test]
    fn esc_steps_focus_back_instead_of_quitting() {
        let mut app = sample_app();
        app.focus = PanelFocus::Tool;
        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Esc,
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert!(app.running);
        assert_eq!(app.focus, PanelFocus::Category);
    }

    #[test]
    fn q_quits_app() {
        let mut app = sample_app();
        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('q'),
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert!(!app.running);
    }

    #[test]
    fn toggle_search_mode() {
        let mut app = sample_app();
        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('/'),
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert!(app.search_active);
    }

    #[test]
    fn esc_cancels_search() {
        let mut app = sample_app();
        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('/'),
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert!(app.search_active);

        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Esc,
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert!(!app.search_active);
        assert!(app.search_query.is_empty());
    }

    #[test]
    fn toggle_favorite_updates_status() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.focus = PanelFocus::Tool;
        app.category_index = category_index("Sistem ve Kaynak Kullanımı");
        app.tool_index = 0;

        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('f'),
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert!(
            app.status_message.contains("favorilere eklendi")
                || app.status_message.contains("favorilerden çıkarıldı")
        );
    }

    #[test]
    fn toggle_favorite_filter() {
        let mut app = sample_app();
        assert!(!app.favorite_only);

        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('c'),
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert!(app.favorite_only);

        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('c'),
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert!(!app.favorite_only);
    }

    #[test]
    fn panel_switching() {
        let mut app = sample_app();
        assert_eq!(app.focus, PanelFocus::Category);

        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('l'),
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert_eq!(app.focus, PanelFocus::Tool);

        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('h'),
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert_eq!(app.focus, PanelFocus::Category);
    }

    #[test]
    fn category_navigation_is_bounded() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        let visible = app.visible_category_indices();
        assert!(visible.len() >= 2, "en az iki görünür kategori");
        app.category_index = visible[0];
        app.move_down();
        assert_eq!(app.category_index, visible[1]);
        for _ in 0..CATEGORIES.len() + 5 {
            app.move_down();
        }
        assert_eq!(app.tab, Tab::Settings, "son satır Ayarlar olmalı");
        for _ in 0..CATEGORIES.len() + 5 {
            app.move_up();
        }
        assert!(!matches!(app.tab, Tab::Store | Tab::Settings));
        assert_eq!(app.category_index, visible[0]);
    }

    #[test]
    fn filtered_tools_empty_when_no_match() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        // Seçili kategori "Sistem ve Kaynak Kullanımı", içinde araçlar var.
        assert!(!app.filtered_tools().is_empty());
    }

    #[test]
    fn filtered_tools_hides_uninstalled() {
        let mut app = sample_app();
        for entry in app.catalog.entries_mut() {
            entry.status = InstalledStatus::Missing;
        }
        assert!(
            app.filtered_tools().is_empty(),
            "kurulu olmayan araçlar ana listede görünmemeli"
        );
        // Mağaza hâlâ tüm kayıtları gösterir.
        assert!(!app.filtered_store_apps().is_empty());
    }

    #[test]
    fn toggle_help() {
        let mut app = sample_app();
        assert!(!app.show_help);
        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('?'),
            crossterm::event::KeyModifiers::empty(),
        ))
        .unwrap();
        assert!(app.show_help);
    }
    fn key(code: crossterm::event::KeyCode) -> crossterm::event::KeyEvent {
        crossterm::event::KeyEvent::new(code, crossterm::event::KeyModifiers::empty())
    }

    fn typed(c: char) -> crossterm::event::KeyEvent {
        key(crossterm::event::KeyCode::Char(c))
    }

    /// Her modalı açar ve verilen tuşlarla yazı yazılınca modalın
    /// kapanmadığını doğrular.
    ///
    /// Regresyon: modal düğümü `self.modal`den dışarı alınırken modalın
    /// `None` varken gözlenmesi, yazılan karakterde modalı kapatıyordu.
    #[test]
    fn typing_inside_modal_never_closes_it() {
        type IsOpen = fn(&modal::Modal) -> bool;
        let openers: Vec<(char, IsOpen)> = vec![
            ('P', |m| matches!(m, modal::Modal::ProjectPicker { .. })),
            ('R', |m| matches!(m, modal::Modal::History)),
            ('N', |m| matches!(m, modal::Modal::ToolForm(_))),
        ];
        for (opener, is_open) in openers {
            let mut app = sample_app();
            app.handle_key(typed(opener)).unwrap();
            assert!(is_open(&app.modal), "'{opener}' modalı açmadı");
            for c in ['/', 't', 'm', 'p', 'Z'] {
                app.handle_key(typed(c)).unwrap();
                assert!(
                    is_open(&app.modal),
                    "'{opener}' modalı '{c}' yazılınca kapandı: {:?}",
                    app.modal
                );
            }
        }
        // S artık Ayarlar sekmesine gider; gelişmiş modal ayrı açılır.
        let mut app = sample_app();
        app.handle_key(typed('S')).unwrap();
        assert_eq!(app.tab, Tab::Settings);
        assert!(!app.modal.is_open());
        app.open_advanced_settings_modal();
        assert!(matches!(app.modal, modal::Modal::Settings { .. }));
        for c in ['/', 't', 'm', 'p', 'Z'] {
            app.handle_key(typed(c)).unwrap();
            assert!(
                matches!(app.modal, modal::Modal::Settings { .. }),
                "gelişmiş ayarlar '{c}' ile kapandı"
            );
        }
    }

    #[test]
    fn project_add_typing_accumulates_and_backspace_pops() {
        let mut app = sample_app();
        app.handle_key(typed('P')).unwrap();
        app.handle_key(typed('A')).unwrap();
        for c in ['/', 't', 'm', 'p'] {
            app.handle_key(typed(c)).unwrap();
        }
        assert_eq!(
            app.modal,
            modal::Modal::ProjectAdd {
                input: "/tmp".into(),
                error: None,
            }
        );
        app.handle_key(key(crossterm::event::KeyCode::Backspace))
            .unwrap();
        app.handle_key(key(crossterm::event::KeyCode::Left))
            .unwrap();
        assert_eq!(
            app.modal,
            modal::Modal::ProjectAdd {
                input: "/tm".into(),
                error: None,
            }
        );
        app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
        assert_eq!(app.modal, modal::Modal::ProjectPicker { index: 0 });
    }

    #[test]
    fn picker_shortcuts_do_not_reach_main_screen() {
        let mut app = sample_app();
        app.handle_key(typed('P')).unwrap();
        // 'q' ana ekranda çıkıştır; modal açıkken etkisiz kalmalı.
        app.handle_key(typed('q')).unwrap();
        assert!(app.running);
        app.handle_key(typed('j')).unwrap();
        app.handle_key(typed('k')).unwrap();
        assert!(matches!(app.modal, modal::Modal::ProjectPicker { .. }));
    }

    #[test]
    fn esc_closes_project_picker() {
        let mut app = sample_app();
        app.handle_key(typed('P')).unwrap();
        assert_eq!(app.modal, modal::Modal::ProjectPicker { index: 0 });
        app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
        assert_eq!(app.modal, modal::Modal::None);
        // Picker kapandıktan sonra ana ekran tuşları yeniden çalışır.
        app.handle_key(typed('j')).unwrap();
        assert_eq!(app.modal, modal::Modal::None);
    }

    #[test]
    fn esc_closes_history() {
        let mut app = sample_app();
        app.handle_key(typed('R')).unwrap();
        assert_eq!(app.modal, modal::Modal::History);
        app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
        assert_eq!(app.modal, modal::Modal::None);
    }

    #[test]
    fn history_x_asks_for_confirmation_and_n_cancels() {
        let mut app = sample_app();
        app.handle_key(typed('R')).unwrap();
        assert_eq!(app.modal, modal::Modal::History);
        app.handle_key(typed('z')).unwrap();
        assert_eq!(app.modal, modal::Modal::History);
        app.handle_key(typed('X')).unwrap();
        assert!(matches!(app.modal, modal::Modal::Confirm { .. }));
        app.handle_key(typed('n')).unwrap();
        assert_eq!(app.modal, modal::Modal::None);
    }

    #[test]
    fn tool_form_keeps_typed_values() {
        let mut app = sample_app();
        app.handle_key(typed('N')).unwrap();
        for c in ['x', 'y'] {
            app.handle_key(typed(c)).unwrap();
        }
        app.handle_key(key(crossterm::event::KeyCode::Tab)).unwrap();
        app.handle_key(typed('Z')).unwrap();
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        let modal::Modal::ToolForm(form) = &app.modal else {
            panic!("form modaldan çıktı: {:?}", app.modal);
        };
        assert_eq!(form.name, "xy");
        assert_eq!(form.description, "Z");
        // Zorunlu alanlar boş: Enter ilk hatalı alana (çalıştırılabilir) odaklar.
        assert_eq!(form.focus, 3);
    }

    #[test]
    fn tool_form_esc_closes_it() {
        let mut app = sample_app();
        app.handle_key(typed('N')).unwrap();
        app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
        assert_eq!(app.modal, modal::Modal::None);
    }

    /// Fare sol-tuş tıklaması üretir.
    fn mouse_down(x: u16, y: u16) -> crossterm::event::MouseEvent {
        crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: x,
            row: y,
            modifiers: crossterm::event::KeyModifiers::empty(),
        }
    }

    /// Fare tekerleği aşağı.
    fn mouse_scroll_down() -> crossterm::event::MouseEvent {
        crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::ScrollDown,
            column: 0,
            row: 0,
            modifiers: crossterm::event::KeyModifiers::empty(),
        }
    }

    #[test]
    fn mouse_click_selects_category() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.terminal_size = Some((100, 30));
        app.focus = PanelFocus::Tool;
        // Borders::ALL: içerik_top=2 üst kenarlık; ilk öğe y=3 → index 0.
        // İkinci kategori: y = 4.
        app.handle_mouse(mouse_down(5, 4)).unwrap();
        assert_eq!(app.focus, PanelFocus::Category);
        let visible = app.visible_category_indices();
        assert_eq!(app.category_index, visible[1]);
        assert_eq!(app.tool_index, 0);
    }

    #[test]
    fn mouse_click_selects_tool() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.terminal_size = Some((100, 30));
        app.focus = PanelFocus::Category;
        app.category_index = category_index("Sistem ve Kaynak Kullanımı");
        // Araç paneli: x >= pane_secondary (varsayılan 28); Borders::ALL sonrası ilk araç y = 3.
        app.handle_mouse(mouse_down(40, 3)).unwrap();
        assert_eq!(app.focus, PanelFocus::Tool);
        assert!(!app.filtered_tools().is_empty());
        assert_eq!(app.tool_index, 0);
    }

    #[test]
    fn mouse_click_on_list_border_is_ignored() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.terminal_size = Some((100, 30));
        app.focus = PanelFocus::Tool;
        let before = app.category_index;
        // y=2 üst kenarlık; seçim değişmemeli.
        app.handle_mouse(mouse_down(5, 2)).unwrap();
        assert_eq!(app.category_index, before);
        assert_eq!(app.focus, PanelFocus::Tool);
    }

    #[test]
    fn mouse_click_accounts_for_scrolled_tool_list() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.terminal_size = Some((100, 30));
        app.focus = PanelFocus::Tool;
        app.category_index = category_index("Sistem ve Kaynak Kullanımı");
        let tool_count = app.filtered_tools().len();
        assert!(tool_count > 5, "kaydırma için yeterli araç olmalı");
        // Seçimi alta indir; ratatui penceresi kayar. Görünür ilk satır
        // artık tool_index - (inner_h - 1) olmalı.
        app.tool_index = tool_count - 1;
        let areas = crate::ui::click_areas((100, 30), false, false, false);
        let inner_h = areas.content_height.saturating_sub(2);
        let offset = crate::ui::list_scroll_offset(app.tool_index, inner_h, tool_count);
        // Görünür ilk satıra tıkla → offset indeksini seçer.
        app.handle_mouse(mouse_down(40, areas.content_top + 1))
            .unwrap();
        assert_eq!(app.tool_index, offset);
    }

    #[test]
    fn mouse_scroll_changes_tool_selection() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.terminal_size = Some((100, 30));
        app.focus = PanelFocus::Tool;
        app.category_index = category_index("Sistem ve Kaynak Kullanımı");
        let before = app.tool_index;
        app.handle_mouse(mouse_scroll_down()).unwrap();
        assert!(app.tool_index > before);
    }

    #[test]
    fn mouse_click_in_narrow_mode_selects_tool_only() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.terminal_size = Some((40, 30));
        app.focus = PanelFocus::Category;
        app.category_index = app.visible_category_indices()[0];
        // Dar modda kategori paneli yok; kenarlık sonrası ilk araç y=3.
        app.handle_mouse(mouse_down(39, 3)).unwrap();
        assert_eq!(app.focus, PanelFocus::Tool);
    }

    /// Hızlı referans tablosunda fare tıklaması doğru satırı seçmeli.
    ///
    /// Tablo kenarlıksız ve kendi penceresini kaydırır; genel liste eşlemesi
    /// (kenarlık + ratatui kaydırması) burada geçerli değildir. Eşleme,
    /// çizimle **aynı** tablo yerleşimini kullanmalıdır.
    #[test]
    fn mouse_click_in_quick_reference_selects_table_row() {
        let mut app = sample_app();
        app.terminal_size = Some((170, 34));
        app.select_commands_tab();
        app.set_commands_mode(CommandsBrowseMode::QuickReference);
        app.commands_filters.clear();
        app.focus = PanelFocus::CommandsList;
        let areas = quick_click_areas(&app, (170, 34));
        // Sekme şeridi + süzgeç satırı + başlık → ilk tablo satırı 3 satır aşağıda.
        let y = areas.commands_quick_top + crate::ui::quick_reference::CHROME_ROWS as u16 + 2;
        app.handle_mouse(mouse_down(120, y)).unwrap();
        assert_eq!(app.focus, PanelFocus::CommandsList);
        assert_eq!(app.commands_entry_index, 2, "tıklanan satır seçilmeli");
    }

    /// Dar terminalde hızlı referans tablosu mod panelinin **altında** çizilir;
    /// fare eşlemesi de aynı yeri görmeli (kayma olmamalı).
    #[test]
    fn mouse_click_in_narrow_quick_reference_selects_table_row() {
        let mut app = sample_app();
        app.terminal_size = Some((60, 30));
        app.narrow_mode = true;
        app.select_commands_tab();
        app.set_commands_mode(CommandsBrowseMode::QuickReference);
        app.commands_filters.clear();
        app.focus = PanelFocus::CommandsList;
        let areas = quick_click_areas(&app, (60, 30));
        assert!(
            areas.commands_quick_top > areas.content_top,
            "dar modda tablo mod panelinin altında olmalı"
        );
        let y = areas.commands_quick_top + crate::ui::quick_reference::CHROME_ROWS as u16;
        app.handle_mouse(mouse_down(20, y)).unwrap();
        assert_eq!(app.focus, PanelFocus::CommandsList);
        assert_eq!(app.commands_entry_index, 0, "ilk tablo satırı seçilmeli");
    }

    /// Hızlı referans fare eşlemesi için tıklama alanları (uygulama ile aynı).
    fn quick_click_areas(app: &App, size: (u16, u16)) -> crate::ui::ClickAreas {
        crate::ui::click_areas_ex(crate::ui::ClickAreasInput {
            size,
            show_help: app.show_help,
            store_tab: app.tab == Tab::Store,
            commands_tab: app.tab == Tab::Commands,
            tool_detail_side: false,
            actions_count: 0,
            panes: app.pane_widths(),
            secondary_cols: app.pane_secondary_cols(),
            commands_quick: true,
            commands_quick_card: app.commands_quick_card,
            commands_grouped: app.commands_mode.needs_group_column(),
        })
    }

    #[test]
    fn mouse_click_ignores_open_modal() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.terminal_size = Some((100, 30));
        app.focus = PanelFocus::Tool;
        app.modal = modal::Modal::History;
        let before = app.category_index;
        app.handle_mouse(mouse_down(5, 4)).unwrap();
        assert_eq!(app.category_index, before);
        assert_eq!(app.focus, PanelFocus::Tool);
    }

    #[test]
    fn mouse_click_settings_first_row_is_update_not_theme() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.terminal_size = Some((100, 30));
        app.select_settings_tab();
        // İlk Ayarlar satırı (Güncelle) y=3; eski kod kenarlık yüzünden Tema açıyordu.
        app.handle_mouse(mouse_down(40, 3)).unwrap();
        assert_eq!(app.settings_action_index, 0);
        assert_eq!(app.settings_picker, None);
        assert_eq!(app.focus, PanelFocus::Tool);
    }

    #[test]
    fn mouse_click_narrow_theme_picker_selects_theme() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.terminal_size = Some((50, 30));
        app.narrow_mode = true;
        app.select_settings_tab();
        app.open_theme_picker();
        // Açılış odağı ve dizini zaten seçiciyi gösterir; tıklamanın etkisini
        // görmek için odağı listeye al ve ilk satır dışında bir yere tıkla.
        app.focus = PanelFocus::Tool;
        let areas = app.click_areas().expect("boyut biliniyor");
        assert!(!areas.wide);
        let half = (areas.content_height / 2).max(3);
        // Alt yarıda tema paneli; kenarlık sonrası ikinci tema.
        let y = areas.content_top + half + 1 + 1;
        app.handle_mouse(mouse_down(10, y)).unwrap();
        assert_eq!(app.focus, PanelFocus::ThemePicker);
        assert_eq!(app.theme_picker_index, 1);

        // Üst yarı hâlâ eylem listesi: ilk satır (Güncelle) seçiciyi kapatır.
        app.handle_mouse(mouse_down(10, areas.content_top + 1))
            .unwrap();
        assert_eq!(app.settings_action_index, 0);
        assert_eq!(app.settings_picker, None);
    }

    #[test]
    fn mouse_click_wide_picker_column_selects_row_and_actions_stay_clickable() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.terminal_size = Some((120, 30));
        app.select_settings_tab();
        app.open_language_picker();
        // Odak başka yerdeyken tıklama hem satırı seçmeli hem odağı vermeli.
        app.focus = PanelFocus::Tool;
        let areas = app.click_areas().expect("boyut biliniyor");
        assert!(areas.wide);
        let side_start = areas.category_end_x + areas.secondary_width;
        // Sağdaki dil sütununda üçüncü satır (kenarlıktan sonra).
        app.handle_mouse(mouse_down(side_start + 2, areas.content_top + 1 + 2))
            .unwrap();
        assert_eq!(app.language_picker_index, 2);
        assert_eq!(app.focus, PanelFocus::LanguagePicker);
        assert_eq!(app.settings_picker, Some(SettingsPicker::Language));

        // Seçicinin solundaki eylem sütunu: ilk satır (Güncelle) uygulanır.
        app.handle_mouse(mouse_down(side_start - 2, areas.content_top + 1))
            .unwrap();
        assert_eq!(app.settings_action_index, 0);
        assert_eq!(app.settings_picker, None);
        assert_eq!(app.focus, PanelFocus::Tool);
    }

    #[test]
    fn esc_closes_open_settings_picker_with_its_message() {
        let mut app = sample_app();
        app.select_settings_tab();
        for (picker, closed) in [
            (SettingsPicker::Theme, crate::i18n::Msg::ThemeClosed),
            (SettingsPicker::Language, crate::i18n::Msg::LanguageClosed),
        ] {
            match picker {
                SettingsPicker::Theme => app.open_theme_picker(),
                SettingsPicker::Language => app.open_language_picker(),
            }
            app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
            assert_eq!(app.settings_picker, None);
            assert_eq!(app.focus, PanelFocus::Tool);
            assert_eq!(app.tab, Tab::Settings, "ilk Esc yalnız seçiciyi kapatır");
            assert_eq!(app.status_message, app.ui_lang().t(closed));
        }
    }

    #[test]
    fn every_way_out_of_settings_closes_the_picker() {
        type Leave = fn(&mut App);
        let ways_out: [(&str, Leave); 5] = [
            ("Araçlarım", App::select_tools_tab),
            ("Komutlar", App::select_commands_tab),
            ("Mağaza", App::select_store_tab),
            ("sekme satırı", |a| a.set_tab_index(0)),
            ("yukarı ok", |a| a.move_tab_up()),
        ];
        for (name, leave) in ways_out {
            let mut app = sample_app();
            mark_all_installed(&mut app);
            app.select_settings_tab();
            app.open_language_picker();
            leave(&mut app);
            assert_ne!(app.tab, Tab::Settings, "{name}");
            assert_eq!(app.settings_picker, None, "{name}");
        }
    }

    #[test]
    fn resize_to_narrow_moves_focus_to_tool() {
        let mut app = sample_app();
        app.focus = PanelFocus::Category;
        app.apply_resize(40, 30);
        assert!(app.narrow_mode);
        assert_eq!(app.focus, PanelFocus::Tool);
        assert_eq!(app.terminal_size, Some((40, 30)));
    }

    #[test]
    fn resize_to_wide_keeps_category_focus() {
        let mut app = sample_app();
        app.focus = PanelFocus::Category;
        app.apply_resize(100, 30);
        assert!(!app.narrow_mode);
        assert_eq!(app.focus, PanelFocus::Category);
        assert_eq!(app.terminal_size, Some((100, 30)));
    }

    #[test]
    fn keyboard_navigation_still_works_in_narrow_terminal() {
        let mut app = sample_app();
        app.apply_resize(40, 30);
        assert_eq!(app.focus, PanelFocus::Tool);
        // `h`/`←` dar modda odak değiştirmez.
        app.handle_key(key(crossterm::event::KeyCode::Left))
            .unwrap();
        assert_eq!(app.focus, PanelFocus::Tool);
        assert!(app.status_message.contains("gizli"));
        // `j`/`↓` arak listesinde gezinir.
        app.handle_key(key(crossterm::event::KeyCode::Down))
            .unwrap();
        assert_eq!(app.focus, PanelFocus::Tool);
    }

    #[test]
    fn store_tab_enter_on_package_manager_entry_asks_for_confirmation() {
        let mut app = sample_app();
        app.store_status
            .insert("aider".into(), crate::detection::InstalledStatus::Missing);
        app.handle_key(typed('m')).unwrap();
        assert_eq!(app.tab, Tab::Store, "mağaza sekmesi seçili olmalı");
        assert!(matches!(app.modal, modal::Modal::None));
        // AI kategorisinde aider (pipx) — sıra değişse bile id ile seç.
        let apps = app.filtered_store_apps();
        let idx = apps
            .iter()
            .position(|e| e.id == "aider")
            .expect("aider AI kategorisinde olmalı");
        app.store_app_index = idx;
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        match &app.modal {
            modal::Modal::Confirm {
                question,
                action: modal::ConfirmAction::InstallStoreApp { id, .. },
            } => {
                assert_eq!(id, "aider");
                assert!(
                    question.contains("pipx") && question.contains("aider-chat"),
                    "soru: {question}"
                );
            }
            other => panic!("onay ekranı bekleniyordu: {other:?}"),
        }
        assert!(
            app.install_job.is_none(),
            "onaydan önce kurulum başlamamalı"
        );
    }

    #[test]
    fn store_tab_enter_on_manual_entry_shows_instructions_without_installing() {
        let mut app = sample_app();
        app.handle_key(typed('m')).unwrap();
        // AI kategorisinde hâlâ manual olan bir kayıt seç (goose).
        let apps = app.filtered_store_apps();
        let goose_idx = apps
            .iter()
            .position(|e| e.id == "goose")
            .expect("goose manual kalmalı");
        app.store_app_index = goose_idx;
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        match &app.modal {
            modal::Modal::StoreManualMenu { id, options, .. } => {
                assert_eq!(id, "goose");
                assert!(!options.is_empty(), "resmî seçenek beklenirdi: {options:?}");
                assert!(
                    options.iter().any(|o| {
                        o.kind == crate::store::manual_options::ManualInstallKind::OpenUrl
                    }),
                    "{options:?}"
                );
            }
            other => panic!("manuel seçenek modalı beklenirdi (kurulum onayı değil): {other:?}"),
        }
        assert!(
            !app.status_message.contains("block.github.io/goose/docs"),
            "uzun talimat durum satırına dökülmemeli: {}",
            app.status_message
        );
        assert!(app.install_job.is_none(), "kurulum başlatılmamalı");
    }

    #[test]
    fn store_tab_enter_on_installable_entry_asks_for_confirmation() {
        let mut app = sample_app();
        // Host’ta ripgrep kurulu olsa bile “kurulmamış” varsay — Install onayı.
        app.store_status
            .insert("ripgrep".into(), crate::detection::InstalledStatus::Missing);
        app.handle_key(typed('m')).unwrap();
        // Mağaza kategori paneline geç: "Dosya ve Arama"
        // (AI → Git → Dosya ve Arama).
        app.handle_key(key(crossterm::event::KeyCode::Left))
            .unwrap();
        assert_eq!(app.focus, PanelFocus::StoreCategory);
        app.handle_key(typed('j')).unwrap();
        app.handle_key(typed('j')).unwrap();
        assert_eq!(app.selected_store_category(), "Dosya ve Arama");
        // Uygulama listesine geç ve ripgrep’i id ile seç (sıra değişebilir).
        app.handle_key(typed('l')).unwrap();
        assert_eq!(app.focus, PanelFocus::StoreApp);
        let apps = app.filtered_store_apps();
        let pos = apps
            .iter()
            .position(|e| e.id == "ripgrep")
            .expect("ripgrep");
        app.store_app_index = pos;
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        match &app.modal {
            modal::Modal::Confirm {
                question,
                action: modal::ConfirmAction::InstallStoreApp { id, .. },
            } => {
                assert!(question.contains("SHA-256"), "soru: {question}");
                assert_eq!(id, "ripgrep");
            }
            other => panic!("onay ekranı bekleniyordu: {other:?}"),
        }
    }

    #[test]
    fn store_enter_on_installed_opens_menu_not_reinstall() {
        let mut app = sample_app();
        app.select_store_tab();
        if let Some(idx) = STORE_CATEGORIES.iter().position(|c| *c == "Dosya ve Arama") {
            app.store_category_index = idx;
        }
        let apps = app.filtered_store_apps();
        let pos = apps
            .iter()
            .position(|e| e.id == "ripgrep")
            .expect("ripgrep");
        app.store_app_index = pos;
        app.store_status.insert(
            "ripgrep".into(),
            crate::detection::InstalledStatus::Installed,
        );
        app.select_store_app();
        match &app.modal {
            modal::Modal::StoreInstalledMenu { id, index, .. } => {
                assert_eq!(id, "ripgrep");
                assert_eq!(*index, 0);
            }
            other => panic!("kurulu menü beklenirdi: {other:?}"),
        }
        // Enter → kaldırma onayı
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        match &app.modal {
            modal::Modal::Confirm {
                action: modal::ConfirmAction::UninstallStoreApp { id, .. },
                ..
            } => assert_eq!(id, "ripgrep"),
            other => panic!("kaldırma onayı beklenirdi: {other:?}"),
        }
    }

    #[test]
    fn store_enter_on_manual_opens_options_modal_not_status_dump() {
        let mut app = sample_app();
        app.select_store_tab();
        if let Some(idx) = STORE_CATEGORIES.iter().position(|c| *c == "AI") {
            app.store_category_index = idx;
        }
        let apps = app.filtered_store_apps();
        let pos = apps
            .iter()
            .position(|e| e.id == "oh-my-pi")
            .expect("oh-my-pi");
        app.store_app_index = pos;
        app.store_status.insert(
            "oh-my-pi".into(),
            crate::detection::InstalledStatus::Missing,
        );
        app.select_store_app();
        match &app.modal {
            modal::Modal::StoreManualMenu {
                id, index, options, ..
            } => {
                assert_eq!(id, "oh-my-pi");
                assert_eq!(*index, 0);
                assert!(
                    options.len() >= 3,
                    "yapılandırılmış seçenek beklenirdi: {options:?}"
                );
                assert!(
                    options.iter().any(|o| o.label.starts_with("Bun")),
                    "{options:?}"
                );
                assert!(
                    options.iter().any(|o| {
                        o.kind == crate::store::manual_options::ManualInstallKind::OpenUrl
                    }),
                    "{options:?}"
                );
            }
            other => panic!("manuel kurulum menüsü beklenirdi: {other:?}"),
        }
        // Uzun install_notes durum satırına dökülmemeli.
        assert!(
            !app.status_message.contains("bun install -g"),
            "durum satırı komut duvarı olmamalı: {}",
            app.status_message
        );
        assert!(
            app.status_message.len() < 120,
            "durum satırı kısa kalmalı: {}",
            app.status_message
        );

        // Enter on first command option → readable command modal
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        match &app.modal {
            modal::Modal::StoreManualCommand {
                id, command, label, ..
            } => {
                assert_eq!(id, "oh-my-pi");
                assert!(label.starts_with("Bun"), "{label}");
                assert!(command.contains("bun install"), "{command}");
            }
            other => panic!("komut modalı beklenirdi: {other:?}"),
        }
        // Esc → menüye dönüş
        app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
        assert!(
            matches!(app.modal, modal::Modal::StoreManualMenu { .. }),
            "{:?}",
            app.modal
        );
    }

    #[test]
    fn theme_enter_opens_side_panel_instead_of_cycling() {
        let mut app = sample_app();
        let before = app.ui_theme();
        app.select_settings_tab();
        app.settings_action_index = 4;
        app.focus = PanelFocus::Tool;
        app.activate_settings_action();
        assert_eq!(app.settings_picker, Some(SettingsPicker::Theme));
        assert_eq!(app.focus, PanelFocus::ThemePicker);
        assert_eq!(app.ui_theme(), before, "Enter temayı hemen değiştirmemeli");
        // Seçici satırını sonraki temaya alıp uygula.
        app.theme_picker_index = before.next().index();
        app.apply_theme_at_picker_index().unwrap();
        assert_eq!(app.ui_theme(), before.next());
    }

    #[test]
    fn language_picker_persists_and_switches_ui_strings() {
        let mut app = sample_app();
        assert_eq!(app.ui_lang(), crate::i18n::Language::Tr);
        app.select_settings_tab();
        app.settings_action_index = 5;
        app.focus = PanelFocus::Tool;
        app.activate_settings_action();
        assert_eq!(app.settings_picker, Some(SettingsPicker::Language));
        assert_eq!(app.focus, PanelFocus::LanguagePicker);
        app.language_picker_index = crate::i18n::Language::En.index();
        app.apply_language_at_picker_index().unwrap();
        assert_eq!(app.ui_lang(), crate::i18n::Language::En);
        assert_eq!(app.state.file.prefs.language.as_deref(), Some("en"));
        assert_eq!(app.ui_lang().t(crate::i18n::Msg::Settings), "Settings");
        // Dil paneli açıkken tema paneli açılırsa dil kapanır.
        app.open_theme_picker();
        assert_eq!(app.settings_picker, Some(SettingsPicker::Theme));
    }

    #[test]
    fn focused_panel_resize_is_per_screen_without_bleed() {
        let mut app = sample_app();
        assert_eq!(
            app.pane_widths().tabs,
            crate::ui::SECONDARY_PANEL_WIDTH_DEFAULT
        );
        assert_eq!(app.pane_widths().list, crate::ui::LIST_PANEL_WIDTH_DEFAULT);

        // Mağaza: uygulama listesine odaklanıp listeyi büyüt.
        app.select_store_tab();
        app.focus = PanelFocus::StoreApp;
        let before_list = app.pane_widths().list;
        app.handle_key(typed('=')).unwrap();
        assert_eq!(
            app.state.file.prefs.pane_sizes.store.list,
            Some(before_list + 1)
        );
        assert!(
            app.state.file.prefs.pane_sizes.tools.list.is_none(),
            "Mağaza boyutu Kurulu'ya sızmamalı"
        );

        // Kurulu: sekme sütununu küçült — Mağaza listesi değişmez.
        app.set_tab_index(0);
        app.focus = PanelFocus::Category;
        let tools_tabs = app.pane_widths().tabs;
        app.handle_key(typed('-')).unwrap();
        assert_eq!(
            app.state.file.prefs.pane_sizes.tools.tabs,
            Some(tools_tabs - 1)
        );
        assert_eq!(
            app.state.file.prefs.pane_sizes.store.list,
            Some(before_list + 1)
        );

        // `[` / `]` artık boyutlandırmaz.
        let tabs_now = app.pane_widths().tabs;
        app.handle_key(typed(']')).unwrap();
        assert_eq!(app.pane_widths().tabs, tabs_now);
    }

    #[test]
    fn tab_and_shift_tab_wrap_focus_without_resetting_selection() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.focus = PanelFocus::Category;
        app.tool_index = 2;
        let selected = app.selected_tool().map(|e| e.id.clone());

        app.handle_key(key(crossterm::event::KeyCode::Tab)).unwrap();
        assert_eq!(app.focus, PanelFocus::Tool);
        assert_eq!(app.selected_tool().map(|e| e.id.clone()), selected);

        // Tool'dan Tab → (aksiyon yoksa) başa sarar: Category.
        app.handle_key(key(crossterm::event::KeyCode::Tab)).unwrap();
        assert_eq!(app.focus, PanelFocus::Category);
        assert_eq!(app.tool_index, 2);

        app.handle_key(key(crossterm::event::KeyCode::BackTab))
            .unwrap();
        assert_eq!(app.focus, PanelFocus::Tool);

        // Sınırda geri bildirim.
        app.focus = PanelFocus::Category;
        for _ in 0..40 {
            app.handle_key(typed('-')).unwrap();
        }
        assert!(
            app.status_message.contains("en küçük") || app.status_message.contains("genişlik"),
            "{}",
            app.status_message
        );
        assert_eq!(app.pane_widths().tabs, crate::ui::TABS_PANEL_WIDTH_MIN);
    }

    #[test]
    fn store_tab_is_followed_by_settings_in_the_category_list() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        app.focus = PanelFocus::Category;
        let visible = app.visible_category_indices();
        app.category_index = *visible.last().expect("görünür kategori");
        app.handle_key(typed('j')).unwrap();
        assert_eq!(app.tab, Tab::Commands, "önce Komut Rehberi");
        assert_eq!(app.selected_tab_index(), visible.len());
        app.handle_key(typed('j')).unwrap();
        assert_eq!(app.tab, Tab::Store);
        assert_ne!(app.tab, Tab::Commands);
        assert_eq!(app.selected_tab_index(), visible.len() + 1);
        app.handle_key(typed('j')).unwrap();
        assert_eq!(app.tab, Tab::Settings);
        assert_eq!(app.selected_tab_index(), visible.len() + 2);
        app.handle_key(typed('k')).unwrap();
        assert_eq!(app.tab, Tab::Store);
        assert_ne!(app.tab, Tab::Settings);
    }

    #[test]
    fn hide_command_drafts_filters_bank_lists() {
        let mut app = sample_app();
        app.select_commands_tab();
        // Hızlı referans: kategoriye bağlı olmadan tüm banka listelenir.
        app.set_commands_mode(crate::commands::CommandsBrowseMode::QuickReference);
        let before = app.filtered_bank_commands().len();
        assert!(before > 0);
        let drafts_visible = app
            .filtered_bank_commands()
            .iter()
            .filter(|c| c.verification.status == crate::commands::VerificationStatus::Draft)
            .count();
        assert!(drafts_visible > 0, "hızlı ref’te draft görünür olmalı");
        app.state.file.prefs.hide_command_drafts = true;
        let after = app.filtered_bank_commands().len();
        assert_eq!(after, before - drafts_visible);
        assert!(app
            .filtered_bank_commands()
            .iter()
            .all(|c| c.verification.status != crate::commands::VerificationStatus::Draft));
    }

    #[test]
    fn commands_tab_keeps_bank_and_local_kinds_distinct() {
        let mut app = sample_app();
        app.select_commands_tab();
        assert_eq!(app.tab, Tab::Commands);
        assert_ne!(app.tab, Tab::Store);
        assert_eq!(app.commands_bank.kind, crate::commands::BANK_KIND);
        assert_eq!(app.commands_local.kind, crate::commands::LOCAL_KIND);
        assert_ne!(app.commands_bank.kind, app.commands_local.kind);
        assert!(!app.commands_bank.commands.is_empty());
        // PATH varlığı bank verification yükseltmez.
        for ent in &app.commands_local.entries {
            if let Some(id) = &ent.bank_id {
                let bank = app.commands_bank.find_by_id_or_name(id).unwrap();
                assert_ne!(
                    format!("{:?}", bank.verification.status),
                    "inherited-from-path"
                );
            }
        }
        app.set_commands_mode(crate::commands::CommandsBrowseMode::SystemPath);
        app.show_selected_command_info();
        assert!(
            app.status_message.contains("nova-local-commands")
                || app.status_message.contains("PATH")
                || app.status_message.contains("Cihazda")
                || app.status_message.contains("eşleşen"),
            "local status: {}",
            app.status_message
        );
    }

    #[test]
    fn store_tab_focus_chain_moves_between_three_panels() {
        let mut app = sample_app();
        app.handle_key(typed('m')).unwrap();
        // `m` uygulama listesine odaklanır.
        assert_eq!(app.focus, PanelFocus::StoreApp);
        // Sola: mağaza kategorileri, sonra sekme listesi.
        app.handle_key(typed('h')).unwrap();
        assert_eq!(app.focus, PanelFocus::StoreCategory);
        app.handle_key(typed('h')).unwrap();
        assert_eq!(app.focus, PanelFocus::Category);
        // Sağa: tekrar mağaza kategorileri ve uygulamalar.
        app.handle_key(typed('l')).unwrap();
        assert_eq!(app.focus, PanelFocus::StoreCategory);
        app.handle_key(typed('l')).unwrap();
        assert_eq!(app.focus, PanelFocus::StoreApp);
        // En sağdaki panelde `l` odakı daha ileri taşımaz.
        app.handle_key(typed('l')).unwrap();
        assert_eq!(app.focus, PanelFocus::StoreApp);
    }

    #[test]
    fn store_tab_search_filters_store_apps() {
        let mut app = sample_app();
        app.handle_key(typed('m')).unwrap();
        app.handle_key(typed('/')).unwrap();
        assert!(app.search_active);
        for c in "fzf".chars() {
            app.handle_key(typed(c)).unwrap();
        }
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        let apps = app.filtered_store_apps();
        assert!(!apps.is_empty());
        assert!(apps.iter().any(|e| e.id == "fzf"), "sonuçlar: {apps:?}");
        assert!(
            app.status_message.contains("sonuç"),
            "mesaj: {}",
            app.status_message
        );
    }

    #[test]
    fn store_tab_leaving_returns_to_tool_categories() {
        let mut app = sample_app();
        app.handle_key(typed('m')).unwrap();
        assert_eq!(app.tab, Tab::Store);
        // Sekme listesine dön ve yukarı hareketle mağazadan çık.
        app.handle_key(typed('h')).unwrap();
        app.handle_key(typed('h')).unwrap();
        assert_eq!(app.focus, PanelFocus::Category);
        app.handle_key(typed('k')).unwrap();
        // Mağaza → Komut Rehberi (araç kategorilerinden hemen önce).
        assert_eq!(app.tab, Tab::Commands);
        assert_ne!(app.tab, Tab::Store);
        app.handle_key(typed('k')).unwrap();
        assert_ne!(app.tab, Tab::Commands);
        // Araç listesi yeniden çizilir; odak zinciri iki panele döner.
        app.handle_key(typed('l')).unwrap();
        assert_eq!(app.focus, PanelFocus::Tool);
    }

    #[test]
    fn store_tab_u_key_starts_live_version_check() {
        let mut app = sample_app();
        app.store_release_provider = Arc::new(FakeProvider::succeeding("9.9.9"));
        app.handle_key(typed('m')).unwrap();
        app.handle_key(typed('U')).unwrap();
        assert!(app.store_check_job.is_some(), "canlı denetim başlamalı");
        // Nova'nın kendi güncelleme ekranı açılmamalı.
        assert!(matches!(app.modal, modal::Modal::None));
    }

    #[test]
    fn tool_tab_u_key_still_opens_nova_update_check() {
        let mut app = sample_app();
        app.handle_key(typed('u')).unwrap();
        assert!(matches!(app.modal, modal::Modal::UpdateCheck { .. }));
        // Artık Idle'da kalmaz; denetim hemen çalışır ve durum satırı dolar.
        match &app.modal {
            modal::Modal::UpdateCheck {
                status: modal::UpdateStatus::Done,
                check: Some(UpdateCheck::NoPublishedRelease { .. }),
                ..
            } => {}
            other => panic!("beklenen Done+NoPublishedRelease, geldi: {other:?}"),
        }
        assert!(
            app.status_message.contains("ikili yayını yok")
                || app.status_message.contains("cargo rebuild"),
            "mesaj: {}",
            app.status_message
        );
    }

    #[test]
    fn settings_commands_bank_refresh_keeps_embedded_when_remote_skipped() {
        let mut app = sample_app();
        let before_sha = app.commands_bank.content_sha256.clone();
        let before_n = app.commands_bank.commands.len();
        app.select_settings_tab();
        app.settings_action_index = 2;
        app.focus = PanelFocus::Tool;
        app.activate_settings_action();
        assert_eq!(app.commands_bank.kind, crate::commands::BANK_KIND);
        assert_eq!(app.commands_bank.content_sha256, before_sha);
        assert_eq!(app.commands_bank.commands.len(), before_n);
        assert!(
            app.status_message.contains("Releases")
                || app.status_message.contains("imzasız main")
                || app.status_message.contains("test:"),
            "mesaj: {}",
            app.status_message
        );
        // Mağaza kind sızmamalı.
        assert!(!app.commands_bank.kind.contains("store"));
    }

    #[test]
    fn ayarlar_guncelle_reports_no_release_and_status() {
        let mut app = sample_app();
        app.select_settings_tab();
        app.settings_action_index = 0;
        app.focus = PanelFocus::Tool;
        app.activate_settings_action();
        match &app.modal {
            modal::Modal::UpdateCheck {
                status: modal::UpdateStatus::Done,
                check: Some(UpdateCheck::NoPublishedRelease { current }),
                error: None,
            } => {
                assert_eq!(current.to_string(), "0.1.0");
            }
            other => panic!("beklenen yayın-yok sonucu, geldi: {other:?}"),
        }
        assert!(
            app.status_message.contains("ikili yayını yok"),
            "mesaj: {}",
            app.status_message
        );
    }

    #[test]
    fn nova_update_check_reports_available_and_up_to_date() {
        let release = crate::update::GitHubRelease {
            tag_name: "v0.2.0".into(),
            version: crate::update::Version::parse("0.2.0").unwrap(),
            body: "tema".into(),
            html_url: "https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.2.0".into(),
            draft: false,
            prerelease: false,
            asset_name: Some("nova-x86_64-unknown-linux-gnu.tar.gz".into()),
            download_url: Some(
                "https://github.com/Teknoloji-Filozoflari/Nova/releases/download/v0.2.0/nova.tar.gz"
                    .into(),
            ),
        };

        let mut app = sample_app();
        app.update_provider = Box::new(FakeNovaUpdateProvider {
            current: crate::update::Version::parse("0.1.0").unwrap(),
            latest: Ok(Some(release.clone())),
        });
        app.start_nova_update_check();
        match &app.modal {
            modal::Modal::UpdateCheck {
                check: Some(UpdateCheck::UpdateAvailable { latest, .. }),
                ..
            } => assert_eq!(latest.to_string(), "0.2.0"),
            other => panic!("beklenen UpdateAvailable, geldi: {other:?}"),
        }
        assert!(
            app.status_message.contains("Yeni Nova sürümü"),
            "mesaj: {}",
            app.status_message
        );

        app.update_provider = Box::new(FakeNovaUpdateProvider {
            current: crate::update::Version::parse("0.2.0").unwrap(),
            latest: Ok(Some(release)),
        });
        app.run_nova_update_check();
        match &app.modal {
            modal::Modal::UpdateCheck {
                check: Some(UpdateCheck::UpToDate { current }),
                ..
            } => assert_eq!(current.to_string(), "0.2.0"),
            other => panic!("beklenen UpToDate, geldi: {other:?}"),
        }
        assert!(
            app.status_message.contains("güncel"),
            "mesaj: {}",
            app.status_message
        );
    }

    #[test]
    fn nova_update_check_reports_error_on_provider_failure() {
        let mut app = sample_app();
        app.update_provider = Box::new(FakeNovaUpdateProvider {
            current: crate::update::Version::parse("0.1.0").unwrap(),
            latest: Err("ağ yok".into()),
        });
        app.start_nova_update_check();
        match &app.modal {
            modal::Modal::UpdateCheck {
                status: modal::UpdateStatus::Done,
                check: Some(UpdateCheck::Error(msg)),
                error: Some(err),
            } => {
                assert!(msg.contains("ağ yok"));
                assert!(err.contains("ağ yok"));
            }
            other => panic!("beklenen Error, geldi: {other:?}"),
        }
        assert!(
            app.status_message.contains("başarısız"),
            "mesaj: {}",
            app.status_message
        );
    }

    fn write_fake_nova_binary(tag: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "nova-app-restart-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("nova");
        std::fs::write(&bin, b"#!/bin/sh\necho nova\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&bin).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&bin, perms).unwrap();
        }
        (dir, bin)
    }

    #[test]
    fn nova_update_success_schedules_self_restart() {
        let mut app = sample_app();
        let (dir, bin) = write_fake_nova_binary("ok");
        let (tx, _progress_tx) = app.begin_job(
            crate::progress::JobKind::NovaRelease,
            "Nova test".into(),
            "test".into(),
            "nova".into(),
            "Nova".into(),
            false,
        );
        tx.send(JobResult::Nova(Ok(crate::update::UpdateOutcome {
            version: crate::update::Version::parse("0.2.0").unwrap(),
            install_dir: dir.clone(),
            binary_path: bin.clone(),
            summary: "kuruldu".into(),
        })))
        .unwrap();
        app.poll_install();
        assert!(!app.running, "güncelleme sonrası döngü kapanmalı");
        assert_eq!(app.pending_self_restart.as_ref(), Some(&bin));
        assert!(
            app.status_message.contains("Yeniden başlatılıyor"),
            "mesaj: {}",
            app.status_message
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nova_update_success_keeps_session_when_restart_binary_missing() {
        let mut app = sample_app();
        let missing = std::env::temp_dir().join(format!(
            "nova-missing-restart-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let (tx, _progress_tx) = app.begin_job(
            crate::progress::JobKind::NovaRelease,
            "Nova test".into(),
            "test".into(),
            "nova".into(),
            "Nova".into(),
            false,
        );
        tx.send(JobResult::Nova(Ok(crate::update::UpdateOutcome {
            version: crate::update::Version::parse("0.2.0").unwrap(),
            install_dir: missing.parent().unwrap().to_path_buf(),
            binary_path: missing,
            summary: "kuruldu".into(),
        })))
        .unwrap();
        app.poll_install();
        assert!(app.running, "bozuk restart oturumu kapatmamalı");
        assert!(app.pending_self_restart.is_none());
        assert!(
            app.status_message.contains("Otomatik yeniden başlatma"),
            "mesaj: {}",
            app.status_message
        );
    }

    #[test]
    fn update_modal_enter_on_idle_like_state_retries_check() {
        let mut app = sample_app();
        app.modal = modal::Modal::UpdateCheck {
            status: modal::UpdateStatus::Idle,
            check: None,
            error: None,
        };
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        match &app.modal {
            modal::Modal::UpdateCheck {
                status: modal::UpdateStatus::Done,
                check: Some(UpdateCheck::NoPublishedRelease { .. }),
                ..
            } => {}
            other => panic!("Enter denetimi çalıştırmalıydı, geldi: {other:?}"),
        }
    }

    #[test]
    fn start_store_install_refuses_manual_entries() {
        let mut app = sample_app();
        // curl|bash kayıtları bilerek `manual` kalır (ör. plandex).
        app.start_store_install("plandex");
        assert!(app.install_job.is_none());
        match &app.modal {
            modal::Modal::StoreManualMenu { id, .. } => assert_eq!(id, "plandex"),
            other => panic!("manuel seçenek modalı beklenirdi: {other:?}"),
        }
        assert!(
            app.status_message.contains("Nova")
                || app.status_message.to_lowercase().contains("kurulum"),
            "mesaj: {}",
            app.status_message
        );
        assert!(
            !app.status_message.contains('\n') && app.status_message.len() < 160,
            "durum satırı kısa kalmalı: {}",
            app.status_message
        );
    }

    #[test]
    fn start_store_install_reports_unknown_ids() {
        let mut app = sample_app();
        app.start_store_install("boyle-bir-uygulama-yok");
        assert!(app.install_job.is_none());
        assert!(
            app.status_message.contains("bulunamadı"),
            "mesaj: {}",
            app.status_message
        );
    }

    /// Canlı sürüm denetimi için sahte sağlayıcı.
    struct FakeProvider {
        releases: std::sync::Mutex<BTreeMap<String, Result<ResolvedRelease, String>>>,
        calls: std::sync::atomic::AtomicUsize,
        fallback: Option<Result<ResolvedRelease, String>>,
    }

    impl FakeProvider {
        fn new(releases: Vec<(String, Result<ResolvedRelease, String>)>) -> Self {
            Self {
                releases: std::sync::Mutex::new(releases.into_iter().collect()),
                calls: std::sync::atomic::AtomicUsize::new(0),
                fallback: None,
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(std::sync::atomic::Ordering::Relaxed)
        }

        /// Her depo için aynı başarılı sonucu döndüren sahte sağlayıcı.
        fn succeeding(version: &str) -> Self {
            let release = resolved(version);
            Self {
                releases: std::sync::Mutex::new(BTreeMap::new()),
                calls: std::sync::atomic::AtomicUsize::new(0),
                fallback: Some(Ok(release)),
            }
        }
    }

    impl ReleaseProvider for FakeProvider {
        fn resolve(
            &self,
            source: &crate::store::manifest::ReleaseSource,
            _etag: Option<&str>,
        ) -> Result<crate::store::manifest::ConditionalRelease, String> {
            self.calls
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            // Depo adını kimlik olarak kullanırız: testler tek uygulama için
            // çalışır.
            let key = source.repo.clone();
            let result = match self.releases.lock().unwrap().get(&key) {
                Some(Ok(release)) => Ok(release.clone()),
                Some(Err(e)) => Err(e.clone()),
                None => match &self.fallback {
                    Some(Ok(release)) => Ok(release.clone()),
                    Some(Err(e)) => Err(e.clone()),
                    None => Err("bilinmeyen depo".into()),
                },
            };
            result.map(
                |release| crate::store::manifest::ConditionalRelease::Fresh {
                    release,
                    etag: None,
                },
            )
        }
    }

    fn resolved(version: &str) -> ResolvedRelease {
        ResolvedRelease {
            version: version.into(),
            download_url: format!("https://example.org/{version}.tar.gz"),
            checksum: "c".repeat(64),
            checksum_url: format!("https://example.org/{version}.sha256"),
        }
    }

    /// Arka plandaki denetimin bitmesini bekler.
    fn wait_for_store_check(app: &mut App) {
        for _ in 0..400 {
            app.poll_store_check();
            if app.store_check_job.is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Testlere özel, çakışmayan önbellek dosyası.
    fn test_cache_path(tag: &str) -> PathBuf {
        let dir = crate::store::test_store_dir();
        let path = dir.join(format!("manifest-cache-{tag}.toml"));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn quiet_pm_probe(app: &mut App) {
        app.store_outdated_override = Some(host::OutdatedPackages::empty());
    }

    #[test]
    fn store_update_check_finds_newer_versions() {
        let cache_path = test_cache_path("yeni");
        let mut app = sample_app();
        quiet_pm_probe(&mut app);
        // Mesaj yalnız kurulu uygulamaları sayar: CI'da rg kurulu olmayabilir.
        app.store_status.insert(
            "ripgrep".into(),
            crate::detection::InstalledStatus::Installed,
        );
        app.store_cache_path = Some(cache_path.clone());
        app.store_release_provider = Arc::new(FakeProvider::new(vec![(
            "BurntSushi/ripgrep".into(),
            Ok(resolved("99.0.0")),
        )]));

        app.check_store_updates();
        wait_for_store_check(&mut app);

        let release = app.store_update_for("ripgrep").expect("çözüm bulunmalı");
        assert_eq!(release.version, "99.0.0");
        assert!(
            app.status_message.contains("güncellemesi var")
                && app.status_message.contains("99.0.0")
                && app.status_message.contains("Güncelleme merkezi"),
            "mesaj: {}",
            app.status_message
        );
        // Diğer depolar sahte sağlayıcıda çözülemez; hata olarak raporlanır.
        assert!(
            app.store_check_errors.contains_key("fzf"),
            "çözülemeyen depolar hata olarak görünmeli"
        );
        let _ = std::fs::remove_file(&cache_path);
    }

    #[test]
    fn store_update_check_reports_unreachable_repos() {
        let cache_path = test_cache_path("hata");
        let mut app = sample_app();
        quiet_pm_probe(&mut app);
        // Mesaj yalnız kurulu uygulamaları sayar: CI'da rg kurulu olmayabilir.
        app.store_status.insert(
            "ripgrep".into(),
            crate::detection::InstalledStatus::Installed,
        );
        app.store_cache_path = Some(cache_path.clone());
        app.store_release_provider = Arc::new(FakeProvider::new(vec![(
            "BurntSushi/ripgrep".into(),
            Err("ağ hatası".into()),
        )]));

        app.check_store_updates();
        wait_for_store_check(&mut app);

        assert!(app.store_update_for("ripgrep").is_none());
        assert!(
            app.store_check_errors.contains_key("ripgrep"),
            "hata kaydedilmeli"
        );
        assert!(
            app.status_message.contains("öğrenilemedi"),
            "mesaj: {}",
            app.status_message
        );
        let _ = std::fs::remove_file(&cache_path);
    }

    #[test]
    fn store_update_check_uses_the_cache_without_network() {
        let cache_path = test_cache_path("onbellek");
        let mut app = sample_app();
        quiet_pm_probe(&mut app);
        let provider = Arc::new(FakeProvider::succeeding("99.0.0"));
        app.store_release_provider = provider.clone();
        app.store_cache_path = Some(cache_path.clone());

        app.check_store_updates();
        wait_for_store_check(&mut app);
        let first_calls = provider.calls();
        assert!(first_calls > 0, "ilk denetim ağa çıkmalı");

        // İkinci denetim taze önbellekten okumalı; sağlayıcıya gitmemeli.
        let mut app2 = sample_app();
        quiet_pm_probe(&mut app2);
        app2.store_release_provider = provider.clone();
        app2.store_cache_path = Some(cache_path.clone());
        app2.check_store_updates();
        wait_for_store_check(&mut app2);
        assert_eq!(provider.calls(), first_calls, "önbellek kullanılmalıydı");
        assert_eq!(
            app2.store_update_for("ripgrep").map(|r| r.version.clone()),
            Some("99.0.0".to_string())
        );

        let _ = std::fs::remove_file(&cache_path);
    }

    #[test]
    fn store_update_without_a_resolved_version_is_refused() {
        let mut app = sample_app();
        app.start_store_update("ripgrep");
        assert!(app.install_job.is_none());
        assert!(
            app.status_message.contains("denetle"),
            "mesaj: {}",
            app.status_message
        );
    }

    /// Koşullu istekte alınan `ETag`'i kaydeden sahte sağlayıcı.
    struct EtagProvider {
        seen: std::sync::Mutex<Vec<Option<String>>>,
    }

    impl EtagProvider {
        fn new() -> Self {
            Self {
                seen: std::sync::Mutex::new(Vec::new()),
            }
        }
    }

    impl ReleaseProvider for EtagProvider {
        fn resolve(
            &self,
            _source: &crate::store::manifest::ReleaseSource,
            etag: Option<&str>,
        ) -> Result<crate::store::manifest::ConditionalRelease, String> {
            self.seen.lock().unwrap().push(etag.map(str::to_string));
            Ok(crate::store::manifest::ConditionalRelease::Fresh {
                release: resolved("1.0.0"),
                etag: Some("W/\"v1\"".into()),
            })
        }
    }

    #[test]
    fn stale_cache_is_revalidated_with_the_etag() {
        let cache_path = test_cache_path("etag");
        let mut app = sample_app();
        quiet_pm_probe(&mut app);
        let provider = Arc::new(EtagProvider::new());
        app.store_release_provider = provider.clone();
        app.store_cache_path = Some(cache_path.clone());

        // İlk denetim: önbellek boş, koşullu istek yapılmaz.
        app.check_store_updates();
        wait_for_store_check(&mut app);
        assert_eq!(
            provider.seen.lock().unwrap().first().cloned().flatten(),
            None,
            "ilk denetimde ETag yoktur"
        );

        // Önbelleği bayatlat: `checked_at` eskiye çekilir.
        let mut cache = manifest::load_cache(&cache_path);
        for entry in cache.entries.values_mut() {
            entry.checked_at = 0;
        }
        manifest::save_cache(&cache_path, &cache).unwrap();

        // İkinci denetim: bayat önbellek, koşullu istek atılmalı.
        let mut app2 = sample_app();
        quiet_pm_probe(&mut app2);
        app2.store_release_provider = provider.clone();
        app2.store_cache_path = Some(cache_path.clone());
        app2.check_store_updates();
        wait_for_store_check(&mut app2);

        let seen = provider.seen.lock().unwrap().clone();
        // Her denetim, canlı `release` kaynağı olan uygulamalar kadar çağrı yapar.
        let tracked = app
            .store
            .entries()
            .iter()
            .filter(|e| {
                crate::store::CpuArch::host().is_none_or(|a| e.supports_arch(a))
                    && e.release.as_ref().is_some_and(|r| r.tracks_releases())
            })
            .count();
        assert!(tracked > 0, "canlı takip edilen uygulama olmalı");
        assert!(
            seen.len() >= tracked * 2,
            "iki denetim de çağrı yapmalı: {} (tracked={tracked})",
            seen.len()
        );
        // İlk denetim koşullu değildir (önbellek boş).
        assert!(
            seen[..tracked].iter().all(|e| e.is_none()),
            "ilk denetimde ETag gönderilmemeli"
        );
        // İkinci denetim bayat önbelleği ETag ile doğrular.
        assert!(
            seen[tracked..]
                .iter()
                .all(|e| e.as_deref() == Some("W/\"v1\"")),
            "bayat önbellek ETag ile doğrulanmalı: {:?}",
            &seen[tracked..]
        );

        let _ = std::fs::remove_file(&cache_path);
    }

    #[test]
    fn store_u_discovers_package_manager_updates() {
        let cache_path = test_cache_path("pm-u");
        let mut app = sample_app();
        app.store_cache_path = Some(cache_path.clone());
        // GitHub tarafını sessizleştir; yalnızca PM yolunu ölç.
        app.store_release_provider = Arc::new(FakeProvider::new(vec![]));
        app.store_host_tools_override = Some(host::HostTools::from_flags(
            true, false, false, false, false,
        ));
        app.store_status
            .insert("htop".into(), crate::detection::InstalledStatus::Installed);
        let mut outdated = host::OutdatedPackages::empty();
        outdated.apt.insert("htop".into());
        app.store_outdated_override = Some(outdated);

        app.check_store_updates();
        wait_for_store_check(&mut app);

        let plan = app
            .store_pm_update_for("htop")
            .expect("htop PM güncellemesi");
        assert_eq!(plan.method, crate::store::InstallMethod::Apt);
        assert!(
            plan.argv.iter().any(|a| a == "--only-upgrade"),
            "{:?}",
            plan.argv
        );
        assert!(app.store_has_pending_update("htop"));
        assert!(
            app.status_message.contains("paket yöneticisi"),
            "mesaj: {}",
            app.status_message
        );
        let _ = std::fs::remove_file(&cache_path);
    }

    #[test]
    fn store_popular_sort_puts_most_starred_first() {
        let mut app = sample_app();
        app.select_store_tab();
        let category = app.selected_store_category().to_string();
        let last_id = app
            .filtered_store_apps()
            .last()
            .map(|e| e.id.clone())
            .expect("kategoride uygulama olmalı");
        for e in app.store.entries_mut() {
            e.stars = None;
            e.installs = None;
            if e.id == last_id {
                e.stars = Some(99_000);
            }
        }
        app.handle_key(key(crossterm::event::KeyCode::Char('y')))
            .unwrap();
        assert!(app.store_sort_popular);
        assert_eq!(app.selected_store_category(), category);
        assert_eq!(app.filtered_store_apps()[0].id, last_id);
        app.handle_key(key(crossterm::event::KeyCode::Char('y')))
            .unwrap();
        assert_ne!(app.filtered_store_apps()[0].id, last_id);
    }

    #[test]
    fn store_profile_confirm_skips_installed_apps() {
        let mut app = sample_app();
        app.select_store_tab();
        let profile = app
            .store
            .profiles()
            .iter()
            .find(|p| p.apps.len() >= 2)
            .cloned()
            .expect("gömülü takım olmalı");
        let index = app
            .store
            .profiles()
            .iter()
            .position(|p| p.id == profile.id)
            .unwrap();
        let done = profile.apps[0].clone();
        app.store_status
            .insert(done.clone(), crate::detection::InstalledStatus::Installed);

        app.handle_key(key(crossterm::event::KeyCode::Char('t')))
            .unwrap();
        assert!(matches!(
            app.modal,
            modal::Modal::StoreProfiles { index: 0 }
        ));
        for _ in 0..index {
            app.handle_key(key(crossterm::event::KeyCode::Down))
                .unwrap();
        }
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        match &app.modal {
            modal::Modal::Confirm {
                question,
                action: modal::ConfirmAction::InstallStoreProfile { name, apps },
            } => {
                assert_eq!(name, &profile.name);
                assert!(!apps.contains(&done), "kurulu araç yeniden kurulmamalı");
                assert!(question.contains("Zaten kurulu:"), "{question}");
            }
            other => panic!("takım onayı beklenirdi: {other:?}"),
        }
    }

    #[test]
    fn store_install_queue_waits_for_open_windows() {
        let mut app = sample_app();
        app.store_install_queue.push_back("ripgrep".into());
        app.modal = modal::Modal::StoreProfiles { index: 0 };
        app.advance_store_install_queue();
        assert_eq!(app.store_install_queue.len(), 1, "açık pencere bölünmemeli");
    }

    #[test]
    fn update_center_lists_pending_updates_and_confirms_with_command() {
        let mut app = sample_app();
        quiet_pm_probe(&mut app);
        app.update_check_ran = true;
        app.store_status
            .insert("htop".into(), crate::detection::InstalledStatus::Installed);
        app.store_pm_updates.insert(
            "htop".into(),
            host::PmUpdatePlan {
                method: crate::store::InstallMethod::Apt,
                argv: vec![
                    "sudo".into(),
                    "apt".into(),
                    "install".into(),
                    "--only-upgrade".into(),
                    "-y".into(),
                    "htop".into(),
                ],
                hint: "htop".into(),
            },
        );
        let items = app.update_center_items();
        assert_eq!(items.len(), 1);
        assert!(items[0].via_pm && items[0].command.contains("--only-upgrade"));

        app.handle_key(key(crossterm::event::KeyCode::Char('v')))
            .unwrap();
        assert!(matches!(app.modal, modal::Modal::Updates { index: 0 }));
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        match &app.modal {
            modal::Modal::Confirm { question, action } => {
                assert!(
                    question.contains("apt install --only-upgrade"),
                    "{question}"
                );
                assert!(matches!(
                    action,
                    modal::ConfirmAction::UpdateStoreApp { id, .. } if id == "htop"
                ));
            }
            other => panic!("onay modalı beklenirdi: {other:?}"),
        }
    }

    #[test]
    fn quick_access_lists_favorites_commands_and_recents() {
        use crate::app::hub::QuickItem;
        let mut app = sample_app();
        for e in app.catalog.entries_mut() {
            e.status = crate::detection::InstalledStatus::Installed;
        }
        let ids: Vec<String> = app.catalog.entries().iter().map(|e| e.id.clone()).collect();
        let (fav, recent) = (ids[0].clone(), ids[1].clone());
        for e in app.catalog.entries_mut() {
            e.favorite = e.id == fav;
        }
        app.state.file.command_favorites.insert("tar".into());
        app.state.file.recents.insert(
            0,
            crate::config::state::RecentEntry {
                id: recent.clone(),
                name: recent.clone(),
                at: now_secs(),
                status: crate::config::state::AttemptStatus::RequestSent,
            },
        );
        let items = app.quick_access_items();
        assert!(matches!(&items[0], QuickItem::FavoriteTool { id, .. } if *id == fav));
        assert!(items
            .iter()
            .any(|i| matches!(i, QuickItem::FavoriteCommand { id, .. } if id == "tar")));
        assert!(items
            .iter()
            .any(|i| matches!(i, QuickItem::Recent { id, .. } if *id == recent)));

        // Komut favorisine Enter → komut kartı.
        app.handle_key(key(crossterm::event::KeyCode::Char('r')))
            .unwrap();
        assert_eq!(app.modal, modal::Modal::History);
        let cmd_pos = app
            .quick_access_items()
            .iter()
            .position(|i| matches!(i, QuickItem::FavoriteCommand { .. }))
            .unwrap();
        for _ in 0..cmd_pos {
            app.handle_key(key(crossterm::event::KeyCode::Down))
                .unwrap();
        }
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();
        assert_eq!(app.tab, Tab::Commands);
        assert_eq!(
            app.selected_bank_command().map(|c| c.id.as_str()),
            Some("tar")
        );
    }

    #[test]
    fn quick_access_launch_from_settings_leaves_no_picker_open() {
        fn ok_launcher(
            _e: &crate::catalog::CatalogEntry,
            _h: &std::path::Path,
            _o: &crate::launcher::LaunchOptions,
        ) -> Result<crate::launcher::LaunchOutcome, NovaError> {
            Ok(crate::launcher::LaunchOutcome {
                tool: "Test".into(),
                action: crate::launcher::LaunchAction::Program,
                terminal: "Konsole",
                working_directory: PathBuf::from("/home/kullanici"),
                emulator_pid: 7,
            })
        }
        let mut app = sample_app();
        for e in app.catalog.entries_mut() {
            e.status = crate::detection::InstalledStatus::Installed;
        }
        let fav = app.catalog.entries()[0].id.clone();
        for e in app.catalog.entries_mut() {
            e.favorite = e.id == fav;
        }
        app.set_launcher(ok_launcher);
        app.select_settings_tab();
        app.open_theme_picker();

        // `R` her sekmede çalışır: tema seçici açıkken favori aracı başlat.
        app.handle_key(key(crossterm::event::KeyCode::Char('r')))
            .unwrap();
        assert_eq!(app.modal, modal::Modal::History);
        app.handle_key(key(crossterm::event::KeyCode::Enter))
            .unwrap();

        assert_eq!(app.tab, Tab::Tools);
        assert!(
            !app.settings_side_picker_open(),
            "Ayarlar'dan çıkınca seçici açık kalmamalı"
        );
        // Araçlarım'da Esc görünmeyen bir seçiciyi kapatmaya harcanmamalı:
        // odak bir adım geri (araç listesi → sekmeler) gider.
        assert_eq!(app.focus, PanelFocus::Tool);
        app.handle_key(key(crossterm::event::KeyCode::Esc)).unwrap();
        assert_eq!(app.focus, PanelFocus::Category, "{}", app.status_message);
    }

    #[test]
    fn store_enter_confirms_pm_update_after_u() {
        let mut app = sample_app();
        quiet_pm_probe(&mut app);
        app.select_store_tab();
        // htop kategorisine git.
        if let Some(idx) = STORE_CATEGORIES.iter().position(|c| *c == "Sistem") {
            app.store_category_index = idx;
        }
        let apps = app.filtered_store_apps();
        let htop_pos = apps.iter().position(|e| e.id == "htop").expect("htop");
        app.store_app_index = htop_pos;
        app.store_pm_updates.insert(
            "htop".into(),
            host::PmUpdatePlan {
                method: crate::store::InstallMethod::Apt,
                argv: vec![
                    "sudo".into(),
                    "apt".into(),
                    "install".into(),
                    "--only-upgrade".into(),
                    "-y".into(),
                    "htop".into(),
                ],
                hint: "htop".into(),
            },
        );
        app.select_store_app();
        match &app.modal {
            modal::Modal::Confirm { question, action } => {
                assert!(
                    question.contains("güncellensin") && question.contains("apt"),
                    "{question}"
                );
                assert!(matches!(
                    action,
                    modal::ConfirmAction::UpdateStoreApp { id, .. } if id == "htop"
                ));
            }
            other => panic!("PM güncelleme onayı beklenirdi: {other:?}"),
        }
    }

    #[test]
    fn host_aware_install_confirm_uses_available_pm() {
        // Katalog birincili brew olan crush; Linux + yalnızca cargo notes’ta
        // yok → brew kalır. gitui: apt birincil, notes’ta cargo var.
        // Bu test yalnızca resolve_install_plan birimini app confirm metninde
        // yansıtır: pipx-only host’ta aider pipx gösterir.
        let mut app = sample_app();
        app.store_status
            .insert("aider".into(), crate::detection::InstalledStatus::Missing);
        app.select_store_tab();
        if let Some(idx) = STORE_CATEGORIES.iter().position(|c| *c == "AI") {
            app.store_category_index = idx;
        }
        let apps = app.filtered_store_apps();
        let pos = apps.iter().position(|e| e.id == "aider").expect("aider");
        app.store_app_index = pos;
        app.select_store_app();
        match &app.modal {
            modal::Modal::Confirm { question, .. } => {
                assert!(
                    question.contains("pipx") && question.contains("aider-chat"),
                    "{question}"
                );
            }
            other => panic!("kurulum onayı beklenirdi: {other:?}"),
        }
    }

    #[test]
    fn store_install_syncs_gemini_into_ai_catalog_category() {
        // gemini-cli mağazada AI’da; ana katalogda yok. Kurulum sonrası
        // "AI ve Kodlama" altında görünmeli ve başlatılabilir olmalı.
        let mut app = sample_app_with_category("AI ve Kodlama");
        assert!(
            app.catalog.get_by_id("gemini-cli").is_none(),
            "önkoşul: gemini-cli gömülü katalogda olmamalı"
        );
        let outcome = crate::store::install::InstallOutcome {
            app_id: "gemini-cli".into(),
            app_name: "Gemini CLI".into(),
            version: "0.0.0".into(),
            executable_path: PathBuf::from("/tmp/fake-gemini"),
            install_dir: PathBuf::from("/tmp"),
            summary: "test kurulum".into(),
        };
        app.apply_install_outcome(outcome);
        let entry = app
            .catalog
            .get_by_id("gemini-cli")
            .expect("kurulum sonrası katalogda olmalı");
        assert_eq!(entry.category, "AI ve Kodlama");
        assert_eq!(entry.executable, "gemini");
        assert!(
            app.state
                .file
                .custom_tools
                .iter()
                .any(|t| t.id == "gemini-cli"),
            "state.toml custom_tools’a yazılmalı"
        );
        // Kurulum sonrası PATH’te bulunursa ana listede görünür.
        if let Some(entry) = app
            .catalog
            .entries_mut()
            .iter_mut()
            .find(|e| e.id == "gemini-cli")
        {
            entry.status = InstalledStatus::Installed;
        }
        let tools = app.filtered_tools();
        assert!(
            tools.iter().any(|t| t.id == "gemini-cli"),
            "AI kategorisi filtresinde görünmeli"
        );
    }

    #[test]
    fn store_sync_skips_when_catalog_already_has_matching_executable() {
        // opencode hem store hem catalog’da; ikinci ekleme olmamalı.
        let mut app = sample_app();
        let before = app.catalog.entries().len();
        app.store_status.insert(
            "opencode".into(),
            crate::detection::InstalledStatus::Installed,
        );
        app.sync_store_app_to_catalog("opencode");
        assert_eq!(app.catalog.entries().len(), before);
        assert!(!app
            .state
            .file
            .custom_tools
            .iter()
            .any(|t| t.id == "opencode"));
    }

    #[test]
    fn kurulu_detail_description_follows_store_catalog_match() {
        use crate::store::sync::{detail_description_for_tool, find_store_for_catalog_tool};

        let app = sample_app();
        let btm = app
            .catalog
            .entries()
            .iter()
            .find(|e| e.id == "btm")
            .expect("btm katalogda olmalı");
        let store =
            find_store_for_catalog_tool(app.store.entries(), &btm.id, &btm.executable, &btm.args)
                .expect("btm → Mağaza bottom eşleşmeli");
        assert_eq!(store.id, "bottom");
        let desc = detail_description_for_tool(&btm.description, Some(store));
        assert_eq!(desc, store.description.as_str());
        assert_ne!(
            desc,
            btm.description.as_str(),
            "Kurulu, Mağaza açıklamasını kullanmalı (id/ikili eşleşmesi)"
        );

        let speed = app
            .catalog
            .entries()
            .iter()
            .find(|e| e.id == "cloudflare-speed-test")
            .expect("cloudflare-speed-test katalogda olmalı");
        assert!(
            find_store_for_catalog_tool(
                app.store.entries(),
                &speed.id,
                &speed.executable,
                &speed.args,
            )
            .is_none(),
            "özel argv’li hız testi curl Mağaza kaydına bağlanmamalı"
        );
        assert_eq!(
            detail_description_for_tool(&speed.description, None),
            speed.description.as_str()
        );
    }

    #[test]
    fn kurulu_update_not_offered_for_exe_only_magaza_match() {
        let mut app = sample_app();
        mark_all_installed(&mut app);
        // btm → Mağaza bottom yalnızca ikili eşleşmesi; Update yok.
        let tools = app.filtered_tools();
        let i = tools
            .iter()
            .position(|e| e.id == "btm")
            .expect("btm kurulu listede olmalı");
        app.tool_index = i;
        app.store_host_tools_override =
            Some(host::HostTools::from_flags(true, true, true, true, true));
        assert!(
            app.selected_tool_update_offer().is_none(),
            "yalnızca ikili Mağaza eşleşmesi Kurulu Update vermemeli"
        );
    }

    #[test]
    fn kurulu_update_confirm_shows_full_command_for_verified_pkg() {
        let mut app = sample_app();
        // Store entry’yi apt’ye zorla.
        let Some(htop_store) = app.store.entries_mut().iter_mut().find(|e| e.id == "htop") else {
            // Gömülü katalogda htop yoksa (şema değişti) atla.
            return;
        };
        htop_store.install_method = crate::store::InstallMethod::Apt;
        htop_store.install_command = Some(vec![
            "sudo".into(),
            "apt".into(),
            "install".into(),
            "-y".into(),
            "htop".into(),
        ]);
        let htop_store = app.store.get_by_id("htop").unwrap().clone();
        if app.catalog.get_by_id("htop").is_none() {
            let tool = crate::store::sync::tool_entry_from_store(&htop_store);
            let mut entry = crate::catalog::catalog_entry_from_tool(&tool).unwrap();
            // filtered_tools yalnızca Kurulu gösterir.
            entry.status = crate::detection::InstalledStatus::Installed;
            entry.resolved_path = Some(PathBuf::from("/usr/bin/htop"));
            app.catalog.entries_mut().push(entry);
        } else if let Some(e) = app
            .catalog
            .entries_mut()
            .iter_mut()
            .find(|e| e.id == "htop")
        {
            e.status = crate::detection::InstalledStatus::Installed;
            e.resolved_path = Some(PathBuf::from("/usr/bin/htop"));
        }
        app.store_host_tools_override = Some(host::HostTools::from_flags(
            true, false, false, false, false,
        ));
        let tools = app.filtered_tools();
        let i = tools
            .iter()
            .position(|e| e.id == "htop")
            .expect("htop kurulu listede olmalı");
        app.tool_index = i;
        let offer = app
            .selected_tool_update_offer()
            .expect("htop id eşleşmesi + apt → Update");
        assert!(offer.full_command().contains("htop"));
        app.confirm_selected_tool_update();
        match &app.modal {
            modal::Modal::Confirm { question, action } => {
                assert!(
                    question.contains("Komut:"),
                    "onay modalı tam komutu göstermeli: {question}"
                );
                assert!(matches!(
                    action,
                    modal::ConfirmAction::UpdateStoreApp { id, .. } if id == "htop"
                ));
            }
            other => panic!("beklenen Confirm modalı, geldi: {other:?}"),
        }
    }

    #[test]
    fn kurulu_project_links_from_trusted_store_match() {
        let app = sample_app();
        let btm = app
            .catalog
            .entries()
            .iter()
            .find(|e| e.id == "btm")
            .expect("btm");
        let store = crate::store::sync::find_store_for_catalog_tool(
            app.store.entries(),
            &btm.id,
            &btm.executable,
            &btm.args,
        )
        .expect("bottom");
        let links = crate::store::sync::tool_project_links(None, None, Some(store));
        assert!(
            !links.is_empty(),
            "Mağaza source https ise proje bağlantısı olmalı"
        );
        assert!(links.iter().all(|l| l.url.starts_with("https://")));
    }

    #[test]
    fn apply_install_outcome_is_idempotent_for_catalog_sync() {
        let mut app = sample_app();
        let outcome = crate::store::install::InstallOutcome {
            app_id: "qwen-code".into(),
            app_name: "Qwen Code".into(),
            version: String::new(),
            executable_path: PathBuf::from("/tmp/qwen"),
            install_dir: PathBuf::from("/tmp"),
            summary: "ok".into(),
        };
        app.apply_install_outcome(outcome.clone());
        app.apply_install_outcome(outcome);
        assert_eq!(
            app.catalog
                .entries()
                .iter()
                .filter(|e| e.id == "qwen-code")
                .count(),
            1
        );
    }

    #[test]
    fn github_stars_use_verified_release_repo_only() {
        let mut app = sample_app();
        app.set_tab(Tab::Store);
        let git_idx = crate::store::STORE_CATEGORIES
            .iter()
            .position(|c| *c == "Git")
            .expect("Git");
        app.store_category_index = git_idx;
        let apps = app.filtered_store_apps();
        let i = apps
            .iter()
            .position(|e| e.id == "lazygit")
            .expect("lazygit");
        app.store_app_index = i;
        let repo = app
            .visible_detail_github_repo()
            .expect("lazygit verified repo");
        assert_eq!(repo.key(), "jesseduffield/lazygit");

        // source GitHub olsa bile repository_url/release yoksa yıldız yok.
        if let Some(entry) = app
            .store
            .entries_mut()
            .iter_mut()
            .find(|e| e.id == "lazygit")
        {
            entry.release = None;
            entry.repository_url = None;
            entry.source = "https://github.com/jesseduffield/lazygit".into();
        }
        assert!(
            app.visible_detail_github_repo().is_none(),
            "yalnızca source yıldız için yetmemeli"
        );
        if let Some(entry) = app
            .store
            .entries_mut()
            .iter_mut()
            .find(|e| e.id == "lazygit")
        {
            entry.repository_url = Some("https://github.com/jesseduffield/lazygit".into());
        }
        assert_eq!(
            app.visible_detail_github_repo().map(|r| r.key()).as_deref(),
            Some("jesseduffield/lazygit")
        );
    }

    #[test]
    fn github_stars_session_cache_skips_repeat_fetch() {
        let mut app = sample_app();
        app.set_tab(Tab::Store);
        let git_idx = crate::store::STORE_CATEGORIES
            .iter()
            .position(|c| *c == "Git")
            .expect("Git");
        app.store_category_index = git_idx;
        let apps = app.filtered_store_apps();
        let i = apps
            .iter()
            .position(|e| e.id == "lazygit")
            .expect("lazygit");
        app.store_app_index = i;
        app.github_stars_cache.insert(
            "jesseduffield/lazygit".into(),
            crate::store::stars::StarsCacheEntry::Ready(12345),
        );
        app.ensure_github_stars_for_visible_detail();
        assert!(
            app.github_stars_job.is_none(),
            "önbellekte varken ağ işi başlamamalı"
        );
        let shown = crate::store::stars::stars_display_line(
            &app.github_stars_cache,
            "jesseduffield/lazygit",
        );
        assert_eq!(shown, "Yıldız: 12345");
        assert!(!shown.to_lowercase().contains("token"));
    }
}
