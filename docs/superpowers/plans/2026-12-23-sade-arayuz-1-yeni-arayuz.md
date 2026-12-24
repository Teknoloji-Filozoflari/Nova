# Sade arayüz, birinci aşama: uygulama planı

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Nova altı satırlık bir ana ekranla açılsın; uygulamalar, Mağaza, komutlar ve Nova ayarları aynı satır düzeniyle gezilsin, yazınca hepsi birlikte aransın.

**Architecture:** `app::pages` bir sayfa yığını tutar ve `App` durumundan `Page` (başlık, metin, satırlar) kurar; `ui::pages` onu çizer ve tıklanan satırı bulur. Kurma, güncelleme, pratik ve kayıt bugünkü `App` işlevleriyle yapılır. Klasik ekran `View::Classic` olarak kalır.

**Tech Stack:** Rust 1.88, ratatui 0.30, crossterm 0.29; `rustix` 1.1 (`fs`) doğrudan bağımlılık olur, ağaçta zaten var.

**Spec:** `docs/superpowers/specs/2026-12-23-sade-arayuz-ve-sunucu-rehberi-design.md`

## Global Constraints

- Üstte sekme, düğme, kutu, logo ya da simge yok.
- Kabuk yok: program ve argümanlar `Command`'a ayrı geçirilir.
- `catalog` ve `content` ratatui/crossterm bilmez; `ui` yalnızca çizer.
- `assets/commands/` ve `assets/store/` değiştirilmez.
- Her yeni `Msg` anahtarı yedi dil dosyasında da bulunur.
- Asgari Rust 1.88; yeni üçüncü taraf paket yok.
- Testler ağa çıkmaz, gerçek terminal ya da süreç başlatmaz.
- Her görevin sonunda `cargo fmt --check`, `cargo clippy --locked --all-targets --all-features -- -D warnings`, `cargo test --locked` geçer.

## Review Focus

1. Basılı tutulan ya da çift basılan Enter: sayfa açılır, iş başlamaz (Görev 4).
2. 1×1'den 200×60'a her pencere boyutu ve çalışırken boyut değişimi: çökme yok, seçili satır görünür (Görev 3, 12).
3. Kiril, Türkçe ve geniş (iki hücrelik) harfli ad ve sorgu: hizalama ve arama bozulmaz (Görev 3, 9).
4. Uzaktan yenilenen katalogda sade metni olmayan ya da kimliği değişen kayıt: katalogdaki açıklamasıyla görünür (Görev 2).
5. Paket aracı olmayan yeni sunucu ve paket yöneticisi tanınmayan dağıtım: var olmayan komut önerilmez (Görev 6).

## Dosyalar

| Dosya | Sorumluluk |
|---|---|
| `src/machine.rs` | Sistem, ad, sunucu/masaüstü; işlemci, bellek, disk |
| `src/content/mod.rs`, `src/content/{store,commands}.rs` | Gömülü sade metinler |
| `assets/content/{store,commands}.toml` | Metinlerin kendisi |
| `src/clipboard.rs` | Kopyalama |
| `src/app/pages/mod.rs` | `Page`, `Row`, `Block`, `Action`, `PageId`; `App::page` |
| `src/app/pages/nav.rs` | Sayfa yığını, imleç, sorgu |
| `src/app/pages/input.rs` | Tuş, fare, `Action` uygulama |
| `src/app/pages/{home,apps,store,commands,nova}.rs` | Sayfaları kurar |
| `src/app/pages/search.rs` | Ortak arama |
| `src/app/open_here.rs` | Programı aynı terminalde çalıştırma |
| `src/ui/pages.rs` | Çizim, tıklama alanı |
| `tests/pages_test.rs` | Dışarıdan: tuşla gez, ekranı oku |

---

### Task 1: Makineyi tanı ve ölç

**Files:** Create `src/machine.rs`; Modify `src/lib.rs`, `Cargo.toml` (unix için `rustix`); Test: aynı dosyada birim test.

**Interfaces — Produces:**
```rust
pub enum System { Debian, Ubuntu, Fedora, Arch, OpenSuse, Linux, MacOs, Windows, Android }
impl System { pub fn id(self) -> &'static str; pub fn parse(id: &str) -> Option<Self>; pub fn is_linux(self) -> bool; pub fn bank_os(self) -> &'static str; pub fn uses_apt(self) -> bool }
pub enum Role { Server, Desktop }
pub struct Machine { pub system: System, pub name: String, pub role: Role }
pub struct Signs { pub os: &'static str, pub termux: bool, pub wsl: bool, pub desktop_sessions: bool }
impl Machine { pub fn detect() -> Self; pub fn from_parts(os_release: Option<&str>, signs: Signs) -> Self }
pub struct Readings { pub cpu: Option<u8>, pub memory: Option<(u64, u64)>, pub disk: Option<(u64, u64)> }
pub struct Meter { /* … */ } impl Meter { pub fn tick(&mut self, now: Instant); pub fn readings(&self) -> &Readings }
```

