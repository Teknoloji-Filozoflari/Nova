//! Windows: kaldırma listesi, Microsoft Store ve winget'in tanıdıkları.

use super::{Program, Source};
use crate::content;
use crate::content::desktop::DesktopApp;
use crate::settings::Eyes;

/// Kaldırma listesi ve Başlat menüsündeki Store uygulamaları, satır satır:
/// tür, kaldırırken yazılacak ad, görünen ad. Windows'un kendi parçaları ve
/// güncellemeleri alınmaz. Yazı UTF-8 olarak yazılır; pencerenin dil ayarı
/// değişmez.
const LIST: &str = "$ErrorActionPreference = 'SilentlyContinue'; $t = [char]9; $u = 'Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*'; $l = @(Get-ItemProperty ('HKLM:\\' + $u), 'HKLM:\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*', ('HKCU:\\' + $u) | Where-Object { $_.DisplayName -and $_.UninstallString -and -not $_.SystemComponent -and -not $_.ParentKeyName -and -not $_.NoRemove -and -not $_.ReleaseType } | ForEach-Object { 'R' + $t + $_.PSChildName + $t + $_.DisplayName }); $s = @{}; Get-StartApps | ForEach-Object { $f = ($_.AppID -split '!')[0]; if (-not $s[$f]) { $s[$f] = $_.Name } }; $l += Get-AppxPackage | Where-Object { -not $_.NonRemovable -and -not $_.IsFramework -and $_.SignatureKind -ne 'System' -and $s[$_.PackageFamilyName] } | ForEach-Object { 'A' + $t + $_.PackageFullName + $t + $s[$_.PackageFamilyName] }; $b = [Text.Encoding]::UTF8.GetBytes($l -join [char]10); $o = [Console]::OpenStandardOutput(); $o.Write($b, 0, $b.Length)";

/// winget'in tanıdıkları. Yalnızca dosyaya yazabilir; dosya hemen silinir.
const KNOWN: &str = "$ErrorActionPreference = 'SilentlyContinue'; $f = Join-Path $env:TEMP ('nova-' + [guid]::NewGuid() + '.json'); winget export -o $f -s winget --disable-interactivity | Out-Null; (Get-Content -Raw $f | ConvertFrom-Json).Sources.Packages.PackageIdentifier; Remove-Item $f";

/// Öbür programların kullandığı, kendi başına açılmayan parçalar ve Windows'un
/// kaldırtmadığı Edge.
const PARTS: [&str; 6] = [
    "Microsoft Visual C++ ",
    "Microsoft .NET ",
    "Microsoft ASP.NET Core ",
    "Microsoft Windows Desktop Runtime",
    "Microsoft Edge",
    "Microsoft Update Health Tools",
];

pub(super) fn programs(eyes: &dyn Eyes) -> Vec<Program> {
    let ask = |script| {
        let answer = eyes.run(&["powershell", "-NoProfile", "-Command", script]);
        answer.map(|(_, text)| text)
    };
    let known = eyes.has("winget").then(|| ask(KNOWN)).flatten();
    from_lists(&ask(LIST).unwrap_or_default(), known.as_deref())
}

