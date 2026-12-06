# Nova v0.3.2 — Windows düzeltmeleri ve gezinme Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Nova v0.3.1'in Windows'ta bozulan yerlerini (ev dizini, bağlantı açma, npm/.cmd başlatma, terminal yok, kutu karakterler) düzeltmek; açılışı Araçlarım'da tutmak, seviye sorusunu bir kez sormak ve Komutlar'dan çıkışı netleştirmek.

**Architecture:** Platform farkları tek yerde toplanır: `config::home_dir()` (HOME → USERPROFILE → HOMEDRIVE+HOMEPATH), `process::resolve_program()` (Windows'ta PATHEXT ile `which`), `browser::opener_command()` (xdg-open / open / rundll32). Windows'ta terminal için `wt` ve `conhost` adaptörleri eklenir. Ekran tamponu, Windows konsol fontunda olmayan simgeler için çizimden sonra güvenli karşılıklara çevrilir.

**Tech Stack:** Rust 1.83, ratatui 0.28, crossterm 0.28, which 8.

**Spec:** oktay'ın 2026-12-06 mesajı + ekran görüntüleri (Codex başlatma hatası, xdg-open hatası, npm kaldırma hatası, Mağaza detayı).

## Global Constraints

- Yeni crate yok; `which` zaten bağımlılık.
- Kabuk (cmd /C, sh -c) ile URL veya argüman birleştirme yok; argümanlar ayrı geçer.
- Linux/macOS davranışı değişmez (HOME öncelikli, xdg-open Linux'ta kalır).
- Arayüz metinleri Türkçe ve sade; tuşlar her ekranda görünür.

## Review Focus

1. HOME tanımlı, USERPROFILE farklı (Git Bash) → HOME kazanır.
2. `npm` yalnızca `npm.cmd` olarak var → kurulum/kaldırma çalışır.
3. URL içinde `&` (ör. `?a=1&b=2`) → bağlantı bölünmeden açılır (kabuk yok).
4. Windows Terminal yok → yeni konsol penceresi (conhost) açılır.
5. Komutlar'da drill/rehber açıkken Esc önce bir adım geri, en üstte Araçlarım'a döner, uygulamadan çıkmaz.

---

### Task 1: Ev dizini (Windows) — config, state, launcher, store

**Files:** Modify `src/config/mod.rs`, `src/app/mod.rs` (`default_home_dir`), `src/app/state.rs`, `src/store/path.rs`, `src/store/native_cli.rs`, `src/store/mod.rs`, `src/update/mod.rs`, `src/main.rs` (uyarı metni).

**Interfaces:** Produces `pub fn crate::config::home_dir() -> Option<PathBuf>` and testable `home_dir_from(home, userprofile, homedrive, homepath)`.

- [ ] Test `home_dir_prefers_home_then_userprofile`: `(Some("/h"),Some("C:\\U"),..) → /h`; `(None,Some("C:\\U"),..) → C:\U`; `(Some(""),None,Some("C:"),Some("\\Users\\x")) → C:\Users\x`; hepsi yok → None.
- [ ] Tüm `env::var_os("HOME")` üretim kullanımlarını `home_dir()` ile değiştir; `$PATH` birleştirmede `env::join_paths`.
- [ ] Sonuç: state.toml Windows'ta `%USERPROFILE%\.config\nova` altında kalıcı → seviye sorusu bir kez sorulur.

### Task 2: Seviye sorusu kalıcı + açılış Araçlarım

**Files:** `src/config/state.rs` (`commands_level: Option<u8>`), `src/app/mod.rs` (`finish_onboarding`, `select_commands_tab`).

- [ ] Test: `finish_onboarding(Some(2))` sonrası `commands_tab == false`, `state.file.commands_level == Some(2)`; ardından `select_commands_tab()` → `AllCommands` rotası + `Advanced` süzgeç (oturumda bir kez).
- [ ] Test: eski state.toml (alan yok) okunur.

### Task 3: Bağlantı açma

**Files:** `src/browser.rs`. `fn opener_command(url) -> (OsString, Vec<OsString>)`: Linux `xdg-open url`, macOS `open url`, Windows `rundll32 url.dll,FileProtocolHandler url`.
- [ ] Test: her platform için cfg'li beklenen argv; hata metni "xdg-open" yerine kullanılan programı söyler. Durum mesajlarındaki "(xdg-open)" kaldırılır.

### Task 4: Program çözümleme (npm.cmd vb.)

**Files:** Create `src/process.rs` (`pub fn resolve_program(name: &str) -> PathBuf`), use in `src/progress.rs::run_command_streaming`, `src/store/host.rs::run_capture`.
- [ ] Test: yol ayırıcı içeren ad olduğu gibi döner; PATH'te olmayan ad olduğu gibi döner; Windows'ta (cfg) `.cmd` uzantılı sahte dosya bulunur.
- [ ] Bulunamayan program hatası: "'npm' bu bilgisayarda bulunamadı (PATH)".

### Task 5: Windows terminal adaptörleri

**Files:** `src/launcher/terminal.rs`: `WindowsTerminal` (`wt -w 0 new-tab -d DIR PROGRAM ARGS`, `;` → `\;`), `Conhost` (`conhost.exe PROGRAM ARGS`, cwd spawn_in ile). `TERMINALS` sonuna eklenir.
- [ ] Testler: wt argv sırası ve `;` kaçışı; conhost argv = program + argümanlar.

### Task 6: Windows'ta görünmeyen simgeler + Kur kısayolu

**Files:** Create `src/ui/glyphs.rs` (`pub fn windows_safe(c: &str) -> Option<&'static str>`, `pub fn apply(buf: &mut Buffer)`), `src/ui/mod.rs` (draw sonunda; Windows'ta varsayılan açık, `NOVA_SAFE_GLYPHS=0/1` ile değiştirilebilir). Mağaza detayındaki `⏎` tuş kapağı → `Enter`.
- [ ] Test: `✓→√`, `★→*`, `◆→♦`, `⏎→↵ yerine Enter metni`, `↗→→`, braille spinner → `|/-\`; ASCII ve Türkçe harfler değişmez.

### Task 7: Komutlar gezinme ve çıkış

**Files:** `src/app/mod.rs` (Esc dalı), `src/ui/mod.rs` (başlık + Klavye satırı).
- [ ] Test: Komutlar/Mağaza/Ayarlar'da geri gidilecek adım yokken Esc → Araçlarım (çıkış değil); Araçlarım'da eski davranış (iki Esc = çıkış).
- [ ] Başlıkta Araçlarım sekmesi "Esc" tuşuyla gösterilir; Komutlar Klavye satırında "←→ panel · Esc geri/Araçlarım".

### Task 8: Doğrulama ve yayın

- [ ] `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`; Windows hedefi için `cargo check --target x86_64-pc-windows-gnu` (varsa).
- [ ] tmux 140x40 ile Esc akışı ve Mağaza detayı ekran görüntüsü.
- [ ] PR → CI yeşil → merge; v0.3.2 için Release iş akışını teklif et.
