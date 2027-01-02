//! Kalıcı kullanıcı durumu (`state.toml`).
//!
//! Kullanıcının **elle** düzenlediği `config.toml` ile karıştırılmamalıdır:
//! bu dosya yalnızca Nova tarafından yazılır ve favorileri, başlatma
//! geçmişini, proje dizinlerini ve tercihleri taşır.
//!
//! İki kural:
//!
//! 1. **Bozuk dosya veri kaybettirmez.** Ayrıştırma başarısız olursa dosya
//!    `state.toml.bozuk-<saniye>` adıyla yedeklenir ve boş durumla devam
//!    edilir. Çağıran, dönen [`StateLoad`] içindeki uyarıyı kullanıcıya
//!    göstermekle yükümlüdür.
//! 2. **Yazma atomiktir ve özeldir.** Aynı dizinde benzersiz, `create_new` ile
//!    ve Unix'te `0600` izinleriyle açılan geçici dosya `sync_all` ile diske
//!    itilir, sonra `rename` ile yerine konur.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Geçmişte en fazla tutulacak kayıt sayısı (üst sınır).
pub const RECENT_LIMIT_MAX: usize = 100;
/// Geçmişte tutulacak kayıt sayısı (varsayılan).
pub const RECENT_LIMIT_DEFAULT: usize = 20;

/// Başlatma denemesinin launcher'a ulaşıp ulaşmadığı.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptStatus {
    /// Terminal başlatma isteği gönderildi. Harici uygulamanın çalıştığını
    /// doğrulamaz.
    #[default]
    RequestSent,
    /// Deneme araç kontrolü veya terminal isteği sırasında reddedildi.
    Rejected,
}

/// Tek bir başlatma denemesi kaydı.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentEntry {
    /// Aracın kimliği.
    pub id: String,
    /// Kayıt anındaki görünen ad (araç katalogdan kalksa da anlaşılsın).
    #[serde(default)]
    pub name: String,
    /// Kayıt anı (UNIX saniye).
    pub at: u64,
    /// Son denemenin sonucu. Eski durum dosyaları geçmişteki isteğin
    /// gönderildiğini varsayar; eski kayıtlar yalnızca başarılı isteklerde
    /// oluşturuluyordu.
    #[serde(default)]
    pub status: AttemptStatus,
}

/// `state.toml`'un kök yapısı.
///
/// Tüm alanlar `#[serde(default)]`: yeni alan eklenince eski dosya okunamaz
/// hâle gelmemelidir.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StateFile {
    /// Favori araç kimlikleri (sıralı ve tekrarsız).
    #[serde(default)]
    pub favorites: BTreeSet<String>,
    /// Komut Rehberi banka favorileri (`CommandEntry.id`).
    ///
    /// Araç `favorites` ve Mağaza ile **karışmaz**; yalnızca kürate banka
    /// kayıtları. Yerel PATH keşfi (`nova-local-commands`) burada tutulmaz.
    #[serde(default)]
    pub command_favorites: BTreeSet<String>,
    /// Kopya kâğıdına eklenen banka komutları (eklenme sırasıyla).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cheat_sheet: Vec<String>,
    /// Yapılan denetimli alıştırmalar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drills: Vec<String>,
    /// Sunucu güvenlik kontrolü adım durumları.
    ///
    /// Anahtar: `server-security-check::<target_id>::<step_id>` (hedefler
    /// birbirinden yalıtılır). Eski `server-security-check::<step_id>` /
    /// çıplak adım id kayıtları yüklemede `local` hedefine taşınır.
    /// Değer: `unchecked` / `ok` / `review` / `na`. Parola, anahtar, token,
    /// host/IP **yazılmaz** — yalnızca durum dizgileri.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub command_checklist: BTreeMap<String, String>,
    /// Checklist ilerleme hedefleri (kalıcı yerel id + görünen ad).
    ///
    /// IP, parola, SSH anahtarı veya başka sır **yazılmaz**. Varsayılan
    /// hedef `local` / “Bu cihaz” yüklemede eklenir.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checklist_targets: Vec<ChecklistTarget>,
    /// Son kullanılanlar, **en yeni önce**.
    #[serde(default)]
    pub recents: Vec<RecentEntry>,
    /// `config.toml`'da duran ama kullanıcı tarafından silinen araçlar.
    #[serde(default)]
    pub hidden_tools: BTreeSet<String>,
    /// Kullanıcının form ile eklediği araçlar (kaynak: Nova).
    #[serde(default)]
    pub custom_tools: Vec<super::ToolEntry>,
    /// Favori proje dizinleri (tam yollar).
    #[serde(default)]
    pub project_dirs: Vec<String>,
    /// Kalıcı tercihler.
    #[serde(default)]
    pub prefs: Prefs,
    /// İlk açılış seviye sorusu (“Terminale yeni misin?”) yanıtlandı ya da
    /// geçildi mi? Bir kez gösterilir.
    #[serde(default)]
    pub onboarding_done: bool,
    /// Nova ile alınan son yedek.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<Backup>,
    /// Kurulum listesinde atlanan adımlar.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub skipped_steps: BTreeSet<String>,
    /// Seviye sorusunun yanıtı: 0 yeni, 1 orta, 2 ileri. Komutlar ilk
    /// açıldığında bu seviyeye göre başlar; soru bir daha sorulmaz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands_level: Option<u8>,
    /// Güvenlik kontrolünde en son bilinen kapılar ve hesaplar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known: Option<Known>,
    /// Başka bir makineden taşınıp burada daha kurulmamış uygulamalar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting_apps: Vec<String>,
    /// İçlerinden, eski makinede sürümü sabit olanlar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting_holds: Vec<String>,
    /// Nova'nın bu makinede değiştirdikleri, **en yeni önce**.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<Change>,
}

