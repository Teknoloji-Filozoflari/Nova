//! Linux: menüdeki dosyalar (`.desktop`) ve onları getiren paketler.

use super::{appimage, Program, Source};
use crate::content;
use crate::content::desktop::DesktopApp;
use crate::machine::System;
use crate::settings::Eyes;

const MENU: &str = "/usr/share/applications";
const FLATPAK: &str = "flatpak/exports/share/applications";
const SNAP: &str = "/var/lib/snapd/desktop/applications";

/// Sistemin kendi araçları bu kategorilerdedir.
const PARTS: [&str; 6] = [
    "Core",
    "Settings",
    "FileManager",
    "TerminalEmulator",
    "PackageManager",
    "Monitor",
];

/// Menüdeki dosyanın gerekenleri.
#[derive(Default)]
struct Entry {
    name: String,
    /// Terminalde açılır ya da menüde görünmez.
    skipped: bool,
    /// Masaüstünün parçası.
    part: bool,
    flatpak: Option<String>,
    snap: Option<String>,
}

pub(super) fn programs(eyes: &dyn Eyes, system: System, language: &str) -> Vec<Program> {
    let mut found = Vec::new();
    for (text, id) in appimage::installed(eyes) {
        let mut entry = parse(&text, language);
        if entry.name.is_empty() {
            entry.name = id.clone();
        }
        found.push((listed(|app| app.id == id), entry, Source::AppImage, id));
    }
    let home = eyes.env("HOME").unwrap_or_default();
    let flatpaks = [
        (format!("/var/lib/{FLATPAK}"), Source::SystemFlatpak),
        (format!("{home}/.local/share/{FLATPAK}"), Source::Flatpak),
    ];
    for (folder, source) in flatpaks {
        for (_, entry) in entries(eyes, &folder, language) {
            let app = |id: &str| listed(|app| app.is_flatpak(id));
            found.extend(
                entry
                    .flatpak
                    .clone()
                    .map(|id| (app(&id), entry, source, id)),
            );
        }
    }
    for (_, entry) in entries(eyes, SNAP, language) {
        let app = |name: &str| listed(|app| app.snap.as_deref() == Some(name));
        found.extend(
            entry
                .snap
                .clone()
                .map(|name| (app(&name), entry, Source::Snap, name)),
        );
    }
    let (paths, entries): (Vec<_>, Vec<_>) = entries(eyes, MENU, language).into_iter().unzip();
    if let Some((source, owners)) = owners(eyes, system, &paths) {
        let mut packaged: Vec<_> = paths.iter().zip(entries).zip(owners).collect();
        // Paketin asıl uygulaması onun adını taşır: vlc.desktop, sonra
        // vlc-openbd.desktop.
        packaged.sort_by_key(|((path, _), owner)| {
            let file = path.rsplit('/').next().unwrap_or_default();
            let stem = file.strip_suffix(".desktop").unwrap_or(file);
            owner.as_deref() != Some(stem)
        });
        for ((_, entry), owner) in packaged {
            let app = |name: &str| listed(|app| app.is_package(name));
            found.extend(owner.map(|name| (app(&name), entry, source, name)));
        }
    }
    let mut programs: Vec<Program> = Vec::new();
    for (app, entry, source, package) in found {
        let known = |program: &Program| program.source == source && program.package == package;
        if entry.part && app.is_none() || programs.iter().any(known) {
            continue;
        }
        programs.push(Program {
            name: entry.name,
            source,
            package,
            app,
        });
    }
    programs
}

fn listed(is_it: impl Fn(&DesktopApp) -> bool) -> Option<String> {
    let mut apps = content::desktop().apps().iter();
    apps.find(|app| is_it(app)).map(|app| app.id.clone())
}

/// Klasördeki, menüde görünen dosyalar.
fn entries(eyes: &dyn Eyes, folder: &str, language: &str) -> Vec<(String, Entry)> {
    let mut names = eyes.names(folder);
    names.retain(|name| name.ends_with(".desktop"));
    names.sort();
    let paths = names.into_iter().map(|name| format!("{folder}/{name}"));
    paths
        .filter_map(|path| {
            let entry = parse(&eyes.read(&path)?, language);
            (!entry.skipped && !entry.name.is_empty()).then_some((path, entry))
        })
        .collect()
}

