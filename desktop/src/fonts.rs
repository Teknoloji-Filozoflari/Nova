//! Sistemin eşaralıklı yazı tipi; bulunamazsa gömülü olan kullanılır.

use crate::view::BOLD;
use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use std::process::Command;
use std::sync::Arc;

/// Kullanıcının yazı tipi seçimi, ör. `NOVA_DESKTOP_FONT="JetBrains Mono"`.
const FONT_ENV: &str = "NOVA_DESKTOP_FONT";

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let family = std::env::var(FONT_ENV).unwrap_or_else(|_| "monospace".into());
    let fallback = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    for (name, target, pattern) in [
        ("system", FontFamily::Monospace, family.clone()),
        (
            "system-bold",
            FontFamily::Name(BOLD.into()),
            format!("{family}:bold"),
        ),
    ] {
        let mut list = fallback.clone();
        if let Some(data) = system_font(&pattern) {
            fonts.font_data.insert(name.into(), Arc::new(data));
            list.insert(0, name.into());
        }
        fonts.families.insert(target, list);
    }
    ctx.set_fonts(fonts);
}

fn system_font(pattern: &str) -> Option<FontData> {
    let output = Command::new("fc-match")
        .args(["-f", "%{file}\n%{index}", "--"])
        .arg(pattern)
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let text = String::from_utf8(output.stdout).ok()?;
    let (file, index) = text.split_once('\n')?;
    let mut data = FontData::from_owned(std::fs::read(file).ok()?);
    // Üst 16 bit değişken yazı tipinin hazır biçimidir; dosya sırası alt bitlerdedir.
    data.index = index.trim().parse::<u32>().ok()? & 0xffff;
    Some(data)
}
