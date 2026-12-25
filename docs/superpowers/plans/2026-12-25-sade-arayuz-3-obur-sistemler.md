# Sade arayüz 3: öbür sistemler — uygulama planı

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Nova Windows, macOS ve Android'de (Termux) de makinenin ayarlarını
göstersin, değiştirsin ve onarsın; Mağaza oralarda `winget` ve `pkg` ile
kursun; Linux için her dağıtımda çalışan tek dosya ve bir Android derlemesi
yayımlansın.

**Architecture:** `machine::Family` üç üye daha alır; `settings.toml` işleri
`windows`, `mac` ve `termux` adımları taşır. Makineye bakış her sistem için
kendi dosyasındadır ve aynı `Seen` değerini doldurur; durum, plan ve sayfalar
değişmeden işler. Mağaza'nın paket adları Nova-Store'dan gelen katalogda değil
`assets/content/packages.toml` dosyasında durur ve `way::options` içinde
katalogdakilere eklenir.

**Tech Stack:** Rust 2021 (MSRV 1.88), ratatui 0.30, crossterm 0.29, serde + toml, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-23-sade-arayuz-ve-sunucu-rehberi-design.md`

## Global Constraints

- Üstte sekme, düğme, kutu, logo ya da simge yok; yeni sayfa düzeni eklenmez.
- Komutlar kabuktan geçmez; program ve argümanlar ayrı verilir. PowerShell
  yalnızca `.exe` karşılığı olmayan işte ve içinde doldurulacak yer olmadan
  kullanılır.
- Kullanıcının görmediği hiçbir şey çalışmaz. Parolayı ya da izni sistem sorar.
- `catalog`, `content` ve `settings` ratatui'yi bilmez.
- `assets/commands/` ve `assets/store/` değişmez.
- Ayar ve onarım metinleri Türkçe ve İngilizce; yeni `Msg` anahtarları yedi
  dilde.
- MSRV 1.88; yeni üçüncü taraf paket yok.
- Testler ağa, gerçek terminale, `sudo`ya ya da makinenin kendi ayarlarına
  dokunmaz. CI'daki deneme bunun dışındadır: atılacak makinede çalışır ve
  `#[ignore]` ile işaretlidir.
- Debian ve Fedora sayfaları ve klasik görünüm değişmez.
- winutil'in kapsamlı "Windows'u hafiflet" işleri kapsam dışıdır.

## Review Focus

- Yönetici olmayan Windows kullanıcısı yönetici isteyen işi açar: komut
  çalışıp "Access is denied" ile bitmemeli; sayfa ne yapacağını söylemeli.
- Termux'ta hem `apt` hem `pkg` vardır: Mağaza `sudo apt` yazmamalı.
- Kayıt defterinde hiç yazılmamış ayar (değer yok) "bilinmiyor" değil,
  Windows'un varsayılanıdır.
- Homebrew ya da winget kurulu değilse güncelleme işi hata vermemeli,
  görünmemeli.
- Linux'tan "Windows'ta nasıl?" diye bakan kişi yolları (`HKCU\Software\…`)
  eksiksiz görmeli ve kopyalamalı.

---

### Task 1: CI gerçek Windows ve macOS'ta test etsin

**Files:** Modify `.github/workflows/ci.yml`; test kodunda gerekirse `cfg(unix)`.

**Interfaces:** Produces: `windows` ve `macos` CI işleri; sonraki görevlerin
`#[ignore]` denemeleri burada çalışır.

- [ ] İki iş ekle: `windows-latest` ve `macos-latest` üzerinde `cargo test --locked`.
- [ ] Gönder, iki işin sonucunu oku. Kırılan test Nova'nın hatasıysa düzelt,
  yalnızca testin varsayımıysa testi o sistemde de doğru yaz.
- [ ] Beklenen: iki iş de yeşil. Commit.

### Task 2: Aileler ve içerik biçimi

**Files:** Modify `src/machine.rs`, `src/content/settings.rs`, `src/settings/plan.rs`, `src/app/pages/{home,setup,setting,setting_work}.rs`, `assets/content/settings.toml`.

**Interfaces:** Produces:
`Family::{Apt, Dnf, Other, Mac, Windows, Termux}`,
`System::family(self) -> Family` (artık her sistemin ailesi var),
`Family::is_linux(self) -> bool`,
`Way.read: Option<Text>` ve `Task::read(&self, family) -> Option<&Text>`,
`Settings::steps(&self, family, role) -> &[String]` (`setup`, `desktop`, `windows`, `mac`, `termux` listeleri),
`Settings.repairs` tek liste kalır; aileye uymayan iş zaten görünmez.