/// Dışarıya açık kapıların ve hesapların, kullanıcının bildiği son hâli.
/// Yenilikler buna göre söylenir. Makinenin adı ve adresi **yazılmaz**.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    /// Yazıldığı an (UNIX saniye).
    pub at: u64,
    /// "22", "53/udp".
    #[serde(default)]
    pub doors: BTreeSet<String>,
    #[serde(default)]
    pub people: BTreeSet<String>,
    /// Yönetici olan ya da root kadar yetkili hesaplar.
    #[serde(default)]
    pub admins: BTreeSet<String>,
}

/// Değişiklik listesinde en fazla tutulacak kayıt sayısı.
pub const CHANGES_KEPT: usize = 200;

/// Nova'nın yaptığı işin türü.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deed {
    Installed,
    Updated,
    Removed,
    /// Ayar uygulandı.
    Applied,
    /// Ayar geri alındı.
    Undone,
    /// Açılışta başlaması istendi.
    TurnedOn,
    TurnedOff,
    /// Paketin sürümü sabitlendi.
    Held,
    /// Sabit paket serbest bırakıldı.
    Freed,
}

/// Nova'nın bu makinede yaptığı bir değişiklik.
///
/// Komutlar ve çıktıları **yazılmaz**; SSH anahtarı da yazılmaz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub deed: Deed,
    /// Ayarın, uygulamanın ya da açılışta başlayanın kimliği.
    pub id: String,
    /// O günkü adı; listeden kalkanın da ne olduğu anlaşılsın.
    #[serde(default)]
    pub name: String,
    /// Ayarın sorusuna verilen yanıt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// Yapıldığı an (UNIX saniye).
    pub at: u64,
    /// Bir adımı olmadı ve yapılanlar geri alınmadı.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partly: bool,
}

impl StateFile {
    /// Değişikliği listenin başına yazar; en eskiler düşer.
    pub fn remember_change(&mut self, change: Change) {
        self.changes.insert(0, change);
        self.changes.truncate(CHANGES_KEPT);
    }
}

/// Kullanıcının adlandırdığı checklist hedefi (manuel izleme).
///
/// Yalnızca kararlı yerel `id` ve görünen `name` tutulur — bağlantı
/// bilgisi, parola veya anahtar yok.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistTarget {
    /// Durum anahtarlarında kullanılan kararlı kimlik (`local`, `prod-lab`, …).
    pub id: String,
    /// Kullanıcının verdiği görünen ad (“Bu cihaz”, “Staging”, …).
    pub name: String,
}

