//! Ekran üstü modallar: onay, özel araç formu/gözden geçirme, proje seçici,
//! geçmiş.
//!
//! Modal açıkken ana ekranın kısayolları **çalışmaz** (bkz.
//! [`crate::app::App::handle_key`]); böylece yıkıcı bir işlem yanlışlıkla
//! tetiklenmez. Modallar dosya sistemi değiştirmez; etki yalnızca
//! [`crate::app::App`]'in onaylanmış eylemlerinden doğar.

use super::form::{ToolForm, ValidTool};
use crate::file_picker::FilePickerState;
use crate::progress::JobKind;
use crate::update::{GitHubRelease, UpdateCheck, Version};
use std::path::PathBuf;

/// Onay ekranının neyi onaylattığı.
#[derive(Debug, Clone, PartialEq)]
pub enum ConfirmAction {
    /// Bir özel aracı sil / gizle.
    DeleteTool { id: String, name: String },
    /// Geçmişi temizle.
    ClearRecents,
    /// Listedeki proje dizinini çıkar.
    RemoveProject { path: PathBuf },
    /// Checklist hedef listesinden çıkar (ilerleme kayıtları silinmez).
    RemoveChecklistTarget { id: String, name: String },
    /// Var olmayan çalışma dizinini oluşturup başlatmayı yeniden dene.
    CreateDir { path: PathBuf, tool_id: String },
    /// Mağaza uygulamasını kur (kullanıcı alanına).
    InstallStoreApp { id: String, name: String },
    /// Nova güncellemesini kur (kullanıcı alanına — GitHub Releases ikilisi).
    InstallUpdate {
        version: String,
        release: Box<crate::update::GitHubRelease>,
    },
    /// Nova’yı GitHub repo `main` (veya dal) üzerinden `cargo install --git` ile kur.
    /// Ağ + derleme gerekir; Releases etiketine bağlı değildir.
    InstallRepoUpdate { plan: crate::update::RepoUpdatePlan },
    /// Mağaza uygulamasını canlı çözümlenmiş yeni sürümle güncelle.
    UpdateStoreApp {
        id: String,
        name: String,
        version: String,
    },
    /// Kurulu mağaza uygulamasını kaldır (arşiv dizini veya PM uninstall).
    UninstallStoreApp { id: String, name: String },
    /// Bir araç takımındaki eksik araçları sırayla kur.
    InstallStoreProfile {
        /// Takımın görünen adı.
        name: String,
        /// Sırayla kurulacak mağaza kimlikleri.
        apps: Vec<String>,
    },
    /// Güncelleme merkezindeki bekleyen güncellemelerin hepsini sırayla
    /// uygula (`A`).
    UpdateAllStoreApps {
        /// Çalışma sırasıyla mağaza kimlikleri.
        ids: Vec<String>,
    },
    /// Mağaza uygulamasını kurmadan, geçici ortamda bir kez çalıştır.
    TryStoreApp {
        id: String,
        name: String,
        argv: Vec<String>,
    },
}

