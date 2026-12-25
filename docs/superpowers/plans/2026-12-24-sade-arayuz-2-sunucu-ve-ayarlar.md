# Sade arayüz, ikinci aşama: sunucu ve ayarlar

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Yeni kurulmuş bir Debian, Ubuntu ya da Fedora'da Nova'yı açan kişi sunucusunu on adımda kursun ve korusun, makinesinin ayarlarını o anki durumlarıyla görüp değiştirsin, bozulan bir şeye nereden bakacağını bulsun.

**Architecture:** İçerik `assets/content/settings.toml`'da durur, `content::settings` çözer. `settings` modülü makineye bakar (`Seen`), bir işin durumunu söyler (`state`) ve çalışacak adımları kurar (`plan`); üçü de `App`'i bilmez. Adımlar Mağaza'nın iş yürütücüsünde (`app::work`) çalışır; yeni sayfalar `app::pages` içindedir.

**Tech Stack:** Rust 1.88, ratatui 0.30, serde + toml, `rustix` (var). Yeni bağımlılık yok.

**Spec:** `docs/superpowers/specs/2026-12-23-sade-arayuz-ve-sunucu-rehberi-design.md` (aşama 2)

## Global Constraints

- Üstte sekme, düğme, kutu, logo ya da simge yok.
- Kabuk yok: içerikteki komut `command_line::split` ile bölünür, yer tutucular bölündükten **sonra** dolar, program ve argümanlar `Command`'a ayrı geçer.
- Kullanıcının görmediği komut çalışmaz; parolayı `sudo` ya da `su` sorar, Nova görmez ve tutmaz.
- `catalog`, `content` ve `settings` ratatui/crossterm bilmez; `ui` yalnızca çizer.
- `assets/commands/` ve `assets/store/` değiştirilmez.
- Ayar ve onarım metinleri Türkçe + İngilizce; her yeni `Msg` anahtarı yedi dilde.
- Asgari Rust 1.88; yeni üçüncü taraf paket yok.
- Testler ağa çıkmaz, gerçek terminal, `sudo` ya da makinenin kendi ayarlarına bakan süreç başlatmaz.
- Klasik görünüm değişmez.
- Her görevin sonunda `cargo fmt --check`, `cargo clippy --locked --all-targets --all-features -- -D warnings`, `cargo test --locked` geçer.

## Review Focus

1. Debian kurulurken root parolası verildi: `sudo` yok, kullanıcı yönetici değil. "Uygula" yerine "Nova'yı root olarak aç" gelir; hiçbir ayar "sudo bulunamadı" ile bitmez (Görev 6).
2. SSH 22'den başka ya da birden çok kapıda: duvar açılmadan önce dinlenen her SSH kapısına izin verilir (Görev 3).
3. Barındırıcının makinesi: yalnızca root ve anahtarı var, `50-cloud-init.conf` parolayı açık tutuyor. Parolayı kapatma, anahtarı olan bir yönetici hesabı yokken önerilmez ve "Uygula" satırı çıkmaz (Görev 5).
4. Komutlar başarıyla bitti ama durum değişmedi (`Include` satırı yok, ayarı başka dosya eziyor): "tamam" yazılmaz, durum yazılır (Görev 4).
5. Üzerinde site çalışan makinede duvar açılıyor: dışarıdan kapanacak kapılar uygulamadan önce yazılır (Görev 5).

## Denenmiş davranışlar

Kararlar kaplarda denendi (Ubuntu 24.04 ve 26.04, Debian 13, Fedora 43, Amazon Linux 2023'te firewalld):

- `ssh -o PreferredAuthentications=none … localhost` root olmadan "Permission denied (publickey,password)." der; parola girişi böyle okunur. OpenSSH 10 arka arkaya on altıncı sorudan sonra adresi bir süre keser: bakış başına bir soru, bakışlar arası en az 10 saniye.
- `/etc/ssh/sshd_config.d/00-nova.conf`, `50-cloud-init.conf`'un önüne geçer. `sshd -t`, `/run/sshd` yoksa 255 döner (Ubuntu'da soket beklerken servis kapalıdır).
- `ufw --force enable` ve `firewalld` açılırken açık SSH oturumu kopmaz. `firewall-offline-cmd` duvar kapalıyken izin yazar.
- fail2ban, yeni başlamışken yeniden başlatılırsa 90 saniye takılır: ayar dosyası paketten önce yazılır.
- `sudo timedatectl set-timezone` ve `hostnamectl set-hostname` yanlış değerde 1 döner. Debian'da yeni ad `/etc/hosts`'a yazılmazsa `sudo` her seferinde uyarır.
- `su --shell /yol/nova root` Nova'yı kabuksuz root olarak açar; `$SHELL` Nova olur.
- dnf5 root olmayan için root'un önbelleğini kopyalar; `dnf -q -C check-upgrade` 100 = güncelleme var, 0 = yok, 1 = önbellek yok.