/// Bir yedeğin yeri ve zamanı. Yedeğin parolası **yazılmaz**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    pub place: String,
    /// Alındığı an (UNIX saniye). Klasörü açılmış ama yedek daha alınmamışsa 0.
    pub at: u64,
}

/// Kalıcı tercihler.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    /// Desteklenen terminal emülatörleri arasında tercih (ör. `"kitty"`).
    /// `None`/boş: `$TERMINAL`, sonra bilinen emülatör listesi.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_terminal: Option<String>,
    /// `current`/`home` yerine kullanılacak varsayılan çalışma dizini.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_working_dir: Option<String>,
    /// Başlatma geçmişinde tutulacak en fazla kayıt sayısı.
    ///
    /// Kullanıcı `config.toml`'da `[ui] recent_limit` ile geçersiz kılar.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "recent_limit"
    )]
    pub recent_limit_value: Option<usize>,
    /// Arayüz teması (ör. `"varsayılan"`, `"karanlık"`). `None` ise sistem
    /// varsayılanı kullanılır.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// Varsayılan AI komut satırı aracının katalog kimliği (`id`).
    /// Yalnızca kurulu olan AI kategorisindeki araçlar seçilebilir.
    /// Ana ekranda `a` tuşu bu aracı başlatır.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_ai_tool: Option<String>,
    /// Resim dosyaları için varsayılan uygulama (katalog `id` veya executable adı).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_image_app: Option<String>,
    /// Video dosyaları için varsayılan uygulama (katalog `id` veya executable adı).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_video_app: Option<String>,
    /// Arayüz dili (`tr`, `en`, `ru`, `az`, `uz`, `kk`). `None` → Türkçe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Son seçili sunucu-güvenlik checklist hedef id’si (`local`, …).
    ///
    /// Yalnızca id; IP/parola/SSH anahtarı tutulmaz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checklist_target: Option<String>,
    /// Eski paylaşılan ikincil sütun genişliği (geriye dönük okuma).
    /// Yeni yazılar [`Self::pane_sizes`] altına, ekran başına gider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_secondary_width: Option<u16>,
    /// Eski paylaşılan liste sütunu (geriye dönük okuma).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_list_width: Option<u16>,
    /// Ekran + panel türüne göre kalıcı boyutlar (çapraz ekran sızıntısı yok).
    #[serde(default, skip_serializing_if = "PaneSizesByScreen::is_empty")]
    pub pane_sizes: PaneSizesByScreen,
    /// Komut Rehberi listelerinde `verification.status = draft` kayıtlarını gizle.
    ///
    /// Varsayılan `false` — draft’lar görünür (rozetle). Açıkken yalnızca
    /// `reviewed` / `verified` banka kayıtları listelenir.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_command_drafts: bool,
    /// Panelli eski ekranla aç. Varsayılan `false`: sayfa görünümü.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub classic_view: bool,
    /// Kullanıcının düzelttiği rol (`server`, `desktop`). `None`: Nova'nın
    /// bulduğu geçerli.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_role: Option<String>,
}

/// Hangi ana sekme / ekran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiScreen {
    /// Kurulu araçlar.
    Tools,
    /// Mağaza.
    Store,
    /// Komut Rehberi.
    Commands,
    /// Ayarlar.
    Settings,
}

/// Tek bir ekranın panel boyut tercihleri.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenPaneSizes {
    /// Sol sekme / kategori sütunu genişliği.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabs: Option<u16>,
    /// İkincil sütun (Mağaza kategorileri, Komut kaynak/banka kategori,
    /// Ayarlar ayar paneli).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary: Option<u16>,
    /// Liste / seçici sütunu genişliği.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<u16>,
    /// Yan detay tercih genişliği (Length); fazla alan yine detaya kalabilir.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_width: Option<u16>,
    /// Alt detay şeridi yüksekliği.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_height: Option<u16>,
    /// AI aksiyon paneli yüksekliği (kenarlık dâhil tercih).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions_height: Option<u16>,
    /// Dar Mağaza'da üst kategori paneli yüksekliği.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_height: Option<u16>,
}

