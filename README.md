# Nova

<p align="center">
  <img alt="Nova ana liste" src="docs/screenshots/main-list.png" width="820">
</p>

<p align="center">
  <strong>Linux terminal araçlarını keşfet, kur, güncelle — tek TUI’de başlat.</strong><br>
  <em>Kurulu olanlar bir Enter uzakta. Geri kalanı Mağaza’da, imzalı katalogla.</em>
</p>

<p align="center">
  <a href="https://github.com/Teknoloji-Filozoflari/Nova/releases"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/Teknoloji-Filozoflari/Nova?style=flat-square&logo=github"></a>
  <a href="https://github.com/Teknoloji-Filozoflari/Nova-Store"><img alt="Nova-Store" src="https://img.shields.io/badge/catalog-Nova--Store-cyan?style=flat-square"></a>
  <a href="LICENSE.md"><img alt="SPDX: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square"></a>
  <img alt="Platform: Linux" src="https://img.shields.io/badge/platform-Linux-333?style=flat-square&logo=linux">
  <img alt="Rust 2021" src="https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust">
</p>

Nova, sık kullandığınız CLI araçlarını **klavye odaklı bir TUI** içinde
kategorilere ayırır. Kurulu araçları yeni bir terminal sekmesinde başlatır;
kurulu olmayanları **Mağaza** üzerinden keşfeder, (mümkünse) kurar ve günceller.
Nova oturumu açık kalır — emülatörünüzün yerini almaz, paket yöneticinizi
değiştirmez; onları bir araya getirir.

> Arch kullanıcıları için: kurulum ve güncellemede **`pacman` tercih edilir**
> (ortamda varsa). Diğer distrolarda `dnf` / `apt` / `brew` / `cargo` /
> `npm` / `pipx` / `uv` yolları da kullanılır.

## Özellikler