/// Açık olan modal.
#[derive(Debug, Clone, PartialEq)]
pub enum Modal {
    /// Modal yok.
    None,
    /// Evet/hayır onayı.
    Confirm {
        /// Sorulacak soru.
        question: String,
        /// Onaylanınca yapılacak eylem.
        action: ConfirmAction,
    },
    /// Özel araç formu.
    ToolForm(Box<ToolForm>),
    /// Form doğrulandıktan sonraki gözden geçirme adımı.
    ToolReview {
        /// Form (Esc ile geri dönülünce korunur).
        form: Box<ToolForm>,
        /// Doğrulanmış değerler.
        valid: Box<ValidTool>,
    },
    /// Proje dizini listesi.
    ProjectPicker {
        /// Seçili satır.
        index: usize,
    },
    /// Proje dizini ekleme (tek satır).
    ProjectAdd {
        /// Girilen metin.
        input: String,
        /// Son hatadan kalan mesaj.
        error: Option<String>,
    },
    /// Sunucu güvenlik checklist hedef seçici.
    ChecklistTargetPicker {
        /// Seçili satır.
        index: usize,
    },
    /// Yeni checklist hedefi (yalnızca görünen ad).
    ChecklistTargetAdd {
        /// Girilen görünen ad.
        input: String,
        /// Son hatadan kalan mesaj.
        error: Option<String>,
    },
    /// Geçmiş görünümü (salt okunur; `X` onaylı temizleme).
    History,
    /// Komut paleti (`:` veya `Ctrl+P`): araç, Mağaza, komut ve eylem
    /// araması.
    Palette {
        /// Yazılan sorgu.
        query: String,
        /// Sonuç listesinde seçili satır.
        index: usize,
    },
    /// Kullanıcı tercihleri: terminal, çalışma dizini, tema, dil ve varsayılan
    /// uygulamalar.
    Settings {
        /// Tercih edilen terminal adı.
        preferred_terminal: String,
        /// Varsayılan çalışma dizini.
        default_working_dir: String,
        /// Arayüz teması.
        theme: String,
        /// Varsayılan AI komut satırı aracının katalog kimliği.
        default_ai_tool: String,
        /// Resim dosyaları için varsayılan uygulama.
        default_image_app: String,
        /// Video dosyaları için varsayılan uygulama.
        default_video_app: String,
        /// Arayüz dili kodu (`tr`/`en`/`ru`/`az`/`uz`/`kk`).
        language: String,
        /// Odaklı alan (0 terminal, 1 çalışma dizini, 2 tema, 3 AI, 4 resim,
        /// 5 video, 6 dil).
        focus: usize,
        /// Son doğrulama/kaydetme hatası.
        error: Option<String>,
    },
    /// Dosya seçici: dizin gezinme ve dosya seçme.
    FilePicker {
        /// Dosya seçici durumu.
        state: FilePickerState,
    },
    /// Güncelleme denetimi ve onay.
    UpdateCheck {
        /// Denetim durumu.
        status: UpdateStatus,
        /// Denetim sonucu.
        check: Option<UpdateCheck>,
        /// Hata mesajı.
        error: Option<String>,
    },
    /// Güncelleme onayı.
    UpdateConfirm {
        /// Mevcut sürüm.
        current: Version,
        /// Yeni sürüm.
        latest: Version,
        /// Yayın kaydı.
        release: GitHubRelease,
    },
    /// Kurulu mağaza uygulaması için eylem menüsü (kaldır / güncelleme denetle).
    StoreInstalledMenu {
        /// Mağaza kimliği.
        id: String,
        /// Görünen ad.
        name: String,
        /// Seçili satır: 0 = Kaldır, 1 = Güncelleme denetle.
        index: usize,
    },
    /// Kurulu olmayan manuel / trust-D mağaza kaydı: yapılandırılmış
    /// kurulum seçenekleri (Bun / brew / curl / kaynak). Nova komut
    /// çalıştırmaz; uzun `install_notes` durum satırına dökülmez.
    StoreManualMenu {
        /// Mağaza kimliği.
        id: String,
        /// Görünen ad.
        name: String,
        /// Seçili satır.
        index: usize,
        /// Ayrıştırılmış seçenekler.
        options: Vec<crate::store::manual_options::ManualInstallOption>,
    },
    /// Manuel seçenekten seçilen tek komutun okunabilir gösterimi.
    StoreManualCommand {
        /// Mağaza kimliği (Esc → menüye dönüş).
        id: String,
        /// Görünen ad.
        name: String,
        /// Seçenek etiketi.
        label: String,
        /// Upstream komut (Nova çalıştırmaz).
        command: String,
        /// Varsa kaynak / belge URL’si.
        source_url: Option<String>,
    },
    /// Kurulu AI aracı için aksiyon menüsü (Mağaza kurulu menüsü / onay
    /// modalı boyut ve görsel dilinde ortalanmış popup).
    ToolActionsMenu {
        /// Katalog araç kimliği.
        tool_id: String,
        /// Görünen ad.
        name: String,
        /// Seçili aksiyon satırı.
        index: usize,
    },
    /// Pratik modu: bir komutun alıştırmasını geçici deneme klasöründe yap.
    Practice(Box<PracticeSession>),
    /// Kopya kâğıdı: seçilen komutları Markdown / PDF olarak dışa aktar.
    CheatSheet {
        /// Son dışa aktarma sonucu (dosya yolu ya da hata).
        message: Option<String>,
    },
    /// Hazır araç takımları (mağaza profilleri): seç → eksikleri tek onayla kur.
    StoreProfiles {
        /// Seçili satır.
        index: usize,
    },
    /// Güncelleme merkezi: kurulu uygulamaların bekleyen güncellemeleri.
    Updates {
        /// Seçili satır.
        index: usize,
    },
    /// İlk açılış: “Terminale ne kadar alışkınsın?” seviye seçimi.
    Onboarding {
        /// Seçili seçenek (0 yeni, 1 biraz, 2 her gün).
        index: usize,
    },
    /// Arka plan kurulum / güncelleme ilerlemesi (cargo spam yok; TUI içinde).
    JobProgress {
        /// İş türü.
        kind: JobKind,
        /// Modal başlığı.
        title: String,
        /// Çalışan komut (gösterim).
        command: String,
        /// Faz etiketi (Derleniyor / İndiriliyor…).
        phase: String,
        /// Kısa durum satırı.
        status_line: String,
        /// Kaydırılabilir iş günlüğü.
        log: Vec<String>,
        /// Günlük kaydırma (alttan yukarı satır sayısı).
        log_scroll: u16,
        /// Spinner karesi.
        spinner: u8,
        /// Bittiğinde `Ok(özet)` / `Err(mesaj)`; `None` = sürüyor.
        done: Option<Result<String, String>>,
    },
}