impl ScreenPaneSizes {
    /// Hiçbir alan set değil mi?
    pub fn is_empty(&self) -> bool {
        self.tabs.is_none()
            && self.secondary.is_none()
            && self.list.is_none()
            && self.detail_width.is_none()
            && self.detail_height.is_none()
            && self.actions_height.is_none()
            && self.secondary_height.is_none()
    }
}

/// Ekranlara göre panel boyutları (`state.toml` → `[prefs.pane_sizes]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneSizesByScreen {
    #[serde(default, skip_serializing_if = "ScreenPaneSizes::is_empty")]
    pub tools: ScreenPaneSizes,
    #[serde(default, skip_serializing_if = "ScreenPaneSizes::is_empty")]
    pub store: ScreenPaneSizes,
    #[serde(default, skip_serializing_if = "ScreenPaneSizes::is_empty")]
    pub commands: ScreenPaneSizes,
    #[serde(default, skip_serializing_if = "ScreenPaneSizes::is_empty")]
    pub settings: ScreenPaneSizes,
}

impl PaneSizesByScreen {
    /// Tüm ekranlar boş mu?
    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
            && self.store.is_empty()
            && self.commands.is_empty()
            && self.settings.is_empty()
    }

    /// Ekranın boyut kaydı (paylaşımsız).
    pub fn get(&self, screen: UiScreen) -> &ScreenPaneSizes {
        match screen {
            UiScreen::Tools => &self.tools,
            UiScreen::Store => &self.store,
            UiScreen::Commands => &self.commands,
            UiScreen::Settings => &self.settings,
        }
    }

    /// Ekranın boyut kaydı (mutasyon için).
    pub fn get_mut(&mut self, screen: UiScreen) -> &mut ScreenPaneSizes {
        match screen {
            UiScreen::Tools => &mut self.tools,
            UiScreen::Store => &mut self.store,
            UiScreen::Commands => &mut self.commands,
            UiScreen::Settings => &mut self.settings,
        }
    }
}

impl StateFile {
    /// Geçmiş sınırını okur (bkz. [`Prefs::recent_limit`]).
    pub fn recent_limit(&self) -> usize {
        self.prefs.recent_limit()
    }
}

impl Prefs {
    /// Geçmiş sınırı; tanımsızsa [`RECENT_LIMIT_DEFAULT`].
    ///
    /// Değer en az 1, en çok [`RECENT_LIMIT_MAX`] olarak kırpılır.
    pub fn recent_limit(&self) -> usize {
        // `recent_limit` 0 ise varsayılan kabul edilir (yanlışlıkla tüm
        // geçmişin susturulmasını önler), aşırı büyük değer kırpılır.
        match self.recent_limit_value {
            Some(0) | None => RECENT_LIMIT_DEFAULT,
            Some(n) => n.min(RECENT_LIMIT_MAX),
        }
    }
}

/// `state.toml`'un yolu (`$XDG_CONFIG_HOME/nova/state.toml`; varsayılanı
/// `~/.config/nova/state.toml`).
///
/// `NOVA_STATE` ortam değişkeni verilmişse o yol kullanılır (yalnızca testler
/// ve taşınabilir kurulumlar için). XDG dizini yoksa `$HOME/.config/nova`
/// kullanılır; ikisi de yoksa `None` döner.
pub fn state_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("NOVA_STATE").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    crate::config::user_config_dir().map(|dir| dir.join("state.toml"))
}

/// Açılışta kullanıcıya söylenecek durum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateWarning {
    /// Ev klasörü bilinmiyor; durum yalnızca bellekte tutulur.
    NoHome,
    /// Dosya okunamadı; eskisi silinmedi, burada duruyor.
    Broken(PathBuf),
}

/// Durum yükleme sonucu.
#[derive(Debug)]
pub struct StateLoad {
    /// Okunan (ya da boş) durum.
    pub state: StateFile,
    /// Kullanıcıya gösterilecek uyarı (bozuk dosya yedeklendiyse).
    pub warning: Option<StateWarning>,
    /// Dosya diskte var mıydı? `false` ise ilk çalıştırma varsayılanları
    /// (gömülü favoriler) tohumlanır.
    pub existed: bool,
}

impl StateLoad {
    /// Dosya yoksa boş durum.
    fn missing() -> Self {
        Self {
            state: StateFile::default(),
            warning: None,
            existed: false,
        }
    }
}

