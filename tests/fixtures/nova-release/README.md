# Nova release self-update fixtures

A signed `SHA256SUMS.txt` and the archive it lists, for **unit tests** of the
self-update verification (`src/update/verify.rs`).

| File | Role |
|------|------|
| `nova-v9.9.9-x86_64-unknown-linux-gnu.tar.gz` | Release archive holding a tiny `nova` script |
| `SHA256SUMS.txt` | Checksums in `sha256sum` format (one extra, unrelated line) |
| `SHA256SUMS.txt.minisig` | Detached minisign signature (prehashed, `ED`) |
| `minisign.pub` / `minisign.pub.b64` | **Test-only** public key |

The key was a throwaway made only to sign these files; its secret half was
never saved. It is **not** the production Nova release key
(`assets/keys/nova-release.pub` once one is pinned). To change a fixture, make
a new throwaway key and re-sign `SHA256SUMS.txt`, e.g.
`minisign -G -p minisign.pub -s /tmp/test.key -W` then
`minisign -S -s /tmp/test.key -m SHA256SUMS.txt`, and delete `/tmp/test.key`.
