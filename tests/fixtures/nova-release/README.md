# Nova release self-update fixtures

A `SHA256SUMS.txt` and the archive it lists, for **unit tests** of the
self-update verification (`src/update/verify.rs`).

| File | Role |
|------|------|
| `nova-v9.9.9-x86_64-unknown-linux-gnu.tar.gz` | Release archive holding a tiny `nova` script |
| `SHA256SUMS.txt` | Checksums in `sha256sum` format (one extra, unrelated line) |

To change the archive, rebuild it and update its line with
`sha256sum nova-v9.9.9-x86_64-unknown-linux-gnu.tar.gz`.
