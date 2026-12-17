# Katalog genel anahtarları (minisign)

| Dosya | Rol |
|-------|-----|
| `nova-store-catalog.pub` | Nova-Store imzalı `store-catalog.toml` (`src/store/remote.rs`) |
| `nova-commands-catalog.pub` | Nova-Commands imzalı banka (`catalog.json` / `manifest.json` / `search-index.json`; `src/commands/remote.rs`) |
| `nova-release.pub` *(henüz yok)* | Nova sürümlerinin `SHA256SUMS.txt.minisig` imzası (`src/update/verify.rs`, `NOVA_RELEASE_PUBLIC_KEY`). Gizli anahtar Nova deposunun `MINISIGN_PRIVATE_KEY` secret’ında. Dosya eklenince sabit de aynı `RW…` satırına çevrilir; Release iş akışı o andan sonra imzasız yayımlamaz. |

Gizli anahtarlar Nova deposunda **tutulmaz**. Store anahtarı Nova-Store CI’de;
Commands anahtarı Nova-Commands `MINISIGN_SECRET_KEY` Actions secret’ında
(kaynak: [Nova-Commands `keys/minisign.pub`](https://github.com/Teknoloji-Filozoflari/Nova-Commands/blob/main/keys/minisign.pub)).

Anahtar döndürme: SSOT depodaki pubkey + Nova pin’i birlikte güncellenir.
