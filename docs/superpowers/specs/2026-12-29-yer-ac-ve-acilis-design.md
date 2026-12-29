# Yer aç ve Açılışta başlayanlar

## Neden

Kullanıcının isteği: "nova üzerinden tüm pc ye hakim olabilmeli kullanıcı",
sonra "açılıştaki programları yönetme ve geniş disk temizlik". Bugün temizlik üç
ayrı ayar; toplamı görünmüyor, çöp kutusu, Flatpak ve Docker hiç yok. Açılışta
neyin başladığı ise hiç görülmüyor.

## Ne olacak

**Ayar değiştir → Yer aç**

- Neyin ne kadar yer kapladığı ve toplamı.
- **Güvenli olanların hepsi** tek işte; komutların hepsi önceden yazar.
- **Tek tek:** paket önbelleği, kullanılmayan Flatpak parçaları, eski günlükler,
  kullanılmayan paketler, küçük resimler.
- **Önce bir bak:** çöp kutusu, Docker'ın kullanmadıkları, en çok ne yer kaplıyor.
  Bunlar "hepsi"ne girmez: silinen geri gelmez.

**Ayar değiştir → Açılışta başlayanlar**

- Masaüstünde bilgisayarla başlayan programlar; Enter kapatır ya da açar.
- Linux'ta kullanıcının kurduğu servisler; sistemin parçaları yalnızca sayılır.

Kullanıcı taslağı 29 Aralık'ta onayladı ("Bu taslakla başla").

## Yollar

| Yol | Artısı | Eksisi |
| --- | --- | --- |
| BleachBit gibi yüzlerce uygulamanın önbelleğini bilmek | En çok yer | Yanlış silme riski, sürekli bakım, uzun liste |
| **Var olan ayar düzenine yeni işler (seçilen)** | Durum, onay, komut, sonuç ve arama hazır | "Hepsi" için ayarın birden çok işi olabilmeli |
| Ayrı bir temizlik modülü | Serbest | Aynı şeyler ikinci kez yazılır |

Açılış listesi içerikten değil makineden okunur; bu yüzden ayar değil, masaüstü
uygulamaları gibi ayrı bir modüldür (`src/startup/`).

## Kararlar

Yer aç:

- **Hiç dokunulmaz:** belgeler, indirilenler, tarayıcı geçmişi ve parolaları.
  Tarayıcı önbelleği de silinmez.
- "Hepsi" yalnızca boş olmayanları çalıştırır. Yetkinin yetmediği iş içinde
  olmaz, adı ayrıca yazar.
- Boyut ölçülemiyorsa söylenmez, uydurulmaz. Bitince gerçekten boşalan yazar.
- Flatpak'ın neyi sileceği kendisine sorulur (`uninstall --unused`, terminal
  olmayınca yanıtı "hayır" sayar).
- Docker: kullanılmayan imajlar ve derleme artıkları. Kaplar, durmuş olsalar da,
  ve veriler (volume) kalır.
- Windows'ta geçici dosyalardan yalnızca bir günden eskiler.

Açılışta başlayanlar:

- **Hiçbir şey silinmez.** Linux'ta `~/.config/autostart` içindeki dosyada
  `Hidden=true`; sistemin dosyası oraya kopyalanır, kendisi değişmez. Windows'ta
  Görev Yöneticisi'nin yazdığı yer (`StartupApproved`). Mac'te
  `launchctl disable`.
- **Sunucuda** yalnızca `systemctl enable` ve `disable`: çalışan servis o anda
  durmaz, bu ekranda da yazar.
- **Sistemin parçaları kapatılamaz:** SSH, ağ, güvenlik duvarı, saat, günlük,
  VPN ve bulut sağlayıcının ajanları. Adıyla bilinenler, açılışın başında
  çalışanlar ve Fedora'nın kendi açtıkları. Emin olunmayan sistemin sayılır.
- **Güvenlik programı kapatılmaz** (Windows Security, virüs programları).
- Mac'te programın kendi eklediği oturum açma öğeleri dışarıdan okunurken izin
  penceresi açar; Nova okumaz, doğru ayar ekranını açar.
- Android'de açılış listesi yoktur.

## Olmayacak

Tarayıcı ve uygulama verisi temizliği, kayıt defteri temizliği, kendiliğinden
çalışan temizlik, servis silmek.

## Adımlar

1. Boyutlar tek yerde, yeni temizlik işleri ve içerik.
2. "Hepsi": birden çok işi olan ayar, boşalanı söyleyen sonuç.
3. Yer aç sayfası.
4. Açılış listesinin okunması: Linux, servisler, Windows, Mac.
5. Açma ve kapama, sayfası, arama.
6. Yedi dil, belgeler, görüntüler, gerçek denemeler.
