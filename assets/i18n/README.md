# Arayüz dilleri (gömülü)

Nova'nın arayüz metinleri bu dizindedir; her dil bir dosyadır (`<kod>.toml`).
Derleme sırasında `build.rs` dizindeki bütün `*.toml` dosyalarını ikiliye
gömer, çalışma anında diskten dosya okunmaz. Paketlere ek dosya gerekmez.

| Dosya | Dil |
|-------|-----|
| `tr.toml` | Türkçe (varsayılan ve temel dil) |
| `en.toml` | English |
| `ru.toml` | Русский |
| `az.toml` | Azərbaycan |
| `uz.toml` | Oʻzbekcha |
| `kk.toml` | Қазақша |
| `tk.toml` | Türkmençe |

## Dosya yapısı

```toml
[meta]
id = "en"                 # state.toml prefs.language değeri; dosya adıyla aynı
name = "English"          # Ayarlar > Dil listesinde görünen ad
aliases = ["en-us", "english"]  # isteğe bağlı, küçük harf
order = 10                # isteğe bağlı; listede küçük önce, yoksa sona

[ui]                      # arayüz metinleri; anahtarlar src/i18n Msg::key
settings = "Settings"

[catalog_short]           # katalog kategorisi kısa adı (sol sekme)
"AI ve Kodlama" = "AI"

[catalog_full]            # katalog kategorisi tam adı
"AI ve Kodlama" = "AI & Coding"

[store_categories]        # Mağaza kategori etiketleri
"Geliştirme" = "Development"

[bank_categories]         # Komut bankası kategori slug etiketleri
network = "Network"
```

Kategori bölümlerinde anahtar, dil değişmez kategori kimliğidir (Türkçe).

## Yeni dil eklemek

1. `tr.toml` dosyasını `<kod>.toml` adıyla kopyalayın, `[meta]` bölümünü
   doldurun ve metinleri çevirin.
2. `cargo test` çalıştırın. `i18n::tests::embedded_locale_files_are_complete`
   eksik ya da bilinmeyen anahtarları, kod ve ad tekrarlarını bildirir.

Rust kodu değişmez. Çalışma anında bir dilde eksik kalan metin `tr.toml`
metnine düşer.

## Yeni metin eklemek

`src/i18n/mod.rs` içindeki `messages!` listesine anahtarı ekleyin
(`YeniAnahtar => "yeni_anahtar",`) ve metni her dil dosyasının `[ui]`
bölümüne yazın.
