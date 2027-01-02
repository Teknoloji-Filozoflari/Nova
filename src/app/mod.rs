//! Uygulama durumu ve ana döngü modülü.
//! `App` yapısı uygulamanın tüm durumunu tutar ve `run` metodu ile
//! terminal arayüzünün ana döngüsünü sürdürür.
//!
//! Bu dosyada tipler, kurulum (`new` / `with_state`) ve ana döngü durur.
//! `App`'in metotları alanlarına göre alt modüllerdedir:
//!
//! | Modül | İçerik |
//! | --- | --- |
//! | `input` | Olay dağıtımı, ana tuş işleyici, Esc sırası, arama, fare tıklama alanları |
//! | `navigation` | Sekme ve liste hareketi, panel odağı, panel boyutları |
//! | `tools_tab` | Araçlarım: seçim, başlatma, AI eylemleri, favoriler, araç detayı |
//! | `commands_tab` | Komut Rehberi: modlar, süzgeçler, görevler, hızlı referans, komut kartı |
//! | `store_tab` | Mağaza: gezinme, detay, profiller, sürüm denetimi, GitHub yıldızları |
//! | `store_jobs` | Arka plan kurulum / güncelleme / kaldırma işleri, Nova güncellemesi |
//! | `settings_tab` | Ayarlar: tema / dil seçicileri, güncelleme denetimi, gelişmiş ayarlar |
//! | `modal_input` | Açık modalın tuşları ve onaylanan eylemler |
//! | `hub` | Favoriler / geçmiş (`R`) ve güncelleme merkezi (`v`) |
//! | `learn` | Komut Rehberi pratik modu ve kopya kâğıdı |
//! | `pages` | Sayfa görünümü: ana ekran, uygulamalar, Mağaza, komutlar, arama |
//! | `work` | Sayfa görünümünde kurma, güncelleme ve kaldırma |
//! | `fetch` | Arka planda listelerin ve Nova'nın yenisini indirme |
//!
//! Alt modüllerdeki `pub(super)` metotlar yalnız `app` içinden çağrılır.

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

mod changes;
mod commands_tab;
mod desktop;
pub mod fetch;
pub mod form;
mod held;
pub mod hub;
mod input;
mod learn;
pub mod modal;
mod modal_input;
mod navigation;
pub(crate) mod open_here;
pub mod pages;
pub mod palette;
mod report;
pub mod script;
mod settings_tab;
pub(crate) mod setup;
mod startup;
pub mod state;
mod store_jobs;
mod store_tab;
mod tools_tab;
pub mod work;

pub use open_here::AS_ROOT_LANGUAGE;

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

/// Mağaza iş kuyruğundaki bir adım: takım kurulumu ya da toplu güncelleme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreQueueItem {
    /// Bu kimlikli kaydı kur.
    Install(String),
    /// Bu kimlikli kaydı güncelle.
    Update(String),
}

impl StoreQueueItem {
    /// Kaydın Mağaza kimliği.
    pub fn id(&self) -> &str {
        match self {
            StoreQueueItem::Install(id) | StoreQueueItem::Update(id) => id,
        }
    }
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
    /// Paket yöneticilerinin yenisi var dedikleri.
    pub outdated: crate::store::host::OutdatedPackages,
}

