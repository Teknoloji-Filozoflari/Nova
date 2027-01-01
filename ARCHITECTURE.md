# Nova Mimari Belgesi

Bu belge Nova projesinin kritik mimari tercihlerini, modül sınırlarını ve tasarım kararlarını açıklar. Erken fazlar (0–5: iskelet, TUI, launcher, katalog, kişiselleştirme, test/yayın) ile sonraki mağaza, komut rehberi, i18n, imzalı katalog ve güncelleme kararlarını birlikte kapsar.

## Genel Yaklaşım

Nova, mevcut terminal araçlarını yeniden yazmak yerine bunları keşfetmek, kataloglamak ve başlatmak için bir üst katmandır. Kullanıcı arayüzü (TUI), araç tanımları (katalog) ve başlatma mantığı (launcher) kesinlikle ayrı tutulur.

Katalog modeli UI'dan bağımsızdır: `catalog` ve `catalog::loader` modülleri `ratatui` veya `crossterm` tiplerini tanımaz, bu yüzden aynı model TOML'dan, testlerden veya başka bir arayüzden kullanılabilir.

## Modül Sınırları

| Modül | Sorumluluk | Bağımlılıklar |
|-------|-----------|--------------|
| `app` | Uygulama durumu, ana döngü, olay yönlendirme, tuş işleme, filtreleme, modal/sekme akışları | `catalog`, `ui`, `event`, `error`, `config::state`, `commands`, `store`, `update` |
| `app::state` | `AppState`: favoriler/geçmiş/proje dizinleri yardımcıları, yol normalizasyonu, göreli zaman | `config::state` |
| `app::form` | Özel araç formu: alanlar, doğrulama, gözden geçirme satırları, kimlik üretimi — yan etkisiz | `catalog`, `config` |
| `app::modal` | Modal durumları, ayar/form ekranları ve onay eylemleri (saf veri) | `app::form` |
| `app::pages` | Sayfa görünümü: sayfaların içeriği, gezinme (`nav`), tuş ve fare, arama sonuçları. Yazı ve satır üretir, çizmez | `app`, `content`, `commands`, `store`, `search::words` |
| `app::work` | Onaylanmış işi (kur, güncelle, kaldır, ayar uygula) sırayla yürütür; sudo isteyeni terminalde, ötekini arka planda | `store::install`, `settings::plan`, `process` |
| `app::setup` | Makinede son görülenler, sorulara verilen yanıtlar, bu hesabın ne yapabileceği | `settings`, `content` |
| `settings` | Makineye bakar (`Seen`), ayarın durumunu söyler (`state`), çalışacak adımları kurar (`plan`), yanıtları denetler (`answer`). Hiçbir şey çalıştırmaz, arayüzü bilmez | `content`, `machine`, `process` |
| `desktop` | Pencereli uygulamalar: kurulu olanları sistemin kendi kaydından okur (`programs`), kurma ve kaldırma adımlarını kurar (`install`, `removal`). Hiçbir şey çalıştırmaz | `content::desktop`, `store::{step, way}`, `machine` |
| `app::desktop` | Bilgisayarda bulunan pencereli uygulamalar ve arka planda yeniden bakılması | `desktop` |
| `app::fetch` | Listelerin ve Nova sürümünün arka planda denetlenmesi, listelerin yenilenmesi | `store`, `commands`, `update` |
| `app::open_here` | Uygulamayı Nova'nın penceresinde açar, kapanınca Nova'ya döner | `terminal_guard`, `launcher::request` |
| `content` | Nova'nın kendi sade metinleri (`assets/content/*.toml`): uygulama, komut, örnek, ders ve araç açıklamaları | `serde`, `commands::bank`, `machine` |
| `machine` | Sistem (Debian, Fedora, Windows…), sunucu mu masaüstü mü, işlemci/bellek/disk ölçümü | — |
| `command_line` | Yazılan komutu programa ve argümanlara ayırır, argümanları kopyalanabilir metne çevirir | — |
| `ui::pages` | Sayfayı çizer, tıklanan noktanın hangi satır olduğunu bulur | `app::pages` (salt okunur) |
| `app::{input, navigation}` | Olay dağıtımı, tuş/fare işleme, Esc sırası; eski görünümde sekme/odak gezinmesi ve panel boyutları | `app`, `ui` (tıklama alanları) |
| `app::{tools_tab, commands_tab, store_tab, settings_tab}` | `App` metotlarının sekme başına bölümü (Araçlarım, Komut Rehberi, Mağaza, Ayarlar) | `app` |
| `app::{store_jobs, modal_input}` | Arka plan kurulum/güncelleme işleri; açık modalın tuşları, faresi ve onaylanan eylemler | `app`, `store`, `update`, `ui::modal` (satır eşlemesi) |
| `app::palette` | Komut paleti: araç, Mağaza, banka komutu ve eylem araması; Enter hedefi | `app`, `search`, `i18n` |
| `ui` | Ratatui çizimi, uyarlanabilir düzen, tema, sözdizimi vurgusu, rehber detay/hızlı ref | `app` (salt okunur), `i18n`, `commands` |
| `ui::theme` | 9 UI teması + palet (`varsayilan` … `kizil`) | — |
| `i18n` | Arayüz dili (`Msg` anahtarları; metinler gömülü `assets/i18n/*.toml`, 7 dil) + kategori etiketleri | `serde`, `toml` |
| `event` | Klavye / terminal olaylarını okuma ve sınıflandırma | `crossterm` |
| `error` | Hata türleri (`NovaError`) ve dönüşümleri | `std`, `toml` |
| `config` | TOML yapıları (serde tipleri), başlatma türü, kullanıcı dosyası yolu, okuma/yazma | `serde`, `toml` |
| `config::state` | `state.toml` şeması (prefs, favoriler, checklist, panel boyutları), atomik yazma | `serde`, `toml` |
| `cli` | Komut satırı alt komutları (`list`, `launch`, `store search`, `install`, `check`, `update`, `pick`, `export`/`import`, `completions`, `man`): ayrıştırma ve yürütme; yan etkiler `CliSystem` arkasında | `catalog`, `store`, `config`, `search`, `detection` |
| `config::transfer` | `nova export` / `nova import`: taşınabilir yedek biçimi, birleştirme, komut satırı | `config::state`, `serde`, `toml` |
| `catalog` | Araç modeli, filtreleme, arama, çalışma dizini modeli | `config`, `detection`, `search`, `launcher::resolve_directory` |
| `catalog::loader` | Gömülü katalog (TOML, `include_str!`), kullanıcı dosyasıyla `id` birleştirme | `catalog`, `config` |
| `commands` | Komut Rehberi: banka modeli, filtreler, checklist, PATH keşfi, repo senkronu | `serde_json`, `store::net` |
| `commands::bank` | `nova-commands-bank` şeması (komut/konsept/görev/profil, verification) | — |
| `commands::local` | `nova-local-commands` PATH keşfi v1 (`stub` = kesildi mi) | `commands::bank` |
| `commands::remote` | İmzalı Nova-Commands Releases istemcisi (minisign + `trusted/` kopya) | `minisign_verify`, `ureq`, `store::channel` |
| `commands::repo_sync` | İmzasız `main` yedek banka senkronu (`content_sha256`); imzalı yenilemeyle birleştirir | `commands::loader`, `commands::remote`, `store::channel`, `store::net` |
| `launcher` | Başlatma orkestrasyonu: istek → adapter → ayrık süreç | `catalog`, `error`, `which` |
| `launcher::request` | `LaunchRequest` ve çalışma dizini doğrulaması | `catalog`, `error` |
| `launcher::terminal` | `TerminalAdapter` + emülatör listesi (yalnızca argüman üretir); Nova Desktop içindeyken sekme isteği | `launcher::request`, `error` |
| `desktop/` (ayrı paket) | Nova Desktop prototipi: Nova'yı ve başlattığı araçları sekmelerde çalıştıran pencere | `eframe`, `alacritty_terminal`; `nova` kütüphanesine bağlı değildir |
| `detection` | PATH **ve mağaza `bin` dizinleri** üzerinden kurulum durumu (üç durumlu) | `which`, `store` |
| `store` | Mağaza kataloğu modeli, trust A–D, kurulum/uninstall, yıldız önbelleği | `serde`, `search` |
| `store::loader` | Gömülü mağaza kataloğu (`assets/store/*.toml`) | `store` |
| `store::remote` | İmzalı Nova-Store Releases istemcisi (minisign + trusted cache) | `minisign_verify`, `ureq`, `store::channel` |
| `store::channel` | İmzalı yayın ile imzasız `main` yedeği arasındaki seçim kuralı (`signed_first`) | — |
| `store::repo_sync` | İmzalı yenileme + imzasız `main` repo yedek senkronu | `store::remote`, `store::channel` |
| `store::stars` | GitHub yıldız sayısı; 7 günlük kalıcı önbellek (`<store>/stars-cache.toml`) | `ureq`, `toml` |
| `store::install` | SHA-256, zip-slip korumalı çıkarma, PM / arşiv kurulum | `sha2`, `flate2`, `tar` |
| `store::extras` | Arşivdeki man sayfaları ve kabuk tamamlamalarını bulup `$XDG_DATA_HOME` altına kopyalama / silme | `config` (ev dizini) |
| `store::http` / `store::net` | HTTPS indirme (boyut/zaman sınırı) | `ureq` |
| `store::registry` | Docker imajlarının yenisi var mı: kayıt yerlerine yalnızca özet ve etiket sorar, imaj indirmez | `ureq`, `serde_json` |
| `store::manifest` / `store::github` | Canlı sürüm takibi + Releases API | `update::Version`, `serde_json` |
| `search` | Arama metnini sadeleştirme (Türkçe `İ`/`ı`), alaka düzeyi (`Relevance`) ve sıralama | — |
| `search::words` | Sayfa görünümünün ortak araması: sözcük dizini, eş anlamlılar, tek harflik yazım hatası | — |
| `file_picker` | Salt okunur dosya seçici durumu | — |
| `media_launcher` | Dosyayı yapılandırılmış uygulamayla **kabuksuz** açma | `error` |
| `update` | Nova self-update (Releases ikili + `cargo install --git`), asset seçimi, restart | `ureq`, `sha2` |
| `update::verify` | Releases ikilisini kurmadan önce `SHA256SUMS.txt` doğrulaması | `store::install` |
| `progress` / `browser` | İlerleme durumları; `xdg-open` tarayıcı yardımcısı | — |

**Kural:** `ui` modülü sadece çizer; iş mantığı içermez. `app` modülü durum tutar, karar verir ve `ui` üzerinden render edilir.

Bir istisna: `ui` içindeki `truncate()` ve genişlik eşikleri çizimle doğrudan ilgili olduğu için `ui`'de durur, ancak bunlar saf fonksiyonlardır ve birim testleri vardır.

## Sayfa Görünümü

Nova bir soruyla açılır: "Ne yapmak istiyorsun?". Her ekran aynı biçimdedir:
üstte `nova@debian:mağaza/sistem` satırı, altında bir başlık, gerekiyorsa kısa
bir metin ve seçilebilen satırlar. Sekme, kutu, düğme yoktur. Tasarımın
gerekçesi: `docs/superpowers/specs/2026-12-23-sade-arayuz-ve-sunucu-rehberi-design.md`.

### Sayfa modeli

`App::page()` uygulama durumundan o anki sayfayı kurar, `ui::pages` çizer.
Sayfalar durum tutmaz. Kurulum bitince, tema değişince ya da başka bir sistem
seçilince bir sonraki çizimde sayfa kendiliğinden doğru görünür; eskimiş satır
kalmaz.

