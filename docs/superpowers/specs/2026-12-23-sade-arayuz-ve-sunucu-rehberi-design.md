# Sade arayüz ve sunucu rehberi: tasarım

> Durum: onaylandı (2026-12-23). Kullanıcı ana ekranı, sunucu adımlarını,
> Mağaza ve komut sayfalarını on altı görselle gördü ve "bu tasarımla ilerle"
> dedi. Görsellerin kaynağı tıklanabilir bir taslaktı; bu belge taslağın
> kurallarını koda dökülecek hâliyle yazar.

## Amaç

Nova, terminali seven ama her şeyi bilmesi gerekmeyen kişinin ilk baktığı yer
olsun. Yeni kurulmuş bir Debian ya da Fedora sunucusunda Nova'yı açan kişi ne
yapacağını sırayla görsün, neden gerektiğini okusun, onaylayınca Nova yapsın ve
sonucu kontrol etsin. Aynı yerden uygulama kursun, unuttuğu komutu bulsun,
makinesinin ayarlarını değiştirsin. Windows, macOS ve Android'de de aynı düzen
kendi içeriğiyle çalışsın.

Bugünkü ekran bunu yapmıyor: ilk açılış bir seviye sorusu ve boş bir araç
listesi gösteriyor; "güvenlik duvarı" araması `shred` komutunu üste çıkarıyor;
masaüstü olmayan bir sunucuda hiçbir uygulama açılamıyor; rehber nasıl
bakılacağını anlatıyor ama nasıl kurulacağını anlatmıyor.

## Hedefler

1. İlk ekran, bilmeyen birinin okuyup seçebileceği altı satır. Aramayı bilmek
   gerekmez.
2. Her şey seçilebilen bir satırdır. Aynı dört tuş her yerde aynı işi yapar:
   ok tuşları, Enter, Esc ve yazmak.
3. Bilen kişi nerede olursa olsun yazmaya başlar; ayar, uygulama, komut ve konu
   tek aramada birlikte gelir.
4. Mağazanın 768 uygulaması ve rehberin 422 komutu birkaç adımda gezilebilir.
   Hiçbir kayıt kaybolmaz.
5. Bir şeyi değiştiren her iş önce ne yapacağını, tam komutu, riskini ve nasıl
   geri alınacağını gösterir; onaydan sonra çalışır; sonra sonucu kontrol eder.
6. Uygulamalar Nova'nın bulunduğu terminalde açılır, kapanınca Nova'ya dönülür.
   Masaüstü olmayan sunucuda da çalışır.

## Hedef olmayanlar

- Terminal içinde ikinci bir terminal çoklayıcı yazmak (bunun için Nova Desktop
  ve tmux var).
- Uzaktaki bir makineyi Nova'nın yönetmesi. Nova hangi makinede açıksa onu
  yönetir; başka sistemin komutları yalnızca gösterilir ve kopyalanır.
- winutil'in Windows'a yaptığı kapsamlı kaldırma ("debloat") işleri.

## Olmaması gerekenler

- Üstte sekme, düğme, kutu, logo ya da simge. Uygulama terminal gibi görünür.
- linutil'in ekranının aynısı. İşlerin listesi esinlenir, düzen Nova'nındır.
- Yeni gelenden bir şey bilmesini isteyen boş ekran ya da soru.
- Kullanıcı görmeden çalışan komut.

## Sınırlar

- Kabuk yok: program ve argümanlar ayrı geçirilir. `curl | sh` çalıştırılmaz.
- `catalog` ratatui/crossterm bilmez; `ui` yalnızca çizer, `app` durumu tutar.
- `assets/commands/` ve `assets/store/` başka depolardan gelir ve çalışırken
  yenilenir. Yeni sade metinler Nova'nın kendi dosyalarında durur; bilinmeyen
  kimlik atlanır, metni olmayan kayıt katalogdaki açıklamasıyla görünür.
- Arayüz metinleri yedi dilde. İçerik metinleri (ayarlar, sade açıklamalar)
  Türkçe ve İngilizce başlar; öbür diller İngilizceyi görür.
- Yeni üçüncü taraf paket yok. Disk ölçümü için `rustix` doğrudan bağımlılık
  olur; crossterm zaten getiriyor (Apache-2.0/MIT, asgari Rust değişmez).
- Asgari Rust 1.88. Testler ağa çıkmaz, gerçek terminal başlatmaz.

## Yaklaşımlar

| | Ne yapılır | Artı | Eksi |
|---|---|---|---|
| A | Bugünkü sekmeli ekran yeniden boyanır | En az kod | Tek harfli kısayollar "yazınca ara" ile çakışır, sekmeler kalır |
| **B** | `app` içinde sayfa yığını, `ui` içinde tek çizici. Bugünkü işlemler (kurma, güncelleme, pratik, kopya kâğıdı, kayıt) aynen çağrılır | Tasarım birebir kurulur, iş mantığı ve testleri korunur | Geçiş boyunca iki görünüm yan yana yaşar |
| C | Sıfırdan yeni uygulama | Temiz başlangıç | Her şey ikinci kez yazılır |

