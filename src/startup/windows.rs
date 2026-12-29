//! Windows: kayıt defterinin "Run" anahtarları ve Başlangıç klasörleri.
//!
//! Kapatma, Görev Yöneticisi'nin yazdığı yere yazılır; programın kendi kaydı
//! yerinde durur.

use super::{is_guard, Starter, Startup, Switch};
use crate::settings::Eyes;

const APPROVED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved";

/// Satır satır: nerede yazdığı, adı, Görev Yöneticisi'ndeki durumu, programın
/// kendi adı ve komutu. Yazı UTF-8 olarak yazılır.
const LIST: &str = "$ErrorActionPreference = 'SilentlyContinue'; $t = [char]9; $v = 'Software\\Microsoft\\Windows\\CurrentVersion'; $l = @(); $w = New-Object -ComObject WScript.Shell; function S($h, $k, $n) { $b = (Get-ItemProperty \"${h}:\\$v\\Explorer\\StartupApproved\\$k\").$n; if ($b) { '{0:x2}' -f $b[0] } }; function D($c) { $c = [Environment]::ExpandEnvironmentVariables($c); $p = if ($c -match '^\"([^\"]+)\"') { $matches[1] } elseif ($c -match '^(.+?\\.exe)') { $matches[1] } else { $c }; (Get-Item -LiteralPath $p).VersionInfo.FileDescription }; foreach ($r in @(@('RU', 'HKCU', \"HKCU:\\$v\\Run\", 'Run'), @('RM', 'HKLM', \"HKLM:\\$v\\Run\", 'Run'), @('R3', 'HKLM', 'HKLM:\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run', 'Run32'))) { $k = Get-Item $r[2]; if ($k) { foreach ($n in $k.GetValueNames()) { $c = [string]$k.GetValue($n); if ($n -and $c) { $l += $r[0], $n, (S $r[1] $r[3] $n), (D $c), $c -join $t } } } }; foreach ($f in @(@('FU', 'HKCU', 'Startup'), @('FM', 'HKLM', 'CommonStartup'))) { foreach ($i in Get-ChildItem -LiteralPath ([Environment]::GetFolderPath($f[2])) -File) { $c = if ($i.Extension -eq '.lnk') { $w.CreateShortcut($i.FullName).TargetPath } else { $i.FullName }; $l += $f[0], $i.Name, (S $f[1] 'StartupFolder' $i.Name), $i.BaseName, $c -join $t } }; $b = [Text.Encoding]::UTF8.GetBytes($l -join [char]10); $o = [Console]::OpenStandardOutput(); $o.Write($b, 0, $b.Length)";

/// Başka bir programı açan programlar; kendi adları onu anlatmaz.
const OPENERS: [&str; 11] = [
    "update.exe",
    "rundll32.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "wscript.exe",
    "cscript.exe",
    "mshta.exe",
    "msiexec.exe",
    "explorer.exe",
    "conhost.exe",
];

#[cfg(test)]
pub(super) fn question() -> String {
    format!("powershell -NoProfile -Command {LIST}")
}

pub(super) fn startup(eyes: &dyn Eyes) -> Startup {
    let answer = eyes.run(&["powershell", "-NoProfile", "-Command", LIST]);
    let mut found = Startup::default();
    for line in answer.unwrap_or_default().1.lines() {
        let parts: Vec<&str> = line.trim_end().splitn(5, '\t').collect();
        let [area, value, state, about, command] = parts[..] else {
            continue;
        };
        let (hive, kind) = match area {
            "RU" => ("HKCU", "Run"),
            "RM" => ("HKLM", "Run"),
            "R3" => ("HKLM", "Run32"),
            "FU" => ("HKCU", "StartupFolder"),
            "FM" => ("HKLM", "StartupFolder"),
            _ => continue,
        };
        let name = match area.starts_with('F') {
            true => about.to_string(),
            false => name(value, about.trim(), command),
        };
        if is_guard(&[value, &name]) {
            found.guards.push(name);
            continue;
        }
        let state = u8::from_str_radix(state, 16).unwrap_or_default();
        found.programs.push(Starter {
            id: format!("{area}:{value}"),
            name,
            on: state & 1 == 0,
            state: None,
            about: command.into(),
            switch: Switch::Registry {
                key: format!("{hive}\\{APPROVED}\\{kind}"),
                name: value.into(),
            },
        });
    }
    found
}

/// Programın okunur adı: dosyasında yazan ya da kaydının adı.
fn name(value: &str, about: &str, command: &str) -> String {
    let command = command.to_lowercase();
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next(),
        None => command.split_inclusive(".exe").next(),
    };
    let program = program.unwrap_or_default().trim();
    let program = program.rsplit('\\').next().unwrap_or_default();
    if !about.is_empty() && !OPENERS.contains(&program) {
        return about.into();
    }
    let short = ["com.squirrel.", "electron.app."]
        .iter()
        .find_map(|start| value.strip_prefix(start))
        .and_then(|rest| rest.rsplit('.').next());
    short.unwrap_or(value).into()
}