- [ ] Testler: Debian 13 `os-release` + oturum yok → `Debian`, `"Debian 13"`, `Server`; aynısı + oturum → `Desktop`; Fedora 43 → `"Fedora 43"`; Mint → `Ubuntu` ve adı "Linux Mint 22"; tanınmayan → `Linux` ve kendi adı; Termux → `Android`; WSL → `Desktop`; dosya yok → `Linux`, "Linux".
- [ ] Testler: `/proc/stat` iki örneğinden yüzde, `/proc/meminfo`'dan (toplam − kullanılabilir, toplam); bozuk metin `None`.
- [ ] Yaz, geçir, commit.

### Task 2: Sade metinler

**Files:** Create `assets/content/store.toml`, `assets/content/commands.toml`, `src/content/{mod,store,commands}.rs`; Modify `src/lib.rs`.

**Interfaces — Produces** (`Text` = `commands::LocalizedString`, `pick(lang)`):
```rust
pub fn store() -> &'static StoreText;      // OnceLock
pub fn commands() -> &'static CommandText;
impl StoreText { pub fn app(&self, id: &str) -> Option<&Text>; pub fn kind(&self, category: &str) -> Option<&Text>; pub fn kinds(&self, role: Role) -> &[String]; pub fn suggested(&self, role: Role) -> &[String]; pub fn set(&self, id: &str) -> Option<&Text>; pub fn sets_first(&self, role: Role) -> &[String] }
impl CommandText { pub fn command(&self, id: &str) -> Option<&Text>; pub fn groups(&self) -> &[Group]; pub fn job(&self, task_id: &str) -> Option<&Text>; pub fn job_groups(&self) -> &[JobGroup]; pub fn lessons(&self) -> &[Lesson]; pub fn common(&self, system: System) -> &[Common] }
pub struct Group { pub id: String, pub title: Text, pub first: Vec<String> }
pub struct Lesson { pub topic: String, pub question: Text }
pub struct Common { pub title: Text, pub command: String }
```

- [ ] Testler: her uygulama, tür, set, komut, iş ve ders kimliği gömülü katalogda var; `STORE_CATEGORIES`'in tamamı iki sırada da birer kez geçer; bankadaki her grup `groups` içinde; hiçbir sade açıklama 46 karakteri geçmez, nokta ile bitmez, boş değildir.
- [ ] Taslaktaki metinleri kimliğe çevirip TOML'a yaz (betik depoya girmez), geçir, commit.

### Task 3: Sayfa modeli ve çizici

**Files:** Create `src/app/pages/{mod,nav,home}.rs`, `src/ui/pages.rs`, `tests/pages_test.rs`; Modify `src/app/mod.rs` (`view`, `nav`, `machine`, `meter`), `src/ui/mod.rs`, `src/ui/theme.rs`.

**Interfaces — Produces:**
```rust
pub enum View { Classic, Pages }                       // App::new → Classic
pub enum Tone { Text, Dim, Bright, Accent, Good, Warn, Code }
pub enum Block { Title(String), Para(String, Tone), Fact { label: String, mark: Option<Mark>, value: String, tone: Tone }, Command(String), Done(String), Pair { name: String, width: usize, note: String, mark: Option<Mark>, tone: Tone }, Raw(String, Tone), Gap }
pub enum Mark { Done, Warn, Number(usize) }
pub enum Kind { Setting, App, Command, Topic, Nova, Other }
pub struct Row { pub title: String, pub note: String, pub note_tone: Tone, pub count: Option<usize>, pub names: Vec<String>, pub mark: Option<Mark>, pub detail: Vec<Block>, pub action: Action, pub info: Option<Action>, pub verb: Msg }
pub enum Item { Heading(String), Row(Box<Row>) }
pub struct Page { pub path: String, pub title: String, pub subtitle: String, pub text: Vec<Block>, pub items: Vec<Item>, pub progress: Option<(usize, usize)>, pub numbered: bool, pub detail_rows: Option<u16>, pub reading: bool, pub results: Option<usize>, pub busy: bool }
impl App { pub fn page(&self) -> Page; pub fn preview(&self, row: &Row) -> Vec<Block>; pub fn show_pages(&mut self) }
impl Nav { pub fn current(&self) -> &PageId; pub fn open(&mut self, page: PageId); pub fn back(&mut self) -> bool; pub fn cursor(&self) -> usize; pub fn move_by(&mut self, delta: isize, len: usize) }
// ui::pages
pub fn draw(f: &mut Frame, app: &App);
pub enum Hit { Row(usize), System }
pub fn hit(app: &App, area: Rect, x: u16, y: u16) -> Option<Hit>;
```
`ThemePalette`'e `select_bg`, `bright`, `line` eklenir; dokuz temada da değer verilir.

