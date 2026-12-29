# Geniş ekranda üç sütun ve Arch ayarları

## Neden

Kullanıcı CachyOS’ta, 200 sütunluk pencerede "Ayar değiştir"i açtı: solda liste,
yanında tek satır, gerisi boş. İki neden var. Nova en çok iki sütun çiziyor. Arch
ailesinde 52 ayar ve kontrolün yalnızca 27’si görünüyor; "Sistemi güncelle" bile
yok.

Onaylanan taslak: `ayar → ağ → port` dört adımlı çizim ("Bu taslakla başla").

## Amaç

- Geniş pencere boş kalmasın; bir sonraki adım açılmadan görünsün.
- Arch, CachyOS, Manjaro ve EndeavourOS kullanan, Debian ve Fedora’dakine yakın
  ayar görsün.

## Kapsam dışı

- 170 sütundan dar pencerenin düzeni ve eski görünüm değişmez.
- openSUSE ve öbür Linux’lar bugünkü ortak ayarlarla kalır.
- Yeni renk, simge, çerçeve yok.

## Yaklaşımlar

| | Ne yapılır | Artı | Eksi |
|---|---|---|---|
| A | Yandaki açıklama uzatılır, iki sütun kalır | En az kod | Boşluk azalır ama dolmaz |
| **B** | Sayfa yığınının son halkaları yan yana çizilir | Sayfalar aynı kalır, her bölümde çalışır | Çizici sütun bilmeli |
| C | Her sayfaya ayrı geniş ekran düzeni | En özel görünüm | Her sayfa iki kez yazılır |

Seçilen: **B** (kullanıcının beğendiği taslak).

## Sütunlar (170 sütun ve üstü)

1. **Bölümün ilk sayfası** (ana ekran, Ayar değiştir, Mağaza…) solda. Ortada
   seçili satırın açacağı liste, sağda o listenin ilk satırının açıklaması.
2. **Daha derinde** solda gelinen liste (soluk, gelinen satır işaretli), ortada
   bulunulan liste, sağda seçili satırın açıklaması.
3. **Metin, soru, onay ve iş sayfaları** soldaki listenin yanında, kalan bütün
   ende çizilir.
4. Seçili satır liste açmıyorsa açıklaması kalan iki sütunu birden kullanır.
5. Arama sonuçları bölümün ilk sayfası gibi davranır; sonuçtan açılan sayfanın
   solunda liste yoktur, çünkü oradan gelinmemiştir.

Tuşlar: `→` satır bir sayfa açıyorsa açar; hiçbir zaman iş başlatmaz. Satırın
kendi `→` işi (uygulamanın bilgisi, klasörün içi) önce gelir. `←` ve Esc bugünkü
gibi. Fare: soldaki satıra tıklamak o satıra döner ve açar, ortadaki önizlemeye
tıklamak oraya geçip satırı seçer.

`→` her genişlikte çalışır; tuş satırında yalnızca üç sütunlu düzende yazar.

## Arch ayarları

- Yeni aile: `Family::Pacman`. `System::Arch` buna gider. Manjaro, CachyOS ve
  EndeavourOS zaten `ID_LIKE=arch` ile Arch tanınıyor.
- Yalnızca Arch’ın kendi belgesiyle ve kapta denenerek doğrulanan komut yazılır.
- **Otomatik güncelleme yok:** Arch bunu önermez, güncelleme gözetimli yapılır.
- **Yönetici yetkisi ve kullanıcı açma yok:** Arch’ta `wheel` grubunun yetkisi
  kapalı gelir; açmak `sudoers` düzenlemek demektir.
- **Dilhane, İzlek ve Sahife’nin sunucuları Arch’ta da kurulur:** betikleri
  dağıtıma bakmaz, yalnızca Docker ve git ister. Kullanıcı Sahife’yi bu yüzden
  görememişti: penceresi olmayan tek uygulamadır, yeri bu bölümdür.
- **Liste eskiyse tek program kurulmaz, bütün sistem güncellenir** (`-Syu`).
  Yalnızca listeyi yenilemek (`-Sy`) Arch’ta desteklenmez, kapta denenince
  pacman’ın kendisi açılmaz oldu.
- Güvenlik duvarı ufw’dir; paketi servisini açmadığı için ayrıca açılır ve
  servisi kapalıyken duvar "açık" sayılmaz.
- Bekleyen güncelleme sayısı `pacman -Qu` ile okunur, liste eskiyse Debian’daki
  gibi "Liste eski" denir.

## NixOS

Kullanıcı "burada nixos neden yok" diye sordu. NixOS artık adıyla tanınır ve
*Sistem değiştir* listesindedir. Mağazadaki uygulamaların çoğunun Nix adı var.
Ayarları `/etc/nixos/configuration.nix` dosyasında durur; komutla değiştirilen
saat, ad ya da servis hata verir veya geri döner. Bu yüzden yalnızca bakan
işler, güncelleme, "Ayar dosyanı uygula" ve eski sürümleri silme gösterilir.
Komutlar NixOS kılavuzundandır; bu ortamda NixOS açılamadığı için denenmedi.

## Komut listesinin eski kalması

Windows’ta "0 konu" yazıyordu: Nova, eskiden indirilmiş komut listesini kendi
içindeki daha yeni listenin önüne koyuyordu. Artık tarihi yeni olan kullanılır.

## Bizim kararlarımız

- Eşik 170: üç sütunun her birine en az 50 hücre kalır.
- Seçim, çalıştırma ve onay mantığı değişmez; yalnızca yerleşim değişir.