| Tür | Anlamı |
| --- | --- |
| `Page` | Yol, başlık, alt başlık, metin (`Block`'lar) ve satırlar |
| `Row` | Ad, yanında kısa not, seçilince altta görünen açıklama, Enter'ın işi (`Action`), `→` ile açılan bilgi |
| `Block` | Bir parça metin: paragraf, "etiket: değer", komut, tablo, komut çıktısı |
| `Tone` | Yazının anlamı (sönük, uyarı, komut…); rengini tema verir |
| `Action` | Enter'ın yapacağı iş. `run_action` yürütür; arama sonucu da aynı işi taşır |
| `PageId` | Hangi sayfa? Yalnızca kimlik taşır, içerik taşımaz |

`Nav` açılan sayfaların yığınını, her birinde seçili satırı ve arama metnini
tutar. Seçim satırın sırasıyla değil işiyle hatırlanır, liste değişse de aynı
satırda kalır.

Genişlik 104 sütun ve üstündeyse açıklama yanda, değilse altta durur; 64
sütunun altında satırda yalnızca ad kalır. 1×1'e kadar her boyutta çizilir ve
seçili satır görünür (`tests/pages_test.rs`).

İki konsolun yazı tipi dardır: Windows konsolu ve sunucunun kendi ekranı
(`TERM=linux`). Orada bulunmayan işaretler (`▌ ✓ ❯`) çizimden sonra
karşılıklarıyla değiştirilir. Hangi karşılıkların kullanılacağına açılışta bir
kez karar verilir (`ui::glyphs::for_this_terminal` → `App::safe_marks`);
`ui::draw` ortam değişkeni okumaz.

### Eski görünüm

`App::view` `Classic` ya da `Pages` olur. İkisi aynı durumu ve aynı işleri
kullanır; `prefs.classic_view` seçimi saklar. `App::new` testler için `Classic`
başlar, `main` ise `Pages` açar. Bu belgede "sekme", "panel" ve "modal" geçen
bölümler eski görünümü anlatır; sayfa görünümünde pencere (modal) açılmaz.

### Sade metinler (`content`)

Mağaza ve komut listeleri başka depolardan gelir, çalışırken yenilenir ve
konuyu bilen için yazılmıştır. Nova aynı kayıtların tek cümlelik sade karşılığını
kendi dosyalarında tutar ve kimlikle eşler. Metni olmayan kayıt kataloğun
açıklamasıyla görünür; yenilenen listeyle gelen kayıt bu yüzden kaybolmaz.

| Dosya | İçerik |
| --- | --- |
| `store.toml` | Uygulamaların ve türlerin metni, öne çıkanlar, hazır setler |
| `commands.toml` | Komutların metni, türler, işler, örneklerin adı ve açıklaması, bankada olmayan örnekler, hangi komutun hangi dağıtımda listelendiği |
| `lessons.toml` | Dokuz ders |
| `drills.toml` | Denetimli alıştırmalar: servis ve Docker işlerinin metni, hazırlığı, denetimi, temizliği |
| `packages.toml` | Mağaza uygulamalarının katalogda olmayan Homebrew, winget ve Termux paket adları |
| `settings.toml` | Makinenin ayarları, kurulum listesi, sık çıkan sorunlar ve güvenlik kontrolleri: metinleri, komutları, hâlleri |
| `tools.toml` | `assets/catalog/` içindeki Türkçe metinlerin İngilizcesi |

Testler gömülü listedeki her uygulamanın ve komutun metni olduğunu, metnin iki
dilde yazıldığını ve satıra sığdığını denetler.

Arayüz yazıları `Msg` anahtarlarıyla yedi dildedir, içerik Türkçe ve
İngilizcedir. `src/app/tests/page_languages.rs` İngilizce seçiliyken bütün
sayfaları dolaşır ve kalan Türkçe yazıyı yakalar.

### İşler (`app::work`)

Kurma, güncelleme ve kaldırma sayfası önce çalışacak komutun tamamını gösterir.
Enter'dan sonra işler sırayla yürür:

- Yönetici yetkisi istemeyen iş arka planda çalışır; sayfa son satırları
  gösterir, bu sırada gezilebilir.
- `sudo` isteyen iş gerçek terminalde çalışır: Nova ekranı bırakır, parolayı
  `sudo` sorar, bitince Nova döner. Aynı oturumda parola yeniden sorulmaz.
- Hata bilinen bir nedense (`parola yanlış`, `paket bulunamadı`, `ağ yok`)
  arayüzün dilinde söylenir; bilinmiyorsa programın kendi yazısı gösterilir.
- Çalışan iş durdurulabilir. İş sürerken Nova kapatılmadan önce sorulur, Nova
  güncellenmez ve görünüm değişmez.

`Enter` basılı tutulsa da ikinci bir işi başlatmaz: bir sayfa açıldıktan hemen
sonra gelen Enter yok sayılır.

### Makinenin ayarları (`settings`, `app::setup`)

Kurulum adımı, ayar, onarım ve güvenlik kontrolü aynı şeydir: `settings.toml`
içinde bir iş (`Task`). Farkları hangi listede durduklarıdır (`setup`,
`desktop`, `repairs`, `checks`, `folders`). Yeni bir ayar eklemek için çoğu
zaman yalnızca bu dosya değişir; durumu da olacaksa `settings::state` içine bir
kol eklenir.

Akış dört parçadır:

1. **Bakış.** `Seen`, `Eyes` üzerinden makineyi okur. Parola istemez, bir şey
   değiştirmez. Okuyamadığı alan `None` kalır; sayfa o durumda bir şey söylemez.
   Yavaş okunanlar arkadan gelir. Testler `Eyes` yerine sahte bir makine verir.
2. **Durum.** `settings::state` görülenden bir hâl (`states` içindeki anahtar)
   ve yargı çıkarır: iyi, yapılabilir, acele. Ana ekranın önerileri yalnızca
   acele olanlardan gelir.
3. **Plan.** `Plan` işin satırlarını bu makineye göre seçer (`when`, `unless`),
   yer tutucuları doldurur ve programla argümanları ayrı tutar. Ekranda gösterilen
   ile çalışan aynı plandır.
4. **Uygulama.** `app::work` adımları sırayla çalıştırır, biri başarısız olursa
   durur. Sonra makineye yeniden bakılır. Komutların hatasız bitmesi yetmez:
   beklenen hâl görülmediyse iş “uygulanamadı” der.

root'un dosyası önce kullanıcının geçici klasörüne yazılır, sonra
`sudo install` ile yerine konur. Dışarıda bırakabilecek işler (`lock`) bitince
kişiye girip giremediği sorulur; giremediyse geri alma satırları çalışır.

`sudo` olmayan makinede (root parolasıyla kurulan Debian) Nova kendini `su` ile
yeniden açmayı önerir. root olarak açılan Nova ortamdan yalnızca dil, tema ve
bulunulan sayfayı alır; PATH sabittir.

Bir işin sorusu (`ask`) kendi sayfasında sorulur, yazılan metin
`settings::answer::checked` denetiminden geçmeden komuta giremez.

### Yazılanı okumak (`diagnosis`, `app::pages::explain`)

Yalnızca bakan dört iş çıkan yazıyı yorumlar: `settings.toml` içinde
`explain = "stops" | "doors" | "disks" | "images"` yazar. `diagnosis` komutların yazdığını
alıp sonuca çevirir; komut çalıştırmaz, saf işlevlerden oluşur. İş bitince
`find_out` bir kez çağrılır, sonucu `Work.found` içinde kalır; sayfa her
çizilişte yeniden okumaz. Sonuç üstte, komutların kendi yazısı altta durur.

- Kayıt yoksa ya da nedeni yazmıyorsa sonuç da bunu söyler. Birden kesilen kayıt
  elektrik kesilmesi de donma da olabilir; Nova birini seçmez.
- Komut çalışamadıysa ya da `sudo` izin vermediyse sonuç çıkarılmaz, nedeni yazar.
- Kapının servisi ya da konteyneri `/proc/<pid>/cgroup` dosyasından okunur.
- `smartctl` bozulan diskte sıfırdan başka bir kodla çıkar. Bu kodlar `fine`
  içindedir: komut başarısız olmamış, haber vermiştir.
- Bunların hiçbiri Nova açılırken çalışmaz; yalnızca disklerin adı makineye
  bakılırken `/sys/block` altından okunur.

### Arkada çalışan işler (gece yedeği, bildirim, Docker kapıları)

Nova arkada çalışmaz ve açılırken yeni bir şey okumaz. Gece yedeği, telefona
haber ve Docker kuralları makineye konan systemd birimleridir; Nova silinse de
çalışırlar. Metinleri `settings.toml` içinde `file` + `lines` olarak durur, uzun
olanı ayrı betiktir (`script = "docker-wall"` → `assets/content/docker-wall.sh`).
Sayfada uzun dosyanın yalnızca ne çalıştırdığı görünür, tamamı **Komutları
kopyala** içindedir.

- Parola ve anahtar `/etc/nova` altında, yalnızca root'un okuduğu dosyalardadır
  (`private`). Uzak adres, bildirim konusu ve anahtar değişiklik listesine
  yazılmaz.
- **Docker.** Kurallar Docker'ın kendi `DOCKER-USER` zincirinden Nova'nın
  zincirine gider ve `ufw`'nin dosyalarından türetilir; `ufw` değişince yeniden
  yazılır. Bunu yapan başka kurallar varsa ya da Docker nftables kullanıyorsa
  betik hiçbir şeye dokunmadan durur.
- **SSH'de ikinci adım.** Önce kod sınanır, sonra on dakikalık bir geri dönüş
  zamanlayıcısı kurulur, en son SSH'nin ayarı değişir. “Girebildim” denince
  zamanlayıcı kalkar; denmezse ya da makine o sırada yeniden başlarsa ayar
  kendiliğinden geri alınır. Açık oturumlar kesilmez.
- Geri alma satırlarının koşulu (`when`) iş başlamadan önceki makineye bakar;
  işin kendi koyduğu dosyaya bağlanamaz.

### Site, özel ağ ve kap güncellemeleri

- **Site** (`assets/content/site.sh`). Her alan adı `/etc/caddy/nova` altında tek
  dosyadır; `Caddyfile`'a yalnızca bir `import` satırı eklenir. Ayarı önce
  Caddy'nin kendi hesabı sınar, kabul etmezse eski dosya geri konur. Nova'nın
  açtığı kapı, SELinux izni ve servis `/etc/nova/site-made` içine yazılır, son
  site kalkınca yalnızca onlar geri alınır.
- **Özel ağ** (`assets/content/private-net.sh`). Ayar `/etc/wireguard/nova.conf`
  içindedir. `/etc/nova/net` altında gizli olmayan kayıtlar durur: adres,
  cihazların adı, açılan kapılar. Nova durumu buradan `sudo` istemeden okur.
  Cihazın gizli anahtarı bir kez ekrana yazılır, sunucuda saklanmaz.
- **SSH'yi kapatmak** SSH'nin ayarına dokunmaz, güvenlik duvarına (`ufw` ya da
  firewalld) kural koyar. Sıra değişmez: önce son üç dakikada bağlanan cihaz
  aranır, sonra on dakikalık geri dönüş zamanlayıcısı açılır, en son kural konur.
  Zamanlayıcı onaya kadar açılışta da başlar. Giriş kapalıyken son cihaz
  çıkarılamaz.
- **Kap güncellemeleri.** `docker` çıktısındaki imaj adları `Order.registry` ile
  `store::registry`'ye gider; altı iş parçacığı kayıt yerlerine anonim sorar,
  bekleme on saniyeyle sınırlıdır. Sabit sürüm etiketinde aynı biçimdeki daha
  yeni etiket aranır. Yanıt gelmeyen imaj için "güncel" denmez. Hesap isteyen
  kayıt yeri ve Docker'ın sakladığı parolalar kullanılmaz.

### Aileler ve makineye bağlı işler

Her ailenin adımları ayrı tablodur (`apt`, `dnf`, `pacman`, `zypper`, `nix`,
`windows`, `mac`, `termux`); ailenin kendi tablosu `each` tablosunun önüne geçer.
openSUSE Tumbleweed `dup`, Leap `update` ile yenilenir.

- Aynı ailede değişen tek adım `when = ["@bayrak"]` ile ayrılır. Bayraklar
  (`plan::FLAGS`) görülen makineden gelir; `tool = "@bayrak"` işi uymadığı
  makinede gizler.
- **Takas dosyası** kendi klasöründedir ve bir systemd `.swap` birimiyle açılır;
  `/etc/fstab` değişmez. btrfs'te ayrı alt birim açılır.
- **DNS** systemd-resolved ya da NetworkManager'ın yanına konan tek dosyadır.
  İkisi de yoksa iş görünmez.
- **NVIDIA.** Kart `/sys/bus/pci/devices` altından bulunur. Dağıtımın sürücüsünün
  desteklemediği eski kartta ve imzasız modülün açılmayacağı makinede (Secure
  Boot) iş görünmez. Fedora'da önce her şey güncellenir: sürücü
  çekirdeğin yenisini de indirir ve yarım yenilenen sistem açılmayabilir.
- **Birimler** tek soruda okunur: `seen::UNITS` listesinde olmayan birim hep
  kapalı görünür. Yeni birim sorulacaksa listeye de eklenir, testler bunu yakalar.
- Video çözücülerin kurulu olup olmadığı arkadan gelen yavaş bakışta okunur.

### Sabitlenen sürümler (`store::held`)

Nova'nın ayrı bir listesi yoktur: sabit olanı paket yöneticisinin kendi kaydından
okur (`apt-mark`, `dnf versionlock`, `IgnorePkg`, `brew pin`,
`winget pin`) ve oraya yazar. Uygulama sayfası açılınca arkada okunur, açılışta
okunmaz. npm, cargo, pipx ve Nix'te böyle bir kayıt olmadığı için satır çıkmaz.

### Güvenlik raporu (`app::report`)

Güvenlik kontrolüne ilk girişte dışarıya açık kapılar, hesaplar ve yöneticiler
`state.toml` içindeki `known` alanına yazılır. Sonraki girişlerde orada olmayan
her şey sayfanın üstünde durur; kullanıcı “Bunları biliyorum” deyince o hâl
bilinen hâl olur. Karşılaştırma, sayfanın zaten yaptığı bakışı kullanır, ek komut
çalışmaz. Rapor belgeler klasörüne `0600` izniyle yazılır; makinenin adı, adresi
ve anahtarlar içine girmez.

### Yapılanların kaydı (`app::changes`)

Biten her kurma, kaldırma, uygulama ve geri alma `state.toml` içindeki `changes`
listesine yazılır: ne, ne zaman, hangi yanıtla. Komut ve parola yazılmaz. Geri
alma kayıttan değil işin kendi planından gelir; makinenin o anki hâli geri almaya
uymuyorsa satır yalnızca sayfayı açar. Liste makineye özeldir, `nova export`
dosyasına girmez.

### Denetimli alıştırmalar (`content::drills`, `app::pages::drill`)

Alıştırma beş parçadır: hazırla, dene, denetle, ipucu, temizle. Hepsi
`drills.toml` içindeki sh satırlarıdır, Nova'da sabit komut yoktur.

- Yalnızca `nova-alistirma` adlı servise, konteynere ve diske dokunulur; testler
  başka bir ada yazan satırı geri çevirir. Servis `systemctl --user` ile kurulur,
  root gerekmez.
- Denetim her koşul için `1` ya da `0` yazar. Önce `probe` çalışır: systemd ya da
  Docker yanıt vermiyorsa “yapılmadı” değil “bakamadım” denir.
- Docker yalnızca root'a açıksa komutlar `sudo docker` ile çalışır, parolayı
  terminalde `sudo` sorar.
- Temizlik sayfadan çıkınca ve Nova kapanırken çalışır. Başarısızsa elle
  yazılacak komut gösterilir. Biten alıştırmalar `state.toml` içindeki `drills`
  listesindedir.

### Komutu satıra getir (`nova pick`)

*Terminali rahatlat* ayarı kabuğa Ctrl+G ekler. Kısayol boş bir geçici dosya
açar, `nova pick <dosya>` çalıştırır ve dosyada yazanı satıra koyar; çalıştırmak
kullanıcıya kalır. Nova standart çıktıya değil dosyaya yazar, çünkü çıktı arayüzün
çizimine gider. Dosya yoksa ya da boş değilse `pick` başlamaz;
yanlış bir yol var olan dosyayı ezmez.

### Masaüstü uygulamaları (`desktop`, `app::desktop`)

Liste `assets/content/desktop.toml` dosyasındadır; Mağaza kataloğundan ayrıdır,
çünkü katalog `PATH`'teki program üstüne kuruludur. İş kimliği `desktop:` ile
başlar ve Mağaza işleriyle aynı sıradan (`app::work`) geçer.

| Sistem | Kurma | Kurulu olanı tanıma |
| --- | --- | --- |
| Debian, Ubuntu, Fedora, Arch | dağıtımın paketi, yoksa Flathub (`--user`) ya da Snap | `.desktop` dosyaları ve onların sahibi olan paket |
| Windows | `winget` | kaldırma kaydı ve Store uygulamaları |
| macOS | `brew --cask` | Uygulamalar klasörleri ve `brew` listesi |

- Sistemin kendi parçaları listelenmez; kaldırılamaz.
- Kendi uygulamalarımız GitHub'daki son sürümden iner. Dosya, aynı sürümün
  `SHA256SUMS` dosyasındaki özetle tutmazsa silinir ve kurulmaz.
- Dağıtımın paketi yoksa sürümdeki AppImage kurulur (`desktop::appimage`):
  dosya Nova'nın Mağaza klasöründeki `.appimage` altına, menü dosyası
  `~/.local/share/applications/nova-<kimlik>.desktop` olarak konur. Kurulu
  olduğu menü dosyasındaki `X-Nova-App` satırından anlaşılır. NixOS'ta,
  glibc'siz dağıtımda ve root hesabında önerilmez.
- `preview` yazan uygulamada asıl sürüm yoksa o etiketli önizleme iner; `web`
  yazan uygulama kurulmaz, sayfası tarayıcıda açılır.
- `tidies` işaretli adım (indirilen dosyayı silmek, diski çıkarmak) önceki adım
  başarısız olsa da çalışır.
- Sunucuda ve Android'de bu sayfalar yoktur.

### Uygulama açma

Uygulama varsayılan olarak Nova'nın penceresinde açılır: Nova alt ekrandan
çıkar, süreci bekler, kapanınca kendi ekranına döner. **Uygulamalar nerede
açılsın?** ayarı `launcher` yolunu (ayrı sekme) seçer.

### Arama

Yazmaya başlamak her sayfada aramayı açar. Uygulamalar, komutlar, konular,
sayfalar ve Nova'nın satırları tek dizinde aranır ve türüne göre gruplanır.
`search::words` sözcük tabanlıdır: ekleri ve büyük harfi ayırmaz, eş anlamlıları
(“şifre” / “parola”) bilir, tek harflik yanlışı hoş görür, anlamsız sözcük
sonucu boşaltmaz. Dizin listeler yenilenince yeniden kurulur. Eski görünümün
araması ayrıdır (aşağıda).

## Araç Kataloğu ve Yapılandırma (Faz 3)

### İki kaynak, tek model

| Kaynak | Yol | Sahibi | Güncelleme |
|--------|-----|--------|------------|
| Gömülü varsayılan | `assets/catalog/*.toml`, `include_str!` ile ikiliye gömülür | Uygulama | Değişebilir |
| Kullanıcı | `config::user_config_path()` → `$XDG_CONFIG_HOME/nova/config.toml` (yoksa `~/.config/nova/config.toml`) | Kullanıcı | Dokunulmaz |

Bu ayrım "kullanıcı verisi uygulama varsayılanlarından ayrıdır" ilkesinin uygulanışıdır: güncelleme yalnızca gömülü dosyayı değiştirir, kullanıcının eklediği araçlar ve favoriler yerinde kalır.

### Sorumluluk paylaşımı: serde tipleri vs. model

- `config` yalnızca **serde tiplerini** tanımlar: `ToolEntry`, `CatalogFile`, `UserConfig`, `UiConfig`, `LaunchKind`. Bunların tüm alanları `#[serde(default)]`'tir, böylece kullanıcı yalnızca değiştirmek istediği alanı yazabilir (`executable`, `id = "command"` takma adıyla da kabul edilir).
- `catalog::loader` dosyaları okur, ayrıştırır, birleştirir ve **ortaya çıkanı doğrular**.
- `catalog::catalog_entry_from_tool` tek bir `ToolEntry`'yi `CatalogEntry`'ye çevirir ve iş kuralı doğrulamasını yapar (boş `id` yok, kategori bilinen sekizden biri, `executable` yol değil, boş argüman yok, `command_help` için boş olmayan `help_text`).

Bu bölünme bağımlılık döngüsünü önler: `catalog` → `config`, tersi değil. `loader`'ın `catalog`'a bağımlı olması sorun değildir, çünkü `catalog` onu tanımaz.

### Birleştirme kuralı (`id` anahtarı)

`loader::merge_with_user(builtin_entries, user_config)`:

1. Gömülü kayıtların her biri için aynı `id`'ye sahip kullanıcı kaydı varsa `CatalogEntry::merge_user` uygulanır.
2. Kullanıcı dosyasında olmayan gömülü kayıtlar olduğu gibi kalır.
3. Yalnızca kullanıcı dosyasında olan kayıtların hepsi `catalog_entry_from_tool` ile doğrulanıp listenin sonuna eklenir; `origin = User` ile işaretlenir.
4. Sonuç `validate_merged` ile tekrar kontrol edilir (`validate_merged`, serde katmanını atlayan yollar için de geçerlidir).

`merge_user` ayrıntıları — hepsi birim testiyle kilitli:

| Alan | Kural | Gerekçe |
|------|-------|---------|
| `name`, `description`, `category`, `executable`, `help_text`, `info_text`, `alternative_to` | Boş değilse kullanıcı kazanır, boşsa varsayılan kalır | Kısmi yapılandırma (`id` + `favorite`) mümkün olsun |
| `args` | Yalnızca **boş değilse** değiştirilir | `args = []` yazmak "varsayılan argümanları sil" anlamına gelmemeli |
| `favorite` | Her zaman kullanıcıdan | Kalıcı favori tohumu |
| `launch_kind` | Varsayılan `interactive` değilse, ya da zaten `interactive` ise uygulanır | Kullanıcı bilinçli olarak `interactive` verip varsayılanı ezebilsin |
| `working_directory` | `WorkingDirChoice::Plain` ise uygulanır | `custom`/`project` yol gerektirir; yolsuzsa `Invalid` ile reddedilir |

`validate_merged` kategori dışı değerleri, `/` içeren `executable`'ları ve `help_text`'siz `command_help` kayıtlarını reddeder. `Catalog::from_entries` ayrıca boş katalog ve yinelenen `id` durumunu reddeder.

### Hata mesajları

Ayrıştırma hatası dosya adını ve `toml`'un verdiği satır/sütunu taşır:

```
'<yol>' geçerli TOML değil: TOML parse error at line 1, column 8 ...
```

İş kuralı hatası hangi `id`/alanla ilgili olduğunu söyler. `main()` bu metni `NovaError::Config` içine sarar ve **kataloğu alt ekrana geçmeden önce** yükler, böylece hata normal terminalde okunabilir kalır.

### Gevşeklik kararı: kullanıcı dosyası araçsız olabilir

Kullanıcı dosyası yoksa yalnızca gömülü katalog kullanılır. Dosya varsa ama `tools` boşsa (`[ui]` ayarı dışında bir şey yok), birleştirme **atlanır** ve gömülü katalog döner. Aksi hâlde `merge_with_user` "katalog boş olamaz" hatası verirdi — oysa kullanıcı yalnızca bir ayar değiştirmiş olabilir. Bozuk TOML hâlâ hatadır.

### Test enjeksiyonu

`loader::load_with_builtin(entries, user_path)` gömülü katalog yerine verilen listeyi kullanır. `load(path)` bundan ibarettir. Entegrasyon testleri `builtin_catalog()` + `Catalog::from_entries` ya da `load_with_builtin` kullanır; hiçbir test kullanıcının gerçek `config.toml` dosyasına bağımlı değildir.

## Başlatma Türü (`LaunchKind`) — `LaunchMode`'dan ayrı

`LaunchMode` (`Terminal` / `Background` / `Detached`) *nerede* çalıştırılacağını, `LaunchKind` ise *ne* yapılacağını söyler:

| `LaunchKind` | Davranış | `LaunchAction` |
|--------------|----------|----------------|
| `Interactive` (varsayılan) | Program olduğu gibi yeni sekmede başlatılır | `Program` |
| `CommandHelp` | Araç **çalıştırılmaz**; TOML'daki sabit `help_text` bir sayfalayıcıya verilir | `CommandHelp` |
| `ShellIntegrationInfo` | Araç çalıştırılmaz; `info_text` görünümü açılır | `IntegrationInfo` |
| `CustomCommand` | Kullanıcının `args`'ı aynen uygulanır | `Program` |

`CommandHelp` için `--help` çalıştırılmaz: bilinmeyen bir araçta alt süreç başlatmak davranışı öngörülemez kılar; metin katalogla birlikte sürümlenir. `LaunchKind::mark()` yalnızca `Interactive` dışındaki türler için detay alanında işaret üretir.

`CustomCommand` dışındaki türlerde kullanıcı `args`'ı birleştirme sırasında uygulanır (yukarıdaki tablo); bu, "varsayılan argümanlar yalnızca gerekli ve güvenli olduğunda" ilkesinin koddaki karşılığıdır.

### stdin sorunu ve geçici dosya

Konsole, `-e` ile başlattığı programa **stdin yönlendiremez** (gerçek Konsole 26.08.2 üzerinde doğrulandı). Sayfalayıcıya metin vermek için kabuk kullanmak (`sh -c "… | less"`) yasaktır. Çözüm:

1. `LaunchRequest::set_stdin(bytes)` isteğe metin koyar.
2. `write_stdin_file()` `std::env::temp_dir()` altında benzersiz, `0700` izinli bir klasör oluşturur; içindeki `help.txt` dosyası `create_new` ve Unix'te `0600` izinleriyle açılır.
3. Konsole, Nova'yı dahili sayfalayıcı modunda açar. Bu mod sayfalayıcıyı dosyayla başlatır ve sayfalayıcı kapandıktan sonra dosyayı siler.
4. Sayfalayıcı `handlers: ["less", "more"]` listesinden PATH'te bulunan ilk adaydır. `find_handler` hiçbirini bulamazsa başlatma açık hatayla reddedilir; `cat` kullanılmaz (tek sayfada kaybolur, kaydırma yok).

Dosya, Konsole'nin asenkron olarak okumasına fırsat vermek için sayfalayıcı kapanana kadar tutulur. Sayfalayıcı kapanınca dosya ve boş klasör silinir. Konsole isteği başarısız olursa Nova oluşturduğu dosyayı temizler; Konsole dahili modu hiç başlatamazsa dosya ve klasör geçici dizinde kalabilir.

## Kurulum Durumu Modeli (üç durumlu)

`detection::InstalledStatus` üç değerlidir:

| Değişken | Anlamı |
|----------|--------|
| `Installed` | Çalıştırılabilir dosya PATH üzerinde bulundu, `resolved_path` dolu |
| `Missing` | Arandı ve bulunamadı |
| `Unknown` | Durum belirlenemedi (boş komut adı, PATH okunamadı vb.) |

Kritik detay: `CatalogEntry::new(...)` durumu **her zaman** `detection::resolve` ile çözer. Hiçbir girdi sessizce `Unknown` varsaymaz; `Unknown` yalnızca gerçekten belirlenemediğinde oluşur. Bunun sonucu olarak `Catalog::missing()` yalnızca `Missing` girdileri döner — `Unknown` olanlar güvenilmez olduğu için "kurulu değil" sayılmaz.

Doğrulama yalnızca PATH taramasıdır (`which`). Hiçbir araç tespit için çalıştırılmaz, `--version` bile çağrılmaz. `executable` boşsa komut adı `id`'den gelir; bu da boşsa `Unknown` olur. Tespit sonucu araç eksik olsa da kayıt listede kalır (`✗` ile görünür).

`symbol()` / `label()` UI metnini üretir, fakat renk seçimi `ui::status_color()` içindedir; model renk bilmez.

## Arama ve Normalizasyon

Araçlarım ad, komut adı, kategori (tam ya da kısa ad) ve açıklamada arar.
Mağaza bunlara ek olarak kaynak deposunun yolunda arar (`sahip/depo`, ör.
`sharkdp`). Kaynak adresinin alan adı aranmaz: kaynakların çoğu `github.com`'da
olduğu için "git" ya da "hub" araması neredeyse bütün mağazayı getirirdi.

Karşılaştırma `search::normalize()` üzerinden yapılır. Bu fonksiyon yalnızca
`to_lowercase()` değildir; Türkçe için iki düzeltme yapar:

- `İ` → `i` + birleşik nokta (`U+0307`) olarak açılır; birleşik nokta atılır. Aksi hâlde `"SİSTEM"` araması `"Sistem"` ile eşleşmez.
- Büyük `I` ASCII `i` (`U+0069`) olur, ancak Türkçe küçük `ı` `U+0131`'dir; `ı` da `i`'ye çevrilir. Aksi hâlde `"BAĞLANTI"` araması `"Bağlantı"` ile eşleşmez.

Bu, tam bir Unicode case-folding değildir; arama amacıyla yeterli, öngörülebilir bir sadeleştirmedir.

**Sıralama.** Sonuçlar en iyi eşleşme üstte gelir. Bir kaydın düzeyi
(`search::Relevance`) eşleştiği en güçlü yerdir:

1. Ad ya da komut aynen sorgu (`rg` → ripgrep)
2. Ad ya da komut sorguyla başlıyor (`git` → GitHub CLI)
3. Adda bir kelime sorguyla başlıyor (`cli` → GitHub CLI)
4. Sorgu adın içinde geçiyor (`git` → lazygit)
5. Kategori
6. Açıklamada bir kelime sorguyla başlıyor
7. Sorgu açıklamanın içinde geçiyor
8. Yalnızca kaynak deposunun yolu (Mağaza)

Aynı düzeydekiler katalog sırasını korur. Mağaza'da popülerlik sıralaması
(`y`) açıkken düzey yine önce gelir; popülerlik her düzeyin içini sıralar.
Böylece komutu aynen `rg` olan ripgrep, deposunun yolunda "rg" geçen daha
popüler llama.cpp'nin (`ggml-org/…`) üstünde kalır.

Eşleşme ve sıra tek yerden gelir: `CatalogEntry::search_rank()` ve
`StoreEntry::search_rank()`. `Catalog::search()`, `App::matches_search()`,
`App::filtered_tools()` ve `Store::search()` bunları kullanır; süzme ile
sıralama birbirinden ayrışmaz. Sorgu tek parça aranır: `"nova test"` yalnızca
bu iki kelimeyi yan yana içeren alanlarla eşleşir. Komut Rehberi'nin araması
ayrıdır (tam ad, ad başı ve niyet puanı; bkz. `filtered_bank_commands`).

**Komut paleti (`app::palette`, `:` / `Ctrl+P`):** Kurulu ve gizli olmayan
araçları, bu makinenin mimarisinde gösterilen Mağaza kayıtlarını, banka
komutlarını (ad, kimlik, kategori ve özet) ve Nova eylemlerini aynı
`search::Query::rank()` ile tek listede sıralar. Sıra önce alaka düzeyi, eşitse
tür (eylem, araç, komut, Mağaza) ve kaynak sırasıdır; en fazla
`PALETTE_LIMIT` (50) sonuç gösterilir. Boş sorgu yalnızca eylemleri listeler.
Eylem adları kısayol yardımındaki yerelleştirilmiş etiketlerdir, böylece
palette arayüz dilinde aranır. Enter bilerek **başlatmaz**: araç, kayıt ya da
komut kendi sekmesinde seçilir (`open_tool_in_launcher`,
`select_store_app_by_id`, `open_command_card`); başlatma bir Enter daha
ister. Yanlış satırda Enter böylece bir programı ya da kurulumu tetiklemez.
Eylemler kısayol tuşlarının çağırdığı yöntemleri çağırır; eylem bir pencere
açarsa (ör. güncelleme merkezi) palette onun yerine geçer. `Ctrl+P` arama
sırasında da çalışır, açık bir pencere varken çalışmaz (pencerenin metin
alanına yazılan `p` bozulmasın). Paletteyken harfler (`j`, `k`, `q` dahil)
sorguya gider; gezinme yalnızca ↑↓ ve fare tekerleğiyledir.

**Arama ile kategori ilişkisi:** Arama sırasında seçili kategori filtresi uygulanmaz. Aksi hâlde kullanıcı "AI ve Kodlama" seçiliyken `tmux` gibi başka kategorideki bir aracı asla bulamazdı. Arama favori filtresinin üzerine uygulanır (favoriler açıksa yalnızca favoriler içinde arar).

## Uyarlanabilir Düzen (`ui`, eski görünüm)

Düzen terminal boyutuna göre üç genişlik moduna ve bir yükseklik eşiğine sahiptir. Eşikler `const` ve derleme zamanında tutarlılığı `const` bloklarıyla doğrulanır:

| Bölge | Eşik | Davranış |
|-------|------|----------|
| Geniş | ≥ `WIDE_MIN_WIDTH` (70) | Sütunlar ekran başına `prefs.pane_sizes.{tools,store,commands,settings}` ile kalıcıdır. `Tab`/`Shift+Tab` görünür panelleri (sekme, liste, detay, alt aksiyon) döngüler; odaklı panel `-`/`+` ile boyutlanır (yatay→genişlik, dikey→yükseklik; kardeşten yer çalar). Eski `pane_secondary_width` / `pane_list_width` yalnızca yedek okumadır |
| Orta | 45–69 | Tek sütun; kategori adı araç paneli başlığında; detay görünür. Mağaza sekmesinde kategoriler üstte, uygulamalar altta |
| Dar | < 45 (`MEDIUM_MIN_WIDTH`) | Yalnızca araç listesi; detay gizli; durum satırında yol gösterilmez |
| Sıkı ipucu | < 52 (`TIGHT_HINT_WIDTH`) | Arama/yardım/durum metinleri kısa biçime düşer |
| Kısa yükseklik | < 14 (`TALL_MIN_HEIGHT`) | Yardım paneli tek satıra iner |
| Yardım açık | `CONTENT_MIN_HEIGHT` (5) + `HELP_HELP_MAX_HEIGHT` (10) | Panel tuş tablosu, dosya yolları ve çalışma dizini için büyür |

Detay panelinin yüksekliği sekmeye göre değişir: araç detayı 8 satır
(`DETAIL_ROWS`), mağaza detayı 13 satır (`STORE_DETAIL_ROWS`) — mağaza detayı
sürüm, canlı takip, kurulum yöntemi ve güven sınıfı (A/B/C/D) taşır. Mağaza
detayı ekrana sığmayacak kadar büyürse içerik alanı korunacak şekilde
kırpılır; yardım paneli büyürken mağaza sekmesinde içerik alanı daralmaz.

Yardım panelinin yüksekliği iki durumda hesaplanır. Normalde `tall` ise 3 satır, değilse 1 satırdır. `?` ile yardım açıldığında panel `height - (başlık + arama + CONTENT_MIN_HEIGHT + detay + durum)` satır alır, en fazla `HELP_HELP_MAX_HEIGHT` olacak şekilde sınırlanır ve en az 1 satırdır. Böylece araç listesi 5 satırdan aza düşmez, tuş tablosu da kırpılmaz. Yükseklik yettiğinde `help_full_lines` 8 satır basar: 5 tuş satırı + `config`/`state` yolları + çalışma dizini. Dar genişlikte (`< WIDE_MIN_WIDTH`) `help_full_lines_narrow` tek sütunlu, en sık kullanılan tuşları önce veren bir liste kullanır; kırpılma kaçınılmazsa en az kritik tuşlar kesilir. Sıkı genişlikte tek satıra indirme (`short_line`) yalnızca yardım kapalıyken uygulanır — açık bir yardım ekranı tek satıra çökmez. Bu davranışın kırpma geri dönüşü `tests/tui_experience_test.rs` içindeki `help_screen_shows_full_key_table_and_paths_when_open` ve `help_screen_renders_without_panic_on_small_terminals` testleriyle korunur.

Tüm metin kesme işlemleri `truncate()` ile karakter bazında yapılır (bayt değil), bu yüzden Türkçe karakterlerde ve emoji genişliğinde panik oluşmaz. `Paragraph` widget'ı alan kenarında zaten kırpar; bu nedenle satırlar ayrıca kesilmek zorunda değildir.

`narrow_mode` `app` durumunda tutulur, çünkü tuş davranışını da etkiler (dar modda `h`/`←` odak değiştirmez). `Resize` olayında güncellenir ve dar moda geçilirse odak araç paneline alınır.

## Komut Rehberi Görünümleri (komut kartı + hızlı referans)

Komut Rehberi iki farklı görünüm sunar.

### Komut kartı (`ui::guide_detail::command_detail_lines`)

Detay paneli tek duvar metin değildir; bölüm sırası sabittir:

```
başlık + rozetler → özet → SÖZDİZİMİ → SEÇENEKLER → ÖRNEKLER → İPUCU
                  → NE ZAMAN İŞE YARAR → platform / risk / paket / ilişkili
```

- `SEÇENEKLER` iki sütunlu **hizalı** tablodur (bayrak + uzun bayrak + açıklama); dar
  panelde (`< NARROW_TABLE_WIDTH`) kart düzenine düşer.
- `ÖRNEKLER` her örnek için yuvarlak çerçeveli kart çizer: başlık, sağda zorluk/risk
  rozetleri, `$` istemli komut satırı ve açıklama. Zorluk sıralaması yalnız açık
  `difficulty` alanına bakar (risk asla sıralama anahtarı değildir).
- `İPUCU` **yalnız gerçek veriden** gelir: `when_to_use`, yoksa `expected_effect`. Veri
  yoksa blok hiç çizilmez.
- Katalogda örnek **çıktısı** alanı bulunmadığı için örnek kartında çıktı bloğu
  çizilmez — uydurma çıktı gösterilmez.

Banka modeli buna üç **isteğe bağlı (additive)** alan ekler: `when_to_use`,
`expected_effect` (komut düzeyi) ve `long` (bayrak uzun biçimi). Alanlar yoksa
`serde` varsayılanıyla boş gelir; eski kataloglar çalışmaya devam eder.

### Hızlı referans (`ui::quick_reference`, `CommandsBrowseMode::QuickReference`)

Komut Rehberi’nin **yedinci** gezinme modudur. Kategori ve mod sütunlarının yanında
kalan alanın tamamını geniş tabloya verir:

- Üstte mod **sekme şeridi** (aktif sekme altı çizili), altında **süzgeç satırı**
  (`bölüm` / `seviye` / `risk` / `süz`) ve sağda satır sayısı.
- Tablo sütunları: `KOMUT · NE YAPAR · ÖRNEK · SEVİYE · RİSK`. Örnek sütunu katalogdaki
  ilk örnektir; örnek çıktısı olmadığı için çıktı sütunu yoktur.
- `bölüm` süzgeci mod başına ayrı alanda tutulur (`commands_quick_category`); `b` tuşu
  döngüler, `x` temizler. `seviye` (`Başlangıç+` dâhil — `LearningLevelFilter::AtLeastBeginner`)
  ve `risk` mevcut banka süzgeçlerini paylaşır.
- Bu modda yan detay sütunu açılmaz. Tablo **birincil görünümdür**: kart şeridi
  kapalıyken tablo tüm içerik alanını kaplar. `Enter` kartı açar (aynı
  `commands_detail_lines`, alt şeritte), `Esc` kapatır — tasarım-1 kartı tasarım-2
  tablosunun üstüne gelir.
- Tablo yerleşimi **tek kaynaktan** hesaplanır (`ui::quick_reference::table_layout`):
  çizim (`ui::draw`) ve fare eşlemesi (`row_index_at_y`) aynı `top`/`height`
  değerlerini kullanır. Ayrı hesaplanırsa tıklamalar satır kayar.

**Karar:** mevcut altı mod korunur; hızlı referans yedinci mod olarak **eklenir**.
Görev odaklı bilgi mimarisi (Başlangıç → Göreve göre → Kullanım bağlamı → …) bozulmaz,
ileride mod şeridi tamamen sekmeye dönüşürse tek değişiklikle yapılabilir.

## Kullanıcı Geri Bildirimi

`app.status_message` anlık geri bildirim taşır: favori eklendi/çıkarıldı, arama sonucu sayısı, başlatma reddi, "başlatma henüz bağlı değil" mesajı.

İki kural:

1. Boşluk, `status_message` yoksa gösterilir. Mesaj her zaman seçili araç bilgisinin **üzerinde** önceliklidir — aksi hâlde kullanıcı eyleminin sonucunu göremez.
2. `↑`/`↓` gezinme mesajı temizler, böylece eski bir mesaj kurulum durumunu kalıcı olarak gizlemez.

`Enter` duruma göre üç farklı mesaj üretir (kurulu → başlatma isteği, kurulu değil → red, bilinmiyor → red). Faz 2'den itibaren kurulu araç için mesaj `launcher`'dan gelen sonuçtur; kurulu olmayan / bilinmeyen durumda `app` başlatıcıyı **hiç çağırmaz**, çünkü kullanıcıya en yakın yerde reddetmek gereksiz bir emülatör aramasını da önler. Bu kontrol `launcher` içinde ayrıca tekrarlanır (savunma katmanı).

## Başlatma Mimarisi (Faz 2)

Katmanlar, her biri tek bir soruya cevap verecek şekilde ayrılmıştır:

| Katman | Soru | Yan etki |
|--------|------|----------|
| `LaunchRequest::from_entry` | *Ne*, *hangi argümanlarla*, *hangi dizinde*? | Yok (süreç başlatmaz) |
| `TerminalAdapter::build_args` | Emülatör bu isteği nasıl komut satırına çevirir? | Yok (yalnızca `Vec<OsString>`) |
| `ProcessSpawner::spawn` | Emülatör süreci başladı mı? | Süreç oluşturur, PID döner |
| `LaunchOutcome` | Kullanıcıya ne söylenebilir? | Yok |

Bu ayrımın amacı, testlerin gerçek bir Konsole açmadan tüm yolu sınaması ve "istek oluşturuldu" ile "uygulama açıldı" iddialarının karışmamasıdır.

### Terminal adapter komutu (plugin sistemi yoktur)

Yeni bir emülatör eklemek `TerminalAdapter` trait'ini uygulayan bir struct yazmak ve `TERMINALS` listesine bir satır eklemekten ibarettir. Dinamik yükleme, harici yapılandırma veya plugin keşfi yoktur — bu, Faz 2 kapsamı dışında bırakılan bilinçli bir sadeleştirmedir.

`preferred` boşken önce `$TERMINAL` (basename bilinen bir adapterse) denenir; sonra `TERMINALS` sırayla `which` ile aranır. Hiçbiri bulunamazsa hata, **aranan** komut adlarını içerir.

### Konsole adapteri ve doğrulanmış argüman sırası

```
konsole --new-tab --workdir <dizin> -e <program> <argümanlar...>
```

- `-e` Konsole'de **tüm izleyen argümanları yakalar**, bu yüzden son seçenek olmak zorundadır. Birim testi (`konsole_dash_e_is_last_option_then_program`) bu sırayı kilitler.
- `--new-tab`: mevcut Konsole penceresinde sekme ister. Hiç pencere yoksa Konsole yeni bir pencere açar; yine de Nova'dan bağımsızdır.
- `--workdir` **geçersiz bir dizin verildiğinde hata vermez, sessizce `$HOME`'a döner** (gerçek Konsole 26.08.2 üzerinde doğrulandı). Bu yüzden dizin doğrulaması Nova'da zorunludur.
- Aracın programı ve argümanları kabuktan geçmez; `Command::new(program).args(...)` ile ayrı ayrı verilir.

### Çalışma dizini modeli

`WorkingDirectory` (katalog modeli, UI'dan bağımsız):

| Değişken | TOML değeri | Davranış |
|----------|-------------|----------|
| `Current` / `Home` | `current` (veya boş) / `home` | `$HOME` |
| `Custom(PathBuf)` | `custom` + `working_dir_path` | Aracın kendi dizini (ör. bir Git deposu) |
| `Project(PathBuf)` | `project` + `working_dir_path` | Proje dizini |

`resolve()` → `resolve_directory(selection, home, validator, tool_name)`:

1. Aday yol `DirectoryValidator::validate` ile kontrol edilir (`is_dir` + `canonicalize`, sembolik bağlantı ve göreli parçalar çözülür).
2. Geçerliyse kanonik tam yol döner.
3. Değilse **asla** sessizce ev dizinine düşülmez; açık hata verilir. Kullanıcı yanlış dizinde açılmış bir araç görmemeli.

`DirectoryValidator` trait'i, `resolve_directory`'nin dosya sistemi olmadan test edilmesini sağlar; üretimde `FsValidator` kullanılır.

`WorkingDirectory::Current` için ev dizini boşsa (yani `$HOME` yoksa) da hata verilir; ev dizini "güvenli varsayılan" olarak varsayılmaz.

### Ayrık başlatma

`CommandSpawner`, emülatörü `stdin/stdout/stderr = Stdio::null()` ile başlatır ve **beklemez**. Gerekçe: Konsole bir kabuktan başlatıldığında çocuk süreç sonlanana kadar ön planda kalıp ebeveynin stdio'sunu tutarı; TUI bundan donmamalıdır. `child.id()` okunduktan sonra `drop(child)` yapılır.

Bu, Nova'nın süreci yeniden sahiplenmediği (reap etmediği) anlamına gelir; PID yalnızca raporlama içindir, süreç yönetiminin sahibi değildir.

### "İstendi" ile "açıldı" arasındaki sınır

`LaunchOutcome::message()` bilinçli olarak "açıldı" demez:

> `'<araç>' Konsole içinde yeni sekmede başlatılması istendi (dizin: <yol>) — sekmenin açıldığını Nova doğrulayamaz, Konsole penceresine bak.`

Süreç `spawn` edilmesi yalnızca Konsole ikilinin çalıştığını kanıtlar; yeni sekmenin açıldığını, aracın PATH'te bulunduğunu veya aracın kendisinin çalıştığını kanıtlamaz. Nova IPC ile sekme takibi yapmaz.

### Hata yönetimi

Başlatma hataları `NovaError::Launcher(String)` olarak döner ve `app::select_tool` bunu **yalnızca** `status_message`'a yazar. `App::handle_key` bu mesajlar için hata döndürmez; bu yüzden hatalı bir başlatma TUI'yi bozmaz veya sonlandırmaz. Ana döngüye yalnızca gerçek TUI/IO hataları (`NovaError`) çıkar.

Sıra önemlidir: kurulum durumu ve çalışma dizini, süreç başlatılmadan **önce** doğrulanır; emülatör araması da doğrulamalardan sonra yapılır. Böylece geçersiz bir girdi hiçbir zaman yarım kalmış bir Konsole sürecine yol açmaz.

### Test enjeksiyonu

- `launch_with(entry, home, &spawner)`: `ProcessSpawner` enjekte edilebilir (kaydeden sahte spawner). Gerçek Konsole gerekmez.
- `App::set_launcher(LaunchFn)`: `app` içindeki başlatıcı fonksiyon işaretçisi testlerde değiştirilir; `select_tool` yolunun tamamı (reddetme dahil) süreç başlatmadan sınanır.

## Ana Döngü (`app::run`)

1. `terminal.draw(|f| ui::draw(f, &app))` — ekranı yeniden çizer.
2. `EventReader::next_event()` — 100 ms zaman aşımıyla bir terminal olayı okur.
3. Olaya göre:
   - `Quit` → `running = false`, döngü biter.
   - `Key` → `app.handle_key()` — arama, gezinme, seçim, çıkış.
   - `Resize` → `app.narrow_mode` güncellenir.
   - `Ignored` → yoksayılır.

`App::handle_key` `pub`'dır: ana döngü ve entegrasyon testleri aynı yolu kullanır, böylece testler gerçek kullanıcı davranışını sınar.

Her karede yeniden çizim yapıldığı için yeniden boyutlandırma ayrı bir "durum" tutmaz; bir sonraki kare yeni boyutla çizilir. Düzenler `Constraint` tabanlı olduğundan taşma üretmez.

### Sekme durumu ve Esc sırası

Etkin ekran tek bir `App::tab` değeridir (`Tab::{Tools, Commands, Store, Settings}`)
ve yalnız `App::set_tab` ile değişir. Ayarlar'ın tema/dil yan paneli
`settings_picker: Option<SettingsPicker>` olarak tutulur: iki seçici aynı anda
açık olamaz ve `set_tab` Ayarlar'dan çıkarken seçiciyi kapatır, bu yüzden seçici
başka bir sekmede açık kalamaz (ör. `R` ile Ayarlar'dan araç başlatınca).

Modal yoksa `Esc` `handle_esc` üzerinden şu sırayı izler: Ayarlar seçicisi →
klavye yardımı (`?`) → Komut Rehberi'nde bir seviye yukarı (`commands_esc_back`)
→ odak bir panel geri → Araçlarım → çıkış onayı. Uygulama yalnız Araçlarım'da art
arda iki `Esc` (ya da `q`) ile kapanır.

## Terminal Yaşam Döngüsü (`main.rs` + `terminal_guard.rs`)

Tüm geri yükleme mantığı `src/terminal_guard.rs` içindedir; `main.rs` yalnızca sırayı kurar (`TerminalGuard` RAII + panik hook'u):

0. `run()`, terminale dokunmadan önce kataloğu (`load_default`) ve `state.toml`'u okur. Bozuk katalog Nova'yı açmaz, hatayı yazar. `state.toml` uyarıları (bozuk dosya, bulunamayan klasör, yüklenemeyen araç) arayüzün diliyle ilk sayfanın altında görünür (`App::starting_notes`).
1. Panik hook'u terminal hazırlanmadan **önce** kurulur; önceki hook korunur ve panik mesajı yine yazdırılır. Hook, terminal hazırlık adımlarının paylaşılan ilerleme bilgisini izler.
2. Raw mode ve alt ekran geçişleri denenmeden önce guard'a işaretlenir. Hazırlık başarısız olursa yalnızca denenmiş adımlar geri alınır; raw mode açılamadıysa alt ekran çıkış dizisi yazılmaz.
3. Uygulama çalışır.
4. `Drop` — hata olsa bile — yalnızca işaretlenmiş `disable_raw_mode()` / `LeaveAlternateScreen` adımlarını çağırır. Alt ekran bırakılmadan önce temizlenir: sunucunun kendi ekranında ikinci bir ekran yoktur, temizlenmeyen görüntü orada kalırdı. Geri yükleme işaretleri atomik olarak tüketildiğinden panic hook ile `Drop` aynı işi iki kez yapmaz.

Doğrulama: normal çıkışta `\x1b[?1049h`/`\x1b[?1049l` çifti görülür; gerçek terminali olmayan ortamda (PTY ustası kapanınca) Nova asılı kalmaz (bkz. Bilinen Eksiklikler).

## Hata Yaklaşımı

Tüm hatalar `NovaError` enum'ı üzerinden temsil edilir. `std::io::Error`, `toml::de::Error`, `toml::ser::Error` için `From` dönüşümleri mevcuttur. `main.rs` hata olduğunda `NovaError` döndürür ve `TerminalGuard`'ın `Drop` sayesinde terminal temizlenir.

## Test Stratejisi

| Katman | Dosya | Kapsam |
|--------|-------|--------|
| Birim (sayfalar) | `src/app/tests/page*.rs` | Sayfa görünümü tuşlarla gezilir: sahte makine, saat, pano ve süreçlerle (`work::World`). Kurma, güncelleme, arama, yedi dil |
| Birim (rastgele) | `src/app/tests/page_random.rs` | Binlerce rastgele tuş, tıklama ve pencere boyutu: Nova kapanmaz, takılmaz, seçili satırı kaybetmez. Aynı tohum aynı yolu yürür |
| Entegrasyon | `tests/pages_test.rs` | Sayfaların ekrana çizimi, her pencere boyutu, fareyle seçim |
| Birim (`content`) | `src/content/*.rs` | Her kaydın sade metni var mı, satıra sığıyor mu, kimlikler listelerde duruyor mu |
| Birim (lib) | `src/**/mod.rs` `mod tests` | Normalizasyon, durum çözümü, `truncate`, düzen eşikleri, TOML ayrıştırma/birleştirme |
| Entegrasyon | `tests/catalog_test.rs` | Gömülü katalog içeriği (zoxide/HTTPie yok, başlatma türleri, alternatifler), bozuk TOML, kullanıcı dosyası birleştirme, kısmi kayıt, doğrulama hataları, Türkçe arama, tespit |
| Entegrasyon | `tests/tui_experience_test.rs` | `handle_key` üzerinden gezinme, arama, favori, Esc sırası, `Enter` davranışı (`set_launcher` ile enjekte edilen başlatıcı), boş kategori |
| Entegrasyon | `tests/launcher_test.rs` | İstek → adapter → spawn yolu: içinde boşluk/özel karakter olan yollar, geçersiz dizinler, eksik araç, emülatör yokluğu, kabuk kullanılmadığı, ayrık başlatma, `from_entry_with_project` proje geçersiz kılma |
| Entegrasyon | `tests/personalization_test.rs` | Favoriler, geçmiş, gizlenen araçlar, özel araç formu, silme, proje dizinleri, `state.toml` yazma/hata yolları |
| Entegrasyon | `tests/render_layout_test.rs` | `tool_row_widths` satır düzeni; dar/geniş eşiklerde sütun bölüşümü |
| Birim (`launcher`) | `src/launcher/*` `mod tests` | Konsole argüman sırası (`-e` son, stdin yolu en sonda), `resolve_directory` (sahte doğrulayıcı), hata metinleri, proje dizini geçersiz kılma |
| Birim (`terminal_guard`) | `src/terminal_guard.rs` `mod tests` | Taklit `TerminalState` ile normal/hata/panik yollarında geri yükleme sırası |

Gerçek Konsole süreci **hiçbir testte** başlatılmaz; gerçek ortam doğrulaması ayrıca ve elle yapılır. Entegrasyon testleri kullanıcının gerçek `config.toml` dosyasını okumaz.

## Geliştirme Akışı

- `cargo build` — derleme
- `cargo test` — tüm testleri çalıştır
- `cargo clippy --all-targets -- -D warnings` — lint kontrolü (uyarı = hata)
- `cargo fmt` / `cargo fmt --check` — kod biçimi

Bu dört kontrol her fazın kabul kriteridir.

## Kişiselleştirme ve Kalıcı Durum (Faz 4)

### İki dosya, iki sahip

| Dosya | Yazan | Neden ayrı |
|-------|-------|-----------|
| `config.toml` | Kullanıcı (elle) | Araç tanımları ve `[ui]`; Nova bunu **asla** yeniden yazmaz |
| `state.toml` | Nova | Favoriler, geçmiş, gizlenenler, form araçları, proje dizinleri, `[prefs]` |

Ayrımın amacı bir bütünlük kuralıdır: arayüzden yapılan her değişiklik (favori,
silme, geçmiş) yalnızca Nova'nın sahip olduğu dosyaya yazılır. Kullanıcının
elle yazdığı yorumlar, sıralama ve biçim bozulmadan kalır. "Silme" bu yüzden iki
farklı anlama sahiptir:

- **Form aracı** (`custom_tools`) → `state.toml`'dan gerçekten kaldırılır.
- **`config.toml` aracı** → dosyaya dokunulmaz; kimlik `hidden_tools` içine
  eklenir ve yalnızca Nova görünümünde gizlenir. Dosyadan silmek kullanıcının
  işidir.
- **Gömülü araç** → silinemez; açık hata mesajı döner.

### Yazma: atomik ve geri alınabilir

```
benzersiz kardeş dosya (create_new, 0600)  →  write_all + sync_all  →  rename(state.toml)
```

`sync_all` + `rename` sayesinde süreç yazma sırasında ölürse eski dosya
bütündür. Bellekteki değişiklik, kalıcı yazma başarılı olduktan sonra
"tamamlanmış" sayılır: `save_new_tool` ve `remove_tool` yazma hatasında
katalogdaki/durumdaki değişikliği geri alır; böylece ekranda görünen ile
diskte duran birbirinden ayrı düşmez.

### Bozuk dosya: kaybetme, bildir

`load_state` çözümleme hatasında dosyayı silmez; `state.toml.bozuk-<unix>`
adıyla yedekler, boş durumla devam eder ve `state_warning` döndürür. Aynı
ilke tek özel araç düzeyinde de uygulanır: `App::with_state` özel araçları
kataloğa geri yüklerken tek bir geçersiz kaydı atlar ve
`AppState::restore_warnings` üzerinden adını ve nedenini başlangıç mesajında
gösterir. Bir aracın bozukluğu diğerlerinin veya dosyanın kaybına yol açmaz.

### Katalog birleştirme sırası

1. Gömülü katalog (`include_str!`).
2. `config.toml` araçları, `id` üzerinden birleştirilir (`merge_user`).
3. `state.toml` özel araçları (`custom_tools`) — yalnızca kimliği katalogda
   yoksa `insert_entry` ile eklenir.

`insert_entry` kaydın `origin` alanını `EntryOrigin::User` yapar. Bu alan
silmeye izin verilip verilmeyeceğini belirler; `catalog_entry_from_tool`
varsayılanı `Builtin` olduğu için yalnızca kullanıcı eklemeleri burada
işaretlenir.

### Favoriler: kimlik anahtarı ve tohum kuralı

Favoriler `id` kümesidir, katalogdaki `CatalogEntry` kopyası değildir. Bu
sayede:

- Katalog güncellenince (araç eklenmesi/çıkarılması) favoriler korunur.
- Katalogdan kalkan bir aracın kimliği listede kalır; araç geri gelirse yine
  favoridir (yetim kimlik budanmaz).
- Gömülü katalogdaki `favorite = true` **yalnızca `state.toml` hiç yokken**
  tohumlanır (`first_run_seed`). Kullanıcı tüm favorileri kaldırdıysa dosya
  boş kalır ve bir sonraki açılışta yeniden doldurulmaz.

### Geçmiş (recents)

- Kayıt anı: kullanıcı araçta Enter ile başlatmayı denediğinde. Kurulu değil,
  kontrol edilemedi veya launcher isteği reddetti durumları da `rejected` olarak
  saklanır; terminal isteği gönderilirse `request_sent` yazılır.
- `request_sent`, harici uygulamanın sağlıklı çalıştığı anlamına gelmez; yalnızca
  terminal isteğinin gönderildiğini belirtir. Önceki şemasında durum alanı
  olmayan geçmiş kayıtları geriye uyumlu biçimde `request_sent` sayılır.
- `record_attempt` aynı `id`'yi önce kaldırır, başına ekler → en yeni önce,
  tekrarsız. Her araç için son denemenin sonucu tutulur.
- Sınır: `config.toml [ui] recent_limit` (yoksa `[prefs] recent_limit`, yoksa
  20; 1..=100 aralığına kırpılır). Aşan kayıtlar sondan düşürülür.
- `clear_recents` onay ister; onaylanınca dosyaya yazılır.

`at` alanı UNIX saniyedir. Görüntüleme `relative_time(now, at)` ile yapılır;
tarih kütüphanesi bağımlılığı eklenmedi, çünkü tek ihtiyaç "x dk önce"
etiketidir.

### Ayarlar

- `S` modalı, `prefs.preferred_terminal` ve `prefs.default_working_dir` değerlerini
  düzenler; `config.toml` ve `state.toml` yollarını gösterir.
- Terminal adı boş (otomatik: `$TERMINAL` sonra bilinen liste) veya desteklenen
  bir emülatör adı olmalıdır; desteklenmeyen adapter seçimi hata verir.
- Çalışma dizini normalize edilir ve var olan bir dizin olduğu doğrulanır.
  Ayar ekranı dizin oluşturmaz.
- Ayarlar tek bir atomik state yazımıyla saklanır. Yazma başarısız olursa önceki
  tercihler belleğe geri yüklenir.

### Proje dizinleri

`project_dirs` kalıcı bir listedir; `active_project` **oturumluktur** ve
`state.toml`'a yazılmaz. Bu bilinçli bir sınırdır: yanlışlıkla kalıcılaşan bir
proje seçimi, sonraki açılışlarda tüm başlatmaları sürpriz bir dizine taşırdı.
Yol normalizasyonu (`normalize_project_path`) `~` genişletir ve mutlak yol
üretir. Liste eklemek **dizin oluşturmaz**.

Eksik dizin akışı iki adımlıdır:

1. Launcher dizini yok olarak bildirir → `App` açık hata mesajı gösterir ve
   `ConfirmAction::CreateDir` modalını açar.
2. Kullanıcı `Enter` ile onaylarsa `create_dir_all` çağrılır; `Esc` ile hiçbir
   şey oluşturulmaz.

Onay olmadan dosya sistemi değişmez. Bu, "asla dosya sistemi değiştirme"
kuralının tek istisnasıdır ve kullanıcıya aittir.

### Form ve gözden geçirme

`app::form` saf bir veri yapısıdır: `ToolForm` alanları tutar, `validate`
doğrular, `to_entry` katalog kaydını üretir. Form **hiçbir yan etki yapmaz**
(dosya yazmaz, süreç başlatmaz); yalnızca `which`/`metadata` okur.

Doğrulama sonrası iki adımlı akış vardır: `ToolForm` → `ToolReview` → kayıt.
Gözden geçirme ekranı `review_lines` ile kaydedilecek **değerleri aynen**
gösterir, böylece "ne yazdım" ile "ne kaydedilecek" arasında fark kalmaz.

Argüman ayrıştırma bilinçli olarak `split_whitespace`'tir: kabuk yok, tırnak
yok, genişletme yok. `*` ve `$HOME` olduğu gibi argüman olur. Sınırı da aynı
yerden gelir: boşluk içeren bir yol tek argüman olarak yazılamaz.

Modal tuş işleme tek bir yazıcıdan geçer: `apply_modal_key` modalı
`mem::replace` ile dışarı alır, kararı yerel bir değişkende toplar ve sonucu tek
seferde geri koyar. Her modalın `Esc` kolu açıkça `take(Modal::None)` döndürür
(boş `Esc => {}` kolu eski bir hataydı: aynı modal geri konuyordu). Form tuşları
`self.modal`'a dokunmadan çalışır ve `FormOutcome` ile sonucu bildirir.

### Modal önceliği

`handle_key` önce `modal != None` kontrolü yapar. Modal açıkken ana ekran
kısayolları (`q`, `n`, `d`, `c`, `r`, `p`, `?`) çalışmaz; harfler form alanına
yazılır, onay ekranında tanınmayan tuşlar yok sayılır. Böylece modal içinde
`q` yazmak uygulamayı kapatmaz — kapanma yalnızca ana ekranda geçerlidir.

**Mağaza bu kuralın dışındadır:** mağaza modal değil, ana ekranın bir sekmesi
olduğu için ana ekran kısayolları (arama, `U`, gezinme) mağaza sekmesinde de
çalışır. Yalnızca katalogla ilgili tuşlar (`f` favori, `c` favori filtresi,
`d` sil/gizle) mağazada karşılığı olmadığı için bilinçli olarak yoksayılır ve
kullanıcıya durum satırında açıklanır.

### Pencerelerde fare

Modal açıkken fare olayı ana ekrana değil `handle_modal_mouse`'a gider:

- **Tekerlek** ↑/↓ tuşu olarak `handle_modal_key`'e gönderilir; yalnızca ↑↓'nin
  liste ya da günlük gezintisi olduğu pencerelerde (`Modal::wheel_navigates`).
  Formlarda ↑↓ alan değiştirir; tekerlek odağı kaydırmaz.
- **Sol tık** satırı seçer; zaten seçili satıra tık Enter'dır (tıkla seç,
  yeniden tıkla aç). Dosya seçicide seçili klasöre tık içine girer (→).
  Formlarda (`ToolForm`, gelişmiş ayarlar) tık yalnızca alana odaklanır
  (`Modal::click_opens_selected`).
- **Onay penceresi fareyle onaylanmaz.** "Kaldır"a çift tık ilk tıkta onay
  penceresini açar; ikinci tık onu onaylamamalı.
- Kutunun dışına, başlık ve ipucu satırlarına tık yoksayılır; pencere kapanmaz,
  formda yazılan metin kaybolmaz.

Satır eşlemesi **tek kaynaktan** gelir: satırlarla çizilen pencereler
(`ui::modal::plan_*`) bir `ModalPlan` üretir: kutu, satırlar, her satırın ait
olduğu öğe (başlık, boşluk ve ipucu satırlarında `None`) ve vurgulu öğe. Çizim bu
planı boyar, `ui::modal::row_at` aynı plana bakar. Sarılan satırlar
`Paragraph::line_count` ile sayılır; uzun bir başlık iki satıra sarılırsa
tıklamalar kaymaz. Tam ekran dosya seçici `list_index_at_y` ile eşlenir.

### Komut satırı (`cli`)

`main` argümanları terminal ham moda alınmadan önce `cli::parse`'a verir.
Argüman yoksa arayüz açılır; dahili sayfalayıcı argümanı ondan da önce ayrılır.
Bilinmeyen bir komut kullanım hatasıdır (2): betikte yazım hatası sessizce bir
arayüz açıp beklememeli.

- **Yan etkisiz çekirdek.** `cli::execute(komut, &CliContext, &mut dyn
  CliSystem)` yalnızca karar verir. Yazdırma, PATH araması, süreç çalıştırma,
  evet/hayır sorusu ve kurulum `CliSystem` üzerindendir; testler sahtesini
  verir. Gerçek kurulum ya da ağ çağrısı yapan test yoktur.
- **Aynı kaynaklar.** Katalog `load_default` + `state.toml`'daki özel araçlar,
  Mağaza `load_store` (son imzalı kopya ya da gömülü; ağ yok). Durum sıkı okunur
  (`transfer::read_state`): bozuk dosya kenara taşınmaz, uyarı verilip özel
  araçlar atlanır.
- **`launch` bu terminalde.** Arayüz aracı yeni bir emülatör sekmesinde açar ve
  `Current` dizini orada ev dizinidir. Komut satırında kabuğun dizini anlamlı
  olduğu için `Current` kabuğun dizinine çözülür; diğer seçimler arayüzdeki gibi
  doğrulanır. Kayıtlı `args` yalnızca `CustomCommand`'da geçer, `--` sonrası
  her türde eklenir. `CommandHelp` / `ShellIntegrationInfo` metni yazdırır.
  Çıkış kodu aracınkidir (Unix'te sinyal 128+n).
- **`install` onayı.** Arayüzdeki `prepare_confirmation` metni yazılır, sonra
  `[e/H]` sorulur. Standart giriş terminal değilse soru sorulamaz ve `--yes`
  olmadan kurulmaz (2). Paket yöneticisi her zaman `PmIoMode::Inherited` ile
  çalışır: arayüz yok, çıktıyı ve sudo parolasını kullanıcı görür. Başarıdan
  sonra uygulama Araçlarım'da yoksa `sync::tool_entry_from_store` ile durum
  dosyasına özel araç olarak yazılır (arayüzün `sync_store_app_to_catalog`'u).

- **`check` ve `update` salt okur.** Arayüzün kendi bakışını (`app::script`)
  arayüzsüz çalıştırır, ayrı bir denetim listesi yoktur. JSON alanları
  eklenebilir ama adları ve anlamları değişmez; bakılamayan şey `unknown` olur.

### Nova'nın man sayfası ve tamamlamaları

Tek kaynak `assets/man/nova.1` ve `assets/shell/{nova.bash,_nova,nova.fish}`.
`cli` bunları `include_str!` ile gömer (`nova man`, `nova completions
<kabuk>`); yayın betikleri (`make-archive.sh`, `linux-packages.sh` + nfpm,
Nix `installShellFiles`) aynı dosyaları kurar. Böylece paketle gelen ile
ikilinin yazdığı ayrışamaz.

- **Elle yazılır, üretilmez.** Ayrıştırıcı el yazımı olduğu için (clap yok)
  tamamlama üretecek bir model yoktur; yeni bağımlılık yerine dosyalar elle
  tutulur ve testlerle `cli::USAGE`'a bağlanır.
- **Kullanım metniyle tutarlılık.** `cli::tests` kullanım metnindeki her
  komutu, alt komutu, uzun seçeneği ve kabuk adını man sayfasında ve üç
  betikte arar; ters yönde betiklerin ve man ÖZET'inin önerdiği komut
  kümesinin kullanım metnindekiyle aynı olduğunu denetler. Yeni bir komut
  eklenip dosyalar güncellenmezse test kırılır.
- **Gerçek kabuklarla.** `tests/completions_test.rs` bash ve fish'te
  tamamlamayı yalıtılmış bir ev dizininde ve sahte bir `nova` ile çalıştırır,
  zsh betiğini `zsh -n` ile ayrıştırır, man sayfasını `groff -ww` ile uyarısız
  derler. Kabuk ya da groff yoksa o test not düşüp geçer.
- **Araç kimlikleri.** `launch` tamamlaması `command nova list` çıktısının ilk
  sütununu kullanır; ağ yok, yalnızca kurulu ve görünür araçlar.
- **zsh yolu.** Debian/Ubuntu `/usr/share/zsh/vendor-completions`, Fedora
  `/usr/share/zsh/site-functions` okur; nfpm girdisi `packager:` ile ayrılır.
  `.deb` içindeki man sayfası Debian kuralı gereği gzip'lidir (`gzip -9n`).

### Yedekleme ve taşıma (`config::transfer`)

`nova export` / `nova import` da `cli::parse` üzerinden gelir
(`transfer::parse_args`) ve terminal ham moda alınmadan çalışır.

- **Ayrı biçim, `state.toml`'un kopyası değil.** `NovaExport` yalnızca
  taşınabilir olanı içerir ve `format = 1` taşır. Daha yeni bir biçim
  reddedilir ("Nova'yı güncelle"); bilinmeyen alanlar yoksayılır, böylece eski
  Nova yeni bir dosyadaki ek alanlara takılmaz. Geçmiş, checklist ve panel
  boyutları makineye özgüdür, dışarıda kalır.
- **Uygulama listesi bekler, kurulmaz.** `export` kurulu Mağaza ve masaüstü
  uygulamalarının kimliklerini `apps`, sabitlenenleri `held_apps` içine yazar. `import` bu makinede
  olmayanları `state.toml` içindeki `waiting_apps` listesine koyar; kurma
  Uygulamalarım'da, komutlar görülüp onaylandıktan sonra `app::work` ile olur.
- **Yollar `~/…`.** Ev dizini altındaki proje ve çalışma dizinleri dışa
  aktarırken `~` ile yazılır, içe aktarırken o makinenin ev dizinine açılır.
- **Yalnızca birleştirme.** Kümeler birleşir, hiçbir şey silinmez. Aynı `id`'li
  özel araç dosyadakiyle değişir ve özet bunu komutuyla gösterir (başka
  makineden gelen bir komutun sessizce yerleşmemesi için). Tercihler yalnızca
  dosyada varsa yazılır. Bu makinede olmayan dizinler atlanır.
- **Sıkı okuma.** Arayüzün `load_state`'i bozuk dosyayı kenara taşır; taşıma
  komutları bunu yapmaz (`read_state`), bozuk durumda hata verip çıkar.
- **Geri alınabilir yazma.** Değişiklik varsa önce `state.toml.import-yedek-<sn>`
  kopyası alınır, sonra `save_state` atomik yazar. `--dry-run` ve "değişecek bir
  şey yok" hiçbir dosyaya dokunmaz. `export` var olan dosyanın üzerine
  `--force` olmadan yazmaz.

## Bilinen Eksiklikler (güncel)

- **`ui` monolit.** `ui/mod.rs` (~4.700 satır, eski görünümün çizimi) hâlâ tek gövde. `app` bölündü: `app/mod.rs` yalnız tipler, kurulum ve ana döngü; metotlar alan dosyalarında (`input`, `navigation`, `*_tab`, `store_jobs`, `modal_input`), testler `app/tests.rs`'te. En büyük parça `commands_tab.rs` (~1.450 satır).
- **İmzalı Releases kanalları boş olabilir.** İstemciler (`commands::remote`, `store::remote`) hazır; Nova-Commands ya da Nova-Store yayımlamamışsa istek 404 ile yumuşak başarısız olur ve tek güncelleme yolu imzasız `main` olur. Bir makinede ilk imzalı yayın doğrulandıktan sonra orada `main` kullanılmaz. Runtime’da “imzalı güncel” sanılmamalı.
- **Bank içerik i18n fiilen TR/EN.** `LocalizedString` 7 dil alanlı; gömülü içerik çoğunlukla `tr`/`en`. Chrome i18n (7 dil) içerik dilinden ayrıdır.
- **PATH keşfi v1 sınırlı.** `$PATH` salt okunur taranır; paket eşlemesi / shell-hash yok. Limit aşımında `stub: true`.
- **Draft-ağır banka.** Gömülü bankada draft oranı yüksek; liste rozetleri + isteğe bağlı “taslakları gizle” tercihi var, içerik doğrulama oranı Commands tarafında yükseltilmeli.
- **Revendor / SSOT senkronu insan sürecine bağlı.** `tools/sync_*.sh`; CI drift alarmı yok.
- **Self-update / paketleme geriliği.** Yayınlar ve distro paketleri release iş akışına bağlı; aarch64 asset seçimi / çok platform paketler ayrı paketleme işi.
- **Terminal seçimi çoklu emülatör.** Otomatik sıra: `$TERMINAL` → xdg-terminal-exec → kitty → … → tmux. Bilinmeyen `$TERMINAL` basename sessizce yok sayılır.
- **Sekme açıldığı doğrulanmıyor.** Mesaj bilinçli olarak "istendi" der; IPC yok.
- **`background` / `detached` yok**; reddedilir.
- **Form aracı düzenleme yok**; türler sınırlı; boşluklu argüman formdan yok.
- **Fare: onay, metin girişi ve bilgi pencereleri yalnızca klavyeyle.** Listelerde, dosya seçicide ve formlarda tık/tekerlek var (bkz. Pencerelerde fare). Kutunun dışına tık pencereyi kapatmaz; çift tık algılanmaz (seçili satıra tık açar).
- **Eski görünümün araması alt dizgi tabanlı.** Sorgu kelimelere bölünmez, yazım hatası hoş
  görülmez. Kısa sorgular kelime içinde de eşleşir: "ağ" Araçlarım'da
  "SSH bağlantısı"nı bulur ve ad eşleşmesi olduğu için Ağ kategorisindeki
  araçların üstüne koyar.
- **Asgari Rust sürümü 1.88** (`rust-version`; CI `msrv` işi derler).
- **Temalar:** 9 tema (`varsayilan`, `acik`, `orman`, `amber`, `okyanus`, `gece`, `gul`, `arduvaz`, `kizil`) Ayarlar’dan seçilir ve `state.toml`’a yazılır.
- **GitHub Releases ikili yayınları vardır**; .deb / .rpm / Nix yayınla gelir. crates.io (`nova-launcher`), AUR (`nova-launcher`, `nova-launcher-bin`) ve Homebrew tap tarifleri `packaging/` altında hazır ve CI'da denenir; gönderimleri bakımcı hesabı ister (`packaging/PUBLISHING.md`). SPDX `MIT OR Apache-2.0`.
- **Mağaza sürüm denetimi kullanıcı isteğine bağlı** (`U`); otomatik yok.
- **Gömülü mağaza 768 uygulama** (`assets/store/*.toml`). İndirilebilir / PM / manual karışımı; “Kur” yalnızca doğrulanabilir kurulum yollarında.
- **Tek çalıştırılabilir dosya kurulur** (man/completion yok).
- **GitHub yıldızları en fazla 7 gün eski.** Sayılar `<store>/stars-cache.toml`'da
  saklanır; süresi geçen sayı gösterilir ve detay açılınca bir kez yenilenir.
  Kimliksiz API saatte 60 istek; yenileme olmazsa eski sayı (yoksa katalogdaki
  haftalık sayı) kalır. Hatalar (404, hız sınırı) saklanmaz; sonraki açılışta
  yeniden sorulur.
- **Nova sürümleri imzalanmaz.** Self-update arşivi `SHA256SUMS.txt` ile doğrular: bu bozuk ya da yarım indirmeyi yakalar, ama özet dosyası aynı yayından geldiği için yayınları değiştirebilen birine karşı korumaz (bkz. “Nova self-update doğrulaması”).
- **Bağımlılık güvenliği CI'da.** `cargo audit` / `cargo deny`; Dependabot açık.

## Proje Dizinini Geçersiz Kılma (Faz 5)

`LaunchRequest::from_entry`, kaydın kendi `working_directory` değerini **hemen** çözer. Etkin bir proje dizini varken bu, kayıttaki eski/bayat `working_dir_path` yüzünden geçerli bir proje olsa bile başlatmanın reddedilmesine yol açıyordu. Çözüm: `from_entry_with_project(entry, home, project: Option<&Path>)` — `project` verilirse `Project(_)` seçimini doğrulamadan **önce** onunla değiştirir; `from_entry` bunu `None` ile çağırır. Aynı değişim `launch_text` yolunda da uygulanır. Etkin proje yokken bayat yol sessizce düşürülmez; açık hata verir.

## Mağaza Kurulum Mimarisi (Faz 6)

Mağaza kataloğu araç kataloğundan **ayrı** tutulur: `assets/catalog/*.toml`
"Nova ile gelen araçlar", `assets/store/*.toml` ise "Nova'nın kurabileceği
uygulamalar" listesidir. İkisi farklı yaşam döngülerine sahiptir — mağaza
kayıtları sürüm + özet + adres taşır, araç kataloğu taşımaz.

### Mağaza bir modal değil, bir sekmedir

Mağaza, ayrı bir katman (`Modal::Store`) olarak değil, **ana ekranın sekme
listesindeki son satır** olarak modellenmiştir. Böylece kullanıcı mağazayı
araç kategorileriyle aynı yerden bulur; ayrı bir kısayol keşfetmesi gerekmez.

| Katman | Soru | Görev |
|--------|------|-------|
| Sekme listesi (sol) | Hangi bölümdeyim? | `CATEGORIES` + "Mağaza" |
| Mağaza kategorileri (orta) | Hangi mağaza kategorisi? | `STORE_CATEGORIES` |
| Mağaza uygulamaları (sağ) | Hangi uygulama? | `Store::by_category` / `Store::search` |

Odak modeli bir **zincir**dir; `h`/`l` (ya da `←`/`→`) bu zincirde gezinir:

| Sekme | Zincir |
|-------|--------|
| Araç (varsayılan) | `Category` → `Tool` → (`ToolDetail` yan/alt) → (`ToolActions` AI) |
| Mağaza (geniş ekran) | `Category` → `StoreCategory` → `StoreApp` → (`StoreDetail`) |
| Mağaza (dar ekran) | `StoreCategory` → `StoreApp` → (`StoreDetail` görünürse) |

`Tab` / `Shift+Tab` zincirde **sarar**; `←`/`→` kenarda durur. Odak değişimi
seçimi veya süren işi sıfırlamaz.

Dar ekranda üç sütun yan yana sığmadığından mağaza kategorileri **üstte**,
uygulamalar **alta** yerleşir; buna göre zincir de sekmeyi düşürür.

`m` tuşu yalnızca bu sekmeye bir **kısayoldur** (`App::select_store_tab`); odağı
doğrudan uygulama listesine götürür ki kurulum eylemi hemen görünsün.

### U ile bağlama duyarlı denetim

`U` tuşu bağlama göre anlam değiştirir:

- Araç sekmesinde → Nova'nın **kendi** güncellemesini denetler.
- Mağaza sekmesinde → mağaza uygulamalarının **canlı sürümlerini** denetler.

Aynı tuşun iki farklı işi yapması kasıtlıdır: kullanıcı hangi bölümdeyse
o bölümle ilgili denetimi tetikler.

### Durum önbelleği

Mağaza satırlarının kurulum durumu her karede `which` çağrısıyla hesaplanmaz;
`App::store_status` önbelleğinden okunur. Önbellek uygulama başlangıcında ve
her kurulum sonrasında (`App::refresh_detection`) tazelenir.

### Katalog doğrulaması

`Store::from_entries` katalog yüklenirken şu kuralları uygular:

1. Kimlikler benzersiz, kategori `STORE_CATEGORIES` içinde olmalı.
2. `download_archive` kaydı **mutlaka** `download_url` ve `checksum`
   taşımalı; `checksum` 64 onaltılık karakter (SHA-256) olmalı.
3. `download_url` yalnızca `https://` şemasında olabilir.

Bu kurallar sayesinde "Kur" eylemi yalnızca gerçekten doğrulanabilir bir
indirme için sunulur. Doğrulanamayan uygulamalar `manual` yöntemdedir ve
resmî kurulum yönergesi gösterilir.

### Kurulum akışı (güvenlik sırası)

```
onay → indir → SHA-256 doğrula → güvenle çıkar → çalıştırılabiliri bul → yerleştir
     → man/tamamlama → manifest → temizle
```

- **Onay zorunludur.** Kurulum başlamadan önce uygulama, sürüm, kaynak, hedef
  dizin ve yapılacak işlemler gösterilir; `Enter` dışında bir yol yoktur.
- **İndirme kabuk değildir.** `ureq` ile doğrudan HTTP GET yapılır; gövde
  dosyaya akıtılır. `curl | sh` deseni yoktur, `sh -c` hiç çalıştırılmaz.
- **Doğrulama çıkarma öncesidir.** `sha2` ile hesaplanan özet, katalogdaki
  özetle birebir karşılaştırılır. Uyuşmazlıkta kurulum durur; **hiçbir dosya
  hedef dizine yazılmaz** ve geçici dosya silinir.
- **Çıkarma korumalıdır.** `tar` + `flate2` ile açılır; mutlak yollar ve `..`
  bileşenleri reddedilir, sembolik/hard link oluşturulmaz, girdi sayısı
  (10.000) ve toplam boyut (512 MB) sınırlıdır, dosya izinleri korunur.
- **Hedef kullanıcı alanındadır.** `is_user_area` hedefin `$HOME` ya da
  Nova'nın kendi veri dizini altında olduğunu doğrular. Dizin henüz yoksa
  yol sözlü olarak normalleştirilir, var olan en derin atası çözümlenir;
  `..` ile kaçış denemeleri reddedilir. `sudo`/root yok, sistem dizinlerine
  yazılmaz.

### Man sayfaları ve kabuk tamamlamaları (`store::extras`)

Arşiv kurulumunda çalıştırılabilir yerleştikten sonra `extras::discover`
çıkarılmış arşivi (en fazla 5 düzey, sıralı, sembolik bağ izlenmeden) tarar.
Yalnızca kurulan komutun adına bağlı dosyalar alınır:

| Tür | Tanınan adlar | Hedef (`$XDG_DATA_HOME` altında) | İçerik denetimi |
| --- | --- | --- | --- |
| man | `ad.N`, `ad.N.gz` (N = 1–9) | `man/manN/` | roff başlığı (`.` / `'\"`) ya da gzip imzası |
| bash | `<exe>.bash`, `<exe>.bash-completion`, `<exe>-completion.bash`, adı `bash` içeren dizinde `<exe>` | `bash-completion/completions/<exe>` | metin (NUL yok) |
| zsh | `_<exe>`, `<exe>.zsh` | `zsh/site-functions/_<exe>` | ilk satır `#compdef` |
| fish | `<exe>.fish` | `fish/vendor_completions.d/<exe>.fish` | metin |

Kararlar:

- **Yalnızca arşiv kurulumu.** Paket yöneticileri bu dosyaları kendi
  yerlerine koyar; Nova ikinci bir kopya yazmaz.
- **Kopya, bağ değil.** Hazırlık dizini kurulum sonunda silinir; dosyalar
  `0644` ile, önce geçici adla yazılıp yerine taşınır (yarım dosya kalmaz).
- **Yabancı dosyaya dokunulmaz.** Hedef zaten varsa ve önceki kurulumun
  manifestinde (`extras`) yoksa atlanır, özette nedeni yazılır. Manifestte
  olanlar yenilenir; yeni sürümde olmayanlar silinir.
- **Kurulumu bozmaz.** Yazılamayan ek dosya kurulumu başarısız yapmaz;
  özetteki "ek dosya atlandı" notunda görünür.
- **Silme dar kapsamlıdır.** `extras::remove` yalnızca manifestteki,
  bilinen dört dizinden birinde duran düz dosyaları siler. Kaldırma
  (`uninstall_archive_app`) ve başarısız kurulumun geri alınması
  (`rollback_archive_install`) bunu çağırır.
- **zsh için kullanıcı adımı.** zsh'nin kullanıcı başına öntanımlı bir
  tamamlama dizini yoktur; README `fpath` satırını söyler. bash-completion,
  fish ve man-db `~/.local/share` altındaki bu dizinleri kendiliğinden okur.

Testler hedef dizini açıkça verir ya da `HOME` ile `XDG_DATA_HOME`'u geçici
bir dizine çevirir; ağ ve gerçek kurulum yoktur.

### Arka planda yürütme

İndirme ağ üzerinden yapıldığı için kurulum ana döngüyü kilitlememek adına
ayrı bir iş parçacığında yürür (`App::start_store_install`). Sonuç bir kanaldan
alınır ve ana döngü her karede `App::poll_install` ile kontrol eder. Bu sayede
Nova'nın TUI'si kurulum sırasında donmaz, durum satırında ilerleme görünür.

### İş kuyruğu: takım kurulumu ve toplu güncelleme

Birden çok iş tek onayla sırayla çalışır: araç takımı kurulumu (`T`) ve
güncelleme merkezindeki "hepsini güncelle" (`V` → `A`). İkisi de
`App::store_queue`'ya `StoreQueueItem::{Install, Update}` adımları koyar;
ana döngü her turda `advance_store_install_queue` ile, önceki iş (arka plan
işi ya da sudo için askıya alınmış terminal) bitince ve kullanıcı başka bir
pencere açmamışken sıradakini başlatır. Başlayamayan ya da hatayla biten
adımların adları toplanır; kuyruk bitince durum satırına tek özet yazılır
(`store_queue_failed_label`: "Takımda kurulamayanlar" / "Güncellenemeyenler").

Toplu güncellemede sıra bilerek gruplanır: önce doğrudan indirilen sürümler,
sonra paket yöneticisi başına bir grup. Aynı yöneticinin işleri art arda
çalışır; sudo isteyen bir yöneticide parola önbelleği sürdükçe parola bir kez
sorulur. Onay penceresi her grubu ve satırları gösterir (uzun listede ilk 12
satır ve kalan sayısı), sudo parolası sorulabilecek yöneticileri ayrıca
belirtir. Tek onay, listedeki işlerin hepsini kapsar; yeni bir güncelleme
eklenmez, tek tek güncelleme (`Enter`) her zamanki gibi kendi onayını ister.

### Tespit entegrasyonu

Mağaza, uygulamayı `<store>/<id>/bin/` altına kurar; bu dizin PATH'te değildir.
`detection::resolve` PATH'te bulamazsa mağaza `bin` dizinlerini tarar. Böylece
mağazadan kurulan araç Nova'da "kurulu" görünür ve doğrudan başlatılabilir.

## Canlı Sürüm Takibi (manifest)

Mağaza kataloğu, uygulamaları "sabit sürüm" olarak değil, **canlı izlenen
kaynaklar** olarak tanımlar. Bu, "uzaktan gelen katalog" değildir; güvenlik
modeli bilinçli olarak tasarlanmıştır.

### Veri akışı

```
gömülü katalog (depo + dosya adı deseni)   ← değiştirilemez
        │
        ▼
GitHub Releases API (en güncel yayın)       ← yalnızca sürüm ipucu
        │
        ▼
upstream'in kendi checksum dosyası          ← bütünlük kaynağı
        │
        ▼
indirilen arşiv ↔ SHA-256 karşılaştırması  ← kurulumun ön şartı
```

### Neden güvenli

| Bilgi | Kaynağı | Saldırgan değiştirebilir mi? |
|-------|---------|-------------------------------|
| Hangi depo izlenecek | Gömülü `assets/store/*.toml` | Hayır |
| Arşiv/checksum dosya adı | Gömülü katalog | Hayır |
| En güncel sürüm | GitHub Releases API | Yalnızca ipucu verir |
| SHA-256 özeti | Upstream'in checksum dosyası | Hayır |

Ağdan gelen veri yalnızca "şu sürümü kontrol et" diyebilir. Upstream'in
yayımladığı özet değiştirilmeden tek bir bayt kurulamaz; çünkü doğrulama
**indirilen dosyaya** karşı yapılır.

### İmzalı Nova-Store kataloğu

Uygulama kataloğu artık yalnızca gömülü TOML’a kilitli değildir; ayrı depo
`Teknoloji-Filozoflari/Nova-Store` imzalı yayın üretebilir. Güvenlik modeli:

```
gömülü pubkey (Nova)  +  uzak store-catalog.toml + .minisig
        │
        ▼
minisign doğrula ──başarısız──► son güvenilen yerel / gömülü katalog (değişmez)
        │
     başarılı
        ▼
Store::from_entries + trusted-store.toml[.minisig] yaz
```

- Uzak adres stub: GitHub Releases `…/Nova-Store/releases/latest/download/store-catalog.toml`
  (+ `.minisig`). `NOVA_STORE_CATALOG_URL` / `_SIG_URL` ile override;
  `NOVA_STORE_CATALOG_DISABLE_REMOTE=1` uzak denemeyi kapatır.
- İmza doğrulanmadan katalog **asla** uygulanmaz; 404 / ağ / bozuk imza
  mevcut güvenilen kopyayı korur.
- Canlı sürüm takibi (uygulama başına GitHub Releases) ayrı kalır; katalog
  yenileme mağazada `U` ile aynı turda denenir.

Ayarlar'daki katalog ve komut bankası yenilemesi aynı kuralı izler
(`store::channel::signed_first`). İmzasız `main` yalnızca yedektir:

- İmzalı yayın doğrulanırsa `main` denenmez; imzalı sonucu ezemez.
- Yayın indirildi ama imza, içerik ya da kayıt tutmadıysa `main` denenmez.
  Bozuk imza kurcalama işareti olabilir; imzasız yola düşmek onu susturur.
- Yayına ulaşılamazsa (ağ, 404) ve diskte imzası doğrulanan bir kopya varsa
  `main` denenmez. Yayını kaldırmak istemciyi imzasız yola geri düşüremez.
- Diskte hiç doğrulanmış imzalı kopya yoksa ve yayına ulaşılamıyorsa tek
  güncelleme yolu `main`'dir (yayın yokken bugünkü durum).

### Nova self-update doğrulaması

Releases ikili güncellemesi (`update::install_nova_release`) arşivi kurmadan
önce `update::verify::download_verified_asset` ile denetler:

```
SHA256SUMS.txt indir ──yok──► reddet (repo `main` yolu önerilir)
   ▼
arşivin özeti SHA256SUMS'ta (tam ad, tek satır) ──yok──► reddet
   ▼
arşivi indir, SHA-256 karşılaştır ──uyuşmaz──► dosyayı sil, reddet
   ▼
çıkar ve ~/.local/bin/nova'ya yaz
```

- Özet dosyası arşivle aynı yayından gelir; bu yüzden denetim bozuk ya da
  yanlış indirmeyi yakalar, yayını değiştirebilen birini durdurmaz. Sürüm
  imzası bilerek yok: imzalama anahtarı üretip saklamak gerektirirdi.
- Doğrulama başarısızsa mevcut ikili yerinde kalır.

### Trust class (A/B/C/D)

Mağaza detayında kaynak sınıfı gösterilir; **A ile B karıştırılmaz**:

| Sınıf | Anlam | Tipik `install_method` |
|-------|--------|-------------------------|
| A | Distro resmi | apt / dnf / pacman |
| B | Proje resmi ikili + imza | `download_archive` + `signature` |
| C | Kayıt defteri (risk notu) | cargo / npm / pipx / uv / brew |
| D | Manuel belgeler (veya imzasız arşiv) | `manual` / imzasız archive |

Bütünlük rozeti (`hash+sig` / `hash`) sınıf B/D arşiv satırlarında ek bilgi olarak kalır.

### API hız sınırı

`api.github.com` kimliksiz çağrılarda IP başına saatte 60 istekle sınırlıdır.
Bu nedenle:

- Çözümlemeler `manifest-cache.toml` içinde 6 saat saklanır; **taze kayıtlar
  ağa hiç çıkmaz**. Sınır korumasının asıl kaynağı bu önbellektir.
- Yayın sorgusu ayrıca `ETag` ile **koşullu** atılır (`If-None-Match`).
  `304 Not Modified` döndüğünde gövde indirilmez (bant genişliği tasarrufu);
  ancak ölçüldüğü kadarıyla `304` yanıtları da sınırdan düşer, yani tekrarlar
  ücretsiz sayılmaz.
- Checksum dosyası `github.com` üzerinden **indirilir**; bu indirmeler API
  sınırdan sayılmaz.
- `GITHUB_TOKEN` verilirse istekler kimlikli yapılır (saatte 5000).
- Sınıra takılıldığında kullanıcıya ne yapması gerektiği açıkça söylenir.
- Detaydaki yıldız sayısı da aynı sınırdan düşer. Bu yüzden sayılar ayrı bir
  önbellekte (`stars-cache.toml`, `store::stars`) 7 gün saklanır; taze sayı için
  istek atılmaz, aynı anda en fazla bir istek yapılır ve bir depo bir oturumda
  en fazla bir kez sorulur.

### Katmanlar

- `store::manifest` — veri modeli (`ReleaseSource`, `ResolvedRelease`),
  `ReleaseProvider` arayüzü, koşullu çözümleme sonucu
  (`ConditionalRelease`), önbellek.
- `store::github` — gerçek çözümleyici. Testlerde sahte sağlayıcı
  (`ReleaseProvider`) verilebilir; `App` alanı `Arc<dyn ReleaseProvider>`
  olduğu için sağlayıcı değiştirilebilir.
- `app` — denetim arka planda yürür (`App::check_store_updates` /
  `App::poll_store_check`), sonuç `App::store_updates` içinde tutulur ve
  mağaza detayında "yeni sürüm X → Y" olarak gösterilir. Denetim
  **mağaza sekmesinde `U`** tuşuyla tetiklenir; araç sekmesindeki `U` ise
  Nova'nın kendi güncellemesini denetler.

## Güvenlik İlkeleri

- Program ve argümanlar her zaman `std::process::Command` ile ayrı ayrı geçirilir; kabuk (`sh -c`) kullanılmaz.
- `sudo` yalnızca kullanıcının komutun tamamını görüp onayladığı işte çalışır: paket yöneticisiyle kurulum, pencereli uygulamaların kaldırılması ve makinenin ayarları (`settings.toml`). Kendiliğinden sistem değişikliği yapılmaz; makineye bakan kod hiçbir şeyi değiştirmez ve parola istemez.
- Parolayı `sudo`, `su` ya da `passwd` kendi terminalinde sorar; Nova okumaz, saklamaz.
- Soruya yazılan yanıt komuta girmeden önce denetlenir (`settings::answer::checked`); özel anahtar metni ekrandan ve bellekteki aramadan silinir.
- Ayar komutları yalnızca ikiliye gömülü `settings.toml` dosyasından gelir. Uzaktan yenilenen listeler ayar komutu taşıyamaz.
- İndirilen betik çalıştırılmaz. Tek istisna Dilhane, İzlek ve Sahife sunucularıdır: depoları `git` ile `/opt` altına alınır, kendi `Sunucu-Kur.sh` dosyaları ekranda yazan komutla çalışır.
- Kurulu olmayan araçlar açıkça "kurulu değil" olarak işaretlenir; sessiz kurulum yoktur.
- Arama metni hiçbir zaman komuta dönüşmez; yalnızca filtreleme için kullanılır.
- Başlatma isteği (program, argümanlar, çalışma dizini) kullanıcı girdisinden kabuk komutu olarak birleştirilmez; `Command::new(program).args(args)` kullanılır.
- Terminal emülatörü ve araç yolları `which` ve `canonicalize` ile çözülür; aracın kendi argümanları `-e`'den sonra olduğu gibi geçirilir, emülatör tarafından yorumlanmaz.
- Uygulama başlatıcısı (`launcher`, `app::open_here`) kurulum yapmaz ve dosya sistemini değiştirmez. Tek `su` çağrısı kişinin seçtiği “Nova’yı root olarak aç” satırıdır.
- Kullanıcı yapılandırması bozuksa **sessizce yok sayılmaz**: uygulama açılmaz, hata dosya ve satır bilgisiyle bildirilir. Böylece kullanıcı yazdığı bir aracın "neden görünmediğini" tahmin etmek zorunda kalmaz.
- `command_help`/`shell_integration_info` türlerinde araç **çalıştırılmaz**; `--help` dahi çağrılmaz. Metin katalogdan gelir.
- Mağaza kurulumu yalnızca kullanıcı alanına yapılır; hedef `$HOME` ya da Nova'nın veri dizini altında değilse güvenlik hatasıyla reddedilir.
- İndirilen arşiv **doğrulanmadan** çalıştırılmaz ve hiçbir yere yazılmaz: SHA-256 uyuşmazlığında kurulum durur.
- Arşiv çıkarımı yol geçişi, sembolik bağ ve aşırı boyut denemelerine karşı korumalıdır; çıkarma kökünün dışına çıkan hiçbir girdi kabul edilmez.
- Doğrulanabilir yayın özeti yayımlamayan uygulamalar için "Kur" eylemi sunulmaz; resmî kurulum yönergesi gösterilir.