/// Durum dosyasını okur.
///
/// - Dosya yoksa: boş durum, `existed = false`.
/// - Dosya bozuk veya okunamıyorsa: dosya yedeklenir, boş durum ve uyarı.
pub fn load_state(path: &Path) -> StateLoad {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return StateLoad::missing(),
        Err(_) => return backup_broken(path, StateFile::default()),
    };
    match toml::from_str::<StateFile>(&content) {
        Ok(state) => StateLoad {
            state,
            warning: None,
            existed: true,
        },
        Err(_) => backup_broken(path, StateFile::default()),
    }
}

/// Bozuk durum dosyasını yanına taşır ve uyarı üretir.
///
/// Taşıma başarısız olursa dosya **silinmez** (veri kaybından kaçınmak için);
/// yalnızca yazma sırasında yeni adla çakışmayacak şekilde durum boş kalır.
fn backup_broken(path: &Path, empty: StateFile) -> StateLoad {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_default();
    let backup = if ext.is_empty() {
        path.with_extension(format!("bozuk-{stamp}"))
    } else {
        path.with_extension(format!("{ext}.bozuk-{stamp}"))
    };
    let kept = match fs::rename(path, &backup) {
        Ok(()) => backup,
        Err(_) => path.into(),
    };
    StateLoad {
        state: empty,
        warning: Some(StateWarning::Broken(kept)),
        existed: false,
    }
}

/// Durumu atomik olarak yazar (üst dizini oluşturur).
pub fn save_state(path: &Path, state: &StateFile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("'{}' dizini oluşturulamadı: {e}", parent.display()))?;
    }
    let content =
        toml::to_string_pretty(state).map_err(|e| format!("Durum TOML'a çevrilemedi: {e}"))?;
    write_private(path, &content)
}

/// Dosyayı bütün olarak ve yalnızca sahibinin okuyacağı izinle yazar; yarım
/// kalan yazma eski dosyayı bozmaz.
pub fn write_private(path: &Path, content: &str) -> Result<(), String> {
    let (tmp, mut file) = create_private_temp_sibling(path).map_err(|e| {
        format!(
            "'{}' için güvenli geçici dosya oluşturulamadı: {e}",
            path.display()
        )
    })?;
    if let Err(e) = file
        .write_all(content.as_bytes())
        .and_then(|()| file.sync_all())
    {
        let _ = fs::remove_file(&tmp);
        return Err(format!("'{}' yazılamadı: {e}", tmp.display()));
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("'{}' yerine konamadı: {e}", path.display())
    })
}

