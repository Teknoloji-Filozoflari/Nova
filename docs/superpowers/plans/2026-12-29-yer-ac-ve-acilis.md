# Yer aç ve Açılışta başlayanlar: plan

> Bu planı uygulayan: superpowers:executing-plans, görev görev, önce test.

**Amaç:** Ayar değiştir altında iki yeni sayfa: diskte yer açmak ve açılışta
başlayanları yönetmek.

**Tasarım:** `docs/superpowers/specs/2026-12-29-yer-ac-ve-acilis-design.md`

## Genel kurallar

- Program ve argümanlar ayrı geçer, kabuk yok; `content` ve `settings` ekranı bilmez.
- Komut çalışmadan önce ekranda yazar. Bilinmeyen söylenmez.
- Testler ağa ve makineye dokunmaz (`eyes::fake::Fake`).
- Arayüz metinleri yedi dilde, içerik tr ve en.
- MSRV 1.88; `cargo fmt`, `clippy -D warnings`.

## Gözden kaçabilecekler

1. Ev klasörü bilinmiyorken `rm` boş yolla kurulmamalı: iş hiç gösterilmez.
2. Bir temizlik olmazsa öbürleri sürmeli, sonuç yalnızca olanı söylemeli.
3. Yarım bakışla (yavaş okunanlar gelmeden) yanlış toplam yazmamalı.
4. Aynı adlı `.desktop` hem sistemde hem kullanıcıda: kullanıcınınki geçerli.
5. Servis kapalı ama soketi açık: ikisi birlikte kapanmalı.

## Görev 1: Boyutlar ve yeni işler

`src/settings/seen/`, `src/settings/state.rs`, `src/settings/plan.rs`,
`assets/content/settings.toml`

- `Seen.sizes: BTreeMap<&'static str, u64>` (`cache` ve `old_logs` yerine), işin
  kimliğiyle. Yavaşlar `finish`te; `complete_from` eksikleri eskiden alır.
- İşler: `flatpak-unused`, `thumbnails`, `trash`, `docker-unused`, `temp-files`,
  `error-reports`, `old-update-files`, `xcode-leftovers`; `package-cache` Mac ve
  Termux'ta da.
- `{home}`: kişinin klasörü; boşsa plan yok.
- `size()`: 1 GB'tan sonra tek ondalık, ayracı dile göre.

## Görev 2: "Hepsi"

`src/content/settings.rs` (`Task.sums`, `Task.rare`, `Folder.apart`),
`src/app/setup.rs`, `src/app/pages/setting.rs`

- `clean-all`: iş kalemleri `sums` içinden, durumu iyi olmayan ve yetkisi yetenler.
- Sonuç: önceki ve sonraki boyut biliniyorsa "{size} boşaldı".

## Görev 3: Sayfa

- `space` klasörü: önce "hepsi", sonra **Tek tek**, sonra **Önce bir bak**; alt
  başlıkta toplam. `disk` onarımı buraya gönderir.

## Görev 4: Açılış listesi

`src/startup/{mod,linux,services,windows,mac}.rs`

- `starters(eyes, system, language) -> Vec<Starter>`;
  `Starter { id, name, on, kind, note, locked, ... }`, `switch(&Starter, on) -> Vec<Step>`.
- Bakış arka planda, `Seen` ile birlikte.

## Görev 5: Açılış sayfası

- `PageId::Startup`; Enter açar ya da kapatır, sonuç aynı sayfada görünür; `sudo`
  isteyen iş sayfasından geçer.

## Görev 6: Bitiş

- Yedi dil, README, CHANGELOG, ekran görüntüleri; Docker'da Debian ve Fedora,
  CI'da Windows ve Mac; bütün denetimler.