## Dosyalar

| Dosya | Sorumluluk |
|---|---|
| `assets/content/settings.toml` | İşler, klasörler, listeler, sözlük (tr + en) |
| `src/content/settings.rs` | İçeriğin çözülmesi ve kuralları |
| `src/settings/mod.rs` | `Family`; ortak türler |
| `src/settings/seen.rs` | Makineye bakış: `Eyes`, `Seen`, `look` |
| `src/settings/state.rs` | İşin durumu: `state` |
| `src/settings/plan.rs` | Çalışacak adımlar: `plan` |
| `src/settings/files.rs` | Root dosyası ve `authorized_keys` yazma |
| `src/store/step.rs`, `src/app/work.rs` | Yeni adım ve iş türleri |
| `src/app/setup.rs` | Bakışı başlatma, uygulama, atlama, yanıtlar, root olarak açma |
| `src/app/pages/setting.rs` | Ayar klasörü, ayar sayfası, sonucu |
| `src/app/pages/setup.rs` | Kurulum, onarım ve kontrol listeleri, ana ekran önerileri |
| `src/app/pages/answer.rs` | Soru sayfaları |

---

### Task 1: İçerik

**Files:** Create `assets/content/settings.toml`, `src/content/settings.rs`; Modify `src/content/mod.rs`. Test: aynı dosyada.

**Interfaces — Produces:**
```rust
pub fn settings() -> &'static Settings;                         // content::settings()
pub struct Settings { pub setup: Vec<String>, pub desktop: Vec<String>, pub repairs: Vec<String>, pub checks: Vec<String>, pub folders: Vec<Folder>, words, tasks }
impl Settings { pub fn task(&self, id: &str) -> Option<&Task>; pub fn tasks(&self) -> &[Task]; pub fn word(&self, id: &str) -> Option<&Word> }
pub struct Folder { pub id: String, pub title: Text, pub note: Text, pub tasks: Vec<String> }
pub struct Word { pub name: Text, pub means: Text }
pub enum Risk { Low, Medium }
pub enum Ask { User, Admin, Zone, Name, Port, Service, Place, Key }
pub struct Question { pub title: Text, pub text: Text, pub wrong: Text }
pub struct Task { pub id: String, pub title: Text, pub why: Text, pub words: String, pub minutes: u8, pub risk: Option<Risk>, pub guard: Option<Text>, pub undo_text: Option<Text>, pub need: Option<String>, pub need_why: Option<Text>, pub word: Option<String>, pub lock: bool, pub terminal: bool, pub ask: Option<Ask>, pub question: Option<Question>, pub parts: Vec<String>, pub urgent: Option<Text>, pub read: Option<Text>, pub fine: Option<Text>, pub fix: Vec<String>, pub states: BTreeMap<String, Text>, pub apt/dnf/any: Option<Way>, pub own: Option<Own> }
impl Task { pub fn looks_only(&self) -> bool /* risk yok */; pub fn way(&self, family: Family) -> Option<&Way>; }
pub struct Way { pub run: Vec<Line>, pub undo: Vec<Line> }
pub struct Line { pub run: Option<String>, pub file: Option<String>, pub lines: Vec<String>, pub unless: Option<String>, pub when: Option<String>, pub view: bool, pub only: Vec<String>, pub fail: Option<Text>, pub empty: Option<Text>, pub fine: Vec<i32> }   // TOML'da düz yazı da olur
pub struct Own { pub unix: Vec<String>, pub windows: Vec<String> }  // kendi bilgisayarında; yalnızca kopyalanır
pub enum Family { Apt, Dnf, Any }                              // settings::Family
```

İçerik: taslaktaki 10 adım, 6 klasör, 6 onarım, masaüstü listesi aynı sözlerle; ekler: `sshkur` (SSH sunucusunu kur), `yenidenbaslat` (Makineyi yeniden başlat), `saatdilimi` ve `makineadi` (8. adımın parçaları), on kontrol (`k-hesap`, `k-guncelleme`, `k-ssh`, `k-duvar`, `k-sudo`, `k-docker`, `k-web`, `k-dns`, `k-yedek`, `k-gunluk`).