fn from_lists(listed: &str, known: Option<&str>) -> Vec<Program> {
    let apps = content::desktop().apps();
    let mut programs: Vec<Program> = Vec::new();
    for line in listed.lines() {
        let mut parts = line.trim_end().splitn(3, '\t');
        let (Some(kind), Some(package), Some(name)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let source = match kind {
            "R" => Source::Registry,
            "A" => Source::Appx,
            _ => continue,
        };
        if PARTS.iter().any(|part| name.starts_with(part)) {
            continue;
        }
        // Store uygulamasının paketi "Kimlik_sürüm_…" diye başlar.
        let id = (source == Source::Appx).then(|| package.split('_').next());
        let app = apps.iter().find(|app| {
            let same = id.is_some_and(|id| id == app.winget.as_deref());
            same || is_called(app, name)
        });
        programs.push(Program {
            name: name.into(),
            source,
            package: package.into(),
            app: app.map(|app| app.id.clone()),
        });
    }
    for id in known.unwrap_or_default().lines().map(str::trim) {
        let app = apps.iter().find(|app| app.winget.as_deref() == Some(id));
        let Some(app) = app else {
            continue;
        };
        if programs.iter().all(|p| p.app.as_deref() != Some(&app.id)) {
            programs.push(Program {
                name: app.name.clone(),
                source: Source::Winget,
                package: id.into(),
                app: Some(app.id.clone()),
            });
        }
    }
    programs
}

/// Windows'taki adı bu uygulamanınki mi? Sonunda sürüm ya da dil yazabilir:
/// "Mozilla Firefox (x64 tr)".
fn is_called(app: &DesktopApp, name: &str) -> bool {
    // "Veri_Ufku version 0.1.0" da aynı uygulamadır.
    let name = name.to_lowercase().replace('_', " ");
    let makers = ["mozilla ", "microsoft "];
    let short = makers.iter().find_map(|maker| name.strip_prefix(maker));
    let own = [Some(&app.name), app.app.as_ref()];
    own.into_iter().flatten().any(|own| {
        let own = own.to_lowercase();
        [Some(name.as_str()), short]
            .into_iter()
            .flatten()
            .any(|name| {
                let rest = name.strip_prefix(own.as_str());
                rest.is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = "R\tVLC media player\tVLC media player\r\n\
        R\t{2474B373-802E-44B6-B098-DAE132586581}_is1\tIzlek version 1.4.0\r\n\
        R\t{A1}\tMicrosoft Visual C++ 2022 X64 Additional Runtime\r\n\
        R\t{B2}\tŞirket Aracı\r\n\
        R\tyarım\r\n\
        A\tSpotifyAB.SpotifyMusic_1.2.0.0_x64__zpdnekdrzrea0\tSpotify\r\n\
        A\tbaska\r\n";

    fn told(found: &[Program]) -> Vec<(String, Option<&str>)> {
        found.iter().map(|p| (p.id(), p.app.as_deref())).collect()
    }

    #[test]
    fn listed_programs_are_matched_with_what_winget_knows() {
        let known =
            "VideoLAN.VLC\r\nSpotify.Spotify\r\nJanDeDobbeleer.OhMyPosh\r\nMozilla.Firefox\r\n";
        let found = from_lists(LISTED, Some(known));
        assert_eq!(
            told(&found),
            [
                ("registry:VLC media player".to_string(), Some("vlc")),
                (
                    "registry:{2474B373-802E-44B6-B098-DAE132586581}_is1".into(),
                    Some("izlek")
                ),
                ("registry:{B2}".into(), None),
                (
                    "appx:SpotifyAB.SpotifyMusic_1.2.0.0_x64__zpdnekdrzrea0".into(),
                    Some("spotify")
                ),
                // Listede karşılığı bulunamadı ama winget kurulu diyor.
                ("winget:Mozilla.Firefox".into(), Some("firefox")),
            ]
        );
    }

    /// winget yoksa ya da yanıt vermediyse adına bakılır.
    #[test]
    fn names_are_enough_without_winget() {
        let found = from_lists(LISTED, None);
        assert_eq!(found[0].app.as_deref(), Some("vlc"));
        assert_eq!(found[1].app.as_deref(), Some("izlek"));
        assert_eq!(found[3].app.as_deref(), Some("spotify"));
        assert_eq!(found.len(), 4);
        let other = from_lists("R\tx\tZoomIt v9\r\nR\ty\tVLC\r\n", None);
        assert_eq!(other[0].app, None, "adı yalnızca benziyor");
        assert_eq!(other[1].app.as_deref(), Some("vlc"));
    }

    #[test]
    fn an_underscore_in_the_name_is_a_space() {
        let found = from_lists("R\t{41C5}_is1\tVeri_Ufku version 0.1.0\r\n", None);
        assert_eq!(found[0].app.as_deref(), Some("veri-ufku"));
    }

    /// Terminal'in Başlat menüsündeki adı "Terminal"; winget'inkiyle iki satır
    /// olurdu.
    #[test]
    fn a_store_app_is_known_by_its_package() {
        let listed = "A\tMicrosoft.WindowsTerminal_1.23.0.0_x64__8wekyb3d8bbwe\tTerminal\r\n";
        let found = from_lists(listed, Some("Microsoft.WindowsTerminal\r\n"));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].app.as_deref(), Some("windows-terminal"));
    }

    /// Edge'i Windows kaldırtmaz.
    #[test]
    fn edge_is_a_part_of_windows() {
        let found = from_lists("R\t{E1}\tMicrosoft Edge\r\n", None);
        assert!(found.is_empty(), "{found:?}");
    }
}
