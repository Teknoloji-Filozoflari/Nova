# Changelog

All notable changes to Nova are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.12.0] — 2027-01-02

Nova artık sunucunu her gece yedekleyebiliyor, programını kendi alan adından
açıyor, uygulama listeni yeni bilgisayara taşıyor ve makinenin neden kapandığını
söylüyor. Önceki sürümün ayarları olduğu gibi kullanılır.

### Eklendi
- **Makine neden kapandı?** *Bir şey bozuldu* altında durur. Önceki kapanışın
  kaydını okur ve söyler: biri mi kapattı, bellek mi bitti, sistem mi çöktü,
  kayıt birden mi kesildi? Kayıt yoksa tahmin etmez. Linux, Windows ve macOS.
- **Bu kapıyı kim açtı?** *Açık portları gör* artık kapıları “dışarıya açık” ve
  “yalnızca bu makineye açık” diye ayırır; yanına programını, servisini ya da
  konteynerini yazar. Docker’ın güvenlik duvarını atlayan kapılarını söyler.
- **Disk sağlam mı?** *Disk ve yedek* altında durur. Diskin kendi ölçümlerini
  okur, bozuluyorsa yedek almanı söyler. Linux’ta `smartmontools` ister, yoksa
  kurmayı önerir.
- **Nova ne değiştirdi?** *Ayar değiştir* altında durur. Bundan sonra Nova’nın
  kurduğu, kaldırdığı ve ayarladığı her şeyi tarihiyle listeler; geri alınabileni
  oradan geri alırsın.
- **Kendiliğinden yedek.** Yedek her gece alınır, eskileri silinir. Nova
  arkada çalışmaz, işi systemd yapar.
- **Yedeği başka yere al.** Aynı yedeği SSH ile başka bir makineye de gönderir.
- **Bozulunca haber ver.** Yedek ya da bir servis hata verince telefonuna ntfy
  ile bildirim gelir.
- **Docker kapılarını kapat.** Docker’ın açtığı kapılar da `ufw` kurallarına
  uyar; yalnızca izin verdiklerin dışarıya açık kalır.
- **SSH’ye ikinci adım.** Anahtardan sonra telefondaki kod da sorulur. Yeni bir
  pencereden girebildiğini söylemezsen on dakika sonra kendiliğinden kapanır.
- **Güvenlik raporu.** *Güvenlik kontrolü* geçen seferden beri açılan kapıyı,
  eklenen kullanıcıyı ve yönetici olan hesabı söyler; sonucu dosyaya yazar.
  Dosyayı yalnızca sen okuyabilirsin.
- **openSUSE.** Ayarlar, güncelleme ve temizlik Tumbleweed ve Leap’te de çalışır.
- **Arch ve openSUSE’de yönetici.** *Yeni kullanıcı aç* ve *Yönetici yap* artık
  bu iki ailede de vardır.
- **Takas dosyası ekle.** Bellek bitince programların kapanmasını önler. Ayrı
  bir dosyadır, geri alınca silinir.
- **DNS seç.** Cloudflare, Quad9, AdGuard, Google ya da kendi adresin. Linux,
  Windows ve macOS; geri alınca otomatiğe döner.
- **Donanım yazılımı.** Anakart ve disk gibi parçaların güncellemesini `fwupd`
  ile bulur ve kurar.
- **Geliştirici önbellekleri.** cargo, npm ve pip’in indirdiklerini *Yer aç*
  altından siler; projelerine dokunmaz.
- **Sürümünü sabitle.** Kurulu bir uygulama güncellenmesin istersen sayfasından
  sabitlersin; güncelleme onu atlar. apt, dnf, pacman, Homebrew ve winget.
- **Yazıcı, video çözücüler ve NVIDIA sürücüsü.** Linux masaüstünde görünür,
  sürücü yalnızca kartı olan bilgisayarda çıkar.
- **Windows Update ve winget onarımı.** Takılan güncellemeyi ve bozulan winget
  kaynağını düzeltir.
- **Mac güvenlik kontrolü.** Disk şifresi, güvenlik duvarı ve Time Machine
  yedeği de kontrol edilir.
- **Alan adı ve HTTPS.** Linux sunucundaki programı kendi alan adından açar;
  sertifikayı Caddy alır ve yeniler. Geri alınca yalnızca o site kapanır.
- **Özel ağdan bağlan.** Telefonun ve bilgisayarın sunucuya WireGuard ile
  bağlanır. Telefon QR koduyla girer, kaybolan cihazı tek başına çıkarırsın.
- **SSH’yi internete kapat.** Giriş yalnızca özel ağa açık kalır. Girebildiğini
  söylemezsen on dakika sonra kendiliğinden geri açılır.
- **Kap güncellemeleri.** Docker’daki hangi uygulamanın yenisi çıkmış, nasıl
  alınır? Yalnızca sorunca bakar, hiçbir şeyi kendisi yenilemez.
- **Uygulama listeni taşı.** `nova export` kurulu uygulamalarını da yazar. Yeni
  bilgisayarda `nova import` sonrası hepsi *Uygulamalarım* altında bekler, bir
  onayla kurulur. Bütün sistemler.