- [ ] Testler: dosya çözülür (`parse` boş dönmez); setup 10, repairs 6, checks 10, folders 6 öğe; her kimlik (klasör, liste, `need`, `parts`, `fix`, `word`) bulunur ve iş kimlikleri tekildir; her metnin tr ve en'i dolu; başlık ≤34, durum ≤46, `why` ≤160 karakter; başlık ve durum nokta ile bitmez, `why`/`guard`/`read` biter.
- [ ] Testler: her komut `command_line::split`'ten geçer; `sudo`'dan sonraki ilk söz ya da ilk söz `sh`, `bash`, `su`, `env` değildir; `curl`/`wget` yoktur; arka planda çalışan `apt install|upgrade|autoremove` ve `dnf install|upgrade|autoremove` satırında `-y` vardır; değiştiren her işin `undo`'su ya da `undo_text`'i vardır; yalnızca bakan işin `undo`'su yoktur, `read`'i vardır; yer tutucular yalnızca `{user} {group} {port} {ssh_port} {service} {zone} {name} {place} {address} {ssh_args} {here}`; `lock` olanlar tam olarak `parola` ve `duvar`.
- [ ] İçeriği ve çözücüyü yaz, geçir, commit.

### Task 2: Makineye bakış

**Files:** Create `src/settings/{mod,seen}.rs`; Modify `src/lib.rs`, `src/progress.rs` ya da `src/process.rs` (süre sınırlı çalıştırma). Test: aynı dosyada, sahte `Eyes` ile.

**Interfaces — Produces:**
```rust
pub trait Eyes { fn run(&self, argv: &[&str]) -> Option<Answer>; fn read(&self, path: &str) -> Option<String>; fn files(&self, dir: &str) -> Vec<FileSeen>; fn has(&self, program: &str) -> bool; fn env(&self, name: &str) -> Option<String>; fn root(&self) -> bool; fn now(&self) -> u64 }
pub struct Answer { pub code: i32, pub out: String, pub err: String }
pub struct FileSeen { pub name: String, pub size: u64, pub changed: u64 }
pub struct Real;                                                // gerçek makine; komut 20 saniyede kesilir
pub struct Person { pub name: String, pub home: String, pub admin: bool, pub keys: Option<usize> }
pub enum Wall { Off, Ufw, Firewalld, Other }
pub struct Ssh { pub installed: bool, pub active: bool, pub ports: Vec<u16>, pub methods: Option<Vec<String>> }
pub struct Clock { pub on: bool, pub can: bool }
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Seen { pub family: Option<Family>, pub root: bool, pub me: String, pub user: Option<String>, pub people: Vec<Person>, pub root_keys: Option<usize>, pub rulers: Vec<String>, pub updates: Option<usize>, pub old_lists: bool, pub reboot: bool, pub ssh: Ssh, pub wall: Option<Wall>, pub open_ports: Vec<u16>, pub auto: Option<bool>, pub fail2ban: Option<bool>, pub zone: Option<String>, pub name: Option<String>, pub clock: Option<Clock>, pub failed: Option<Vec<String>>, pub disk: Option<u8>, pub unused: Option<usize>, pub cache: Option<u64>, pub journal: Option<u64>, pub trim: Option<bool>, pub ssd: bool, pub monitor: Option<String>, pub flathub: Option<bool>, pub docker: Option<usize>, pub web: Vec<String>, pub dns: Vec<String>, pub address: Option<String>, pub backup: Option<Backup> }
pub fn look(eyes: &dyn Eyes, family: Family) -> Seen;
pub fn count_keys(text: &str) -> usize;
pub fn services(eyes: &dyn Eyes) -> Vec<Service>;               // soru sayfası için
```

`user`: Nova root değilse kendisi; root ise `SUDO_USER`, yoksa yönetici olan ilk kişi, yoksa ilk kişi, yoksa `None`. Kişi: uid 1000–59999 ve kabuğu `nologin`/`false` olmayan.
`address`: `SSH_CONNECTION`'ın sunucu adresi; sunucu adresi özel ama bağlanan değilse bilinmez; SSH yoksa `ip -br address`'teki ilk genel/özel adres.
SSH kapıları: root ise `sshd -T`; değilse okunabilen `Port` satırları, `ssh.socket`'in `Listen`'i ve `SSH_CONNECTION`'ın kapısı; hiçbiri yoksa 22.