/// Güncelleme denetim durumu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    /// Henüz denetim yapılmadı.
    Idle,
    /// Denetim devam ediyor.
    Checking,
    /// Denetim tamamlandı.
    Done,
}

impl Modal {
    /// Modal açık mı?
    pub fn is_open(&self) -> bool {
        !matches!(self, Modal::None)
    }

    /// Ana ekran tuşlarının engellenip engellenmeyeceği.
    pub fn blocks_main_keys(&self) -> bool {
        self.is_open()
    }

    /// Fare tekerleği bu pencerede ↑/↓ tuşu olarak işlenir mi?
    ///
    /// Yalnızca ↑↓'nin liste ya da günlük gezintisi olduğu pencerelerde.
    /// Formlarda ↑↓ alan değiştirir; tekerlek odağı kaydırmasın. Onay
    /// penceresi ve öbürleri tekerleği yoksayar.
    pub fn wheel_navigates(&self) -> bool {
        matches!(
            self,
            Modal::ProjectPicker { .. }
                | Modal::ChecklistTargetPicker { .. }
                | Modal::History
                | Modal::Palette { .. }
                | Modal::Updates { .. }
                | Modal::StoreProfiles { .. }
                | Modal::StoreInstalledMenu { .. }
                | Modal::StoreManualMenu { .. }
                | Modal::ToolActionsMenu { .. }
                | Modal::Onboarding { .. }
                | Modal::FilePicker { .. }
                | Modal::JobProgress { .. }
        )
    }

    /// Seçili satıra tık, satırı açar mı (Enter)?
    ///
    /// Listelerde evet: tıkla seç, yeniden tıkla aç. Formlarda hayır:
    /// Enter formu gönderir, tık yalnızca alana odaklanır.
    pub fn click_opens_selected(&self) -> bool {
        !matches!(self, Modal::ToolForm(_) | Modal::Settings { .. })
    }
}

/// Açık pratik oturumu.
#[derive(Debug, Clone, PartialEq)]
pub struct PracticeSession {
    /// Banka komut kimliği.
    pub command_id: String,
    /// Alıştırma sırası (`CommandEntry.practice`).
    pub index: usize,
    /// Geçici deneme klasörü.
    pub sandbox: std::path::PathBuf,
    /// İpucu açık mı?
    pub show_hint: bool,
    /// Çözüm açık mı?
    pub show_solution: bool,
    /// Son kontrol sonucu (`None` = henüz denetlenmedi).
    pub result: Option<bool>,
    /// Bu oturumda geçilen alıştırmalar.
    pub passed: Vec<usize>,
}
