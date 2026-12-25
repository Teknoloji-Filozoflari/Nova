# Nova packaging

Deterministic helpers used by `.github/workflows/release.yml`.

| Path | Purpose |
|------|---------|
| `scripts/make-archive.sh` | tar.gz / zip stage for GitHub Releases |
| `scripts/linux-packages.sh` | `.deb` + `.rpm` via nfpm |
| `scripts/render-recipes.sh` | Fill the AUR / Homebrew templates with a release's checksums |
| `aur/nova-launcher/` | AUR PKGBUILD template, builds from the tag's source archive |
| `aur/nova-launcher-bin/` | AUR PKGBUILD template, repackages the release tar.gz |
| `homebrew/` | Homebrew tap formula template (source build, Linux + macOS) |
| `PUBLISHING.md` | One-time setup and per-release steps for crates.io, AUR, Homebrew |
| `nfpm.yaml.tmpl` | Shared nfpm metadata |
| `nix/` | Flake + classic `default.nix` |
| `windows/pack.ps1` | Windows zip helper |
| `macos/` | macOS archive notes |
| `deb/`, `rpm/` | Distro install notes |

## Man page and shell completions

Sources: `assets/man/nova.1`, `assets/shell/{nova.bash,_nova,nova.fish}`
(also embedded in the binary as `nova man` / `nova completions <shell>`).

| Package | Where they go |
|---------|---------------|
| tar.gz (Linux, macOS) | `man/nova.1`, `completions/` inside the archive |
| `.deb` | `/usr/share/man/man1/nova.1.gz`, `/usr/share/bash-completion/completions/nova`, `/usr/share/zsh/vendor-completions/_nova`, `/usr/share/fish/vendor_completions.d/nova.fish` |
| `.rpm` | same, zsh under `/usr/share/zsh/site-functions/_nova` |
| Nix | `installManPage` + `installShellCompletion` |
| AUR (both) | `/usr/share/man/man1/nova.1`, `/usr/share/bash-completion/completions/nova`, `/usr/share/zsh/site-functions/_nova`, `/usr/share/fish/vendor_completions.d/nova.fish` |
| Homebrew | `man1.install`, `bash_completion` / `zsh_completion` / `fish_completion` |
| crates.io (`cargo install`) | not installed; use `nova man` / `nova completions <shell>` |
| Windows zip | not included |

## Release assets (v0.2.0+)

- `nova-vX.Y.Z-x86_64-unknown-linux-gnu.tar.gz`
- `nova-vX.Y.Z-aarch64-unknown-linux-gnu.tar.gz`
- `nova-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz` (static, any Linux)
- `nova-vX.Y.Z-aarch64-unknown-linux-musl.tar.gz` (static, any Linux)
- `nova-vX.Y.Z-aarch64-linux-android.tar.gz` (Termux)
- `nova-vX.Y.Z-x86_64-unknown-linux-gnu.deb` / `.rpm`
- `nova-vX.Y.Z-aarch64-unknown-linux-gnu.deb` / `.rpm`
- `nova-vX.Y.Z-x86_64-pc-windows-msvc.zip`
- `nova-vX.Y.Z-x86_64-apple-darwin.tar.gz`
- `nova-vX.Y.Z-aarch64-apple-darwin.tar.gz`
- `nova-vX.Y.Z-nix-expr.tar.gz`
- `SHA256SUMS.txt`

## Checksums

Releases are not signed. Every asset is listed in `SHA256SUMS.txt`; check a
download with `sha256sum -c --ignore-missing SHA256SUMS.txt`. Nova's own
self-update checks the archive against this file before installing it.

## Runner notes

- Linux builds use `ubuntu-22.04` for its older glibc, Windows `windows-latest`.
- Android uses the NDK that `ubuntu-latest` ships with (API 24).
- Running the workflow by hand without a tag only tries the packaging.
- macOS uses `macos-latest` only (native aarch64 + cross `x86_64-apple-darwin`).
  macOS matrix cells are `continue-on-error` so a runner outage does not block
  publishing Linux/Windows/Nix assets.

## Package names

The Cargo package is `nova-launcher` because `nova` is taken on crates.io.
The binary and the library are still called `nova`. The AUR packages
(`nova-launcher`, `nova-launcher-bin`) and the Homebrew formula
(`nova-launcher`) use the same name, which also keeps clear of Homebrew's
`nova` cask (a different app).

## Distribution recipes

`packaging/aur/*/PKGBUILD.in`, `.SRCINFO.in` and
`packaging/homebrew/nova-launcher.rb.in` hold `@VERSION@` / `@SHA256_*@`
placeholders. Render them for a published tag:

```bash
./packaging/scripts/render-recipes.sh v0.4.0 /tmp/recipes
```

The release workflow does the same after publishing and attaches the result
as the `nova-vX.Y.Z-recipes` workflow artifact. The `Packaging` workflow
builds all three from the current branch (`cargo package`, `makepkg` in an
Arch container, `brew install --build-from-source` on Linuxbrew). Edit the
`.SRCINFO.in` files together with the PKGBUILDs: CI diffs them against
`makepkg --printsrcinfo`.

Publishing needs the maintainers' own accounts; see `PUBLISHING.md`.