- [ ] Testler (kaplardan alınan gerçek çıktılarla): Ubuntu, Debian ve Fedora için `look`; `sudo` grubu / `wheel`; yalnızca root; `apt-get -s` sayımı (14); dnf 100/0/1; `Permission denied (publickey,gssapi-keyex,gssapi-with-mic,password).`; `Connection reset` → `methods: None`; ufw.conf açık/kapalı, firewalld etkin, `nftables.service` etkin; kapılar 22 + 2222; NAT arkasındaki adres `None`; yeni çekirdek → `reboot`; hiçbir komut yanıt vermezse her alan "bilinmiyor", çökme yok.
- [ ] Yaz, geçir, commit.

### Task 3: Durum ve adımlar

**Files:** Create `src/settings/{state,plan,files}.rs`; Modify `src/store/step.rs`, `src/store/way.rs` (`ready` → `pub(crate)`). Test: aynı dosyalarda.

**Interfaces — Consumes:** `Settings`, `Task`, `Line`, `Seen`. **Produces:**
```rust
pub enum Verdict { Good, Open, Urgent }
pub struct State { pub key: &'static str, pub verdict: Verdict, pub values: Vec<(&'static str, String)> }
pub fn state(id: &str, seen: &Seen, now: u64) -> Option<State>;
pub struct Plan { pub steps: Vec<Step>, pub undo: Vec<Step>, pub terminal: bool }
pub fn plan(task: &Task, family: Family, facts: &Facts, host: &InstallHost, has: &dyn Fn(&str) -> bool) -> Option<Plan>;
pub struct Facts { values: BTreeMap<&'static str, Vec<String>> }   // yer tutucular; çok değerli olan komutu çoğaltır
impl Facts { pub fn of(seen: &Seen, family: Family, answer: Option<(Ask, &str)>) -> Self }
// store::step
Step::Place(RootFile)      // önce geçici dosya, sonra `[sudo] install -b --backup=numbered -D -m 644`; aynıysa dokunmaz
Step::Keys(KeyFile)        // authorized_keys'e satır ekler; root ise sahibini düzeltir
pub struct RootFile { pub path: String, pub text: String, pub shown: Vec<String>, pub sudo: bool }
pub struct KeyFile { pub home: PathBuf, pub keys: Vec<String> }
// `Line::when`/`unless`: "program", "/yol", "user:AD"
```