- [ ] Testler: `every_system_has_a_family`; `any` yalnızca Linux ailelerinde;
  `way(Family::Windows)` yalnızca `windows` adımını verir; `own` işi yalnızca
  Linux ailelerinde görünür; aileye özel `read` genel olanın önüne geçer.
- [ ] Windows'ta `is_bare` her zaman doğrudur (komutta `sudo` yazmaz) ama
  `Order.root` korunur.
- [ ] `commands_are_plain_programs` testine: `powershell` yalnızca
  `-NoProfile -Command` ile ve `{…}` yeri olmadan geçer.
- [ ] Kırmızıyı gör, yaz, yeşili gör, commit.

### Task 3: Makineye bakış

**Files:** Create `src/settings/seen/{windows,mac,termux}.rs`; `seen.rs` → `seen/mod.rs`. Modify `src/settings/state.rs`.

**Interfaces:** Consumes Task 2. Produces:
`Seen.switches: BTreeMap<&'static str, bool>` (iş kimliği → istenen hâlde mi),
`Seen.apps: Option<usize>` (yenisi olan uygulamalar),
`Wall::System` (sistemin kendi duvarı),
`Seen::glance`/`finish` aileye göre dağıtır.

Okunacaklar:

| Sistem | Ne | Nereden |
|---|---|---|
| Windows | yönetici mi | `whoami /groups`: `S-1-16-12288` ya da `S-1-16-16384` |
| Windows | uzantılar, koyu görünüm | `reg query HKCU\…` (değer yoksa varsayılan) |
| Windows | hazırda bekletme | `reg query HKLM\SYSTEM\CurrentControlSet\Control\Power /v HibernateEnabled` |
| Windows | duvar | `…\SharedAccess\Parameters\FirewallPolicy\{Domain,Public,Standard}Profile /v EnableFirewall` |
| Windows | sshd | `sc query sshd` (1060: kurulu değil, 4: çalışıyor) |
| Windows | disk | `powershell … [System.IO.DriveInfo]` |
| Windows | yenisi olanlar | `winget upgrade --disable-interactivity` tablosu |
| macOS | yönetici mi | `id -Gn` içinde `admin` |
| macOS | duvar | `socketfilterfw --getglobalstate` |
| macOS | gizli dosyalar, Dock | `defaults read com.apple.finder AppleShowAllFiles`, `defaults read com.apple.dock autohide` |
| macOS | uzaktan giriş | `netstat -an -p tcp` içinde `*.22 … LISTEN` |
| macOS | yenisi olanlar | `brew outdated --quiet` |
| Termux | dosya izni | `~/storage` |
| Termux | ssh | `ssh` programı |
| Termux | yenisi olanlar | `apt list --upgradable` |
| macOS, Termux | disk | `df -k /`, `df -k $HOME` |

- [ ] Her sistem için iki sahte makine (yeni kurulmuş, bakımlı) ile `glance` ve
  `finish` testleri; değer yok, komut yok, yabancı dilde çıktı durumları.
- [ ] `state` testleri: her yeni işin her durumunun metni var.
- [ ] CI denemesi (`#[ignore]`): gerçek Windows ve macOS'ta `glance` duvarı,
  diski ve anahtarları bilir. Commit.

### Task 4: İşlerin metinleri ve komutları

**Files:** Modify `assets/content/settings.toml`, `src/content/settings.rs` (testler).

Yeni işler: `apps-update` (Windows, macOS, Termux), `system-firewall`,
`restore-point`, `file-extensions`, `dark-mode`, `hibernation`,
`remote-login` (Windows, macOS), `repair-files`, `reset-network`,
`hidden-files`, `dock`, `system-updates`, `flush-dns`, `phone-files`,
`ssh-client`, `stay-awake`, `mirror`. Var olan `disk`, `address`, `ports`,
`password`, `logged-in`, `services`, `no-internet` öbür sistemlerin
adımlarını da alır. Klasör: "Görünüm ve dosyalar" (`look`).

