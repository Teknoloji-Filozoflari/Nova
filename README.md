# Nova

<p align="center">
  <img alt="Nova’nın ilk sayfası: Ne yapmak istiyorsun?" src="docs/screenshots/home.png" width="820">
</p>

<p align="center">
  <strong>Terminalde ne yapmak istediğini sorar, yolunu gösterir.</strong><br>
  <em>Sunucunu kur ve koru, ayarlarını değiştir, uygulamalarını aç, komutları öğren ya da hatırla.</em>
</p>

<p align="center">
  <a href="https://github.com/Teknoloji-Filozoflari/Nova/releases"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/Teknoloji-Filozoflari/Nova?style=flat-square&logo=github"></a>
  <a href="https://github.com/Teknoloji-Filozoflari/Nova-Store"><img alt="Nova-Store" src="https://img.shields.io/badge/catalog-Nova--Store-cyan?style=flat-square"></a>
  <a href="LICENSE.md"><img alt="SPDX: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square"></a>
  <img alt="Platform: Linux, macOS, Windows, Android" src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows%20%7C%20Android-333?style=flat-square">
  <img alt="Rust 2021" src="https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust">
</p>

Nova’yı terminalde `nova` yazarak açarsın. Kurulu terminal uygulamalarını
listeler ve açar, 768 uygulamalık Mağaza’dan yenisini kurar, komutları sıfırdan
öğretir ya da unuttuğunu buldurur. Yeni bir Debian ya da Fedora sunucusunda
yapılacakları sırayla gösterir: güncelleme, SSH anahtarı, güvenlik duvarı,
yedek. Listeler makinene göre gelir: Debian’da `apt`, Fedora’da `dnf`,
Arch’ta `pacman`, Windows’ta PowerShell komutlarını görürsün.

Paket yöneticinin ya da terminalinin yerine geçmez, onları kullanır. Bir şey
kurmadan ya da değiştirmeden önce çalışacak komutun tamamını gösterir ve onayını
bekler.

## Dört şey yeter

| Tuş | Ne yapar |
| --- | --- |
| `↑` `↓` | satır seçer |
| `Enter` | açar |
| `Esc` | geri döner |
| yazmaya başla | her şeyi arar |

Enter’ın seçili satırda ne yapacağı ekranın altında yazar. `→` uygulamanın bilgi
sayfasını, `?` yardımı açar. Fare de çalışır: tıkladığın satır açılır, tekerlek
listeyi gezdirir.

<p align="center">
  <img alt="Nova’da arama: hangi klasör yer kaplıyor" src="docs/screenshots/search.png" width="820">
</p>

Aradığını günlük sözlerle yazabilirsin: “disk dolu”, “hangi klasör yer
kaplıyor”, “makinenin adını değiştir”. Uygulamalar, komutlar, konular ve ayarlar
birlikte gelir.

## Neler var?

### Sunucumu kur ve koru

<p align="center">
  <img alt="Nova’da yeni sunucunun on bir adımı" src="docs/screenshots/setup.png" width="820">
</p>

Yeni sunucuda yapılacak on bir iş, sırasıyla. Nova her adımın yanına makinende
gördüğünü yazar: “14 güncelleme, 13 tanesi güvenlik”, “Parolayla
girilebiliyor”. Yarıda bırakırsan kaldığın yerden sürer, istemediğin adımı
atlarsın. Bilgisayarda liste masaüstü için altı adımdır.

<p align="center">
  <img alt="Nova’da bir ayarın sayfası" src="docs/screenshots/setting.png" width="820">
</p>

Her adım önce neden gerektiğini, ne değiştireceğini ve çalışacak komutları
gösterir. **Uygula** deyince komutlar gözünün önünde sırayla çalışır, parolayı
`sudo` sorar, Nova görmez. Sonunda sonuç makineden yeniden okunur; olmadıysa
“tamam” demez, neden olmadığını ve nereye bakacağını söyler. Geri alınabilen
ayarın **Geri al** satırı vardır.

Seni dışarıda bırakabilecek işlerde (parolayla girişi kapatmak, güvenlik
duvarını açmak, SSH’ye ikinci adım, SSH’yi internete kapatmak) ikinci bir
pencereden girmeni ister. Giremediysen **Giremedim, geri al** eski hâline
döndürür. Son ikisi, girebildiğini söylemezsen on dakika sonra kendiliğinden
geri alınır.