pub struct App {
    /// Uygulamanın çalışıp çalışmadığını belirler.
    pub running: bool,
    /// Çizilen arayüz: sayfalar ya da panelli eski ekran.
    pub view: pages::View,
    /// Sayfa görünümünde bulunulan yer.
    pub nav: pages::Nav,
    /// Nova'nın açık olduğu makine.
    pub machine: crate::machine::Machine,
    /// İstem satırındaki işlemci, bellek ve disk ölçümleri.
    pub meter: crate::machine::Meter,
    /// Bu pencerede açılmayı bekleyen uygulama.
    pub(crate) pending_here: Option<open_here::HereRun>,
    /// Bu makineye uygulama nasıl kurulur? Sayfa görünümü açılınca ve her
    /// işin sonunda yeniden bakılır.
    pub install_host: crate::store::way::InstallHost,
    /// Kurulum yolları; her karede yeniden hesaplanmaz.
    ways: pages::Ways,
    /// Sayfa görünümünün araması.
    finder: pages::Finder,
    /// Süren ya da son biten iş.
    pub work: Option<work::Work>,
    /// Makinenin görülen hâli ve ayar sorularının yanıtları.
    setup: setup::Setup,
    /// Kurulu masaüstü uygulamaları.
    desktop: desktop::Programs,
    startup: startup::Found,
    held: held::Look,
    moving: pages::Moving,
    /// `nova pick` ile açıldıysa `Some`; içinde seçilen komut.
    pub picked: Option<Option<String>>,
    /// Kaldırma sorusunda: birlikte gidecek paketler.
    also_removed: Vec<String>,
    /// Güncellenebilecek uygulamalar; hiç bakılmadıysa `None`.
    updates: Option<Vec<pages::AppUpdate>>,
    /// İşin Nova'nın dışına dokunduğu yerler.
    pub world: work::World,
    /// Saat; testte ileri alınır.
    pub now: fn() -> std::time::Instant,
    /// Panoya kopyalayan işlev; testte sahtesi verilir.
    pub copier: fn(&str) -> crate::clipboard::Copied,
    /// Terminalin yazı tipinde olmayan simgelerin karşılıkları.
    pub safe_marks: Option<crate::ui::glyphs::Twin>,
    /// Sıradan hesabın "Nova'yı root olarak aç" satırından mı açıldı?
    opened_as_root: bool,
    /// Kök panelde ilk `Esc` basıldı; ikinci `Esc` uygulamadan çıkar.
    pub esc_quit_armed: bool,
    /// Mağaza kartında teknik ayrıntılar (`i`) açık mı?
    pub store_details_expanded: bool,
    /// Mağaza listesi popülerliğe (yıldız, sonra kurulum) göre mi sıralı? (`y`)
    pub store_sort_popular: bool,
    /// Sırada bekleyen Mağaza işleri (takım kurulumu, toplu güncelleme);
    /// önceki iş bitince sıradaki başlar.
    pub store_queue: std::collections::VecDeque<StoreQueueItem>,
    /// Kuyrukta başaramayan işlerin adları (özet için).
    pub store_queue_failed: Vec<String>,
    /// Kuyruk bitince başarısızların önüne yazılan etiket
    /// ("Takımda kurulamayanlar", "Güncellenemeyenler").
    pub store_queue_failed_label: &'static str,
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
    pub update_provider: Arc<dyn UpdateProvider + Send + Sync>,
    /// Sayfa görünümünde arka planda inenler.
    pub fetch: fetch::Fetch,
    /// Arka planda süren mağaza kurulum işi (varsa).
    pub install_job: Option<InstallJob>,
    /// sudo TTY gerektiren PM kurulum/güncelleme (ana döngüde işlenir).
    pub pending_tty_pm: Option<PendingTtyPm>,
    /// Pratik modunda Enter: TUI askıdayken deneme klasöründe açılacak kabuk.
    pub pending_practice_shell: Option<modal::PracticeSession>,
    /// Sayfa görünümünde açık alıştırma.
    pub practice: Option<pages::Exercise>,
    /// Açık denetimli alıştırma.
    pub drill: Option<pages::OpenDrill>,
    /// Komut satırı açılacak denetimli alıştırma.
    pub pending_drill: Option<String>,
    /// Makinede bir alıştırmadan kalan var.
    drill_left: Option<crate::content::drills::Field>,
    /// Listeye eklenmekte olan araç.
    pub draft: Option<pages::Draft>,
    /// Klasör seçerken son bakılan klasörün içindekiler.
    pub folders: pages::Folders,
    /// PATH'teki programlar; araç eklerken bir kez okunur.
    pub programs: std::cell::OnceCell<Vec<PathBuf>>,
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
    /// GitHub yıldız önbelleği (`owner/repo` → sayı ve alındığı zaman).
    ///
    /// Yalnızca doğrulanmış `release.repo` / `repository_url` için doldurulur.
    /// Token veya ham API gövdesi tutulmaz. `App::new` bellekte tutar;
    /// `main` diskteki kopyayı (`<store>/stars-cache.toml`) yükler.
    pub github_stars_cache: crate::store::stars::StarsCache,
    /// Arka planda süren tek yıldız sorgusu (hız sınırı dostu; sırayla).
    pub github_stars_job: Option<GithubStarsJob>,
    /// Yıldız sayısını çeken fonksiyon (testlerde ağsız sahtesi verilir).
    pub github_stars_fetcher: crate::store::stars::StarsFetchFn,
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
            if catalog.insert_entry(entry.clone()).is_err() {
                state.lost_tools.push(entry.name);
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
        let machine = crate::machine::Machine::detect();
        let mut app = Self {
            running: true,
            view: pages::View::default(),
            nav: pages::Nav::default(),
            install_host: crate::store::way::InstallHost::elsewhere(machine.system),
            ways: pages::Ways::default(),
            finder: pages::Finder::default(),
            work: None,
            setup: setup::Setup::default(),
            desktop: desktop::Programs::default(),
            startup: startup::Found::default(),
            held: held::Look::default(),
            moving: pages::Moving::default(),
            picked: None,
            also_removed: Vec::new(),
            updates: None,
            world: work::World::real(),
            machine,
            meter: crate::machine::Meter::default(),
            pending_here: None,
            now: std::time::Instant::now,
            copier: crate::clipboard::copy,
            safe_marks: None,
            opened_as_root: false,
            esc_quit_armed: false,
            store_details_expanded: false,
            store_sort_popular: false,
            store_queue: Default::default(),
            store_queue_failed_label: "Kurulamayanlar",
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
            update_provider: Arc::new(crate::update::DefaultUpdateProvider),
            fetch: fetch::Fetch::default(),
            install_job: None,
            pending_tty_pm: None,
            pending_practice_shell: None,
            practice: None,
            drill: None,
            pending_drill: None,
            drill_left: None,
            draft: None,
            folders: pages::Folders::default(),
            programs: std::cell::OnceCell::new(),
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
            github_stars_cache: crate::store::stars::StarsCache::in_memory(),
            github_stars_job: None,
            github_stars_fetcher: crate::store::stars::fetch_stargazers_count,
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
        let mut window_theme = WindowTheme::new();

        while self.running {
            window_theme.follow(self.ui_theme())?;
            terminal.draw(|f| ui::draw(f, self))?;

            if let Some(event) = EventReader::next_event(tick_rate)? {
                self.handle_event(event, terminal)?;
            }

            if self.view == pages::View::Pages {
                self.page_tick();
            }
            // Arka plandaki kurulum ve sürüm denetimi işlerini kontrol et.
            self.poll_work();
            self.run_pending_terminal(terminal)?;
            self.poll_install();
            self.advance_store_install_queue();
            self.poll_store_check();
            self.poll_fetch();
            self.poll_github_stars();
            self.ensure_github_stars_for_visible_detail();
            // sudo parola isteyen apt/dnf: TUI’yi bırakıp gerçek TTY ile çalıştır.
            self.run_pending_tty_pm(terminal)?;
            // Pratik modu: deneme klasöründe kabuk.
            self.run_pending_practice_shell(terminal)?;
            self.run_pending_drill(terminal)?;
            self.run_pending_here(terminal)?;
        }

        // Alıştırma yarımken çıkılırsa ondan kalan bir şey olmasın.
        if let Some(field) = self.drill_left {
            self.clean_drill(field, terminal)?;
        }
        self.practice = None;
        if let modal::Modal::Practice(session) = &self.modal {
            crate::commands::practice::remove_sandbox(&session.sandbox);
        }
        Ok(())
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

    /// Katalogdaki tüm araçların kurulum durumunu yeniden belirler.
    pub fn refresh_detection(&mut self) {
        self.programs.take();
        for entry in self.catalog.entries_mut().iter_mut() {
            (entry.status, entry.resolved_path) = (self.world.detect)(&entry.executable);
        }
        self.refresh_store_status();
    }
}

/// Nova Desktop penceresine bildirilen tema; başka terminalde hiçbir şey yazmaz.
struct WindowTheme {
    inside: bool,
    shown: Option<ui::UiTheme>,
}

impl WindowTheme {
    fn new() -> Self {
        Self {
            inside: crate::launcher::terminal::inside_nova_desktop(),
            shown: None,
        }
    }

    /// Tema değiştiyse (nereden değişmiş olursa olsun) pencereye bildirir.
    fn follow(&mut self, theme: ui::UiTheme) -> std::io::Result<()> {
        if !self.inside || self.shown == Some(theme) {
            return Ok(());
        }
        self.shown = Some(theme);
        crate::terminal_guard::write_sequence(&theme.window_colors())
    }
}

impl Drop for WindowTheme {
    fn drop(&mut self) {
        // Nova bir kabuk sekmesinde çalıştıysa kabuk pencerenin renklerine döner.
        if self.shown.is_some() {
            let _ = crate::terminal_guard::write_sequence(ui::theme::RESET_WINDOW_COLORS);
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
mod tests;
