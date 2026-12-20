# Nova'yı yayımlama: crates.io, AUR, Homebrew

Bu adımlar hesap ister, CI bunları kendisi yapmaz. Tarifler ve denetimleri
repoda hazır (`packaging/README.md`).

İlk yayın, bu tarifleri içeren bir sürüm olmalı: `v0.3.4` ve öncesinin
arşivlerinde man sayfası ve tamamlamalar yok, `-bin` paketi onları kurar.

## Her sürümde

1. `Cargo.toml` ve `packaging/nix/package.nix` içindeki sürümü yükselt
   (ör. `0.3.5`), `CHANGELOG.md`'de `[Unreleased]` başlığını sürüme çevir,
   `main`'e birleştir.
2. Etiketi kendi makinenden gönder: `git tag v0.3.5 && git push origin v0.3.5`.
   Yayın iş akışı paketleri ve `SHA256SUMS.txt`'yi yayımlar, sonra
   `nova-v0.3.5-recipes` iş çıktısında dolu PKGBUILD'leri ve formülü bırakır
   (Actions → Release çalıştırması → Artifacts). Aynısını elle de üretebilirsin:
   `./packaging/scripts/render-recipes.sh v0.3.5 /tmp/recipes`.
3. Aşağıdaki üç yere gönder.

## crates.io

Bir kez: <https://crates.io> üzerinde GitHub ile giriş yap, Account Settings →
API Tokens'tan `publish-new` ve `publish-update` yetkili bir token oluştur,
`cargo login` ile kaydet.

Her sürümde, etiketin olduğu temiz bir checkout'ta:

```bash
git checkout v0.3.5
cargo publish --locked --dry-run   # paketler ve derler, göndermez
cargo publish --locked
```

Kurulum: `cargo install nova-launcher` (ikili adı `nova`).

## AUR

Bir kez: <https://aur.archlinux.org> hesabı aç, SSH açık anahtarını hesabına
ekle. Paket adlarının boş olduğunu sitede ara (`nova-launcher`,
`nova-launcher-bin`). İlk gönderimde depo kendiliğinden oluşur:

```bash
git clone ssh://aur@aur.archlinux.org/nova-launcher-bin.git
git clone ssh://aur@aur.archlinux.org/nova-launcher.git
```

Her sürümde, her iki paket için:

```bash
cp /tmp/recipes/aur/nova-launcher-bin/{PKGBUILD,.SRCINFO} nova-launcher-bin/
cd nova-launcher-bin
makepkg -si          # isteğe bağlı: yerelde dene
git add PKGBUILD .SRCINFO
git commit -m "Update to 0.3.5"
git push
```

`nova-launcher` için aynısı. PKGBUILD'deki `Maintainer` satırına kendi adını
ve e-postanı yazabilirsin; değiştirirsen şablonu da güncelle.

Kurulum: `paru -S nova-launcher-bin` (hazır ikili) ya da
`paru -S nova-launcher` (kaynaktan derler).

## Homebrew

`homebrew-core` yeni projeler için bilinirlik şartı arar (yıldız, kullanıcı
sayısı), bu yüzden kendi tap deposuyla başla.

Bir kez: GitHub'da `Teknoloji-Filozoflari/homebrew-tap` adında herkese açık
bir depo oluştur, içine boş bir `Formula/` klasörü koy.

Her sürümde:

```bash
git clone https://github.com/Teknoloji-Filozoflari/homebrew-tap.git
cp /tmp/recipes/homebrew/nova-launcher.rb homebrew-tap/Formula/
cd homebrew-tap
git add Formula/nova-launcher.rb
git commit -m "nova-launcher 0.3.5"
git push
```

Kurulum: `brew install teknoloji-filozoflari/tap/nova-launcher`
(Linux'ta Linuxbrew, macOS'ta Homebrew; ikisinde de kaynaktan derler).

## Yayından sonra

README'nin Kurulum bölümüne çalışan komutları ekle:
`cargo install nova-launcher`, `paru -S nova-launcher-bin`,
`brew install teknoloji-filozoflari/tap/nova-launcher`.

İleride istersen bu gönderimler de yayın iş akışına bağlanabilir
(crates.io token'ı, AUR SSH anahtarı ve tap deposu için yazma token'ı
GitHub secret olarak eklenir).