| | |
| --- | --- |
| **Başlatıcı katalog** | AI, Git, dosya/arama, sistem, ağ, Docker, yardımcılar, özel araçlar — arama, favoriler, geçmiş, proje dizinleri |
| **Kurulum durumu** | `PATH` + Nova mağaza `bin` taranır; tespit sırasında araç **çalıştırılmaz**. Ana listede yalnızca kurulu olanlar |
| **Mağaza** | Ayrı katalog; arşiv+SHA-256, paket yöneticisi veya resmi yönerge. Arch’ta `pacman` önce |
| **İmzalı + repo katalog** | [Nova-Store](https://github.com/Teknoloji-Filozoflari/Nova-Store) **Releases** (minisign) ve **`main` repo** senkronu — imza doğrulanmazsa uzak Releases verisi uygulanmaz |
| **Nova self-update** | **GitHub Releases** ikilisi *ve* repo **`main`** üzerinden `cargo install --git` (ağ + derleme). İkisi birbirinin yerine geçmez |
| **AI aksiyonları** | Kurulu AI araçta `Enter` → Mağaza tarzı aksiyon modalı (Aç / Devam / Çıkış / Yardım) |
| **Komut Rehberi** | Görev odaklı bilgi bankası (Başlangıç → Göreve göre…); PATH ≠ katalog; çalıştırma yok; en fazla 3 içerik paneli |
| **Hızlı referans** | Komut Rehberi’nin 7. modu: geniş tabloda `KOMUT · NE YAPAR · ÖRNEK · SEVİYE · RİSK` + bölüm/seviye/risk/arama süzgeci; `Enter` komut kartını açar |
| **Tema + dil** | Dokuz tema; `tr` varsayılan — en / ru / az / uz / kk / tk |
| **Klavye + fare** | Liste tıklama/kaydırma; açılır pencerelerde de: tıkla seç, seçili satıra yeniden tıkla aç, formda tık alana odaklanır (onay yalnızca klavyeyle); `Tab`/`Shift+Tab` panel odağı; odaklı panel `-`/`+` ile boyutlanır (ekran başına `state.toml`) |

<p align="center">
  <img alt="Nova Mağaza" src="docs/screenshots/store.png" width="820">
</p>

## Kurulum

Nova **Linux-first** bir TUI’dir. GitHub Releases `v0.2.0+` ile Linux
x86_64/aarch64, Debian/Fedora paketleri, Nix ifadesi, Windows zip ve macOS
arşivleri yayımlanır. Windows/macOS’ta Linux paket yöneticisi yolları
(pacman/dnf/apt) yok; brew/cargo/npm ve arşiv kurulumu kullanılabilir.

Tüm varlıklar için `SHA256SUMS.txt` vardır. Nova’nın kendi güncellemesi
(Releases ikilisi) arşivi kurmadan önce bu dosyayla doğrular; dosya yoksa ya
da özet tutmazsa kurmaz. minisign imzası repo secret’ı (`MINISIGN_PRIVATE_KEY`)
tanımlıysa eklenir; sürüm anahtarı Nova’ya sabitlendiğinde
(`assets/keys/nova-release.pub`) self-update `SHA256SUMS.txt.minisig`
olmadan güncellemez. Elle doğrulama:
`minisign -Vm SHA256SUMS.txt -p nova-release.pub`, ardından `sha256sum -c --ignore-missing SHA256SUMS.txt`.

### Linux — tar.gz (önerilen, kullanıcı alanı)

| Arch | Asset |
| --- | --- |
| x86_64 | `nova-v0.3.4-x86_64-unknown-linux-gnu.tar.gz` |
| aarch64 | `nova-v0.3.4-aarch64-unknown-linux-gnu.tar.gz` |

```bash
TAG=v0.3.4
TARGET=x86_64-unknown-linux-gnu   # veya aarch64-unknown-linux-gnu
curl -sL "https://github.com/Teknoloji-Filozoflari/Nova/releases/download/${TAG}/nova-${TAG}-${TARGET}.tar.gz" -o nova.tgz
tar -xzf nova.tgz
install -m 755 "nova-${TAG}-${TARGET}/nova" ~/.local/bin/nova
# isteğe bağlı: man sayfası ve kabuk tamamlamaları
D="nova-${TAG}-${TARGET}"; S="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm644 "$D/man/nova.1"              "$S/man/man1/nova.1"
install -Dm644 "$D/completions/nova.bash"   "$S/bash-completion/completions/nova"
install -Dm644 "$D/completions/_nova"       "$S/zsh/site-functions/_nova"
install -Dm644 "$D/completions/nova.fish"   "$S/fish/vendor_completions.d/nova.fish"
```

zsh için `fpath` satırı [aşağıda](#man-sayfası-ve-kabuk-tamamlaması). `.deb`,
`.rpm` ve Nix paketleri bu dosyaları kendileri kurar.

### Debian / Ubuntu (`.deb`)

| Arch | Asset |
| --- | --- |
| amd64 | `nova-v0.3.4-x86_64-unknown-linux-gnu.deb` |
| arm64 | `nova-v0.3.4-aarch64-unknown-linux-gnu.deb` |

```bash
sudo apt install ./nova-v0.3.4-x86_64-unknown-linux-gnu.deb
```

### Fedora / RHEL-like (`.rpm`)

| Arch | Asset |
| --- | --- |
| x86_64 | `nova-v0.3.4-x86_64-unknown-linux-gnu.rpm` |
| aarch64 | `nova-v0.3.4-aarch64-unknown-linux-gnu.rpm` |

```bash
sudo dnf install ./nova-v0.3.4-x86_64-unknown-linux-gnu.rpm
```

### NixOS / Nix

Release’deki `nova-v0.3.4-nix-expr.tar.gz` veya depodaki `packaging/nix`:

```bash
# klon üzerinden
nix run ./packaging/nix
# veya GitHub (flake input `nova-src`; yerel: --override-input nova-src path:.)
nix run 'git+https://github.com/Teknoloji-Filozoflari/Nova?dir=packaging/nix'
```

### Windows (x86_64)

Asset: `nova-v0.3.4-x86_64-pc-windows-msvc.zip` (`nova.exe`)

```powershell
Expand-Archive nova-v0.3.4-x86_64-pc-windows-msvc.zip -DestinationPath $env:LOCALAPPDATA\Nova
# nova.exe yolunu PATH'e ekleyin veya kısayol oluşturun
```

### macOS

| Arch | Asset |
| --- | --- |
| Intel | `nova-v0.3.4-x86_64-apple-darwin.tar.gz` |
| Apple Silicon | `nova-v0.3.4-aarch64-apple-darwin.tar.gz` |

```bash
tar -xzf nova-v0.3.4-aarch64-apple-darwin.tar.gz
install -m 755 nova-v0.3.4-aarch64-apple-darwin/nova /usr/local/bin/nova
```

`~/.local/bin` (Linux) PATH’te olsun. Sonraki sürümler için **Ayarlar → Nova güncelle**
(`U`) Releases kanalını kullanır; `main`’deki commit’ler için aynı ekranda
**`G`** → `cargo install --git` (ağ + derleme).

### Kaynaktan / repo `main`

```bash
git clone https://github.com/Teknoloji-Filozoflari/Nova.git
cd Nova
cargo run                 # geliştirme
cargo build --release && ./target/release/nova
# veya:
cargo install --git https://github.com/Teknoloji-Filozoflari/Nova.git --branch main --force --locked
```

Gereksinimler: Rust toolchain; Linux’ta desteklenen bir terminal backend
(`$TERMINAL`, kitty, alacritty, wezterm, gnome-terminal, konsole, foot, xterm,
tmux, …). Emülatör yokken arayüz gezilebilir; başlatma backend bulamazsa hata verir.

## Kullanım

```text
┌────────────┬───────────────────┬──────────────────────────────┐
│ Kategoriler│ Araçlar / Mağaza /│ Ayrıntı (yan veya alt)       │
│ + Rehber   │ Komut listesi     │ Kurulu AI: Enter → modal     │
│ + Mağaza   │                   │ Rehber: max 3 içerik paneli  │
│ + Ayarlar  │                   │                              │
└────────────┴───────────────────┴──────────────────────────────┘
```

| Tuş | İşlev |
| --- | --- |
| `↑`/`↓`, `j`/`k` | Listede gezin |
| `←`/`→`, `h`/`l` | Komşu panele (kenarda durur) |
| `Tab` / `Shift+Tab` | Paneller arası (görsel sırada, başa/sona sarar) |
| `Enter` | Kategoriye gir / başlat / mağazada kur·onay |
| `/` | Ara |
| `:` / `Ctrl+P` | Komut paleti: kurulu araçlar, Mağaza kayıtları, Komut Rehberi komutları ve Nova eylemleri (Ayarlar, Güncellemeler, Mağaza…) tek aramada. `Enter` araca veya kayda gider ve seçer (başlatmak için bir `Enter` daha); eylemleri doğrudan çalıştırır |
| `f` | Favori |
| `c` / `p` | Yalnızca favoriler / proje dizinleri |
| `r` | Favoriler ve geçmiş: favori araçlar, favori komutlar, son kullanılanlar; `Enter` başlatır ya da komut kartını açar |
| `v` | Güncellemeler: kurulu uygulamaların bekleyen sürüm / paket yöneticisi güncellemeleri; `Enter` seçileni onaylı günceller, `A` hepsini tek onayla sırayla günceller (önce doğrudan indirmeler, sonra paket yöneticisi başına), `U` yeniden denetler |
| `s` | Ayarlar |
| `m` | Mağaza |
| `g` | Komut Rehberi |
| `b` | Hızlı referans modunda bölüm süzgecini değiştir (`bölüm: Tümü ▾`) |
| `Enter` | Hızlı referans modunda komut kartını açar / kapatır (alt şerit) |
| `u` / `U` | Bağlama duyarlı güncelleme (Nova veya Mağaza) |
| `G` | Nova: repo `main` → `cargo install --git` (güncelleme penceresinde) |
| `o` | Dosya seçici |
| `a` | Varsayılan AI CLI |
| `n` / `d` | Özel araç ekle / sil (Komut Rehberi'nde `d`: pratik modu) |
| `Space` / `w` | Komut Rehberi: komutu kopya kâğıdına ekle / Markdown·PDF dışa aktar |
| `?` | Yardım |
| `-` / `+` (veya `=`) | Odaklı paneli daralt / genişlet (yatayda genişlik, dikeyde yükseklik); ekran başına `state.toml` → `prefs.pane_sizes` |
| `Esc` / `q` | Geri / çık |

Onay pencerelerinde `Enter` onaylar, `Esc` vazgeçer.

<p align="center">
  <img alt="Nova Kurulu AI aksiyon modalı" src="docs/screenshots/ai-actions.png" width="820">
</p>

İlk açılışta Nova bir kez “Terminale ne kadar alışkınsın?” diye sorar ve
seçime göre Başlangıç rotasını ya da orta / ileri seviye komutları açar.

<p align="center">
  <img alt="Nova ilk açılış seviye sorusu" src="docs/screenshots/onboarding.png" width="820">
</p>

Komut kartı kısadır: örnekler kolaydan ileriye sıralanır, her örneğin altında
örnek çıktı görünür; bu bilgisayarda kurulu değilse dağıtıma uygun kurulum
satırı gösterilir. `e` tüm ayrıntıyı açar; kurulu bir araçla eşleşen kartta
`K` aracın Araçlarım kartına (ve geri) geçer.

<p align="center">
  <img alt="Nova komut kartı: örnekler ve örnek çıktılar" src="docs/screenshots/command-card.png" width="820">
</p>

Aramaya cümle yazabilirsin: “dosya nasıl sıkıştırılır” ya da “how to compress
a folder” gibi sorgular niyete göre puanlanır, en uygun komutlar (gzip, tar,
zip…) üste gelir.

<p align="center">
  <img alt="Nova niyetle arama" src="docs/screenshots/commands-intent-search.png" width="820">
</p>

Günlük Linux komutlarının kartında Windows'taki PowerShell karşılığı ayrı bir
bölümde durur; Linux örneklerine karışmaz.

<p align="center">
  <img alt="Nova komut kartında Windows (PowerShell) bölümü" src="docs/screenshots/commands-windows-section.png" width="820">
</p>

**Pratik modu (`d`):** alıştırması olan komutlarda Nova geçici bir deneme
klasörü açar (örnek dosyalarla), `Enter` ile o klasörde bir kabuk başlatır;
komutunu yazıp `exit` ile dönünce sonucu kontrol eder. `h` ipucu, `s` çözüm,
`n` sonraki alıştırma. Klasör pratik kapanınca silinir. Bu bir kum havuzu
değildir: kabuk senin yetkilerinle çalışır, yalnızca çalışma klasörü geçicidir.

<p align="center">
  <img alt="Nova pratik modu" src="docs/screenshots/commands-practice.png" width="820">
</p>

**Kopya kâğıdı:** listede `Space` komutu kopya kâğıdına ekler (satırda `▪`),
`w` listeyi açar; `m` Markdown, `p` PDF olarak `~/Belgeler` (yoksa
`~/Documents` ya da ev dizini) altına `nova-kopya-kagidi.md/.pdf` yazar. PDF
için ek program gerekmez.

<p align="center">
  <img alt="Nova kopya kâğıdı" src="docs/screenshots/commands-cheat-sheet.png" width="820">
</p>

<p align="center">
  <img alt="Nova Komut Rehberi Başlangıç" src="docs/screenshots/commands-start.png" width="820">
</p>

<p align="center">
  <img alt="Nova Komut Rehberi görev detayı" src="docs/screenshots/commands-task-detail.png" width="820">
</p>

<p align="center">
  <img alt="Nova Komut Rehberi sunucu güvenlik kontrolü" src="docs/screenshots/commands-security-checklist.png" width="820">
</p>

<p align="center">
  <img alt="Nova Komut Rehberi hızlı referans" src="docs/screenshots/commands-quick-reference.png" width="820">
</p>

<p align="center">
  <img alt="Nova Komut kartı" src="docs/screenshots/commands-quick-reference-card.png" width="820">
</p>

### Komut satırından

`nova` argümansız arayüzü açar. Argümanla arayüz açılmadan çalışır; betiklerde
kullanılabilir:

```sh
nova list                    # kurulu araçlar: kimlik<TAB>ad<TAB>kategori
nova list --all              # hepsi, dördüncü sütunda durum
nova launch btop             # aracı bu terminalde çalıştırır, çıkış kodunu döndürür
nova launch sunucu -- uptime # '--' sonrası araca eklenir
nova store search ripgrep    # kimlik<TAB>ad<TAB>kurulu/-<TAB>açıklama, en iyi eşleşme üstte
nova install ripgrep         # arayüzdeki onay bilgisini yazar, [e/H] sorar
nova install ripgrep --yes   # betikte: sormadan kurar
nova --version
```

- `launch` aracı yeni sekmede değil **bu terminalde** çalıştırır. Aracın
  çalışma dizini "geçerli" ise kabuğun dizini kullanılır; ev ya da özel dizin
  tanımlıysa o. Kayıtlı argümanlar arayüzdeki gibi yalnızca özel komutlarda
  geçer. Kullanım metni araçları metni yazar, programı çalıştırmaz. Geçmişe
  kaydedilmez.
- `install` terminal yoksa (boru, cron) `--yes` olmadan kurmaz ve 2 ile çıkar.
  Zaten kuruluysa hiçbir şey yapmaz. Paket yöneticisinin çıktısı ve sudo
  parolası bu terminalde görünür. Kurulan uygulama Araçlarım'da yoksa arayüzdeki
  gibi özel araç olarak eklenir. Elle kurulan kayıtlar yönergeyi yazar.
- `store search` ağa çıkmaz: son imzalı Mağaza kopyası ya da gömülü katalog.
- `nova completions <bash|zsh|fish>` tamamlama betiğini, `nova man` man
  sayfasını standart çıktıya yazar (aşağıya bakın).
- Çıkış kodları: 0 başarı, 1 başarısız ya da sonuç yok, 2 kullanım hatası;
  `launch` aracın kendi kodunu döndürür. Bilinmeyen bir komut arayüzü açmaz,
  kullanım metniyle 2 döner.

#### Man sayfası ve kabuk tamamlaması

`.deb`, `.rpm` ve Nix paketleri `man nova` sayfasını ve bash, zsh, fish
tamamlamalarını sistem dizinlerine kurar. tar.gz arşivinde `man/` ve
`completions/` dizinlerinde gelir (yukarıdaki kurulum adımları). `cargo install`
ya da kendini güncelleme ile gelen tek ikili için aynı dosyalar Nova'nın
içindedir:

```sh
S="${XDG_DATA_HOME:-$HOME/.local/share}"
mkdir -p "$S/man/man1" "$S/bash-completion/completions" "$S/zsh/site-functions" "$S/fish/vendor_completions.d"
nova man              > "$S/man/man1/nova.1"
nova completions bash > "$S/bash-completion/completions/nova"
nova completions zsh  > "$S/zsh/site-functions/_nova"
nova completions fish > "$S/fish/vendor_completions.d/nova.fish"
```

bash (`bash-completion` 2.x ile), fish ve `man` bu dizinleri kendiliğinden
okur. zsh okumaz: `~/.zshrc` içinde `compinit` satırından **önce**
`fpath=(~/.local/share/zsh/site-functions $fpath)` olmalı. Tamamlama alt
komutları, seçenekleri ve `nova launch` için kurulu araç kimliklerini
(`nova list`) önerir. Kimlikler için ağa çıkılmaz.

## Kurulu uygulamalar vs Mağaza

Nova’da **iki katalog** vardır; karıştırmayın:

| | Araç kataloğu (ana liste) | Mağaza |
| --- | --- | --- |
| Kaynak | `assets/catalog/*.toml` + `~/.config/nova/config.toml` | Gömülü `assets/store/*.toml` → imzalı Nova-Store Releases **ve** repo `main` senkronu |
| Amaç | Kurulu araçları başlatmak | Kurulu olmayanları keşfetmek / kurmak / güncellemek |
| Ana listede | Yalnızca kurulu olanlar | Kurulu + kurulabilir / yönergeli |
| Sürüm / checksum | Yok | Var (indirme ve canlı denetim) |

Akış:

1. Nova açılır → kurulum durumu taranır.
2. Kurulu araçlar kategori listesinde → `Enter` ile yeni sekmede başlar.
3. Kurulu olmayanlar Mağaza’da kalır → kaynak, lisans, güven sınıfı, yöntem.
4. Onay sonrası kurulum: arşiv+SHA-256, paket yöneticisi (**Arch’ta `pacman`**), veya yalnızca resmi yönerge.
5. Kurulumdan sonra araç ana katalogda görünür.

**Güven sınıfları (A/B/C/D):** A distro resmi (`pacman`/`dnf`/`apt`), B proje ikili+imza, C kayıt defteri (cargo/npm/pypi) risk notuyla, D yalnızca dokümantasyon. A ile B birleştirilmez.

## Çalışma şeması

```mermaid
flowchart TB
  subgraph UI["TUI (ratatui)"]
    Cat[Kategori / araç listesi]
    StoreTab[Mağaza sekmesi]
    Settings[Ayarlar / Tema / Dil]
  end

  subgraph Core["Çekirdek"]
    App[app: durum + olaylar]
    Detect[detection: PATH + store bin]
    Launch[launcher: TerminalAdapter]
    Update[update: Releases + git main]
  end

  subgraph Data["Veri"]
    EmbCat["assets/catalog/*.toml"]
    EmbStore["assets/store/*.toml"]
    UserCfg["~/.config/nova/config.toml"]
    State["~/.config/nova/state.toml"]
    Trusted["trusted-store + .minisig"]
  end

  subgraph External["Dış dünya"]
    Term[Terminal sekmesi]
    GH[Nova Releases ikili]
    GitMain["Nova git main (cargo install)"]
    NSRel[Nova-Store imzalı Releases]
    NSRepo["Nova-Store repo main"]
    PM["pacman / dnf / apt / …"]
  end

  Cat --> App
  StoreTab --> App
  Settings --> App
  EmbCat --> App
  UserCfg --> App
  EmbStore --> App
  Trusted --> App
  App --> Detect
  App --> Launch --> Term
  App --> Update --> GH
  Update --> GitMain
  StoreTab -->|"U: imza doğrula"| NSRel
  StoreTab -->|"repo senkron"| NSRepo
  StoreTab -->|kurulum| PM
  State -.-> App
```

Modül sınırları: [ARCHITECTURE.md](ARCHITECTURE.md).

## Ayarlar

`s` ile Ayarlar sekmesi:

<p align="center">
  <img alt="Nova Ayarlar" src="docs/screenshots/settings.png" width="720">
</p>

| Bölüm | Ne yapar |
| --- | --- |
| **Nova güncelle** | GitHub **Releases** ikilisini denetler → onayla `~/.local/bin/nova`. Yayın yoksa veya `main` istiyorsanız **`G`**: `cargo install --git` (ağ + derleme; Releases etiketi gerekmez). |
| **Mağaza kataloğu** | İmzalı Nova-Store **Releases** + repo **`main`** senkronu. İmzası geçmeyen Releases gövdesi uygulanmaz. |
| **Özel araç ekle** | Yerel TUI/komutu kataloğa yazmadan kaydet |
| **Tema** | `varsayilan`, `acik`, `orman`, `amber`, `okyanus`, `gece`, `gul`, `arduvaz`, `kizil` |
| **Dil** | `tr` (varsayılan), `en`, `ru`, `az`, `uz`, `kk`, `tk` |

Dil/tema metinleri derleme zamanı tablolarındadır (`src/i18n`).

## Nova-Store

Mağaza kataloğunun uzun vadeli sahibi:

**[Teknoloji-Filozoflari/Nova-Store](https://github.com/Teknoloji-Filozoflari/Nova-Store)**

- Katkı: kategori TOML/JSON PR’ları Nova-Store’a (Nova Rust’ına uygulama kaydı eklemeyin).
- Yayın: CI şema / benzersiz id / SPDX / kaynak URL / kurulum yöntemi doğrular; imzalı `store-catalog.toml` (+ `.minisig`) Releases’a konur.
- Nova: gömülü minisign genel anahtarıyla doğrular (`assets/keys/nova-store-catalog.pub`); başarısızlığa karşı son güvenilen kopyaya düşer. Repo `main` senkronu imzasızdır — UI bunu açıkça belirtir. Yalnızca imzalı yayına ulaşılamazken ve makinede daha önce doğrulanmış imzalı kopya yokken kullanılır; imzalı kataloğu ezmez.

| Ortam değişkeni | Anlam |
| --- | --- |
| `NOVA_STORE_DIR` | Mağaza kurulum kökü (varsayılan `~/.local/share/nova/store/`) |
| `NOVA_STORE_CATALOG_URL` / `NOVA_STORE_CATALOG_SIG_URL` | Uzak imzalı katalog / imza |
| `NOVA_STORE_REPO_CATALOG_URL` | Repo `main` katalog JSON override |
| `NOVA_STORE_CATALOG_DISABLE_REMOTE=1` | Uzak katalog denemesini kapat |
| `NOVA_GIT_SOURCE_URL` / `NOVA_GIT_BRANCH` | Nova kaynak güncellemesi (`cargo install --git`) |

### Man sayfaları ve kabuk tamamlamaları

Mağazadan arşivle kurulan bir aracın paketinde man sayfası ya da kabuk
tamamlaması varsa Nova onları da `$XDG_DATA_HOME` (yoksa `~/.local/share`)
altına kopyalar. Kurulum özeti hangilerinin yerleştiğini yazar
(`man/tamamlama: man 1, bash, zsh, fish`).

| Dosya | Hedef | Kendiliğinden okunur mu? |
| --- | --- | --- |
| Man sayfası (`rg.1`, `eza.1.gz`) | `man/man<N>/` | Evet, `~/.local/bin` `PATH`'teyse `man` bu dizini de tarar |
| bash (`rg.bash`, `completions/bash/rg`) | `bash-completion/completions/<araç>` | Evet, `bash-completion` 2.x yüklüyse |
| fish (`rg.fish`) | `fish/vendor_completions.d/` | Evet |
| zsh (`_rg`, `bat.zsh`) | `zsh/site-functions/_<araç>` | Hayır, aşağıdaki satır gerekir |

zsh bu dizine kendiliğinden bakmaz. `~/.zshrc` içinde `compinit` satırından
**önce** şunu ekleyin:

```zsh
fpath=(~/.local/share/zsh/site-functions $fpath)
```

Var olan bir dosyanın üzerine yazılmaz; yalnızca aynı aracın önceki
kurulumunun yazdıkları yenilenir. Kaldırma ve başarısız kurulumun geri alınması
bu dosyaları da siler. Paket yöneticisiyle kurulanlarda (pacman, apt, brew…)
bu işi paket yöneticisi zaten yapar; Nova dokunmaz.

## Yapılandırma

| Dosya | Amaç |
| --- | --- |
| `~/.config/nova/config.toml` | Elle araç ayarları ve özel girdiler (Nova üzerine yazmaz) |
| `~/.config/nova/state.toml` | Favoriler, geçmiş, proje dizinleri, dil, tema |

`XDG_CONFIG_HOME` tanımlıysa dosyalar `nova/` altına gider. Bozuk `state.toml`
silinmeden yedeklenir.

```toml
[[tools]]
id = "btop"
favorite = true

[[tools]]
id = "sunucu-gelistirme"
name = "Geliştirme sunucusu"
category = "Özel Araçlar"
executable = "ssh"
args = ["user@host.example"]
description = "Geliştirme sunucusuna bağlanır"
launch_kind = "custom_command"
```

Program ve argümanlar ayrıdır; `args` içinde kabuk genişletmesi / boru /
yönlendirme yoktur. Şema: [ARCHITECTURE.md](ARCHITECTURE.md).

### Yedekleme ve başka makineye taşıma

```sh
nova export ~/dotfiles/nova.toml     # dosyaya yazar (var olanı --force olmadan ezmez)
nova export > nova.toml              # dosya verilmezse ya da '-' ise standart çıktı
nova import --dry-run nova.toml      # neyin değişeceğini gösterir, hiçbir şey yazmaz
nova import nova.toml                # birleştirir
```

Taşınanlar: favori araçlar ve komutlar, kopya kâğıdı, gizlenen araçlar, proje
dizinleri, Nova içinden eklenen özel araçlar ve tercihler (terminal, varsayılan
çalışma dizini, tema, dil, varsayılan AI/görsel/video uygulaması, Komut Rehberi
düzeyi). Ev dizini altındaki yollar `~/…` olarak yazılır; dosya dotfiles
reposunda tutulabilir ve kullanıcı adı farklı makinede de çalışır.

İçe aktarma yalnızca ekler, hiçbir şeyi silmez. Aynı kimlikli özel araç
dosyadakiyle değiştirilir ve özet satırında komutuyla gösterilir; bu makinede
olmayan proje dizinleri atlanır. Yazmadan önce mevcut `state.toml`
`state.toml.import-yedek-<zaman>` olarak kopyalanır. Geçmiş, checklist ve panel
boyutları makineye özgü olduğu için taşınmaz; elle yazılan `config.toml`
zaten bir dosya olduğu için olduğu gibi kopyalanabilir. İçe aktarırken Nova'yı
kapalı tut: açık bir oturum kapanırken kendi durumunu yazar.

## Güvenlik

- Shell birleştirme yok: `Command` + ayrı argv.
- Tespit için program çalıştırılmaz.
- Mağaza arşivleri: indir → SHA-256 → yol geçişi korumalı çıkarma → kullanıcı alanı.
- İmzası doğrulanmayan uzak Releases kataloğu uygulanmaz.
- Sistem dizinlerine yazmaz; `sudo` yalnızca kullanıcı onaylı sistem PM kurulumlarında (apt/dnf/pacman), kabuksuz argv ile.
- Özel araçlar mevcut kullanıcı yetkileriyle çalışır; Nova onların güvenliğini garanti etmez.

## Ekran görüntüleri

README’deki görseller `ratatui` `TestBackend` ile gerçek `ui::draw`
çıktısından üretilir (mock değil). Yeniden üretmek için:

[`docs/screenshots/README.md`](docs/screenshots/README.md)

## Katkı ve lisans

```bash
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
```

Bağımlılık / `deny.toml` değiştiyse: `cargo audit` && `cargo deny check`.

- Süreç: [CONTRIBUTING.md](CONTRIBUTING.md)
- Mimari: [ARCHITECTURE.md](ARCHITECTURE.md)
- Sürümleme: [docs/VERSIONING.md](docs/VERSIONING.md)
- Issues: [GitHub Issues](https://github.com/Teknoloji-Filozoflari/Nova/issues)

SPDX: `MIT OR Apache-2.0` — [MIT](LICENSE-MIT) veya [Apache-2.0](LICENSE-APACHE);
özet [LICENSE.md](LICENSE.md).