- [ ] Testler (80×24, 120×32, 44×34): ana ekranda `nova@debian`, başlık, satırlar, tuş satırı; `┌ │ ┐` kutu çizgisi yok (geniş pencerede yalnızca tek `│` sütunu); seçili satırda `▌`; dar pencerede not sütunu yok, açıklamada var; sütunlar iki hücrelik harfte hizalı; `hit` her görünen satır için çizilen satırı verir; 1×1…200×60 boyutlarında çökmez ve yeterli yükseklikte seçili satır görünür.
- [ ] Yaz, geçir, commit.

### Task 4: Tuş ve fare

**Files:** Create `src/app/pages/input.rs`; Modify `src/app/input.rs`, `src/app/mod.rs`, `src/main.rs`.

**Interfaces — Produces:** `App::handle_page_key(&mut self, key: KeyEvent)`, `App::run_action(&mut self, action: Action)`, `App::notice(&mut self, text: String)`; ileti 6 saniye sonra ya da sonraki tuşta silinir. `App.now: fn() -> Instant` testte sabitlenir.

- [ ] Testler: ↑ ilk satırdan sona geçer; imleç sayfa başına hatırlanır; harf aramayı açar, Esc sırası (tek tür → sorgu → geri → başka sistem → iki Esc çıkış); Backspace; `?`; Ctrl+C çıkar; sayfa açıldıktan 350 ms içinde ya da öncekinden 350 ms içinde gelen Enter iş başlatan satırı çalıştırmaz ama sayfa açan satırı çalıştırır; pencere açıkken tuş pencereye gider; fare satırı açar, dar ekranda ilk tıklama seçer, tekerlek gezer.
- [ ] `main` yeni görünümle açılır; `prefs.classic_view` doğruysa klasikle. Onboarding sorusu yalnızca klasikte.
- [ ] Yaz, geçir, commit.

### Task 5: Uygulamalarım ve aynı pencerede açma

**Files:** Create `src/app/open_here.rs`, `src/app/pages/apps.rs`; Modify `src/app/mod.rs` (`run`), `src/app/tools_tab.rs`, `src/launcher/mod.rs`.

**Interfaces — Produces:**
```rust
// launcher
pub struct Command_ { pub program: PathBuf, pub args: Vec<OsString>, pub cwd: PathBuf }
pub fn prepare(entry: &CatalogEntry, home: &Path, options: &LaunchOptions) -> Result<Prepared, NovaError>;
// app
pub enum Way { Here, Adapter }                     // Nova Desktop ya da seçili terminal → Adapter
pub struct HereRun { pub title: String, pub steps: Vec<Prepared>, pub pause: Pause, pub after: After }
pub enum Pause { WhenShortOrFailed, Always }
impl App { pub fn run_pending_here(&mut self, terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<(), NovaError> }
```

- [ ] Testler: tercih yoksa `Way::Here`; Nova Desktop ya da `preferred_terminal` varsa `Adapter`; satır basan araçta Enter komut sayfasına gider; etkileşimli araçta `pending_here` dolar ve geçmişe yazılır; favoriler ve son açılanlar üstte, tekrar yok; eylemli araçta (claude) eylemler satır olur; hiç araç yoksa sayfa Mağaza'yı gösterir; `needs_pause(1 sn, 0) == true`, `needs_pause(5 sn, 0) == false`, `needs_pause(5 sn, 1) == true`.
- [ ] Yaz, geçir, commit.

### Task 6: Mağaza

**Files:** Create `src/app/pages/store.rs`; Modify `src/store/host.rs`, `src/store/mod.rs` (`InstallMethod::Go`), `src/detection/mod.rs` (`~/go/bin`), `src/app/store_jobs.rs`.

**Interfaces — Produces:**
```rust
pub enum InstallWay { Archive, Steps(Vec<InstallPlan>), Manual }
pub fn install_way(entry: &StoreEntry, tools: &HostTools, system: System, arch: Option<CpuArch>) -> InstallWay;
pub fn tools_of(system: System) -> HostTools;      // başka sisteme bakarken
```