- **Komutu satıra getir.** Terminalde Ctrl+G Nova’da aradığın komutu satıra
  yazar, çalıştırmaz. *Terminali rahatlat* ayarıyla gelir: bash, zsh, fish ve
  PowerShell.
- **Denetimli alıştırmalar.** *Dersler* altında beş servis, altı Docker işi. Nova
  deneme servisini kurar, işi sen yaparsın, gerçekten olup olmadığına bakar ve
  çıkınca siler. Linux.
- **Betikten kullan.** `nova check` güvenlik kontrolünün, `nova update` bekleyen
  güncellemelerin sonucunu yazar; `--json` ile betik okur. İkisi de hiçbir şeyi
  değiştirmez.

### Düzeltildi
- Windows’ta aramaya yazılan ilk harf saniyelerce bekletebiliyordu; artık hemen
  cevap verir.
- SSH’nin ayarlarını gösteren iş, yeni OpenSSH’de (10.4 ve sonrası) boş
  kalıyordu; ayar adlarının büyük harfle başladığı çıktıyı da okur.

## [0.11.0] — 2026-12-31

Nova artık paketi olmayan uygulamaları da AppImage’ından kuruyor. Teknoloji
Filozofları’nın üç uygulaması daha listede. Önceki sürümün ayarları olduğu gibi
kullanılır.

### Eklendi
- **AppImage kurma.** Dağıtımına uygun paketi olmayan uygulamayı Nova kendisi
  kurar: dosyayı indirir, doğrular, kendi klasörüne koyar ve uygulama menüne
  ekler. Yönetici parolası gerekmez; kaldırınca ikisi de silinir. Piksel
  Atölyesi böylece Arch ve CachyOS’a da kurulur. Kendi Arch tarifiyle
  kurulmuşsa Nova onu da tanır ve kaldırır.
- **Piksel Nonogram** ve **Veri Ufku**, Teknoloji Filozofları satırında. Veri
  Ufku’nun şimdilik yalnızca önizleme sürümü var; Nova bunu yanında yazar.
- **SQL Atlası** da aynı satırdadır. Kurulan bir program değil web sayfası
  olduğu için tarayıcıda açılır.

### Değişti
- Büyük uygulamaların indirilmesi yavaş bağlantıda 10 dakikada kesilmez, 30
  dakikaya kadar beklenir. Durdur dersen indirme hemen bırakılır.

## [0.10.0] — 2026-12-30

Nova artık sistemi yeni sürümüne geçiriyor, az belleği uzatıyor ve terminali
rahatlatıyor. Önceki sürümün ayarları olduğu gibi kullanılır.

### Eklendi
- **Çekirdek ayarlarını sıkılaştır.** Sunucu kurulumunda isteğe bağlı yeni bir
  adım, *Ağ ve güvenlik duvarı* altında da durur. Ağdan gelen sahte yol
  tariflerini dinlemez, çekirdeğin iç bilgisini sıradan kullanıcılardan gizler.
  Debian, Fedora ve Arch ailelerinde çalışır, geri alınabilir.
- **Yeni sürüme geç.** Debian 12’yi 13’e, Ubuntu’yu ve Fedora’yı bir sonraki
  sürüme taşır. Kaynak listelerini önce yedekler, eklediğin depolara dokunmaz.
  Fedora’nın desteği bittiyse bunu söyler. Geri dönüşü yoktur.
- **Az belleği uzat (zram).** Belleği az sunucularda programların kapanmasını
  geciktirir. Debian, Fedora ve Arch ailelerinde çalışır, geri alınabilir.
- **Terminali rahatlat.** bash, zsh ve PowerShell son 50.000 komutu hatırlar,
  yukarı tuşu yazdığın harflerle başlayanları getirir; `..`, `ll`, `la` ve `mkcd`
  kısayolları eklenir. Nova dosyana yalnızca kendi bölümünü yazar, geri alınca
  onu siler.
- **Windows ayarları:** Başlat’ta web araması, görev çubuğundan programı
  sonlandırma, reklam kimliği, uzun dosya yolları ve WSL’i kurma.
- **Mac ayarları:** animasyonları azaltma, Finder’da klasör yolu ve yer
  değiştirmeyen masaüstleri.

### Düzeltildi
- PowerShell 7’den açılan Nova’da Windows PowerShell komutlarının bir kısmının
  çalışmaması.
- fail2ban’in, SSH 22’den başka bir kapıdaysa o kapıyı korumaması. Engellenen
  adres oradan denemeyi sürdürebiliyordu. Nova artık SSH’ın bütün kapılarını
  yazar; eski ayar duruyorsa hangi kapının korunmadığını söyler, işi bir kez
  daha uygulamak yeter.

## [0.9.0] — 2026-12-30

Nova artık Windows’ta da terminali sıfırdan öğretiyor. Önceki sürümün ayarları
olduğu gibi kullanılır.

### Eklendi
- **Windows için sıfırdan dersler.** PowerShell’i hiç bilmeyene dokuz kısa ders:
  terminal, klasörler, dosya arama, izinler, borular, çalışan programlar,
  winget, ağ ve servisler. Komutlar Windows ile gelen PowerShell 5.1’de de
  çalışır.

### Değişti
- Windows’un komutları `$` yerine `>` işaretiyle gösterilir; terminalde de öyle
  görünürler.

## [0.8.0] — 2026-12-30

