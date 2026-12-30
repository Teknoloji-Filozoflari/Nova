//! Windows derslerindeki komutların gerçek Windows'ta denenmesi.
//!
//! Dersi hiç bilmeyen biri okur; çalışmayan satırı kendi hatası sanar.
//! Komutlar gerçekten çalışır, bu yüzden test kendiliğinden başlamaz. CI
//! atılacak bir makinede çağırır:
//! `cargo test --test windows_lessons_test -- --ignored --nocapture`

#![cfg(windows)]

use nova::content::lessons;
use nova::machine::System;
use std::process::Command;

/// Çalıştırılmaz, yalnızca adı ve seçenekleri denetlenir: pencere açar,
/// program kurar ya da kapatır, bir ayarı değiştirir, denenen makinenin ağına
/// göre değişir. Edge'i açık olmayan makinede onu aramak boş döner.
const ONLY_CHECKED: [&str; 19] = [
    "explorer .",
    "Set-ExecutionPolicy RemoteSigned -Scope CurrentUser",
    "Get-Process *edge*",
    "taskmgr",
    "taskkill /pid 1234",
    "Stop-Process -Id 1234",
    "Stop-Process -Name notepad",
    "Start-Process ping example.com",
    "winget search vlc",
    "winget install VideoLAN.VLC",
    "winget list",
    "winget uninstall VideoLAN.VLC",
    "winget upgrade",
    "winget upgrade --all",
    "ping example.com",
    "Test-NetConnection example.com -Port 443",
    "Restart-Service Spooler",
    "Set-Service Spooler -StartupType Automatic",
    "eventvwr",
];

fn lines() -> String {
    let me = std::env::var("USERNAME").unwrap();
    let mut lines = Vec::new();
    let mut checked = 0;
    for lesson in lessons().on(System::Windows) {
        lines.push(format!("# {}", lesson.topic));
        for run in lesson.parts(System::Windows).filter_map(|p| p.run.as_ref()) {
            let only = ONLY_CHECKED.contains(&run.as_str());
            checked += usize::from(only);
            let mark = if only { "? " } else { "" };
            lines.push(format!("{mark}{}", run.replace("ayse", &me)));
        }
    }
    assert_eq!(checked, ONLY_CHECKED.len(), "derste olmayan satır var");
    lines.join("\n")
}

/// `powershell` Windows ile gelen 5.1, `pwsh` sonradan kurulan 7'dir.
fn runs_in(shell: &str) {
    let file = std::env::temp_dir().join(format!("nova-dersler-{shell}.txt"));
    std::fs::write(&file, lines()).unwrap();
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/windows_lessons.ps1");
    let status = Command::new(shell)
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script])
        .arg(&file)
        // Testi başlatan PowerShell 7'nin modül yolu 5.1'e geçerse 5.1 kendi
        // modüllerini yükleyemez. Terminalden açılan kabuk bu yolu almaz.
        .env_remove("PSModulePath")
        .status()
        .unwrap();
    assert!(status.success(), "{shell}: yukarıdaki satırlara bak");
}

#[test]
#[ignore = "gerçek komut çalıştırır"]
fn every_command_works_in_the_powershell_of_windows() {
    runs_in("powershell");
}

#[test]
#[ignore = "gerçek komut çalıştırır, PowerShell 7 ister"]
fn every_command_works_in_powershell_7() {
    runs_in("pwsh");
}