Listeler: `windows = [apps-update, system-firewall, file-extensions]`,
`mac = [apps-update, system-firewall, system-updates→yok]` gibi yalnızca
durumu okunabilen işlerden kurulur; üçten az adımı olan sistemde liste satırı
çıkmaz.

- [ ] Testler: her sistemde en az üç klasör, iki onarım; durumlu her liste
  adımının durumu okunur; başka aileye ait program adı geçmez
  (Windows adımında `sudo`, Termux adımında `sudo` yok).
- [ ] CI denemesi (`#[ignore]`): Windows'ta `file-extensions`, `dark-mode` ve
  `hibernation`, macOS'ta `hidden-files`, `dock` ve `system-firewall`
  uygulanır, durumu "iyi" olur, geri alınca eskiye döner. Commit.

### Task 5: Windows'ta yönetici olmak

**Files:** Modify `src/app/setup.rs`, `src/app/open_here.rs`, `src/app/pages/rights.rs`, `assets/i18n/*.toml`, `src/i18n/mod.rs`.

**Interfaces:** `Rights::NotElevated`; `Msg::{RootWindows, RootWindowsOpen, RootWindowsOpened}`.

- [ ] Yönetici olmayan Windows'ta root isteyen iş başlamaz; satır "Nova'yı
  yönetici olarak aç" der ve
  `powershell -NoProfile -Command "Start-Process -Verb RunAs -FilePath '…\nova.exe'"`
  çalıştırır. Yoldaki `'` ikiye katlanır. İzni Windows sorar.
- [ ] Testler: satır, komut, kaçış, izin verilmeyince ileti. Commit.

### Task 6: Mağaza: winget ve pkg

**Files:** Create `assets/content/packages.toml`, `src/content/packages.rs`, `tools/check_packages.py`. Modify `src/store/{mod,host,way,try_run,trust}.rs`, `src/app/pages/store.rs`, `src/app/store_tab.rs`.

**Interfaces:** `InstallMethod::{Winget, Pkg}`; `HostTools.{winget, pkg}`;
`content::packages().winget(id) / .pkg(id) -> Option<&str>`;
`way::options(entry)` bunları katalogdakilere ekler.

Komutlar: `winget install --id X -e --accept-source-agreements --accept-package-agreements`,
`winget upgrade --id X -e …`, `winget uninstall --id X -e`; `pkg install -y X`,
`pkg uninstall -y X`, yenileme `pkg install -y X`.

- [ ] Testler: Termux'ta `apt` programı olsa da `HostTools` onu yok sayar;
  Windows'ta öncelik winget; `owner` WinGet klasörünü, `Program Files`'ı ve
  Termux `$PREFIX/bin`'i tanır; `winget upgrade` ve `apt list --upgradable`
  çıktısından yenisi olanlar bulunur; her kimlik katalogda vardır.
- [ ] Adlar winget kaynağının ve Termux deposunun kendi listesinden
  `tools/check_packages.py` ile doğrulanır. Doğrulanmayan ad yazılmaz. Commit.

### Task 7: Tek dosya ve Android derlemesi

**Files:** Modify `.github/workflows/release.yml`, `src/update/mod.rs`, `packaging/README.md`, `README.md`.

- [ ] `pick_release_asset_from_for`: musl ikilisi musl, gnu ikilisi gnu,
  Android ikilisi yalnızca `android` arşivini seçer; hiçbiri öbürünü almaz
  (musl olmayan eski yayında gnu ikilisi gnu'yu almayı sürdürür).
- [ ] release.yml: `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`
  (ikisinde `file` "statically linked" demeli) ve `aarch64-linux-android`
  (NDK, API 24). Yayın notu tablosuna satırları.
- [ ] musl ikilisini burada derle ve Debian, Fedora ve Alpine kaplarında aç.
- [ ] Deneme paketleme koşusu yeşil. Commit.

### Task 8: Belgeler, görüntüler, son denetim

**Files:** `README.md`, `ARCHITECTURE.md`, `CHANGELOG.md` (`[Unreleased]`), `assets/man/nova.1`.

- [ ] README "ayarları henüz yok" sözü kalkar; hangi sistemde ne olduğu yazılır.
- [ ] Her sistemin ana ekranı ve ayarları 80 ve 120 sütunda elle gezilir.
- [ ] fmt, clippy, bütün testler, MSRV, audit/deny; CI yeşil.
- [ ] Son gözden geçirme; kararlar ve ertelenenler deftere ve kullanıcıya.
