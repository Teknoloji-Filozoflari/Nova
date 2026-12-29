# Geniş ekranda üç sütun ve Arch ayarları — uygulama planı

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** 170 sütun ve üstünde sayfa yığınını üç sütunda göstermek; Arch ailesine ayar eklemek.

**Architecture:** `Nav` üst listeyi ve seçili satırını verir, `App::columns()` hangi sayfaların yan yana duracağını söyler, `ui::pages` çizer. Arch ayrı bir `Family`’dir; içerik `settings.toml`’da `pacman = {…}` ile gelir.

**Spec:** `docs/superpowers/specs/2026-12-29-genis-ekran-ve-arch-design.md`

## Global Constraints

- 170 sütundan dar pencerenin çıktısı hücresi hücresine aynı kalır.
- `ui` yalnızca çizer, `app` karar verir. Yeni bağımlılık yok, MSRV 1.88.
- `→` iş başlatmaz. Program ve argüman ayrı geçer, kabuk yok.
- Metinler yedi dilde; içerik Türkçe ve İngilizce.

## Review Focus

- 169 ile 170 arasında pencereyi büyütüp küçültmek: seçim aynı kalır.
- Çok uzun soldaki liste: gelinen satır görünür kalır.
- Aramadan açılan sayfa: solda yanlış liste görünmez.
- Alçak ama çok geniş pencere (200×6): çökmez, seçili satır görünür.
- Önizlenen listede tıklama: iş başlatmaz.

## Görevler

- [x] 1. `Nav::parent()` ve `Nav::cursor_on(page, rows)`; `→` sayfa açar.
- [x] 2. `App::columns()`: üst liste, önizlenen liste, açıklama.
- [x] 3. `ui::pages`: sütunların çizimi, fare, tuş satırı, rastgele tuş testi.
- [x] 4. `Family::Pacman` ve ayrıştırıcı; `Other` ile aynı kaldığı test edilir.
- [x] 5. Arch’ta bakılanlar: bekleyen güncelleme, sahipsiz paket, önbellek, ufw.
- [x] 6. Arch içeriği; `archlinux` kabında gerçek deneme.
- [x] 7. Belgeler, ekran görüntüsü, bütün kontroller, son gözden geçirme.
- [x] 8. Eski indirilmiş komut listesi yenisinin önüne geçmez.
- [x] 9. NixOS adıyla tanınır.
