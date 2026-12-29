# Katkı

Katkılar memnuniyetle karşılanır. Nova `MIT OR Apache-2.0` (SPDX) çift
lisanslıdır; kullanıcı iki lisanstan birini seçer (bkz. `LICENSE.md`,
`LICENSE-MIT`, `LICENSE-APACHE`). Katkı göndererek, katkınızın her iki lisans
koşulu altında projeye dahil edilip dağıtılmasına izin vermiş olursunuz. Ayrı
bir yazılı lisans anlaşması varsa o anlaşma geçerlidir.

## Kurulum

```bash
git clone <depo-adresi>
cd nova
cargo build
cargo test
```

## Göndermeden önce

CI'daki `check` işi şu komutları çalıştırır:

```bash
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
```

Bağımlılık veya `deny.toml` değiştiyse `security` işi de geçer olmalı:

```bash
cargo audit
cargo deny check
```

`desktop/` ayrı bir pakettir (Rust 1.96); kökteki komutlar onu kapsamaz.
Değiştirdiysen:

```bash
cd desktop
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Kurallar

- Katalog (`assets/catalog/*.toml`) ve araç modelleri UI'dan bağımsız kalır;
  `catalog` modülü `ratatui`/`crossterm` tanımaz.
- Program ve argümanlar `std::process::Command` ile **ayrı ayrı** geçirilir;
  kullanıcı girdisinden kabuk komutu birleştirilmez. `sudo` yalnızca komutun
  tamamı gösterilip onay alındıktan sonra, sistemin paket yöneticisi ya da
  `assets/content/settings.toml` içindeki bir ayar için çalışır.
- Yeni bir pencereli uygulama `assets/content/desktop.toml` dosyasına eklenir.
  Paket adları `python3 tools/check_packages.py` ile resmî listelerde aranır.
- Yeni bir ayar `assets/content/settings.toml` dosyasına eklenir: Türkçe ve
  İngilizce metin, çalışacak komutlar ve varsa geri alması. Komut gerçek bir
  Debian ve Fedora makinesinde denenmeden “doğrulandı” denmez.
- Testler gerçek terminal sekmesi açmaz, gerçek Konsole başlatmaz, kullanıcının
  gerçek yapılandırma ve durum dosyalarına yazmaz. Davranış testleri `handle_key`
  ve enjekte edilen adapterler üzerinden yapılır.
- Ekranda görünen her yazı ilk kez terminal açan birine anlaşılır olmalı:
  kısa, düz ve o satırda ne olacağını söyleyen. Arayüz yazıları yedi dilde
  eklenir (`assets/i18n/*.toml`).
- Mağaza ya da komut listesine yeni kayıt geldiğinde (senkron)
  `assets/content/store.toml` ya da `commands.toml` içine Türkçe ve İngilizce
  tek satırlık metni eklenir: en çok 46 harf, büyük harfle başlar, sonunda
  nokta olmaz, kesme işareti kıvrıktır (’). `assets/catalog/` içindeki bir metin
  değişirse İngilizcesi `assets/content/tools.toml` içinde güncellenir. Eksik
  metni testler söyler.
- Yeni bağımlılık eklerken gerekçeyi, lisans etkisini ve MSRV etkisini yazın.
- Davranış değişikliği varsa `README.md`; tasarım kararı varsa
  `ARCHITECTURE.md` aynı değişiklikte güncellenir.
- Bir şeyi "doğrulandı" diye yazmadan önce gerçekten çalıştırın; doğrulanmamış
  aşamaları doğrulanmamış olarak işaretleyin.

## Commit mesajı

`<kapsam>: <kısa emir kipi açıklama>` biçimi önerilir, ör. `launcher: proje
dizini geçersiz kılmayı düzelt`.
