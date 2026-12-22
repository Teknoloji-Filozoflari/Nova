# Nova Desktop (prototip)

Nova'nın kendi penceresi. Açılınca ilk sekmede `nova` çalışır; Nova'dan
başlatılan araçlar aynı pencerede yeni sekme olur. Ayrı bir terminal
emülatörü gerekmez. `nova` komutu değişmez: SSH'ta ve başka terminallerde
eskisi gibi çalışır.

Terminal motoru Alacritty'nin `alacritty_terminal` kütüphanesi, pencere `egui`.

## Çalıştırma (Linux)

```bash
cargo build --release --bin nova
cd desktop && cargo build --release
./target/release/nova-desktop --nova ../target/release/nova
```

`--nova` verilmezse önce `nova-desktop`'ın yanındaki, sonra PATH'teki `nova`
kullanılır. Araçların sekmede açılması için `nova` bu depodaki sürüm olmalı;
eski sürüm (0.3.4 ve öncesi) araçları kurulu bir terminalde açar.

Derlemek için Rust 1.96 ya da yenisi gerekir (`rustup update stable`); yalnızca
`nova` için 1.88 yeterlidir.

X11'de `libxkbcommon-x11` kurulu olmalı (Debian/Ubuntu: `libxkbcommon-x11-0`).

Yazı tipi sistemin eşaralıklı yazı tipidir; değiştirmek için:
`NOVA_DESKTOP_FONT="JetBrains Mono" nova-desktop`.

Uygulama menüsüne eklemek için `nova` ve `nova-desktop` PATH'teyken:

```bash
install -Dm644 nova-desktop.desktop ~/.local/share/applications/nova-desktop.desktop
```

## Kısayollar

| Tuş | İş |
|-----|----|
| Ctrl+Tab / Ctrl+Shift+Tab | Sonraki / önceki sekme |
| Ctrl+Shift+T | Yeni kabuk sekmesi |
| Ctrl+Shift+N | Nova sekmesine git (kapandıysa aç) |
| Ctrl+Shift+W | Sekmeyi kapat |
| Ctrl+Shift+C / Ctrl+Shift+V | Kopyala / yapıştır (Shift+Insert de yapıştırır) |
| Shift+PageUp / PageDown | Geçmişte kaydır |
| Shift + sürükle | Fareyi kullanan uygulamada metin seç |
| Ctrl + `+` / `-` | Yakınlaştır / uzaklaştır |

Hata koduyla ya da iki saniyeden kısa sürede biten aracın sekmesi, çıktısı
okunabilsin diye Enter'a kadar açık kalır.

Sekmeyi ya da pencereyi kapatmak süren bir işi sonlandıracaksa önce sorulur:
açık bir araç, kabukta çalışan bir komut ya da Nova'nın yaptığı bir kurulum.
Yalnızca boş kabuk ve Nova varsa sorulmaz.

Pencerenin renkleri Nova'da seçilen temadır (Ayarlar → Tema): sekme çubuğu,
kabuk sekmeleri ve onay kutuları da seçim anında değişir. Kendi renklerini
yazan araçlar etkilenmez.

## Nasıl çalışır

Pencere, yalnızca kullanıcının erişebildiği bir dizinde Unix soketi açar ve
sekmelere `NOVA_DESKTOP_SOCKET` ile `NOVA_DESKTOP_BIN` değişkenlerini verir.
Nova bunları görünce araçları `nova-desktop open-tab --cwd <dizin> -- <program>
[argüman…]` ile açar (`src/launcher/terminal.rs`, `NovaDesktop`). Bu durumda
Ayarlar'daki terminal tercihi uygulanmaz. Araya kabuk girmez.

Tema için ayrı bir protokol yoktur: Nova pencerenin içindeyken yazı, zemin ve
vurgu rengini standart OSC 10/11/12 dizileriyle bildirir, pencere öteki
renkleri bunlardan türetir (`src/palette.rs`). Başka terminallerde Nova bu
dizileri yazmaz.

## Bilinen eksikler

- Açık temada pencere, Nova başlayana kadar çok kısa süre koyu görünebilir.
- Yalnızca Linux. Soket Unix'e özgü; macOS denenmedi, Windows'ta derlenmez.
- Yalnızca X11'de (sanal ekranda) denendi; Wayland ve gerçek ekran kartı denenmedi.
- Yazı boyutu ve yazı tipi için ayar ekranı yok.
- Renkli emoji, bitişik harf (ligature), terminalde resim ve Çince/Japonca giriş yok.
- Yayın paketlerinde yok. CI derler ve test eder, ama pencereyi açmaz.