Kurulum bitince **Güvenlik kontrolü yap** on yere bakar: hesaplar,
güncellemeler, SSH, portlar, yönetici yetkileri, Docker, sertifika, DNS, yedek,
günlükler. Yalnızca bakar, düzeltmesi yanında durur. Geçen seferden beri
dışarıya açılan kapıyı, eklenen kullanıcıyı ve yönetici olan hesabı en üstte
söyler. **Raporu dosyaya yaz** sonucu saklayabileceğin bir dosyaya koyar.

### Sunucu güvende kalsın

Beş iş kendi başlığında durur, adıyla da aranır. Yalnızca makinende işe
yarayanı görünür; hepsi geri alınır.

- **Kendiliğinden yedek:** yedek her gece alınır, eskileri silinir. Nova
  arkada çalışmaz; işi Linux’un kendi zamanlayıcısı (systemd) yapar.
- **Yedeği başka yere al:** aynı yedeği SSH ile başka bir makineye de gönderir.
  Sunucu gitse de yedek kalır.
- **Bozulunca haber ver:** yedek ya da bir servis hata verince telefonuna
  [ntfy](https://ntfy.sh) ile bildirim gelir. İçinde makinenin ve servisin adı
  yazar. Kendi ntfy sunucunu da verebilirsin.
- **Docker kapılarını kapat:** Docker’ın açtığı kapılar güvenlik duvarını
  atlar. Bu ayar onları `ufw` kurallarına uydurur.
- **SSH’ye ikinci adım:** anahtarın çalınsa da telefonundaki kod olmadan
  hesabına girilmez.

Rocky, Alma ve RHEL’de yedekler ve SSH’nin ikinci adımı için EPEL deposu
gerekir; yoksa Nova hiçbir şeyi değiştirmeden durur ve bunu söyler.

### Siteni yayınla

Linux sunucuda çalışır, hepsi geri alınır.

- **Alan adı ve HTTPS:** sunucunda çalışan programı kendi alan adından açar.
  Sertifikayı [Caddy](https://caddyserver.com) alır ve kendisi yeniler. Alan
  adını önce sunucunun adresine yönlendirirsin. Nova başlamadan bakar: 80 ve
  443 boş mu, program çalışıyor mu, ad bir adrese gidiyor mu? Caddy’de kendi
  yazdığın siteler yerinde kalır.
- **Özel ağdan bağlan:** telefonun ve bilgisayarın sunucuya WireGuard ile,
  yalnızca senin cihazlarına açık bir ağdan bağlanır. Telefon QR koduyla girer.
  Cihazın internetteki başka işleri bu ağdan geçmez.
- **SSH’yi internete kapat:** sunucunun girişini yalnızca özel ağa bırakır.
  Nova önce bir cihazının gerçekten bağlandığına bakar. Girebildiğini
  söylemezsen on dakika sonra, sunucu yeniden başlasa da, girişi geri açar.

Rocky, Alma ve RHEL’de Caddy, WireGuard ve QR kodu için EPEL deposu gerekir.
Sunucuyu kiraladığın yerin ayrı güvenlik duvarı varsa kapıları orada sen açarsın.
Sunucunun kendi duvarını önce kur. Sonradan kurarsan alan adını ve özel ağı aynı
yanıtlarla bir kez daha uygula; kapıları o zaman açılır.

### Bir şey bozuldu

<p align="center">
  <img alt="Nova’da sık çıkan yedi sorun" src="docs/screenshots/repairs.png" width="820">
</p>

İnternet yok, makine kapandı, SSH ile giremiyorum, servis açılmıyor, disk doldu,
paket kurulumu yarım kaldı, saat yanlış. Sorununu seçersin, Nova bakılacak
komutları sırayla çalıştırır ve çıkan yazının ne dediğini açıklar.

Üç soruda sonucu kendisi söyler, komutların yazdığı altında durur:

- **Makine neden kapandı?** Biri mi kapattı, bellek mi bitti, kayıt birden mi
  kesildi? Kayıt yoksa ya da nedeni yazmıyorsa Nova tahmin etmez, bunu söyler.
- **Açık portları gör:** hangi kapıyı hangi program, servis ya da konteyner
  açmış, dışarıdan ulaşılıyor mu? **Ayar değiştir → Ağ ve güvenlik duvarı**
  altındadır.
- **Disk sağlam mı?** Diskin kendi ölçümlerini okur. **Ayar değiştir → Disk ve
  yedek** altındadır. Linux’ta `smartmontools` ister, yoksa kurmayı önerir.
  Sanal sunucuda diske sağlayıcın bakar.

**Kap güncellemeleri** de sonucu kendisi söyler: Docker’daki uygulamalarından
hangisinin yenisi çıkmış, nasıl alınır? **Ayar değiştir → Güncelleme**
altındadır. Yalnızca sen açınca sorar, hiçbir kabı kendisi yenilemez.

### Uygulamalarımı aç

<p align="center">
  <img alt="Nova’da kurulu uygulamalar" src="docs/screenshots/my-apps.png" width="820">
</p>

Kurulu uygulamaların, yanında ne işe yaradıkları. Enter uygulamayı bu pencerede
açar, kapatınca Nova’ya dönersin. Ayrı terminal sekmesinde açılsın istersen
**Ayar değiştir → Uygulamalar nerede açılsın?** Listede olmayan bir komutu
**Kendi aracını ekle** ile eklersin. **Güncellemeler** yenisi çıkanları bulur,
istersen hepsini birlikte günceller.

Yeni bilgisayara geçerken eskisinde `nova export`, yenisinde `nova import`
çalıştırırsın. Eski uygulamaların Uygulamalarım’da tek satırda bekler; listeye
bakar, bir kez onaylarsın, hepsi sırayla kurulur.

### Mağazadan uygulama kur

<p align="center">
  <img alt="Nova Mağaza’nın türleri" src="docs/screenshots/store-kinds.png" width="820">
</p>

768 uygulama, 21 türde. Her uygulamanın sayfasında ne işe yaradığı, nereden
geleceği, ne kadar yaygın olduğu ve benzerleri yazar. Hazır setler (başlangıç,
web, Python, bulut ve diğerleri) birkaç uygulamayı bir kerede kurar.

<p align="center">
  <img alt="Nova Mağaza’da lazydocker’ın sayfası" src="docs/screenshots/app.png" width="820">
</p>

### Masaüstü uygulamaları

<p align="center">
  <img alt="Nova’da masaüstü uygulamalarının türleri" src="docs/screenshots/desktop.png" width="820">
</p>

Tarayıcı, ofis, müzik, oyun: pencereli 81 uygulama da **Mağazadan uygulama kur →
Masaüstü uygulamaları** altındadır; bilgisayarında kurulabilenler görünür. Debian, Ubuntu, Fedora ve Arch’ta dağıtımın
kendi paketiyle, orada yoksa Flathub’dan; Windows’ta `winget`, macOS’ta `brew`
ile kurulur.

**Bu bilgisayarda kurulu olanlar** yalnızca bu listedekileri değil, bilgisayarda
kurulu bütün pencereli uygulamaları gösterir; istemediğini oradan kaldırırsın.
Nova önce sorar, çalışacak komutu ve birlikte gidecek paketleri yazar. Ayarlar,
dosya yöneticisi gibi sistemin kendi parçaları listede yoktur: yanlışlıkla
kaldırılırsa masaüstü bozulur.

**Teknoloji Filozofları** satırında Nova’yı yapanların öbür uygulamaları durur:
Dilhane, İzlek, Piksel Atölyesi, Piksel Nonogram ve Veri Ufku. Bunlar depolarda
olmadığından Nova GitHub’daki son sürümü indirir, `SHA256SUMS` ile doğrular ve
paket yöneticine kurdurur. Dağıtımına uygun paket yoksa AppImage’ını kendi
klasörüne koyar, uygulama menüne ekler. SQL Atlası web sayfasıdır, tarayıcıda açılır.
Dilhane ile İzlek’in sunucuları ve Sahife (BookOrbit’in değiştirilmiş, resmî
olmayan bir sürümü) Debian, Fedora ya da Arch sunucuna da kurulur; bunun için önce
**Docker’ı kur** ayarı gerekir.

Sunucuda ve Android’de pencereli uygulamalar gösterilmez.

### Komut öğren ya da hatırla

<p align="center">
  <img alt="Nova’da tar komutunun sayfası" src="docs/screenshots/command.png" width="820">
</p>

Dokuz kısa ders terminali hiç bilmeyene baştan anlatır; Windows’un dersleri
ayrıdır ve PowerShell öğretir. 422 komutun her birinde
Enter ile kopyalanan hazır örnekler vardır; Nova yalnızca makinende işe yarayan
komutları listeler. Başka bir sisteme bakmak istersen **Ayar değiştir → Sistem
değiştir**.

- **Güvenli klasörde dene:** 25 komut için Nova örnek dosyalarla geçici bir
  klasör açar, komutunu orada yazarsın, dönünce doğru olup olmadığını söyler.
  Klasör çıkınca silinir. Kabuk senin yetkilerinle çalışır; geçici olan yalnızca
  klasördür.
- **Denetimli alıştırmalar:** Linux’ta beş servis, Docker olan yerde altı Docker
  işi. Nova küçük bir deneme servisi ya da konteyneri hazırlar, işi sen gerçek
  komutlarla yaparsın, Nova makineye bakıp olup olmadığını söyler. Hepsinin adı
  `nova-alistirma`dır; kendi servislerine dokunulmaz, çıkınca silinir.
- **Kopya kâğıdı:** yanında bulunmasını istediğin komutları eklersin, tek sayfa
  PDF ya da Markdown olarak alırsın.

### Ayar değiştir

<p align="center">
  <img alt="Nova’da değiştirilebilen ayarlar" src="docs/screenshots/nova-settings.png" width="820">
</p>

Makinenin terminalden değişen ayarları başlık başlık durur; her birinin yanında
şu anki hâli yazar.

| Başlık | İçindekiler |
| --- | --- |
| **Güncelleme** | sistemi güncelleme, otomatik güncelleme, donanım yazılımı, Docker kaplarının yenisi, Debian, Ubuntu ve Fedora’da yeni sürüme geçme |
| **Yer aç** | paket önbelleği, kullanılmayan paketler, eski günlükler, geliştirici önbellekleri, çöp kutusu, Docker |
| **Açılışta başlayanlar** | bilgisayarla birlikte başlayan programlar ve servisler |
| **Kullanıcılar ve SSH** | yeni kullanıcı, yönetici yapma, parola, SSH anahtarı, parolayla girişi kapatma, SSH’ye ikinci adım |
| **Ağ ve güvenlik duvarı** | güvenlik duvarı, port açma, DNS seçme, Docker kapılarını kapatma, özel ağ, SSH’yi internete kapatma, açık portlar, adresin |
| **Servisler ve günlükler** | hata verenler, yeniden başlatma, açılışta başlatma, canlı günlük, telefona haber |
| **Disk ve yedek** | doluluk, disk sağlığı, büyük dosyalar, takas dosyası, yedek alma, her gece ve başka yere yedek |
| **Sunucunda uygulamalar** | alan adı ve HTTPS, Docker, Dilhane, İzlek ve Sahife sunucuları |
| **Saat, ad ve sistem** | saat dilimi, makine adı, belleği sıkıştırma (zram), yazıcı, video çözücüler, NVIDIA sürücüsü, yeniden başlatma |
| **Terminal** | uzun geçmiş ve kısayollar; Windows’ta WSL ve uzun dosya yolları |
| **Görünüm ve dosyalar** | dosya uzantıları, gizli dosyalar, koyu görünüm, animasyonlar, Başlat’ta web araması (Windows, macOS) |

**Nova ne değiştirdi?** Nova’nın kurduğu, kaldırdığı ve ayarladığı her şeyi
tarihiyle listeler. Birini seçince sayfası açılır; geri alınabiliyorsa oradan geri
alırsın. Liste yalnızca bu makinede durur, eski sürümlerin yaptıkları içinde
yoktur.

**Yer aç** neyin ne kadar yer kapladığını yazar. Silinmesi bir şey kaybettirmeyen
artıkları tek işte ya da tek tek temizler, bitince ne kadar yer boşaldığını
söyler. Çöp kutusu ile Docker’ın kullanmadıkları ayrı durur: oradan silinen geri
gelmez. Belgelerine, indirdiklerine, tarayıcı geçmişine ve parolalarına
dokunulmaz.

<p align="center">
  <img alt="Nova’da neyin ne kadar yer kapladığı" src="docs/screenshots/space.png" width="820">
</p>

**Terminali rahatlat** bash, zsh ve PowerShell’in son 50.000 komutunu saklar.
Birkaç harf yazıp yukarı tuşuna basınca öyle başlayanlar gelir; `..` üst klasöre
çıkar, `ll` ve `la` listeler, `mkcd` klasör açıp içine girer. **Ctrl+G** Nova’nın
aramasını açar, seçtiğin komutu satırına yazar; çalıştırmak sana kalır. Öbürleri
fish’te zaten vardır, oraya yalnızca bu eklenir. Nova bunları
kabuğunun ayar dosyasının sonuna, kendi işaretleri arasına yazar. Senin
satırlarına dokunmaz, geri alınca yalnızca kendi bölümünü siler.

**Sürümünü sabitle** kurulu bir uygulamanın sayfasındadır. Sabitlediğin uygulama
güncellenmez, güvenlik düzeltmesi de gelmez; aynı satırdan serbest bırakırsın.

**Takas dosyası** ve **DNS seç** geri alınabilir: biri dosyasını siler, öbürü
otomatiğe döner. **NVIDIA sürücüsü** yalnızca kartın varsa görünür. Fedora’da
önce bütün sistemi günceller; openSUSE’de şimdilik yoktur.

**Yeni sürüme geç** Debian 12’yi 13’e, Ubuntu’yu ve Fedora’yı bir sonraki sürüme
taşır; sürümün artık güncelleme almıyorsa onu da söyler. Geri dönüşü yoktur,
önce yedek al.

**Açılışta başlayanlar** bilgisayarla birlikte kendiliğinden başlayan programları,
Linux’ta servisleri de gösterir; Enter kapatır ya da açar. Hiçbir şey silinmez,
kapattığını aynı yerden açarsın. Kapatılan servis o anda durmaz, bir sonraki
açılışta başlamaz. SSH, ağ, saat gibi sistem parçaları ayrı durur ve Nova onları
kapatmaz: biri olmadan sunucuna bir daha giremeyebilirsin. Güvenlik programları da
buradan kapatılmaz. Windows’ta ve macOS’ta yalnızca sistemin kendi ekranından
değişen programlar için Nova o ekranı açar. Android’de bu sayfa yoktur.

<p align="center">
  <img alt="Nova’da sunucuyla birlikte başlayan servisler" src="docs/screenshots/startup.png" width="820">
</p>

<p align="center">
  <img alt="Nova’da Windows’u hazırlama adımları" src="docs/screenshots/windows.png" width="820">
</p>

Her makine kendi ayarlarını görür. En çoğu Debian, Ubuntu, Fedora, Arch
(CachyOS, Manjaro, EndeavourOS), openSUSE ve akrabalarındadır. NixOS’ta ayarlar kendi
dosyasında durduğu için yalnızca ona uyanlar, öbür Linux’larda dağıtıma bağlı
olmayan birkaçı çıkar. Windows’ta geri yükleme noktası, güvenlik duvarı, sistem dosyalarını onarma,
macOS’ta Dock, uzaktan giriş ve sistem güncellemesi, Android’de (Termux)
telefonunun dosyalarına erişmek ve sunucuna telefondan bağlanmak gibi işler
bulunur. Windows’ta yönetici isteyen bir ayarın sayfası Nova’yı yönetici olarak
açmayı önerir; izni Windows sorar. Başka bir sistemin komutlarına **Sistem değiştir** ile
bakabilirsin; orada komutlar çalışmaz, kopyalanır.

Penceren 170 sütundan genişse liste, içi ve açıklaması yan yana durur; sağ ok
ilerler, sol ok döner.

<p align="center">
  <img alt="Nova’da geniş pencerede yan yana üç sütun" src="docs/screenshots/wide.png" width="820">
</p>

Nova’nın kendi ayarları listenin sonundadır:

| Satır | Ne yapar |
| --- | --- |
| **Sistem değiştir** | Nova makineni yanlış tanıdıysa ya da başka bir sistemin komutlarına bakmak istersen |
| **Nova’nın teması** | Dokuz tema; seçerken ekran o renge döner |
| **Nova’nın dili** | Türkçe, İngilizce, Rusça, Azerbaycanca, Özbekçe, Kazakça, Türkmence. Uygulama ve komut açıklamaları Türkçe ve İngilizcedir |
| **Uygulamalar nerede açılsın?** | Bu pencerede ya da ayrı terminal sekmesinde |
| **Uygulamaların açıldığı klasör** | Uygulamalar bu klasörde başlar |
| **Nova’yı güncelle** | Yeni sürümü arar, onaylarsan kurup Nova’yı yeniden başlatır |
| **Listeleri yenile** | Mağaza ve komut listelerinin yenisini indirir |
| **Eski görünüm** | Panelli ekrana geçer |

Arayüz metinleri `assets/i18n/<kod>.toml` dosyalarındadır
(`assets/i18n/README.md`).

### Eski görünüm

Panelli ekran bir süre daha duruyor: **Ayar değiştir → Eski görünüm**. Dönmek
için oradaki Ayarlar’da **Yeni görünüm**’ü seç. Tuşları ve ekranları:
[docs/eski-gorunum.md](docs/eski-gorunum.md).

## Kurulum

Nova **Linux-first** bir TUI’dir. GitHub Releases `v0.2.0+` ile Linux
x86_64/aarch64, Debian/Fedora paketleri, Nix ifadesi, Windows zip ve macOS
arşivleri yayımlanır. Mağaza her sistemde onun kendi paket yöneticisini
kullanır: Windows’ta `winget`, macOS’ta `brew`, Android’de Termux’un `pkg`si.
Orada yalnızca kurulabilen uygulamalar listelenir. Mac’inde Homebrew yoksa
Nova önce onu kurmayı anlatır.

Linux paketleri glibc 2.34 ve sonrasını ister: Debian 12+, Ubuntu 22.04+,
güncel Fedora, RHEL 9 ailesi, Amazon Linux 2023. Alpine’da ve daha eski
dağıtımlarda [tek dosyayı](#her-linux--tek-dosya) kullan.

Tüm varlıklar için `SHA256SUMS.txt` vardır. Nova’nın kendi güncellemesi
(Releases ikilisi) arşivi kurmadan önce bu dosyayla doğrular; dosya yoksa ya
da özet tutmazsa kurmaz. Elle doğrulama:
`sha256sum -c --ignore-missing SHA256SUMS.txt`.

### Linux — tar.gz (önerilen, kullanıcı alanı)

| Arch | Asset |
| --- | --- |
| x86_64 | `nova-v0.12.0-x86_64-unknown-linux-gnu.tar.gz` |
| aarch64 | `nova-v0.12.0-aarch64-unknown-linux-gnu.tar.gz` |

```bash
TAG=v0.12.0
TARGET=x86_64-unknown-linux-gnu   # veya aarch64-unknown-linux-gnu
curl -sL "https://github.com/Teknoloji-Filozoflari/Nova/releases/download/${TAG}/nova-${TAG}-${TARGET}.tar.gz" -o nova.tgz
tar -xzf nova.tgz
install -Dm755 "nova-${TAG}-${TARGET}/nova" ~/.local/bin/nova
# isteğe bağlı: man sayfası ve kabuk tamamlamaları
D="nova-${TAG}-${TARGET}"; S="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm644 "$D/man/nova.1"              "$S/man/man1/nova.1"
install -Dm644 "$D/completions/nova.bash"   "$S/bash-completion/completions/nova"
install -Dm644 "$D/completions/_nova"       "$S/zsh/site-functions/_nova"
install -Dm644 "$D/completions/nova.fish"   "$S/fish/vendor_completions.d/nova.fish"
```

zsh için `fpath` satırı [aşağıda](#man-sayfası-ve-kabuk-tamamlaması). `.deb`,
`.rpm` ve Nix paketleri bu dosyaları kendileri kurar.

### Her Linux — tek dosya

Hiçbir sistem kitaplığı istemez; Alpine’da ve Debian 11 gibi eski dağıtımlarda
da açılır. Kurulumu yukarıdakiyle aynıdır, yalnızca `TARGET` değişir:

```bash
TARGET=x86_64-unknown-linux-musl   # veya aarch64-unknown-linux-musl
```

### Android (Termux)

64 bit ARM telefon ve Android 7 ya da yenisi gerekir. Termux’ta:

```bash
TAG=v0.12.0
TARGET=aarch64-linux-android
curl -sL "https://github.com/Teknoloji-Filozoflari/Nova/releases/download/${TAG}/nova-${TAG}-${TARGET}.tar.gz" -o nova.tgz
tar -xzf nova.tgz
install -m 755 "nova-${TAG}-${TARGET}/nova" "$PREFIX/bin/nova"
```

### Debian / Ubuntu (`.deb`)

| Arch | Asset |
| --- | --- |
| amd64 | `nova-v0.12.0-x86_64-unknown-linux-gnu.deb` |
| arm64 | `nova-v0.12.0-aarch64-unknown-linux-gnu.deb` |

```bash
curl -LO https://github.com/Teknoloji-Filozoflari/Nova/releases/download/v0.12.0/nova-v0.12.0-x86_64-unknown-linux-gnu.deb
sudo apt install ./nova-v0.12.0-x86_64-unknown-linux-gnu.deb
```

Yeni kurulmuş bir Debian’da `curl` yoksa `wget` ile indir; `sudo` yoksa önce
`su -` ile root ol, ikinci satırı `sudo`suz yaz.

### Fedora / RHEL-like (`.rpm`)

| Arch | Asset |
| --- | --- |
| x86_64 | `nova-v0.12.0-x86_64-unknown-linux-gnu.rpm` |
| aarch64 | `nova-v0.12.0-aarch64-unknown-linux-gnu.rpm` |

```bash
sudo dnf install https://github.com/Teknoloji-Filozoflari/Nova/releases/download/v0.12.0/nova-v0.12.0-x86_64-unknown-linux-gnu.rpm
```

### NixOS / Nix

Release’deki `nova-v0.12.0-nix-expr.tar.gz` veya depodaki `packaging/nix`:

```bash
# klon üzerinden
nix run ./packaging/nix
# veya GitHub (flake input `nova-src`; yerel: --override-input nova-src path:.)
nix run 'git+https://github.com/Teknoloji-Filozoflari/Nova?dir=packaging/nix'
```

### Windows (x86_64)

Asset: `nova-v0.12.0-x86_64-pc-windows-msvc.zip` (`nova.exe`)

```powershell
Expand-Archive nova-v0.12.0-x86_64-pc-windows-msvc.zip -DestinationPath $env:LOCALAPPDATA\Nova
# nova.exe yolunu PATH'e ekleyin veya kısayol oluşturun
```

### macOS

| Arch | Asset |
| --- | --- |
| Intel | `nova-v0.12.0-x86_64-apple-darwin.tar.gz` |
| Apple Silicon | `nova-v0.12.0-aarch64-apple-darwin.tar.gz` |

```bash
tar -xzf nova-v0.12.0-aarch64-apple-darwin.tar.gz
install -m 755 nova-v0.12.0-aarch64-apple-darwin/nova /usr/local/bin/nova
```

`~/.local/bin` (Linux) PATH’te olsun. Sonraki sürümler için **Ayar değiştir →
Nova’yı güncelle** yeterlidir; Releases kanalını kullanır. `main`’deki son
commit’ler için aşağıdaki `cargo install --git` satırı (ağ ve derleme ister).

### Kaynaktan / repo `main`

```bash
git clone https://github.com/Teknoloji-Filozoflari/Nova.git
cd Nova
cargo run                 # geliştirme
cargo build --release && ./target/release/nova
# veya:
cargo install --git https://github.com/Teknoloji-Filozoflari/Nova.git --branch main --force --locked
```

Gereksinim: Rust 1.88 ya da yenisi. Uygulamalar Nova’nın kendi penceresinde
açılır, başka bir şey gerekmez. Ayrı sekmede açılsın istersen tanınan bir
terminal gerekir (`$TERMINAL`, kitty, alacritty, wezterm, gnome-terminal,
konsole, foot, xterm, tmux ve diğerleri). Sunucunun kendi siyah ekranında da
çalışır; oradaki yazı tipinin bilmediği işaretlerin yerine bildikleri çizilir.

## Komut satırından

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
nova check                   # güvenlik kontrolünün sonucu: durum<TAB>kimlik<TAB>ad<TAB>görülen
nova check --json            # aynı sonuç, betiğin okuyacağı biçimde
nova update                  # bekleyen güncellemeler; hiçbirini kurmaz
nova update --json
nova --version
```

- `launch` aracı **bu terminalde** çalıştırır. Aracın
  çalışma dizini "geçerli" ise kabuğun dizini kullanılır; ev ya da özel dizin
  tanımlıysa o. Kayıtlı argümanlar arayüzdeki gibi yalnızca özel komutlarda
  geçer. Kullanım metni araçları metni yazar, programı çalıştırmaz. Geçmişe
  kaydedilmez.
- `install` terminal yoksa (boru, cron) `--yes` olmadan kurmaz ve 2 ile çıkar.
  Zaten kuruluysa hiçbir şey yapmaz. Paket yöneticisinin çıktısı ve sudo
  parolası bu terminalde görünür. Kurulan uygulama Araçlarım'da yoksa arayüzdeki
  gibi özel araç olarak eklenir. Elle kurulan kayıtlar yönergeyi yazar.
- `store search` ağa çıkmaz: son imzalı Mağaza kopyası ya da gömülü katalog.
- `check` ve `update` yalnızca bakar, hiçbir şeyi değiştirmez ve parola sormaz.
  Bakılamayan şey `unknown` yazar, iyi sayılmaz. `check` acil
  ya da yeni bir şey varsa 1, hiç bakılamadıysa 2 döner; cron ya da izleme
  programı bu kodla uyarabilir.
- `nova pick <dosya>` komut satırı kısayolu içindir (**Terminali rahatlat**):
  aramayı açar, seçtiğin komutu boş bir dosyaya yazar, çalıştırmaz.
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

## Uygulamalarım ve Mağaza

Nova’da **iki katalog** vardır:

| | Araç kataloğu (Uygulamalarım) | Mağaza |
| --- | --- | --- |
| Kaynak | `assets/catalog/*.toml` + `~/.config/nova/config.toml` | Gömülü `assets/store/*.toml` → imzalı Nova-Store Releases **ve** repo `main` senkronu |
| Amaç | Kurulu araçları başlatmak | Kurulu olmayanları keşfetmek / kurmak / güncellemek |
| Listede | Yalnızca kurulu olanlar | Kurulu + kurulabilir / yönergeli |
| Sürüm / checksum | Yok | Var (indirme ve canlı denetim) |

Akış:

1. Nova açılır → kurulum durumu taranır; tespit için hiçbir araç çalıştırılmaz.
2. Kurulu uygulamalar **Uygulamalarımı aç** altındadır → `Enter` ile açılır.
3. Kurulu olmayanlar Mağaza’da kalır → kaynak, güven sınıfı, yöntem.
4. Kurma sayfası çalışacak komutun tamamını gösterir. Onaydan sonra kurulum: arşiv+SHA-256, sistemin paket yöneticisi (`apt`, `dnf`, `pacman`, `brew`, `winget`) ya da `cargo` / `npm` / `pipx` / `uv`. Nova’nın kuramadıklarında resmi yönerge açılır.
5. Kurulan uygulama Uygulamalarım’da görünür.

**Güven sınıfları (A/B/C/D):** A distro resmi (`pacman`/`dnf`/`apt`), B proje ikili+imza, C kayıt defteri (cargo/npm/pypi) risk notuyla, D yalnızca dokümantasyon. A ile B birleştirilmez.

## Çalışma şeması

```mermaid
flowchart TB
  subgraph UI["Sayfalar (ratatui)"]
    Cat[Uygulamalarımı aç]
    StoreTab[Mağazadan uygulama kur]
    Guide[Komut öğren ya da hatırla]
    Settings[Ayar değiştir]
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
    EmbBank["assets/commands/catalog.json"]
    Plain["assets/content/*.toml: sade metinler"]
    UserCfg["~/.config/nova/config.toml"]
    State["~/.config/nova/state.toml"]
    Trusted["trusted-store + .minisig"]
  end

  subgraph External["Dış dünya"]
    Term[Bu pencere ya da terminal sekmesi]
    GH[Nova Releases ikili]
    GitMain["Nova git main (cargo install)"]
    NSRel[Nova-Store imzalı Releases]
    NSRepo["Nova-Store repo main"]
    PM["pacman / dnf / apt / …"]
  end

  Cat --> App
  StoreTab --> App
  Guide --> App
  Settings --> App
  EmbBank --> App
  Plain --> App
  EmbCat --> App
  UserCfg --> App
  EmbStore --> App
  Trusted --> App
  App --> Detect
  App --> Launch --> Term
  App --> Update --> GH
  Update --> GitMain
  Settings -->|"listeleri yenile: imza doğrula"| NSRel
  Settings -->|"imzalı kopya hiç yoksa"| NSRepo
  StoreTab -->|kurulum| PM
  State -.-> App
```

Modül sınırları: [ARCHITECTURE.md](ARCHITECTURE.md).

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

Taşınanlar: kurulu Mağaza ve masaüstü uygulamalarının listesi, favori araçlar ve komutlar, kopya kâğıdı, gizlenen araçlar, proje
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
- `sudo` yalnızca komutun tamamını görüp onayladığın işte çalışır: paket yöneticisiyle kurulumda ve ayarlarda. Kabuk yoktur; program ve argümanları ayrı geçirilir.
- Parolayı `sudo` ya da `su` kendisi sorar; Nova görmez, saklamaz. Makineye bakarken parola istenmez, bir şey değişmez.
- root’un dosyasına yazılacak satırlar önce ekranda gösterilir, geçici dosyaya yazılır ve `sudo install` ile yerine konur. Var olan SSH ayar dosyan değiştirilmez, Nova yanına kendi dosyasını koyar.
- Kabuğunun ayar dosyasında yalnızca Nova’nın işaretleri arasındaki satırlar yazılır ve silinir.
- Yapıştırılan metin özel (gizli) anahtarsa ekrandan silinir, saklanmaz ve kullanılmaz.
- Özel araçlar mevcut kullanıcı yetkileriyle çalışır; Nova onların güvenliğini garanti etmez.

## Ekran görüntüleri

README’deki görseller `ratatui` `TestBackend` ile gerçek `ui::draw`
çıktısından üretilir (mock değil). Yeniden üretmek için:

[`docs/screenshots/README.md`](docs/screenshots/README.md)

## Teşekkür

Hangi ayarların bir araya gelmesi gerektiğini seçerken
[winutil](https://github.com/ChrisTitusTech/winutil),
[linutil](https://github.com/ChrisTitusTech/linutil) ve
[macutil](https://github.com/ChrisTitusTech/macutil), çekirdek ayarlarını
seçerken [secure-linux](https://github.com/ChrisTitusTech/secure-linux), terminal
kısayollarını seçerken [mybash](https://github.com/ChrisTitusTech/mybash) ve
[powershell-profile](https://github.com/ChrisTitusTech/powershell-profile)
incelendi (hepsi Chris Titus Tech, MIT). Metinler, komutlar ve tasarım Nova’nındır.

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