Seçilen: **B**. Kullanıcı nasıl yapılacağını bize bıraktı; seçim bizim.

## Ekran

```
  nova@debian:mağaza/sistem ❯ █          işlemci %18   bellek 1,2/4 GB   disk 9/40 GB
  ──────────────────────────────────────────────────────────────────────────────────

  Sistem
  87 uygulama, en çok kurulan üstte.

    ✓ btop              İşlemci, bellek ve diski canlı izler
  ▌   htop              Çalışan programları izle, durdur
      fastfetch         Makinenin özetini gösterir

    $ sudo apt install -y htop
    Etkileşimli süreç görüntüleyici.

  ↑↓ seç   enter aç   esc geri                                 aradığını biliyorsan yaz
```

- **İstem satırı.** `nova@sistem:yer`. Yazınca `❯` ve yazılan metin gelir. Sağda
  makinenin o anki durumu; aramada sonuç sayısı; başka sistemin listesindeyken
  "Fedora için bakıyorsun". Ölçülemeyen değer yazılmaz.
- **Tek çizgi.** Adım listelerinde ilerlemeyi de gösterir (`4/10`).
- **Başlık, bir cümle, satırlar.** Satırlar soluk ara başlıklarla gruplanır.
  Seçili satır `▌` ve yumuşak zemin alır.
- **Seçili satırın açıklaması** listenin altında (3 satır; dar pencerede 6;
  komut sayfasında örnek ve çıktısı için 6–9). 104 sütun ve üstünde açıklama
  sağ yana taşınır.
- **Tuş satırı** her sayfada o an işe yarayanı yazar.
- 64 sütunun altında satırlarda yalnızca ad kalır, geri kalanı altta görünür.
- Yükseklik yetmezse sırasıyla açıklama alanı, cümle ve başlık feda edilir;
  liste en son gider. Hiçbir boyutta çökmez.

### Tuşlar

| Tuş | İş |
|---|---|
| ↑ ↓ | Gez, uçtan öbür uca geçer |
| PgUp PgDn | Listede on satır, metin sayfasında beş satır |
| Enter | Seçili satırı aç ya da uygula |
| → | Kurulu uygulamanın bilgi sayfası |
| Esc | Sırasıyla: tek türe daraltılmış sonuç → arama → bir önceki sayfa → başka sistem görünümü → çıkış (iki kez) |
| Backspace | Arama boşken bir geri |
| ? | Arama boşken yardım |
| Herhangi bir harf | Ara |
| Ctrl+C | Çık |

Fare tıklaması satırı açar (dar pencerede ilk tıklama seçer), tekerlek gezer.

Sayfa açıldıktan hemen sonra gelen Enter (basılı tutma, çift basma) iş
başlatmaz; yalnızca yeni bir basış başlatır.

## Sayfalar

**Ana ekran.** Üstte varsa "Nova'nın önerisi" (en çok iki acele iş), altında
altı satır: Sunucumu kur ve koru · Ayar değiştir · Uygulamalarımı aç ·
Mağazadan uygulama kur · Komut öğren ya da hatırla · Bir şey bozuldu. Son satır
makineyi ne sandığımızı ve yanlışsa nereden düzeltileceğini yazar. İçeriği
olmayan satır o sistemde hiç görünmez.

**Uygulamalarım.** Favoriler, son açılanlar, kurulu olanların hepsi; altta
bakım: hepsini güncelle, mağazadan kur, kendi aracını ekle. Enter açar, → bilgi
sayfasını getirir. Yalnızca komut satırında kullanılan araçlarda (rg, jq gibi)
Enter kullanım örneklerini açar.

**Mağaza.** Öne çıkanlar (önerilen, en çok kurulan 20, hazır setler) ve
türüne göre 21 tür; her türün yanında sayısı ve ne işe yaradığı. Tür sayfasında
yıllık kurulum sayısına göre sıralı liste, komutu olmayanlar sonda "elle
kurulur". Uygulama sayfası: durumu, nereden geldiği, yaygınlığı, benzerleri,
sitesi, tam komutu. Dağıtımda olmayan araç (cargo, npm, pipx, go) önce sistemin
kendi deposundan kurulur ve bu komut da gösterilir.

**Komutlar.** Öğren (dersler, güvenli klasörde dene, konular) ve hatırla (sık
işler, bütün işler, türüne göre bütün komutlar, hazır listeler, kopya kâğıdı).
Komut sayfası amacıyla yazılmış hazır örneklerdir; Enter kopyalar.

**Ayarlar.** Konu, sonra ayar. Her ayarın yanında şu anki durumu. Ayar sayfası:
neden, şimdi, süre ve risk, geri alma, varsa dikkat, dosyaya yazılacaklar,
komutlar. Nova'nın kendi ayarları en altta.

**Sunucumu kur ve koru.** On adım, sırayla, ilerleme çizgisiyle; sonda on
maddelik güvenlik kontrolü.

**Bir şey bozuldu.** Sorundan başlar; bakılacak komutları çalıştırır ve çıkan
yazının nasıl okunacağını söyler.

