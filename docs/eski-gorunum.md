# Eski görünüm

Nova’nın panelli ekranı. Yeni görünümde **Ayar değiştir → Eski görünüm** ile
açılır, Nova sonraki açılışlarda da burada kalır. Dönmek için `s` ile Ayarlar’ı
açıp **Yeni görünüm**’ü seç.

<p align="center">
  <img alt="Nova ana liste" src="screenshots/main-list.png" width="820">
</p>

```text
┌────────────┬───────────────────┬──────────────────────────────┐
│ Kategoriler│ Araçlar / Mağaza /│ Ayrıntı (yan veya alt)       │
│ + Rehber   │ Komut listesi     │ Kurulu AI: Enter → modal     │
│ + Mağaza   │                   │ Rehber: max 3 içerik paneli  │
│ + Ayarlar  │                   │                              │
└────────────┴───────────────────┴──────────────────────────────┘
```

| Tuş | İşlev |
| --- | --- |
| `↑`/`↓`, `j`/`k` | Listede gezin |
| `←`/`→`, `h`/`l` | Komşu panele (kenarda durur) |
| `Tab` / `Shift+Tab` | Paneller arası (görsel sırada, başa/sona sarar) |
| `Enter` | Kategoriye gir / başlat / mağazada kur·onay |
| `/` | Ara |
| `:` / `Ctrl+P` | Komut paleti: kurulu araçlar, Mağaza kayıtları, Komut Rehberi komutları ve Nova eylemleri (Ayarlar, Güncellemeler, Mağaza…) tek aramada. `Enter` araca veya kayda gider ve seçer (başlatmak için bir `Enter` daha); eylemleri doğrudan çalıştırır |
| `f` | Favori |
| `c` / `p` | Yalnızca favoriler / proje dizinleri |
| `r` | Favoriler ve geçmiş: favori araçlar, favori komutlar, son kullanılanlar; `Enter` başlatır ya da komut kartını açar |
| `v` | Güncellemeler: kurulu uygulamaların bekleyen sürüm / paket yöneticisi güncellemeleri; `Enter` seçileni onaylı günceller, `A` hepsini tek onayla sırayla günceller (önce doğrudan indirmeler, sonra paket yöneticisi başına), `U` yeniden denetler |
| `s` | Ayarlar |
| `m` | Mağaza |
| `g` | Komut Rehberi |
| `b` | Hızlı referans modunda bölüm süzgecini değiştir (`bölüm: Tümü ▾`) |
| `Enter` | Hızlı referans modunda komut kartını açar / kapatır (alt şerit) |
| `u` / `U` | Bağlama duyarlı güncelleme (Nova veya Mağaza) |
| `G` | Nova: repo `main` → `cargo install --git` (güncelleme penceresinde) |
| `o` | Dosya seçici |
| `a` | Varsayılan AI CLI |
| `n` / `d` | Özel araç ekle / sil (Komut Rehberi'nde `d`: pratik modu) |
| `Space` / `w` | Komut Rehberi: komutu kopya kâğıdına ekle / Markdown·PDF dışa aktar |
| `?` | Yardım |
| `-` / `+` (veya `=`) | Odaklı paneli daralt / genişlet (yatayda genişlik, dikeyde yükseklik); ekran başına `state.toml` → `prefs.pane_sizes` |
| `Esc` / `q` | Geri / çık |

Onay pencerelerinde `Enter` onaylar, `Esc` vazgeçer.

<p align="center">
  <img alt="Nova Kurulu AI aksiyon modalı" src="screenshots/ai-actions.png" width="820">
</p>

İlk açılışta Nova bir kez “Terminale ne kadar alışkınsın?” diye sorar ve
seçime göre Başlangıç rotasını ya da orta / ileri seviye komutları açar.

<p align="center">
  <img alt="Nova ilk açılış seviye sorusu" src="screenshots/onboarding.png" width="820">
</p>

Komut kartı kısadır: örnekler kolaydan ileriye sıralanır, her örneğin altında
örnek çıktı görünür; bu bilgisayarda kurulu değilse dağıtıma uygun kurulum
satırı gösterilir. `e` tüm ayrıntıyı açar; kurulu bir araçla eşleşen kartta
`K` aracın Araçlarım kartına (ve geri) geçer.

<p align="center">
  <img alt="Nova komut kartı: örnekler ve örnek çıktılar" src="screenshots/command-card.png" width="820">
</p>

Aramaya cümle yazabilirsin: “dosya nasıl sıkıştırılır” ya da “how to compress
a folder” gibi sorgular niyete göre puanlanır, en uygun komutlar (gzip, tar,
zip…) üste gelir.

<p align="center">
  <img alt="Nova niyetle arama" src="screenshots/commands-intent-search.png" width="820">
</p>

Günlük Linux komutlarının kartında Windows'taki PowerShell karşılığı ayrı bir
bölümde durur; Linux örneklerine karışmaz.

<p align="center">
  <img alt="Nova komut kartında Windows (PowerShell) bölümü" src="screenshots/commands-windows-section.png" width="820">
</p>

**Pratik modu (`d`):** alıştırması olan komutlarda Nova geçici bir deneme
klasörü açar (örnek dosyalarla), `Enter` ile o klasörde bir kabuk başlatır;
komutunu yazıp `exit` ile dönünce sonucu kontrol eder. `h` ipucu, `s` çözüm,
`n` sonraki alıştırma. Klasör pratik kapanınca silinir. Bu bir kum havuzu
değildir: kabuk senin yetkilerinle çalışır, yalnızca çalışma klasörü geçicidir.

<p align="center">
  <img alt="Nova pratik modu" src="screenshots/commands-practice.png" width="820">
</p>

**Kopya kâğıdı:** listede `Space` komutu kopya kâğıdına ekler (satırda `▪`),
`w` listeyi açar; `m` Markdown, `p` PDF olarak `~/Belgeler` (yoksa
`~/Documents` ya da ev dizini) altına `nova-kopya-kagidi.md/.pdf` yazar. PDF
için ek program gerekmez.

<p align="center">
  <img alt="Nova kopya kâğıdı" src="screenshots/commands-cheat-sheet.png" width="820">
</p>

<p align="center">
  <img alt="Nova Komut Rehberi Başlangıç" src="screenshots/commands-start.png" width="820">
</p>

<p align="center">
  <img alt="Nova Komut Rehberi görev detayı" src="screenshots/commands-task-detail.png" width="820">
</p>

<p align="center">
  <img alt="Nova Komut Rehberi sunucu güvenlik kontrolü" src="screenshots/commands-security-checklist.png" width="820">
</p>

<p align="center">
  <img alt="Nova Komut Rehberi hızlı referans" src="screenshots/commands-quick-reference.png" width="820">
</p>

<p align="center">
  <img alt="Nova Komut kartı" src="screenshots/commands-quick-reference-card.png" width="820">
</p>

<p align="center">
  <img alt="Nova Mağaza" src="screenshots/store.png" width="820">
</p>

## Ayarlar

`s` ile Ayarlar sekmesi:

<p align="center">
  <img alt="Nova Ayarlar" src="screenshots/settings.png" width="720">
</p>

| Bölüm | Ne yapar |
| --- | --- |
| **Nova güncelle** | GitHub **Releases** ikilisini denetler → onayla `~/.local/bin/nova`. Yayın yoksa veya `main` istiyorsanız **`G`**: `cargo install --git` (ağ + derleme; Releases etiketi gerekmez). |
| **Mağaza kataloğu** | İmzalı Nova-Store **Releases** + repo **`main`** senkronu. İmzası geçmeyen Releases gövdesi uygulanmaz. |
| **Özel araç ekle** | Yerel TUI/komutu kataloğa yazmadan kaydet |
| **Tema** | `varsayilan`, `acik`, `orman`, `amber`, `okyanus`, `gece`, `gul`, `arduvaz`, `kizil` |
| **Dil** | `tr` (varsayılan), `en`, `ru`, `az`, `uz`, `kk`, `tk` |

Dil metinleri `assets/i18n/<kod>.toml` dosyalarındadır ve ikiliye gömülür; yeni dil kod değişikliği olmadan eklenir (`assets/i18n/README.md`). Tema adları `src/ui/theme.rs` içindedir.