fn create_private_temp_sibling(path: &Path) -> std::io::Result<(PathBuf, File)> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .unwrap_or_else(|| std::ffi::OsStr::new("state"))
        .to_string_lossy();
    for _ in 0..100 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let counter = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(
            ".{file_name}.tmp-{}-{nanos}-{counter}",
            std::process::id()
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "benzersiz geçici dosya adı oluşturulamadı",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nova-state-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_state_is_not_an_error() {
        let dir = temp_dir("eksik");
        let load = load_state(&dir.join("state.toml"));
        assert!(!load.existed);
        assert!(load.warning.is_none());
        assert!(load.state.favorites.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_round_trips() {
        let dir = temp_dir("tur");
        let path = dir.join("state.toml");
        let mut state = StateFile::default();
        state.favorites.insert("opencode".into());
        state.recents.push(RecentEntry {
            id: "opencode".into(),
            name: "OpenCode".into(),
            at: 1_700_000_000,
            status: AttemptStatus::RequestSent,
        });
        state.project_dirs.push("/home/x/proje".into());
        state.checklist_targets.push(ChecklistTarget {
            id: "local".into(),
            name: "Bu cihaz".into(),
        });
        state.prefs.checklist_target = Some("local".into());
        save_state(&path, &state).unwrap();

        let load = load_state(&path);
        assert!(load.existed);
        assert_eq!(load.state.favorites, state.favorites);
        assert_eq!(load.state.recents, state.recents);
        assert_eq!(load.state.project_dirs, state.project_dirs);
        assert_eq!(load.state.checklist_targets, state.checklist_targets);
        assert_eq!(load.state.prefs.checklist_target.as_deref(), Some("local"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_state_is_backed_up_and_not_lost() {
        let dir = temp_dir("bozuk");
        let path = dir.join("state.toml");
        fs::write(&path, "favorites = [ 'a'\n[[[\n").unwrap();

        let load = load_state(&path);
        assert!(!load.existed);
        let Some(StateWarning::Broken(kept)) = &load.warning else {
            panic!("uyarı yok: {:?}", load.warning);
        };
        assert!(kept.exists(), "eskisinin söylenen yeri doğru olmalı");
        assert!(!path.exists(), "bozuk dosya yerinde kalmamalı");
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("bozuk"))
            .collect();
        assert_eq!(backups.len(), 1, "tek yedek olmalı");
        let kept = fs::read_to_string(backups[0].path()).unwrap();
        assert!(kept.contains("favorites"), "yedek içerik korunmalı");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_leaves_no_temp_file() {
        let dir = temp_dir("gecici");
        let path = dir.join("state.toml");
        save_state(&path, &StateFile::default()).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn saved_state_is_private_to_the_current_user() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_dir("izin");
        let path = dir.join("state.toml");
        save_state(&path, &StateFile::default()).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode & 0o077, 0, "durum dosyası başkalarına kapalı olmalı");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_state_without_new_fields_loads() {
        let state: StateFile = toml::from_str("favorites = [\"btop\"]\n").unwrap();
        assert!(state.favorites.contains("btop"));
        assert!(state.command_favorites.is_empty());
        assert!(state.recents.is_empty());
        assert_eq!(state.recent_limit(), RECENT_LIMIT_DEFAULT);
    }

    #[test]
    fn old_recent_entries_default_to_request_sent() {
        let state: StateFile =
            toml::from_str("[[recents]]\nid = \"btop\"\nname = \"btop\"\nat = 10\n").unwrap();
        assert_eq!(state.recents[0].status, AttemptStatus::RequestSent);
    }

    #[test]
    fn recent_limit_is_clamped() {
        assert_eq!(Prefs::default().recent_limit(), RECENT_LIMIT_DEFAULT);
        let p: Prefs = toml::from_str("recent_limit = 0\n").unwrap();
        assert_eq!(p.recent_limit(), RECENT_LIMIT_DEFAULT);
        let p: Prefs = toml::from_str("recent_limit = 500\n").unwrap();
        assert_eq!(p.recent_limit(), RECENT_LIMIT_MAX);
        let p: Prefs = toml::from_str("recent_limit = 5\n").unwrap();
        assert_eq!(p.recent_limit(), 5);
    }

    #[test]
    fn pane_widths_round_trip_in_toml() {
        let p: Prefs =
            toml::from_str("pane_secondary_width = 30\npane_list_width = 40\nlanguage = \"en\"\n")
                .unwrap();
        assert_eq!(p.pane_secondary_width, Some(30));
        assert_eq!(p.pane_list_width, Some(40));
        assert_eq!(p.language.as_deref(), Some("en"));
        let old: Prefs = toml::from_str("language = \"tr\"\n").unwrap();
        assert!(old.pane_secondary_width.is_none());
        assert!(old.pane_list_width.is_none());
        assert!(old.pane_sizes.is_empty());
    }

    #[test]
    fn pane_sizes_per_screen_round_trip_without_bleed() {
        let raw = r#"
[pane_sizes.tools]
tabs = 30
list = 36

[pane_sizes.store]
secondary = 22
list = 40
detail_height = 12
"#;
        let p: Prefs = toml::from_str(raw).unwrap();
        assert_eq!(p.pane_sizes.tools.tabs, Some(30));
        assert_eq!(p.pane_sizes.tools.list, Some(36));
        assert!(p.pane_sizes.tools.secondary.is_none());
        assert_eq!(p.pane_sizes.store.secondary, Some(22));
        assert_eq!(p.pane_sizes.store.list, Some(40));
        assert_eq!(p.pane_sizes.store.detail_height, Some(12));
        assert!(p.pane_sizes.commands.is_empty());
        assert!(p.pane_sizes.settings.is_empty());
    }
}