Nova artık geniş ekranı dolduruyor, Arch ailesinin ayarlarını yapıyor ve
NixOS’u tanıyor. Önceki sürümün ayarları olduğu gibi kullanılır.

### Eklendi
- **Geniş pencerede üç sütun.** 170 sütundan itibaren liste, içinde ne olduğu
  ve açıklaması yan yana durur. Sağ ok ilerler, sol ok döner, sütunlar kayar.
  Sağ ok hiçbir şey çalıştırmaz; onun için Enter gerekir.
- Ayar konularının yanında şu anki durum: “42 güncelleme bekliyor”, “güvenlik
  duvarı açık”, “3,2 GB açılabilir”.
- **Arch, CachyOS, Manjaro ve EndeavourOS ayarları:** güncelleme, güvenlik
  duvarı, SSH, fail2ban, yedek, yer açma, onarım ve kontroller. Dilhane, İzlek
  ve Sahife’nin sunucuları burada da kurulur.
- **NixOS** adıyla tanınır, *Sistem değiştir* listesindedir. Mağaza Nix ile
  kurar; ayarlar NixOS’un kendi dosyasına uyar.

### Düzeltildi
- Nova’yı güncelledikten sonra yeni terminalde eski sürümün açılması. Nova
  `~/.cargo/bin` gibi başka bir yerden açıldıysa artık o kopya da yenilenir.
  Paket yöneticisinin kurduğu kopyaya dokunulmaz; terminal onu açıyorsa Nova
  yerini söyler.
- Komut rehberinde eski listelerin kalması. Eskiden indirilmiş bir kopya, yeni
  Nova ile gelen listenin yerine geçiyordu; Windows’ta “0 konu” yazıyordu.
  Artık hangisi yeniyse o kullanılır.
- Bir ayar uygulanamayınca yalnızca çıkış kodunun yazması. Ne yapılacağı
  biliniyorsa artık o yazar.

## [0.7.0] — 2026-12-29

Nova artık bilgisayarında yer açıyor ve açılışta nelerin başladığını
gösteriyor. Önceki sürümün ayarları olduğu gibi kullanılır.

### Eklendi
- **Yer aç.** Neyin ne kadar yer kapladığını gösterir; güvenle silinebilecekleri
  tek işte ya da tek tek temizler, bitince boşalan yeri söyler. Paket önbelleği,
  kullanılmayan paketler ve Flatpak parçaları, eski günlükler, küçük resimler,
  Windows’ta geçici dosyalar, macOS’ta Xcode artıkları. Çöp kutusu ve Docker’ın
  kullanmadıkları ayrı durur. Belgelere, indirilenlere, tarayıcı geçmişine ve
  parolalara dokunulmaz.
- **Açılışta başlayanlar.** Bilgisayarla birlikte başlayan programları ve Linux
  servislerini listeler, Enter ile kapatır ya da açar. Hiçbir şey silinmez.
  SSH, ağ ve saat gibi sistem parçaları ile güvenlik programları kapatılmaz.

### Değişti
- *Güncelleme ve temizlik* başlığı ikiye ayrıldı: *Güncelleme* ve *Yer aç*.

## [0.6.0] — 2026-12-29

Nova artık pencereli uygulamaları da kurup kaldırıyor, sunucuna kendi
uygulamalarını kuruyor. Önceki sürümün ayarları olduğu gibi kullanılır.

### Eklendi
- **Masaüstü uygulamaları.** Mağazada pencereli 78 uygulama daha: tarayıcı,
  ofis, müzik, oyun ve diğerleri. Linux’ta dağıtımın paketi, yoksa Flathub;
  Windows’ta `winget`, macOS’ta `brew` ile kurulur.
- **Bu bilgisayarda kurulu olanlar.** Linux, Windows ve macOS’ta kurulu bütün
  pencereli uygulamalar listelenir ve onay sorusundan sonra kaldırılır.
  Sistemin kendi parçaları listelenmez.
- **Teknoloji Filozofları.** Dilhane, İzlek ve Piksel Atölyesi GitHub’daki son
  sürümlerinden, `SHA256SUMS` ile doğrulanarak kurulur ve güncellenir.
- **Sunucunda uygulamalar.** Debian, Ubuntu ve Fedora’da Docker’ı kurar;
  Dilhane, İzlek ve Sahife sunucularını kendi kurucularıyla kurar, sonra yeni
  sürüme geçirir.

### Düzeltildi
- Windows’ta uygulama kaldırırken `winget` artık gereksiz yere Microsoft Store
  koşullarını sormaz.
- İndirilecek dosya yerinde yoksa Nova artık “internete ulaşılamadı” demez;
  yeni sürümün hazırlanıyor olabileceğini söyler.

## [0.5.0] — 2026-12-25

Nova artık Windows, macOS ve Android'de de o sistemin kendi ayarları ve
mağazasıyla çalışıyor. Önceki sürümün ayarları olduğu gibi kullanılır.

### Eklendi
- **Windows, macOS ve Android ayarları.** *Ayar değiştir*, *Hazırla* listesi ve
  *Bir şey bozuldu* artık bu sistemlerde de o sistemin kendi komutlarıyla
  çalışır; ayarın sayfası şimdiki hâlini gösterir, geri alma yolunu yazar.
  Windows ve macOS ayarları her değişiklikte gerçek makinelerde denenir.
