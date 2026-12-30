# Masaüstü uygulamaları ve bilgisayarda kurulu olanlar

## Neden

Nova'nın mağazasında yalnızca terminal programları var. Kullanıcının isteği:
"nova üzerinden tüm pc ye hakim olabilmeli kullanıcı bu işletim sistemi fark
etmeksizin, tabi asıl temelde linux yatıyor". winutil ve linutil gibi pencereli
uygulamalar da kurulabilmeli, bilgisayarda zaten olanlar kaldırılabilmeli.

## Ne olacak

- **Mağaza → Masaüstü uygulamaları:** seçilmiş 50-60 uygulama, türlerine göre.
- **Uygulamalarım ve Mağaza → Bu bilgisayarda kurulu olanlar:** Nova kurmuş
  olsun olmasın, menüdeki bütün uygulamalar. Kaldırma onaydan geçer; birlikte
  gidecek paketler yazar.
- İkisi de ortak aramada bulunur.
- Sunucuda ve Android'de görünmez.

## Yollar

| Yol | Artısı | Eksisi |
| --- | --- | --- |
| Nova-Store kataloğuna eklemek | Tek liste | Katalog `PATH`'teki program üstüne kurulu; pencereli uygulamanın çoğu orada yok. Başka depo. |
| **Ayrı içerik dosyası ve ayrı modül (seçilen)** | Terminal listeleri karışmaz, tanıma işletim sisteminin kendi kaydından yapılır | İkinci bir liste |
| Paket yöneticisinin bütün deposunu göstermek | Her şey var | On binlerce kayıt; ilk kez kullanan bulamaz |

## Kararlar

- **Kurulum yolu:** Debian/Ubuntu/Fedora/Arch'ta dağıtımın paketi; yoksa
  Flathub, `--user` ile (yönetici parolası istemez). Ubuntu'nun snap olarak
  verdikleri snap ile. Windows'ta `winget`, Mac'te `brew --cask`.
- **Kurulu olanı tanıma (Linux):** menüdeki `.desktop` dosyaları ve onların
  paketleri (`dpkg -S`, `rpm -qf`, `pacman -Qo`; Flatpak ve Snap dosyada yazar).
  Windows: kaldırma kaydı ve Store uygulamaları. Mac: Uygulamalar klasörü ve
  `brew`.
- **Sistemin parçaları listelenmez:** ayarlar, terminal, dosya yöneticisi gibi
  kategorisi `Settings`, `System` ya da `Core` olanlar. Yanlışlıkla kaldırılan
  masaüstünü bozar.
- **Mac'te elle kurulan** uygulama Çöp Kutusu'na taşınır; geri alınabilir.
- Komutlar kabuksuz çalışır, çalışmadan önce ekranda yazar.
- Paket adları resmî listelerde aranır (`tools/check_packages.py`).

## Kendi uygulamalarımız

- Dilhane, İzlek ve Piksel Atölyesi listenin ilk türüdür ve Mağaza’nın ilk
  sayfasında kendi satırları vardır.
- Depolarda olmadıkları için GitHub’daki son sürümden iner. Dosyanın adı ve özeti
  aynı sürümün `SHA256SUMS` dosyasından okunur; tutmayan dosya silinir, kurulmaz.
  `SHA256SUMS` yayımlamayan uygulama listeye alınmaz.
- Dağıtıma uygun paket yoksa AppImage kurulur: dosya kullanıcının kendi
  klasörüne, kaydı uygulama menüsüne konur; yönetici yetkisi istenmez.
- Paketi dağıtımın paket yöneticisi kurar; kaldırma öbür uygulamalarla aynıdır.
  Depoda olmayanı sistem güncellemesi yenilemediğinden yalnızca bunların
  **Güncelle** satırı vardır.
- Dilhane, İzlek ve Sahife sunucuya da kurulur: **Ayar değiştir → Sunucunda
  uygulamalar**. Depo `/opt` altına alınır, uygulamanın kendi `Sunucu-Kur.sh`
  betiği çalışır. “İndirilen betik çalıştırılmaz” kuralının tek istisnası budur:
  yalnızca bu üç depo, dosya olarak, ekranda yazan komutla.

## Olmayacak

Uygulama verilerini silmek, Nova'dan pencereli uygulama açmak, lisans
anahtarı ya da deposu eklenmesi gereken yazılımlar.

## Adımlar

1. İçerik dosyası, okuyucusu ve ad denetimi.
2. Kurulu olanları tanıma (`src/desktop/`), her sistem için saf çözümleyiciler.
3. Kurma ve kaldırma komutları.
4. Sayfalar, arama, iş akışına bağlama, yedi dil.
5. Gerçek Debian, Fedora, Windows ve Mac'te deneme; belgeler.