- [ ] Testler: Debian'da apt notu olan `htop` tek adım; yalnızca cargo'su olan uygulama cargo yokken `sudo apt install -y cargo` + kendi komutu, cargo varken tek adım; Fedora'da `golang`, Debian'da `golang-go`; tanınmayan dağıtımda araç yoksa `Manual`; arşiv kaydı `Archive`; go komutu `go install yol@sürüm` dışında reddedilir.
- [ ] Testler: tür sayıları toplamı 768; tür sayfası kurulum sayısına göre, elle kurulanlar sonda; uygulama sayfasında tam komut görünür ve "Kur" satırı `InstallApp`; kurulu uygulamada Aç/Güncelle/Kaldır; set sayfası eksik sayısını yazar; benzerler aynı türden.
- [ ] Yaz, geçir, commit.

### Task 7: Komutlar

**Files:** Create `src/app/pages/commands.rs`; Modify `src/app/learn.rs` (`open_practice_for(id)`, `toggle_cheat_sheet(id)`), `src/ui/guide_detail.rs` (konu metni sayfada da kullanılsın).

- [ ] Testler: Debian'da `dnf` listede yok, Fedora'da `apt` yok; her komut tam bir grupta; komut sayfasında örnek satırı kopyalar, tehlikeli komut uyarı taşır; ders sırası dokuz; konu sayfası metni kaydırılır; alıştırma satırı pratik penceresini açar; kopya kâğıdına ekle/çıkar satırın adını değiştirir.
- [ ] Yaz, geçir, commit.

### Task 8: Nova'nın kendi ayarları ve sistem

**Files:** Create `src/app/pages/nova.rs`; Modify `src/config/state.rs` (`Prefs.classic_view: bool`, `Prefs.machine_role: Option<String>`).

- [ ] Testler: tema ve dil sayfasında geçerli olan ✓; Enter uygular ve kaydeder; "Başka sistemin listeleri" Windows'u seçince komut listesi ve istem satırı değişir, kurma satırı yerine kopyalama gelir; rol değişimi kaydedilir ve Mağaza sırasını değiştirir; eski görünüm seçilir ve hatırlanır; klasikteki Ayarlar'dan dönülür.
- [ ] Yaz, geçir, commit.

### Task 9: Ortak arama

**Files:** Create `src/app/pages/search.rs`.

**Interfaces — Produces:** `App::search_rows(&self, query: &str) -> Vec<(Kind, Row)>`; dizin (dil, sistem, katalog boyu ve sürümü) değişince yeniden kurulur.

- [ ] Testler (Debian): "disk dolu" → `df` ya da `ncdu` ilk üçte; "güvenlik duvarı" → ilk komut `ufw`, `shred` yok; "dosya bul" → `find`; "htop" → uygulama grubu ilk; "şifre"/"parola" aynı sonuçlar; "SİSTEM" = "sistem"; Kiril sorgu çökmez; eşleşme yoksa öneri metni; "3 sonuç daha" grubu açar; "Get-Process" Windows'a ait olduğu yazılarak gelir. Bütün sorgular 50 ms altında (hata ayıklama derlemesinde).
- [ ] Yaz, geçir, commit.

### Task 10: Pencereler sayfa düzeninde, kopyalama

**Files:** Create `src/clipboard.rs`; Modify `src/ui/modal.rs`.

**Interfaces — Produces:** `clipboard::copy(text: &str) -> Copied`, `enum Copied { Sure, Sent }`, `fn osc52(text: &str) -> String`.

- [ ] Testler: `osc52("ls")` = `"\x1b]52;c;bHM=\x07"`; yeni görünümde açılan her pencerede kutu çizgisi yok, başlık ve tuşlar görünür, fare satırı doğru öğeyi bulur; kurulum ilerlemesi sayfa olarak çizilir, bitince Enter uygulama sayfasına döner.
- [ ] Yaz, geçir, commit.

### Task 11: Yedi dil ve belgeler

**Files:** Modify `assets/i18n/*.toml`, `README.md`, `ARCHITECTURE.md`, `assets/man/nova.1`, `tools/capture_screens.rs`, `docs/screenshots/`.

- [ ] Testler: her dilde her sayfa çizilir; İngilizcede sayfa çatısında Türkçe harfli metin kalmaz.
- [ ] Yaz, geçir, commit.

### Task 12: Dayanıklılık

- [ ] Test: sabit tohumlu 20.000 tuş, rastgele boyutlarda; çökme yok, seçim listede, her sayfadan Esc ile ana ekrana dönülür.
- [ ] Gerçek ikili 80×24 ve 120×32 PTY'de, Debian ve Fedora kaplarında açılıp gezilir; görüntüler alınır.
- [ ] Boşta işlemci kullanımı klasik ekranla karşılaştırılır.