- **Yönetici olarak aç (Windows).** Yönetici isteyen bir ayarın sayfası Nova'yı
  yönetici olarak açmayı önerir. İzni Windows sorar.
- Mac'te mağazadaki 146 uygulama daha `brew` ile kurulur; önceden elle ya da
  derlenerek kuruluyordu.
- Mağaza Windows'ta `winget`, Android'de Termux'un `pkg` komutuyla kurar,
  günceller ve kaldırır. winget'in koşullarını Nova senin adına kabul etmez,
  terminalde sana sordurur. Mac'te npm'deki uygulamalar için önce Node önerilir.
- Homebrew'u olmayan Mac'te uygulama kurmak, Homebrew'u kurmayı anlatan sayfayı
  açar.
- Her Linux'ta açılan tek dosya (`…-unknown-linux-musl`) ve Termux için Android
  arşivi (`aarch64-linux-android`). Nova kendini kendi türüyle günceller.

### Düzeltildi
- Windows'ta ve WSL'de açılış: Nova 768 uygulamanın her biri için PATH
  klasörlerine baştan bakıyordu; artık klasörleri bir kez okuyor.
- Windows'ta terminalde açılan uygulamalar `cmd`'nin açamadığı bir klasör
  adıyla başlıyordu; Windows Terminal de dosya adından tanınmıyordu.
- Bozuk ayar dosyasında çıkan hata tek satıra sıkışmıyor, okunur biçimde
  yazılıyor.
- Çıktısı bir dosyaya ya da başka bir programa yönlendirilen Nova, görünmeden
  beklemek yerine terminal gerektiğini söyleyip kapanır.
- Mac'te kapalı olan root hesabına `su` ile geçmek önerilmiyor.

## [0.4.0] — 2026-12-25

Nova artık panelli bir ekranla değil, tek bir soruyla açılıyor: "Ne yapmak
istiyorsun?" Yeni kurulan bir Linux sunucusunu adım adım kurup korumayı da
üstleniyor. Önceki ekran duruyor: **Ayar değiştir → Eski görünüm**.

### Yükseltirken bil
- Açılışta yeni görünüm gelir ve tuşları farklıdır: ok tuşları, `Enter`, `Esc`
  ve yazarak arama. Eski görünümü bir kez seçersen Nova onu hatırlar; tuşları
  `docs/eski-gorunum.md` içinde.
- Yeni görünümde uygulamalar aynı pencerede açılır, kapanınca Nova'ya dönülür.
- Nova `sudo`yu artık yalnızca mağaza kurulumlarında değil, onayladığın sistem
  ayarlarında da çalıştırır. Parolayı `sudo` ya da `su` sorar; Nova görmez.
- Bilinmeyen bir argüman artık arayüzü açmıyor (aşağıda "Komut satırı").
- Kaynaktan derlemek için en az Rust 1.88 gerekir.
- Aşağıda tek harfle ya da `Ctrl` ile anılan tuşlar eski görünümündür.

### Eklendi
- Yeni görünüm. Ana ekranda yapılabilecek işler düz cümlelerle durur;
  uygulamalar, Mağaza ve Komut Rehberi oradan açılır. Yazmaya başlayınca
  hepsinde birden arar. Yedi dilde, 80×24'lük bir sunucu ekranında da çalışır;
  uygulama, komut ve sistem ayarı açıklamaları Türkçe ve İngilizcedir.
- **Sunucumu kur ve koru.** Yeni bir sunucu için sıralı on adım: güncelleme,
  kendi kullanıcın, SSH anahtarı, parolayla girişi kapatma, güvenlik duvarı,
  otomatik güncelleme, fail2ban, saat dilimi ve makine adı, yedek ve geri
  yükleme denemesi, izleme. Her adım şu anki durumunu gösterir ve atlanabilir.
  Masaüstü kendi kısa listesini görür.
- **Ayar değiştir.** Linux ayarları konulara ayrıldı. Bir ayarın sayfası neden
  gerektiğini, süresini, riskini, yazılacak dosyayı, çalışacak komutları ve
  nasıl geri alınacağını onaydan önce gösterir. Nova uygular, sonra sonucu
  makineden okur. Girişini kesebilecek bir adım yarıda kalırsa geri alır.
  Debian, Ubuntu, Fedora ve akrabalarında çalışır; Windows, macOS ve Android
  ayarları henüz yok.
- **Bir şey bozuldu.** Altı yaygın sorun için neye, hangi sırayla bakılacağı ve
  çıktının ne anlama geldiği. Yalnızca bakar.
- **Güvenlik kontrolü.** Sunucu için on başlık. Yalnızca bakar, bulduğunu
  düzelten ayara götürür.
- `sudo` olmayan Debian'da ya da yönetici olmayan hesapta Nova, `su` ile root
  olarak yeniden açılır ve kalınan sayfadan sürer.
- Nova Desktop prototipi (`desktop/`): Nova'yı kendi penceresinde açan ayrı,
  isteğe bağlı uygulama. Nova onun içinde çalışırken başlattığı araçları aynı
  pencerede yeni sekmede açar, seçilen tema pencerenin tamamına uygulanır.
  Yalnızca Linux; yayın paketlerinde yok (`desktop/README.md`).