- [ ] Testler: `state`'in verebileceği her anahtar içerikte vardır ve yer tutucuları doludur (bütün işler × örnek `Seen`'ler); hiç bilgi yokken `None` döner.
- [ ] Testler: `duvar` (apt) SSH kapıları 22 ve 2222 iken `ufw allow 22/tcp`, `ufw allow 2222/tcp`, sonra `ufw --force enable`; sshd yoksa izin satırı yok; (dnf) `firewall-offline-cmd --add-port=2222/tcp`, `systemctl enable --now firewalld`'den önce; `ufw` kuruluysa kurulum adımı yok; liste eskiyse başa `apt update` gelir; root iken hiçbir adımda `sudo` yok; `kullanici` hesap varken yalnızca `usermod`, yokken `useradd` + `passwd` (terminal ister); `parola`'nın dosyası üç satır ve `sshd -t`'den önce; yanıttaki boşluk ya da `;` tek argüman kalır.
- [ ] Testler: `Place` aynı içerikte dosyaya dokunmaz, farklıyken yedeğini bırakır (`install` geçici klasörde, `sudo`'suz); `Keys` klasörü 700, dosyayı 600 açar, var olan anahtarı ikinci kez yazmaz, son satırı yarım dosyaya yeni satırdan başlar.
- [ ] Yaz, geçir, commit.

### Task 4: Uygulama, geri alma ve bakma işi

**Files:** Create `src/app/setup.rs`; Modify `src/app/work.rs`, `src/app/mod.rs`, `src/config/state.rs`. Test: `src/app/tests/page_setup.rs`.

**Interfaces — Consumes:** `plan`, `state`, `look`. **Produces:**
```rust
Goal::{Apply, Undo, Look}
World { pub look: Arc<dyn Fn(Family) -> Seen + Send + Sync>, pub has: fn(&str) -> bool, … }
WorkItem { pub undo: Vec<Step>, pub rescue: Vec<Step>, … }      // rescue: kilit işinde bir adım olmazsa çalışır
impl App {
  pub(crate) fn seen(&self) -> Option<&Seen>;
  pub(crate) fn look_around(&mut self);                         // en az 10 sn arayla, arka planda
  pub(crate) fn poll_look(&mut self);
  pub(crate) fn apply_task(&mut self, id: &str);
  pub(crate) fn undo_task(&mut self, id: &str);
  pub(crate) fn check_task(&mut self, id: &str);                // yalnızca bakan iş
  pub(crate) fn task_state(&self, id: &str) -> Option<State>;
}
StateFile { pub skipped_steps: BTreeSet<String>, pub backup: Option<Backup> }
pub struct Backup { pub place: String, pub at: u64 }            // config::state
```

- [ ] Testler (sahte `run` ve `look`): adımlar sırayla çalışır, biri olmazsa durur; iş bitince makineye yeniden bakılır ve sonuç durumdan okunur; komutlar oldu ama durum değişmediyse sonuç iyi değildir ve durumu yazar; kilit işinde `sshd -t` olmazsa dosya geri alınır; `Goal::Look`'ta bir komut olmasa da ötekiler çalışır ve her birinin çıktısı kendi altındadır; `terminal` isteyen iş arka planda başlamaz; iş sürerken ikinci iş başlamaz; bakış 10 saniye dolmadan yinelenmez; bir sonraki bakış SSH'ı okuyamazsa eski yanıt korunur.
- [ ] Yaz, geçir, commit.

### Task 5: Ayar sayfaları

**Files:** Create `src/app/pages/setting.rs`; Modify `src/app/pages/{mod,nav,input,nova,work,search,home}.rs`, `src/ui/pages.rs` (dosya satırları). Test: `src/app/tests/page_setting.rs`.

**Interfaces — Produces:**
```rust
PageId::{SettingKind(String), Setting(String)}
Action::{Apply(String), Undo(String), Check(String), Entered(Option<String>)}
Block::File(String)                                             // "+ /yol"
impl App { pub(super) fn task_row(&self, id: &str, number: Option<usize>) -> Option<Row>; pub(super) fn setting_page(&self, id: &str) -> Page; pub(super) fn has_task(&self, id: &str) -> bool }
```
Ayarlar sayfası: altyazı "Konu seç. İçinde her ayarın şu anki durumu yazar.", klasörler, sonra "Nova’nın kendi ayarları". Ayar sayfası taslaktaki sırayla: başlık, neden; `şimdi`, `nerede`, `süre`/`etkisi`, `geri al`, sözlük, `dikkat`; dosya ve komutlar; satırlar "Uygula" / "Yeniden uygula" / "Çalıştır", "Komutları kopyala", "Geri al". Kopyada dosya `sudo tee … <<'EOF'` bloğudur.

- [ ] Testler: her klasör ve her iş sayfası Debian, Ubuntu, Fedora ve "öbür Linux"ta açılır, iki dilde boş metin ve dolmamış `{` yoktur; işi olmayan klasör görünmez; durum notu yeşil/sarı; Mac, Windows ve Android'de makine klasörü yoktur.
- [ ] Testler: anahtarsız `parola` sayfasında "Uygula" yok, ilk satır "Önce: SSH anahtarını ekle"; `duvar` sayfası kapanacak kapıları yazar (80, 443); başka sistemde yalnızca kopyalama vardır; sonuç sayfası: kilit işinde "Girebildim" ve "Giremedim, geri al", öbürlerinde "Geri al" ve "Listeye dön"; "güvenlik duvarı" araması ilk sırada ayarı getirir.
- [ ] Yaz, geçir, commit.

### Task 6: Kurulum listesi ve ana ekran

**Files:** Create `src/app/pages/setup.rs`; Modify `src/app/pages/{home,input,nav,mod,search}.rs`, `src/app/setup.rs`, `src/app/open_here.rs`. Test: `src/app/tests/page_setup.rs`.

**Interfaces — Produces:** `PageId::{Setup, Checks}`; `Action::{Skip(String), Unskip(String), AsRoot}`; `App::{setup_list(&self) -> &[String], passed(&self, id: &str) -> bool, next_step(&self, after: Option<&str>) -> Option<String>, open_as_root(&mut self, terminal)}`.

- [ ] Testler: numaralı on satır, biten ✓, acele sarı numara, ilerleme `4/10`; liste sıradaki adım seçili açılır; atlanan adım "atlandı" yazar ve geçmiş sayılır, atlama geri alınır, dosyada kalır; sonuçta "Sıradaki adım" sonraki geçilmemiş adıma gider; hepsi bitince "hepsi tamam".
- [ ] Testler: ana ekranda en çok iki öneri, adım sırasıyla; önce yapılması gereken varsa o önerilir; öneri yoksa başlık da yoktur; masaüstünde "Bilgisayarımı hazırla"; desteklenmeyen sistemde satır yok.
- [ ] Testler: `sudo` yokken ya da kullanıcı yönetici değilken "Nova’yı root olarak aç"; komutu `su --shell <nova> root`'tur, `XDG_*` aktarılmaz; `$SHELL` Nova'nın kendisiyse "kendi terminalimi aç" yolları `/bin/bash`'e düşer.
- [ ] Yaz, geçir, commit.

### Task 7: Soru sayfaları

**Files:** Create `src/app/pages/answer.rs`; Modify `src/app/pages/{nav,mod,input,setting}.rs`. Test: `src/app/tests/page_answer.rs`.

**Interfaces — Produces:** `PageId::Answer(String)` (iş kimliği; `asks()` doğru); `Action::Answer { task: String, value: String }`; `App.answers: BTreeMap<String, String>`; `fn checked(ask: Ask, text: &str) -> Result<String, ()>`.

Kurallar: kullanıcı adı `[a-z_][a-z0-9_-]{0,31}` ve makinede yok; makine adı parçaları 1–63, harf/rakam/tire, tire ile başlayıp bitmez, toplam ≤253; kapı 1–65535; yer `/` ile başlar; anahtar türü bilinen, ikinci alanı base64 ve kendi türüyle başlar; `-----BEGIN` ile başlayan yazı "bu gizli anahtar, kimseye verme" der.

- [ ] Testler: her kural için geçerli ve geçersiz örnekler; saat dilimleri yazdıkça süzülür ("istan" → Europe/Istanbul); servis listesinde hata verenler üstte; geçerli yanıt ayar sayfasını komutla açar; yanlış yanıtta Enter bir şey yapmaz ve nedeni yazar; root'un anahtarı yeni kullanıcıya tek satırla geçer; yer sistemle aynı diskteyse uyarı.
- [ ] Yaz, geçir, commit.

### Task 8: Onarım ve güvenlik kontrolü

**Files:** Modify `src/app/pages/{setup,setting,work,home,nav,mod,search}.rs`, içerik. Test: `src/app/tests/page_repair.rs`.

**Interfaces — Produces:** `PageId::Repairs`.

- [ ] Testler: altı sorun, açıklama = neden; `internet`'te ilk olmayan komutun `fail` metni sonuç olur, hepsi olduysa `fine`; `servisacilmiyor` önce servisi sorar; `sshgir` yalnızca kopyalanır; on kontrolün her birinin durumu vardır ve düzeltme satırları ilgili ayarı açar; ana ekranda "Bir şey bozuldu" en altta; komutu çalışmayacak kontrolde (Docker yok) "Çalıştır" yoktur.
- [ ] Yaz, geçir, commit.

### Task 9: Diller, belgeler, görseller

**Files:** Modify `assets/i18n/*.toml`, `README.md`, `ARCHITECTURE.md`, `CONTRIBUTING.md`, `assets/man/nova.1`, `tools/capture_screens.rs`, `docs/screenshots/*`.

- [ ] README ve ARCHITECTURE'da "sudo yalnızca Mağaza'da" sözü: onay verilen ayarlar için de; kabuk yok, önce gösterir. winutil ve linutil adlarıyla anılır.
- [ ] Yeni görseller: ana ekran, kurulum, ayar sayfası, onarım. Yedi dilde bütün yeni sayfalar 80×24 ve 44×34'te taşmadan çizilir (test).
- [ ] Geçir, commit.

### Task 10: Gerçek deneme ve son inceleme

- [ ] Kaplarda gerçek program: Ubuntu 24.04 ve 26.04'te on adım, Debian 13'te root parolalı makine, Fedora ailesinde duvar ve SSH; ikinci bir makineden girerek.
- [ ] Rastgele tuşlar yeni sayfalarla; bilerek bozma (yukarıdaki beş odak ve durum kuralları).
- [ ] Bütün dalın son incelemesi.