fn parse(text: &str, language: &str) -> Entry {
    let mut entry = Entry::default();
    let mut own_name = None;
    let lines = text
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]");
    // Sonraki bölümler sağ tık menüsünündür.
    for line in lines.skip(1).take_while(|line| !line.starts_with('[')) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "Name" => entry.name = value.into(),
            "Type" => entry.skipped |= value != "Application",
            "NoDisplay" | "Hidden" | "Terminal" => entry.skipped |= value == "true",
            "Categories" => entry.part = value.split(';').any(|one| PARTS.contains(&one)),
            "X-Flatpak" => entry.flatpak = Some(value.into()),
            "X-SnapInstanceName" => entry.snap = Some(value.into()),
            _ if key.strip_prefix("Name[") == Some(&format!("{language}]")) => {
                own_name = Some(value.to_string());
            }
            _ => {}
        }
    }
    entry.name = own_name.unwrap_or(entry.name);
    entry
}

/// Dosyaları getiren paketler, aynı sırayla; paketi olmayanınki yoktur.
fn owners(
    eyes: &dyn Eyes,
    system: System,
    paths: &[String],
) -> Option<(Source, Vec<Option<String>>)> {
    if paths.is_empty() {
        return None;
    }
    let ask = |question: &[&str], paths: &[String]| {
        let paths = paths.iter().map(String::as_str);
        let argv: Vec<&str> = question.iter().copied().chain(paths).collect();
        eyes.run(&argv).map(|(_, text)| text)
    };
    // Arch'ta da dpkg kurulu olabilir; önce dağıtımın kendi aracı.
    let is_here = |tool, families: &[System]| {
        eyes.has(tool) && (families.contains(&system) || system == System::Linux)
    };
    if is_here("dpkg", &[System::Debian, System::Ubuntu]) {
        let text = ask(&["dpkg", "-S"], paths)?;
        let owner = |path: &String| {
            let mut lines = text.lines().filter_map(|line| line.split_once(": "));
            let (owners, _) =
                lines.find(|(owners, file)| file == path && !owners.starts_with("diversion"))?;
            let first = owners.split(", ").next()?;
            Some(first.split(':').next()?.to_string())
        };
        return Some((Source::Apt, paths.iter().map(owner).collect()));
    }
    if is_here("rpm", &[System::Fedora, System::OpenSuse]) {
        let source = match system {
            System::OpenSuse => Source::Zypper,
            _ => Source::Dnf,
        };
        let question = ["rpm", "-qf", "--qf", "%{NAME}\\n"];
        // Paketi olmayan dosyanın satırı adıyla başlayan bir cümledir.
        let name = |line: &str| (!line.contains(' ')).then(|| line.to_string());
        let text = ask(&question, paths)?;
        let mut owners: Vec<_> = text.lines().map(name).collect();
        if owners.len() != paths.len() {
            // Bir dosya iki paketin olabilir; o zaman satırlar kayar.
            let one = |path: &String| {
                let text = ask(&question, std::slice::from_ref(path))?;
                name(text.lines().next()?)
            };
            owners = paths.iter().map(one).collect();
        }
        return Some((source, owners));
    }
    if is_here("pacman", &[System::Arch]) {
        let text = ask(&["pacman", "-Qo"], paths)?;
        let owner = |path: &String| {
            let mut lines = text
                .lines()
                .filter_map(|line| line.split_once(" is owned by "));
            let (_, owner) = lines.find(|(file, _)| file == path)?;
            Some(owner.split(' ').next()?.to_string())
        };
        return Some((Source::Pacman, paths.iter().map(owner).collect()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::programs;
    use crate::settings::eyes::fake::Fake;

    const VLC: &str = "[Desktop Entry]\nType=Application\nName=VLC media player\nName[tr]=VLC ortam oynatıcısı\nCategories=AudioVideo;Player;\n[Desktop Action new]\nName=Yeni\n";
    const SETTINGS: &str =
        "[Desktop Entry]\nType=Application\nName=Settings\nCategories=GNOME;GTK;Settings;\n";
    const FILES: &str =
        "[Desktop Entry]\nType=Application\nName=Files\nCategories=GNOME;GTK;System;FileManager;\n";
    const BOXES: &str =
        "[Desktop Entry]\nType=Application\nName=VirtualBox\nCategories=Emulator;System;\n";
    const HIDDEN: &str = "[Desktop Entry]\nType=Application\nName=Yardımcı\nNoDisplay=true\n";
    const HTOP: &str = "[Desktop Entry]\nType=Application\nName=Htop\nTerminal=true\n";
    const ALACRITTY: &str =
        "[Desktop Entry]\nType=Application\nName=Alacritty\nCategories=System;TerminalEmulator;\n";
    const OFFICE: &str =
        "[Desktop Entry]\nType=Application\nName=LibreOffice\nCategories=Office;\n";
    const SPOTIFY: &str = "[Desktop Entry]\nType=Application\nName=Spotify\nX-Flatpak=com.spotify.Client\nCategories=Audio;\n";
    const FIREFOX: &str =
        "[Desktop Entry]\nType=Application\nName=Firefox\nX-SnapInstanceName=firefox\n";

    const SHARE: &str = "/usr/share/applications";

    /// Nova'nın bu hesaba koyduğu AppImage, menü dosyasındaki işaretinden
    /// tanınır.
    #[test]
    fn an_appimage_is_found_in_the_own_menu() {
        let eyes = Fake {
            env: vec![("HOME", "/home/ayse")],
            folders: vec![(
                "/home/ayse/.local/share/applications",
                &["nova-veri-ufku.desktop", "nova-eski.desktop"],
            )],
            files: vec![
                (
                    "/home/ayse/.local/share/applications/nova-veri-ufku.desktop",
                    "[Desktop Entry]\nType=Application\nName=Veri_Ufku\nX-Nova-App=veri-ufku\n",
                ),
                (
                    "/home/ayse/.local/share/applications/nova-eski.desktop",
                    "[Desktop Entry]\nType=Application\nX-Nova-App=eski\n",
                ),
            ],
            ..Fake::default()
        };
        let found = programs(&eyes, System::Arch, "tr");
        assert_eq!(
            names(&found),
            [("eski", "eski"), ("Veri_Ufku", "veri-ufku")]
        );
        assert_eq!(found[1].app.as_deref(), Some("veri-ufku"));
        assert_eq!(found[1].source, Source::AppImage);
        // Listeden çıkmış uygulama da kaldırılabilir.
        assert_eq!(found[0].app, None);
    }

    fn names(found: &[Program]) -> Vec<(&str, &str)> {
        let pair = |program| {
            let Program { name, package, .. }: &Program = program;
            (name.as_str(), package.as_str())
        };
        found.iter().map(pair).collect()
    }

    fn debian() -> Fake {
        Fake {
            folders: vec![
                (
                    SHARE,
                    &[
                        "vlc.desktop",
                        "vlc-openbd.desktop",
                        "org.gnome.Settings.desktop",
                        "org.gnome.Nautilus.desktop",
                        "virtualbox.desktop",
                        "gizli.desktop",
                        "htop.desktop",
                        "Alacritty.desktop",
                        "libreoffice-startcenter.desktop",
                        "elle.desktop",
                        "mimeinfo.cache",
                    ],
                ),
                (
                    "/var/lib/flatpak/exports/share/applications",
                    &["com.spotify.Client.desktop"],
                ),
                (
                    "/var/lib/snapd/desktop/applications",
                    &["firefox_firefox.desktop"],
                ),
            ],
            files: vec![
                ("/usr/share/applications/vlc.desktop", VLC),
                ("/usr/share/applications/vlc-openbd.desktop", VLC),
                ("/usr/share/applications/org.gnome.Settings.desktop", SETTINGS),
                ("/usr/share/applications/org.gnome.Nautilus.desktop", FILES),
                ("/usr/share/applications/virtualbox.desktop", BOXES),
                ("/usr/share/applications/gizli.desktop", HIDDEN),
                ("/usr/share/applications/htop.desktop", HTOP),
                ("/usr/share/applications/Alacritty.desktop", ALACRITTY),
                ("/usr/share/applications/libreoffice-startcenter.desktop", OFFICE),
                ("/usr/share/applications/elle.desktop", BOXES),
                (
                    "/var/lib/flatpak/exports/share/applications/com.spotify.Client.desktop",
                    SPOTIFY,
                ),
                (
                    "/var/lib/snapd/desktop/applications/firefox_firefox.desktop",
                    FIREFOX,
                ),
            ],
            answers: vec![(
                "dpkg -S /usr/share/applications/Alacritty.desktop /usr/share/applications/elle.desktop /usr/share/applications/libreoffice-startcenter.desktop /usr/share/applications/org.gnome.Nautilus.desktop /usr/share/applications/org.gnome.Settings.desktop /usr/share/applications/virtualbox.desktop /usr/share/applications/vlc-openbd.desktop /usr/share/applications/vlc.desktop",
                1,
                "alacritty: /usr/share/applications/Alacritty.desktop\n\
                 dpkg-query: no path found matching pattern /usr/share/applications/elle.desktop\n\
                 libreoffice-common: /usr/share/applications/libreoffice-startcenter.desktop\n\
                 nautilus: /usr/share/applications/org.gnome.Nautilus.desktop\n\
                 gnome-control-center: /usr/share/applications/org.gnome.Settings.desktop\n\
                 diversion by x from: /usr/share/applications/virtualbox.desktop\n\
                 virtualbox-7.1: /usr/share/applications/virtualbox.desktop\n\
                 vlc:amd64: /usr/share/applications/vlc-openbd.desktop\n\
                 vlc:amd64: /usr/share/applications/vlc.desktop\n",
            )],
            programs: &["dpkg"],
            env: vec![("HOME", "/home/ayse")],
            ..Fake::default()
        }
    }

    #[test]
    fn programs_in_the_menu_are_found_with_their_packages() {
        let found = programs(&debian(), System::Debian, "tr");
        assert_eq!(
            names(&found),
            [
                ("Alacritty", "alacritty"),
                ("Firefox", "firefox"),
                ("LibreOffice", "libreoffice-common"),
                ("Spotify", "com.spotify.Client"),
                ("VirtualBox", "virtualbox-7.1"),
                ("VLC ortam oynatıcısı", "vlc"),
            ]
        );
        let sources: Vec<Source> = found.iter().map(|program| program.source).collect();
        use Source::{Apt, Snap, SystemFlatpak};
        assert_eq!(sources, [Apt, Snap, Apt, SystemFlatpak, Apt, Apt]);
        let ours: Vec<&str> = found.iter().filter_map(|p| p.app.as_deref()).collect();
        assert_eq!(
            ours,
            ["alacritty", "firefox", "libreoffice", "spotify", "vlc"]
        );
    }

    #[test]
    fn rpm_answers_in_the_order_it_was_asked() {
        let ask = "rpm -qf --qf %{NAME}\\n /usr/share/applications/a.desktop /usr/share/applications/libreoffice-startcenter.desktop /usr/share/applications/vlc.desktop";
        let fedora = |answers| Fake {
            folders: vec![(
                SHARE,
                &[
                    "a.desktop",
                    "libreoffice-startcenter.desktop",
                    "vlc.desktop",
                ],
            )],
            files: vec![
                ("/usr/share/applications/a.desktop", BOXES),
                (
                    "/usr/share/applications/libreoffice-startcenter.desktop",
                    OFFICE,
                ),
                ("/usr/share/applications/vlc.desktop", VLC),
            ],
            answers,
            programs: &["rpm"],
            ..Fake::default()
        };
        let one_by_one = "file /usr/share/applications/a.desktop is not owned by any package\nlibreoffice-core\nvlc\n";
        let found = programs(&fedora(vec![(ask, 1, one_by_one)]), System::Fedora, "en");
        let expected = [
            ("LibreOffice", "libreoffice-core"),
            ("VLC media player", "vlc"),
        ];
        assert_eq!(names(&found), expected);
        assert_eq!(found[0].source, Source::Dnf);
        assert_eq!(found[0].app.as_deref(), Some("libreoffice"));

        // Bir dosya iki paketindeyse satırlar kayar; tek tek sorulur.
        let shifted = "a\nb\nlibreoffice-core\nvlc\n";
        let found = programs(
            &fedora(vec![
                (ask, 0, shifted),
                (
                    "rpm -qf --qf %{NAME}\\n /usr/share/applications/vlc.desktop",
                    0,
                    "vlc\n",
                ),
            ]),
            System::Fedora,
            "en",
        );
        assert_eq!(names(&found), [("VLC media player", "vlc")]);
    }

    #[test]
    fn pacman_says_who_owns_a_file() {
        let arch = Fake {
            folders: vec![(SHARE, &["vlc.desktop"])],
            files: vec![("/usr/share/applications/vlc.desktop", VLC)],
            answers: vec![(
                "pacman -Qo /usr/share/applications/vlc.desktop",
                0,
                "/usr/share/applications/vlc.desktop is owned by vlc 3.0.21-1\n",
            )],
            programs: &["dpkg", "rpm", "pacman"],
            ..Fake::default()
        };
        let found = programs(&arch, System::Arch, "en");
        assert_eq!(names(&found), [("VLC media player", "vlc")]);
        assert_eq!(found[0].source, Source::Pacman);
    }

    /// Kendi hesabına kurulan Flatpak parola istemez, yolu da başkadır.
    #[test]
    fn a_flatpak_of_this_account_is_told_apart() {
        let home = Fake {
            folders: vec![(
                "/home/ayse/.local/share/flatpak/exports/share/applications",
                &["com.spotify.Client.desktop"],
            )],
            files: vec![(
                "/home/ayse/.local/share/flatpak/exports/share/applications/com.spotify.Client.desktop",
                SPOTIFY,
            )],
            env: vec![("HOME", "/home/ayse")],
            ..Fake::default()
        };
        let found = programs(&home, System::Linux, "tr");
        assert_eq!(found[0].source, Source::Flatpak);
        assert_eq!(found[0].app.as_deref(), Some("spotify"));
    }
}