- Dağıtım tarifleri: crates.io, AUR ve Homebrew. Cargo paketi `nova-launcher`
  adını alır (crates.io'da `nova` başka bir projenin); kurulan ikili ve
  kütüphane adı yine `nova`dır. `packaging/aur/` kaynaktan derleyen
  `nova-launcher` ve yayın arşivini kullanan `nova-launcher-bin` PKGBUILD'lerini,
  `packaging/homebrew/` bir tap formülünü taşır; ikisi de man sayfasını ve
  bash, zsh, fish tamamlamalarını kurar. `packaging/scripts/render-recipes.sh`
  bunları bir yayının `SHA256SUMS.txt` dosyasıyla doldurur; yayın iş akışı
  dolu tarifleri iş çıktısı olarak ekler. Yeni `Packaging` iş akışı
  `cargo package`, Arch Linux'ta `makepkg` ve Linuxbrew'da `brew install`
  ile hepsini dener. Yayımlama adımları `packaging/PUBLISHING.md`'de.
- Nova'nın kendi man sayfası (`man nova`) ve bash, zsh, fish tamamlamaları.
  `.deb`, `.rpm` ve Nix paketleri bunları kurar; tar.gz arşivinde `man/` ve
  `completions/` dizinlerindedir. Tek ikili için `nova man` ve
  `nova completions <bash|zsh|fish>` aynı dosyaları yazar. `nova launch`
  tamamlaması kurulu araç kimliklerini önerir.
- Mağazadan arşivle kurulan araçların man sayfaları ve bash, zsh, fish
  tamamlamaları `~/.local/share` (`$XDG_DATA_HOME`) altına yerleştirilir:
  `man/manN`, `bash-completion/completions`, `zsh/site-functions`,
  `fish/vendor_completions.d`. Var olan dosyanın üzerine yazılmaz; güncelleme
  yalnızca aracın kendi dosyalarını yeniler, kaldırma ve başarısız kurulum
  onları da siler. zsh için `fpath` satırı README'de.
- Komut paleti (`:` veya `Ctrl+P`). Kurulu araçlar, Mağaza kayıtları, Komut
  Rehberi banka komutları ve Nova eylemleri (sekmeler, güncellemeler, Nova
  güncelleme denetimi, yeni araç, proje dizinleri, dosya seçici, yardım) tek
  aramada; sıralama Araçlarım ve Mağaza aramasıyla aynıdır. `Enter` araca ya da
  kayda gidip seçer, başlatmaz; eylemler doğrudan çalışır. Fareyle de seçilir.
- Güncelleme merkezinde (`v`) hepsini güncelle: `A`. Bekleyen güncellemelerin
  hepsi tek onayla sırayla çalışır; önce doğrudan indirmeler, sonra paket
  yöneticisi başına gruplar. Onay penceresi grupları ve sudo parolası
  sorulabilecek yöneticileri gösterir. Biri başarısız olursa sıradakine
  geçilir ve sonda güncellenemeyenler tek satırda yazılır.
- Komut satırı: `nova list [--all]`, `nova launch <id> [-- argümanlar]`,
  `nova store search <sorgu>`, `nova install <id> [--yes]`, `nova help`,
  `nova --version`. Arayüz açılmadan çalışır, çıktısı sekmeyle ayrılmış
  satırlardır. `launch` aracı bu terminalde çalıştırıp onun çıkış kodunu
  döndürür; `install` arayüzdeki onay bilgisini yazıp `[e/H]` sorar, terminal
  yoksa `--yes` ister. Bilinmeyen bir argüman artık arayüzü açmıyor, kullanım
  metniyle 2 döndürüyor.
- Yedekleme ve taşıma: `nova export [--force] [DOSYA]` ve
  `nova import [--dry-run] DOSYA`. Favoriler, kopya kâğıdı, gizlenen araçlar,
  proje dizinleri, özel araçlar ve tercihler tek TOML dosyasına yazılır; ev
  dizini yolları `~/…` olarak taşınır. İçe aktarma yalnızca birleştirir, önce
  mevcut durumu `state.toml.import-yedek-<zaman>` olarak yedekler; `--dry-run`
  yalnızca değişecekleri gösterir. Geçmiş ve checklist taşınmaz.
- Açılır pencerelerde fare. Listelerde (proje ve checklist hedefi seçiciler,
  favoriler/geçmiş, güncellemeler, araç takımları, Kurulu ve manuel kurulum
  menüleri, araç eylemleri, ilk açılış sorusu) tekerlek seçimi taşır; tık satırı
  seçer, seçili satıra yeniden tık açar. Dosya seçicide klasöre ikinci tık içine
  girer. Formlarda tık alana odaklanır; formu göndermez. Kurulum günlüğü
  tekerlekle kayar. Onay penceresi bilerek yalnızca klavyeyle onaylanır.

### Değişti
- Arayüz çevirileri Rust kodundan `assets/i18n/<kod>.toml` dosyalarına taşındı
  (7 dil, metinler aynı). Dosyalar derlemede ikiliye gömülür; yeni dil eklemek
  için dizine bir dosya koymak yeter. Bir dilde eksik kalan metin Türkçe
  metne düşer. Yapı ve adımlar `assets/i18n/README.md` içinde.
- Arama sonuçları en iyi eşleşme üstte sıralanıyor (Araçlarım ve Mağaza):
  önce adı ya da komutu aynen sorgu olan, sonra adı sorguyla başlayan, adının
  bir kelimesi sorguyla başlayan ve adında geçen; ardından kategori, açıklama
  ve (Mağaza'da) kaynak deposu. Mağaza'da `rg` ripgrep'i, `docker` docker'ı ilk
  sıraya getiriyor. Popülerlik sıralaması (`y`) açıkken her düzey kendi içinde
  popülerliğe göre diziliyor.
- GitHub yıldız sayıları diske yazılıyor (`<store>/stars-cache.toml`) ve 7 gün
  boyunca yeniden sorulmuyor; önceden her açılışta baştan soruluyordu
  (kimliksiz API saatte 60 istek). Süresi geçen sayı ekranda kalır, detay
  açılınca bir kez yenilenir; yenileme başarısız olursa eski sayı silinmez.
- Mağaza araması komut adına da bakıyor (`mc` → Midnight Commander). Kaynak
  adresinde alan adı değil yalnızca depo yolu aranıyor (`sharkdp` → bat, fd,
  hexyl, hyperfine); "git" 493 yerine 41, "hub" 472 yerine 7 sonuç veriyor.
- Asgari Rust sürümü `Cargo.toml`'da `rust-version = "1.88"` olarak yazıldı
  (en yüksek gereksinim `zip` 9'dan). CI'daki yeni `msrv` işi bu sürümle derler.
  Eskimiş `zeroize = "=1.8.1"` sabitlemesi (Rust 1.83 için) kaldırıldı; 1.9.2.
- İç yapı (davranış değişmedi): 9.500 satırlık `src/app/mod.rs` bölündü.
  `mod.rs`'de tipler, kurulum ve ana döngü kalır; `App` metotları `input`,
  `navigation`, `tools_tab`, `commands_tab`, `store_tab`, `store_jobs`,
  `settings_tab`, `modal_input` dosyalarında, testler `app/tests.rs`'te.
  Sekme `set_tab` ile değişir; Esc sırası `handle_esc`'te.
- Bağımlılıklar güncellendi: `ratatui` 0.30, `crossterm` 0.29, `toml` 1.2,
  `sha2` 0.11, `zip` 9.7.3, `tar` 0.4.47, `flate2` 1.1.11, `which` 8.0.7,
  `minisign-verify` 0.3.2. `zip` 9.8 ve sonrası Rust 1.89 istediği için 9.7.3'te
  kaldı; en düşük Rust sürümü 1.88 olarak sürüyor.

### Güvenlik
- Nova'nın kendi güncellemesi (Releases ikilisi) indirdiği arşivi artık hiç
  denetlemeden kurmuyor. Önce yayındaki `SHA256SUMS.txt` indiriliyor, arşivin
  SHA-256'sı onunla karşılaştırılıyor; dosya yoksa ya da özet tutmazsa arşiv
  silinip kurulum yapılmıyor ve mevcut ikili yerinde kalıyor. Yayınlar
  imzalanmıyor: Release iş akışındaki isteğe bağlı minisign adımı ve
  `MINISIGN_PRIVATE_KEY` secret'ı kaldırıldı.
- İmzasız `main` artık imzalı yayını ezemiyor. Ayarlar'daki "Komut bankasını
  yenile" ve "Mağaza kataloğunu yenile" imzalı Releases yayınını doğrulasa da
  ardından Nova-Commands / Nova-Store `main`'ini çekiyor, içerik farklıysa onu
  uyguluyordu; imza böylece hiçbir şeyi korumuyordu. Şimdi `main` yalnızca
  imzalı yayına ulaşılamazken (ağ, 404) ve diskte doğrulanmış imzalı kopya
  yokken deneniyor. İmzası ya da içeriği tutmayan yayında `main`'e
  geçilmiyor; bir kez doğrulanan imzalı kanal yayın kaldırılınca imzasız
  yola geri düşmüyor. Durum satırı hangisinin olduğunu söylüyor.

### Düzeltildi
- Linux paketleri Debian 12, Ubuntu 22.04, RHEL 9 ailesi ve Amazon Linux
  2023'te de açılıyor. Önceki sürümler oralarda kuruluyor ama glibc 2.39 istediği için çalışmıyordu. `.deb` ve `.rpm` artık
  gereken glibc sürümünü bildirir; eskisinde kurulmak yerine nedenini söyler.
- Onay, form ve menü pencereleri her temada camgöbeği kalıyordu; artık seçilen
  temanın vurgu rengini kullanır.
- Mağaza aramasında Türkçe büyük harf: "SİSTEM" hiçbir şey bulamıyordu
  (`to_lowercase` "İ"yi "i" ile birleşik noktaya açar). Mağaza artık
  Araçlarım'la aynı sadeleştirmeyi (`search::normalize`) kullanıyor.
- Dosya seçici (`o`): arkadaki ana ekranın yazıları satır aralarından
  görünüyordu, tuş ipucu bulunulan klasörü gösteren başlığı örtüyordu ve seçili
  satırda iki ▶ vardı. Pencere artık ekranı temizliyor, ipucu alt kenarda,
  başlıkta klasör ve öğe sayısı görünüyor. Okunamayan klasörün hatası listenin
  ilk satırında; başlığı örtmüyor.
- Ayarlar'da tema/dil seçicisi açıkken `R` ile bir araç başlatılınca seçici
  arka planda açık kalıyordu; Araçlarım'da basılan ilk Esc görünmeyen seçiciyi
  kapatmaya gidiyordu ("Tema paneli kapatıldı."). Seçici artık sekme değişince
  kapanıyor.
- Testler ağa çıkmıyor: indirici testi `example.org`'a gerçek istek atıyor ve
  sonucu doğrulamıyordu. Durum kodu denetimi `ensure_success` olarak ayrıldı ve
  sunucusuz test ediliyor; bağlantı hatası kapalı bir yerel portla deneniyor.
- Nix paketi derleniyor: testler geçici bir ev dizininde ve sırayla
  çalışıyor. Üç test makineye göre kırılabiliyordu: Kurulu sekmesini kullanan
  boyutlandırma testi PATH'te araç bekliyordu, `is_user_area` testleri `HOME`'u
  kilitsiz okuyordu, arşiv kaldırma testi de başka bir test `NOVA_STORE_DIR`'i
  ortasında ayarladığında yanlış dizine bakıyordu. Artık hepsi her makinede
  geçiyor; Nix'te atlanan test kalmadı.

## [0.3.4] — 2026-12-08

### Düzeltildi
- Mağaza: gömülü katalog Nova-Store'un doğrulanmış paket adlarıyla yenilendi.
  v0.3.3'teki kopya, paket adı denetimi gelmeden önce alınmıştı; ~60 uygulamada
  yanlış `pacman` adı (ör. `pacman4console`, `bastet`, `nsnake`, `cbonsai`
  yalnızca AUR'da), 22 uygulamada yanlış `apt`, 12 uygulamada yanlış `brew`
  adı vardı.
- Mağaza: Arch'ta yalnızca AUR'da olan bir araç artık "pacman · A distro resmi"
  olarak gösterilmiyor ve kurulum başlatılmıyor; "AUR · topluluk" rozeti ve
  `paru -S AD` komutu gösteriliyor. Paket yöneticisi "hedef bulunamadı" derse
  hata satırı nedenini ve varsa AUR komutunu söylüyor.
- Mağaza: Fedora desteği. 332 araçta gerçek Fedora deposundan doğrulanmış
  `dnf` satırı var (önce 3); eksik `apt`/`pacman` satırları da eklendi.
  cargo / PyPI / npm adları kayıt defterlerine karşı denetleniyor
  (watson → `td-watson`, termframe git'ten).

### Eklendi
- CI ve sürüm iş akışı: `tools/check_store_drift.py` gömülü kataloğun kurulum
  alanlarını Nova-Store `main` ile karşılaştırır; eski kopya ile sürüm çıkmaz.

## [0.3.3] — 2026-12-08

### Security

- serde_json updated to 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650).

### Changed

- Komut Rehberi detail stops scrolling at the end of the content instead of
  scrolling into empty space.
- Konu Rehberi uses two columns on wide terminals: command table and
  explanation on the left, examples and tips on the right.
- Store: on wide screens the app list gets the spare width (descriptions are
  no longer cut), the detail panel keeps what the short card needs. A list
  width set with `-`/`=` is kept as is.
- `u` (Denetle) result names the installed apps that have an update and points
  to the update center (`v`); the count no longer includes apps that are not
  installed.
- Komutlar on Arch no longer applies a hidden `arch` distro filter, so apt,
  dpkg, nix and other distros' commands are listed. Tüm komutlar category
  counts show `shown/total` when a filter hides commands.
- Command bank refreshed: 15 new package commands (apt-get, apt-cache,
  apt-mark, snap, yay, makepkg, paccache, checkupdates, reflector, pactree,
  nix-store, nix-channel, …) and richer Bağlam profiles.

## [0.3.2] — 2026-12-06

### Fixed (Windows)

- Home directory is found via `USERPROFILE` when `HOME` is not set: settings,
  favorites and the level answer are saved, and installed tools (e.g. Codex)
  launch instead of failing with "ev dizini bulunamadı".
- Tools launch in Windows Terminal (`wt`) or a new console window (`conhost`).
- Links open with the platform opener (`rundll32` on Windows, `open` on macOS)
  instead of `xdg-open`.
- Package managers shipped as `.cmd` (npm, …) are found, so install, update
  and uninstall work; a missing program gives a plain message.
- Glyphs missing from the Windows console font (✓ ★ ⏎ ↗ ◆ …) are drawn with
  safe look-alikes. `NOVA_SAFE_GLYPHS=0/1` turns this off/on.

### Changed

- The level question is asked once; the answer is saved and applied when
  Komutlar is first opened. Nova always starts on Araçlarım.
- Esc in Komutlar, Mağaza and Ayarlar steps back and finally returns to
  Araçlarım instead of quitting. The header shows `Esc Araçlarım`, and the key
  bar lists `←→ panel` and `Esc geri · Araçlarım` first.
- Store detail shows `Enter Kur` instead of a `⏎` key cap.

## [0.3.1] — 2026-12-05

### Added

- Update center (`v`): installed store apps with a newer release or a
  package-manager update in one list, with the exact command; `Enter`
  updates after confirmation, `U` checks again.
- Favorites and history (`R`): favorite tools, favorite commands and recently
  launched tools in one selectable list; `Enter` launches the tool or opens
  the command card.
- Store: Nix support. `nix profile install|upgrade|remove nixpkgs#ATTR` plans
  from verified catalog lines (667 apps), and "try without installing" via
  `nix shell` and other `install_notes` lines.
- Store: popularity (GitHub stars, Homebrew installs), "Benzer" similar tools,
  `y` sort by popularity, `t` ready-made tool bundles installed in one step.
- Commands: intent search. Sentences such as "dosya nasıl sıkıştırılır" or
  "how to compress a folder" are scored against each command's intent phrases,
  name, tags and summary (Turkish suffix-aware stems, a small synonym table);
  best matches come first.
- Command cards show the Windows (PowerShell) equivalent in its own short
  section instead of mixing it with the Linux examples.
- Practice mode (`d` on a command): a throwaway folder seeded with sample
  files, `Enter` opens a shell there, Nova checks the result on `exit`.
  Hint / answer / next / reset keys; the folder is removed on close.
- Cheat sheet: `Space` adds a command (`▪` in the list), `w` exports the list
  as Markdown or PDF (built-in PDF writer, no extra dependency).
- Command bank vendored from Nova-Commands #50 (reviewed advanced commands,
  PowerShell equivalents, intent phrases, practice exercises).

## [0.3.0] — 2026-12-05

### Added

- First-launch question "Terminale ne kadar alışkınsın?": opens the Commands
  Start route, or All commands filtered to intermediate / advanced. Asked once
  (`onboarding_done` in `state.toml`); `Esc` skips it.
- Commands: route row (`1`-`7`) under the search bar replaces the category and
  navigation columns on wide screens; list rows show a risk dot and summary.
- Short command card by default (`e` toggles the full card): examples sorted
  easy → advanced, each with a sample output (`output` / `output_note` from
  Nova-Commands), the most used options and a tip.
- Install line for this computer: detects the distro from `/etc/os-release`
  (pacman, apt, dnf, zypper, apk, xbps, emerge, nix, brew on macOS) and shows
  only the matching command when the tool is missing.
- `K` jumps from an installed tool's card to its command card and back.
- Store: new store card and tab bar, "try without installing" (`d`), license
  shown next to the source links; `Esc` goes back.
- Extra per-tool actions are no longer limited to AI tools (lazygit, gh,
  atuin, duf).
- Store catalog: 768 apps in 21 categories (new: Bulut ve Altyapı, Kabuk ve
  İstem, Paket ve Sürüm).
- Command bank (333 commands): second examples for 55 everyday commands,
  advanced examples for awk, sed, xargs, find, ssh, systemctl and journalctl,
  sample outputs, nix package refs.

### Changed

- README screenshots regenerated from the current UI; new first-launch and
  command card scenes.
- Wrapped example commands no longer repeat the `$` prompt on continuation
  lines.

## [0.2.0] — 2026-11-22

### Added

- Multi-platform GitHub Release packages:
  - Linux `x86_64` + `aarch64` `.tar.gz`
  - Debian/Ubuntu `.deb` (amd64 + arm64)
  - Fedora/RHEL-like `.rpm` (x86_64 + aarch64)
  - Nix expression (`packaging/nix`, flake + classic)
  - Windows `x86_64` `.zip` (`nova.exe`)
  - macOS `x86_64` + `aarch64` `.tar.gz`
- `SHA256SUMS.txt` for every release asset; optional minisign when
  `MINISIGN_PRIVATE_KEY` is configured (unsigned packages still publish).
- Self-update asset picker selects host OS/arch (Linux aarch64, Windows,
  macOS) while keeping the Linux x86_64 path unchanged.
- Zip archive extraction for Windows self-update installs.

### Changed

- Release workflow builds a matrix of native/cross targets instead of a
  single Linux x86_64 tarball.
- Versioning docs and README install section cover Debian, Fedora, NixOS,
  Windows, and macOS download/install commands.

### Notes

- Nova remains a **Linux-first** TUI. Windows/macOS builds ship for
  convenience; Linux package-manager store paths (pacman/dnf/apt) are not
  available there — brew/cargo/npm/archive flows still apply when tools exist.
- Arch/pacman stays the preferred **runtime** package manager on Arch hosts;
  deb/rpm/nix exist for distribution reach.

## [0.1.0] — 2026-11-01

### Added

- Initial GitHub Release: `nova-v0.1.0-x86_64-unknown-linux-gnu.tar.gz` +
  `SHA256SUMS.txt`.
- TUI launcher, store, commands guide, settings, and self-update scaffolding.

[0.12.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.12.0
[0.11.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.11.0
[0.10.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.10.0
[0.9.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.9.0
[0.8.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.8.0
[0.7.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.7.0
[0.6.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.6.0
[0.5.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.5.0
[0.4.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.4.0
[0.3.4]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.3.4
[0.3.3]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.3.3
[0.3.2]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.3.2
[0.3.1]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.3.1
[0.3.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.3.0
[0.2.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.2.0
[0.1.0]: https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.1.0
