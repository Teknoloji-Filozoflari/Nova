# Nova ekran görüntüleri

Bu klasördeki PNG’ler README’de ve `docs/eski-gorunum.md`’de kullanılır. Hepsi **gerçek
`nova::ui::draw` çıktısıdır** — elle çizilmiş mock değil. Dil **tr**, tema
**varsayilan** (README ile aynı).

## Nasıl üretildi

Headless ortamda gerçek bir PTY / Konsole yok; bunun yerine uygulamadaki
`TestBackend` yolunu (entegrasyon testleriyle aynı) kullanıyoruz:

1. `tools/capture_screens.rs` — yeni görünümün sayfalarını (`capture_pages`) ve
   eski görünümün ekranlarını açar, `ui::draw` ile çizer, hücreleri JSON’a yazar.
2. `docs/screenshots/render_frames.py` — JSON hücrelerini monospace PNG’ye
   rasterize eder (DejaVu Sans Mono).

```bash
cargo run --locked --bin capture-screens -- docs/screenshots/frames
python3 docs/screenshots/render_frames.py docs/screenshots/frames docs/screenshots
```

Yeni görünüm (Debian 13 sunucu, 100 sütun):

| PNG | Sahne |
| --- | --- |
| `home.png` | İlk sayfa · Ne yapmak istiyorsun? |
| `setup.png` | Yeni sunucunun on bir adımı |
| `setting.png` | Bir ayarın sayfası (güvenlik duvarı) |
| `repairs.png` | Bir şey bozuldu |
| `search.png` | Arama · hangi klasör yer kaplıyor |
| `my-apps.png` | Uygulamalarım |
| `store-kinds.png` | Mağaza’nın türleri |
| `app.png` | Mağaza’da bir uygulamanın sayfası |
| `desktop.png` | Masaüstü uygulamaları (Debian 13 masaüstü) |
| `command.png` | Bir komutun sayfası |
| `nova-settings.png` | Ayar değiştir |
| `space.png` | Yer aç (Debian 13 masaüstü) |
| `startup.png` | Açılışta başlayanlar |
| `wide.png` | Geniş pencerede üç sütun (CachyOS masaüstü, 180 sütun) |
| `windows.png`, `mac.png`, `android.png` | Öbür sistemlerin hazırlık listeleri |

Eski görünüm (`docs/eski-gorunum.md`):

| PNG | Sahne |
| --- | --- |
| `main-list.png` | Kurulu ana liste (Sistem) |
| `store.png` | Mağaza · Dosya ve Arama |
| `settings.png` | Ayarlar (Nova güncelle / katalog / banka / tema / dil) |
| `ai-actions.png` | Kurulu AI · Enter aksiyon modalı |
| `commands-start.png` | Komut Rehberi · Başlangıç (rota satırı + Konular + Konu Rehberi) |
| `commands-task-detail.png` | Komut Rehberi · görev drill + yan detay (Grup+Liste+Detay) |
| `commands-security-checklist.png` | Komut Rehberi · Sunucu güvenlik kontrolü |
| `commands-quick-reference.png` | Komut Rehberi · Hızlı referans (geniş tablo + filtre satırı) |
| `commands-quick-reference-card.png` | Komut Rehberi · Hızlı referans + komut kartı (alt şerit) |
| `onboarding.png` | İlk açılış · “Terminale ne kadar alışkınsın?” seviye sorusu |
| `command-card.png` | Komut Rehberi · kısa komut kartı (awk: örnekler + örnek çıktılar) |

Komut Rehberi kareleri **en fazla 3 içerik paneli** kuralına uyar (#62): eski
Mod+Grup+Liste+Detay (4 sütun) düzeni yakalanmaz. Commit sonrası breadcrumb
görev yolunu gösterir; komutlar otomatik çalıştırılmaz.

Hızlı referans kareleri **gömülü (vendored) komut bankasından** üretilir:
kullanıcının disk önbelleği (`~/.local/share/nova/commands`) sürüme göre
değişirse kareler kaymasın diye `NOVA_COMMANDS_DIR` boş bir dizine yönlendirilir.

Kurulu görünüm için yakalayıcı, katalogda seçili araçları
`InstalledStatus::Installed` işaretler (PATH taraması yapmaz). Mağaza ve
Ayarlar metinleri gömülü katalog ve dil dosyalarından (`assets/i18n`) gelir.

`frames/*.json` ara çıktıdır; isteğe bağlı olarak commit edilmez (yeniden
üretilebilir). PNG’ler README için kalıcıdır.