**Başka sistem.** Listeler seçilen sisteme göre gelir; komutlar çalışmaz,
kopyalanır; istem satırı renk değiştirir.

## Arama

- Kelimeler Türkçe harflerden arındırılır, dolgu kelimeleri atılır, eş anlamlı
  kökler (parola/şifre, güvenlik duvarı/firewall…) katılır.
- Her kelime eşleşmelidir. Hiç sonuç yoksa kelimeler tek tek denenir.
- Ad en ağır, sonra anahtar kelime, sade açıklama, açıklama. Silen ve tehlikeli
  komutlar geriye düşer; kolay komutlar ve çok kurulan uygulamalar öne çıkar.
- Sonuç türüne göre gruplanır: en iyi sonucun türü üstte, her türden ilk üçü,
  gerisi "N sonuç daha" satırında.
- Başka sistemin komutu yalnızca burada karşılığı yoksa ya da adı aynen
  yazıldıysa, hangi sisteme ait olduğu yazılarak gelir.

## Makineyi tanıma

`/etc/os-release` ad ve sürümü verir. Masaüstü oturumu (`/usr/share/xsessions`,
`/usr/share/wayland-sessions`) kurulu değilse sunucu sayılır; WSL masaüstü
sayılır; Termux Android'dir. Kullanıcı düzeltirse seçim `state.toml`'a yazılır.

Ölçümler: işlemci `/proc/stat` farkı, bellek `/proc/meminfo`, disk `statvfs`.
İki saniyede bir okunur, süreç başlatılmaz.

## İş çalıştırma

- **Uygulama açma.** TUI askıya alınır, program aynı terminalde çalışır, bitince
  dönülür. Tam ekran programdan sonra doğrudan, satır basan ya da hata veren
  programdan sonra Enter ile. Nova Desktop içinde yeni sekme açılır; kullanıcı
  ayarlardan bir terminal seçtiyse o kullanılır.
- **Mağaza.** Bugünkü arka plan işleri ve parola sorulunca askıya alma aynen
  kalır. Uygulama sayfası onay ekranıdır: tam komut görünür, "Kur" satırındaki
  Enter onaydır. Setler, güncelleme ve kaldırma bugünkü onay penceresini
  kullanır; pencere sayfa düzeninde, kutusuz çizilir.
- **Ayar uygulama.** Adımlar aynı terminalde sırayla, her komut ekrana
  yazılarak çalışır; biri başarısız olursa durur. Root dosyası önce geçici
  dosyaya yazılır, `sudo install` ile yerine konur. Sonra ayarın kontrolü
  yeniden okunur ve sonuç sayfada gösterilir. SSH ve güvenlik duvarı gibi
  dışarıda bırakabilecek işlerde Nova "Girebildim / Giremedim, geri al" diye
  sorar.
- Parolayı `sudo` sorar; Nova görmez, tutmaz.

Bu, "Nova yalnızca Mağaza'da sudo çalıştırır" sözünü değiştirir: artık onay
verilen ayarlar için de çalıştırır. README ve ARCHITECTURE aynı değişiklikte
güncellenir. Kabuk kullanmama ve önce gösterip sonra çalıştırma kuralı kalır.

## Kopyalama

Varsa masaüstünün yardımcı programı (`wl-copy`, `xclip`, `pbcopy`, `clip`,
`termux-clipboard-set`), yoksa OSC 52 kaçış dizisi; SSH üzerinden kullanıcının
kendi panosuna ulaşır. Yalnızca OSC 52 kullanıldıysa ileti "gönderildi" der,
çünkü terminalin kabul edip etmediği bilinemez.

## Geçiş

Bugünkü ekran `View::Classic` olarak kalır; testleri onu sınamayı sürdürür.
Nova yeni görünümle açılır. "Nova'nın kendi ayarları › Eski görünüm" klasik
ekrana döndürür ve seçim hatırlanır. Klasik ekran, yeni sayfalar bir sürüm
boyunca kullanıldıktan sonra ayrı bir değişiklikle kaldırılır.

## Aşamalar

1. **Yeni arayüz.** Sayfa yığını, çizici, arama, ana ekran, uygulamalar (aynı
   pencerede açma), Mağaza, Komutlar, Nova'nın kendi ayarları, makine tanıma,
   kopyalama, yedi dil.
2. **Sunucu ve ayarlar.** Ayar içeriği ve yürütücüsü; Debian ve Fedora için on
   adım, konu konu ayarlar, onarım, güvenlik kontrolü. Belgelerdeki sudo sözü.
3. **Öbür sistemler.** Windows, macOS, Android ayarları; Mağaza için winget ve
   pkg komutları; her Linux'ta çalışan tek dosya (musl) ve Android derlemesi.

Her aşama kendi başına kullanılabilir. Birinci aşama bittiğinde ikinci aşamanın
satırları görünmez; boş sayfa açılmaz.

## Kaynaklar

winutil ve linutil (ikisi de MIT) hangi işlerin insanlara gerektiği konusunda
örnek alındı. Metinler ve düzen Nova'nındır; onlardan betik alınırsa dosyanın
başında ve README'de adlarıyla anılır.
