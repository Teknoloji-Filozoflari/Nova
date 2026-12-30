//! Kurmanın ve kaldırmanın adımları.
//!
//! Önce dağıtımın kendi paketi seçilir; yoksa Ubuntu'nun snap'i, o da yoksa
//! Flathub. Flathub'dan bu hesaba kurulur: yönetici parolası istemez, sistemi
//! değiştirmez. Dağıtımına uygun paketi olmayan ama AppImage yayımlayan
//! uygulamayı Nova kendisi yerine koyar. Komutlar ekranda yazdığı gibi, kabuk olmadan çalışır.

use super::appimage::AppImage;
use super::download::Download;
use super::{Program, Source};
use crate::content::desktop::{DesktopApp, Release};
use crate::content::settings::View;
use crate::machine::System;
use crate::store::step::{Order, Step};
use crate::store::way::{plan, InstallHost};
use crate::store::{store_install_dir, CpuArch, InstallMethod};

const FLATHUB: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";

/// Uygulama bu makineye nereden ve hangi adımlarla kurulur? Nova'nın
/// kuramadığı uygulama için `None`.
pub fn install(app: &DesktopApp, host: &InstallHost) -> Option<(Source, Vec<Step>)> {
    let tools = &host.tools;
    match host.system {
        System::Android => return None,
        System::Windows => {
            if let Some(id) = app.winget.as_deref().filter(|_| tools.winget) {
                let argv = ["winget", "install", "-e", "--id", id, "-s", "winget"];
                return Some((Source::Winget, run(InstallMethod::Winget, &argv, host)));
            }
            return from_release(app, host);
        }
        System::MacOs => {
            let Some(cask) = &app.cask else {
                return from_release(app, host);
            };
            let step = in_view(&["brew", "install", "--cask", cask]);
            return Some((Source::Brew, vec![step]));
        }
        _ => {}
    }
    if let Some(package) = app.package(host.system) {
        if let Some(steps) = from_system(package.install(), host) {
            return Some(steps);
        }
    }
    if host.system == System::Ubuntu && tools.snap {
        if let Some(name) = &app.snap {
            let step = as_root(&["snap", "install", name], host);
            return Some((Source::Snap, vec![step]));
        }
    }
    if app.no_arm && host.arch == Some(CpuArch::Aarch64) {
        return None;
    }
    if let Some(id) = &app.flatpak {
        return from_flatpak(&["flathub", id], host);
    }
    from_release(app, host)
}

/// Dağıtımın deposundan ya da indirilmiş dosyadan kurar.
fn from_system(package: &str, host: &InstallHost) -> Option<(Source, Vec<Step>)> {
    use InstallMethod::{Apt, Dnf, Pacman};
    let tools = &host.tools;
    let file = package.contains(['/', '\\']);
    let (source, method, argv): (_, _, &[&str]) = if tools.apt {
        (Source::Apt, Apt, &["sudo", "apt", "install", "-y", package])
    } else if tools.dnf {
        (Source::Dnf, Dnf, &["sudo", "dnf", "install", "-y", package])
    } else if tools.pacman {
        let what = if file { "-U" } else { "-S" };
        let argv = &["sudo", "pacman", what, "--noconfirm", package];
        return Some((Source::Pacman, run(Pacman, argv, host)));
    } else {
        return None;
    };
    Some((source, run(method, argv, host)))
}

/// Flathub'daki uygulamayı ya da indirilmiş paketi kurar. İndirilen paket de
/// çalışma ortamını Flathub'dan alır.
fn from_flatpak(what: &[&str], host: &InstallHost) -> Option<(Source, Vec<Step>)> {
    let mut steps = match host.tools.flatpak {
        true => Vec::new(),
        false => from_system("flatpak", host)?.1,
    };
    // root'un kendi hesabına kurulan uygulama başkasının menüsüne gelmez.
    let (source, scope) = match host.root {
        true => (Source::SystemFlatpak, "--system"),
        false => (Source::Flatpak, "--user"),
    };
    let shop = ["remote-add", scope, "--if-not-exists", "flathub", FLATHUB];
    steps.push(order(&[&["flatpak"], &shop[..]].concat()));
    let app = [&["flatpak", "install", scope, "-y"], what].concat();
    // Yarıda kesilen Flatpak kurulumu ardında bir şey bırakmaz.
    steps.push(Step::Order(Order {
        cut: true,
        ..command(&app)
    }));
    Some((source, steps))
}

/// GitHub'daki sürüm sayfasından: indirir, doğrular, kurar, dosyayı siler.
fn from_release(app: &DesktopApp, host: &InstallHost) -> Option<(Source, Vec<Step>)> {
    let release = app.release.as_ref()?;
    let (file, ending) = file_for(release, host)?;
    let folder = store_install_dir()?.join(".indirilen");
    let to = folder.join(format!("{}.{ending}", app.id));
    let path = to.to_str()?;
    let steps = match ending {
        "exe" => vec![order(&[path])],
        "dmg" => {
            let disk = to.with_extension("disk");
            let disk = disk.to_str()?;
            let app = format!("{}.app", app.app.as_deref()?);
            let (from, home) = (format!("{disk}/{app}"), format!("/Applications/{app}"));
            vec![
                order(&[
                    "hdiutil",
                    "attach",
                    "-nobrowse",
                    "-readonly",
                    "-mountpoint",
                    disk,
                    path,
                ]),
                order(&["ditto", &from, &home]),
                Step::Order(Order {
                    tidies: true,
                    ..command(&["hdiutil", "detach", disk])
                }),
            ]
        }
        "flatpak" => from_flatpak(&[path], host)?.1,
        "AppImage" => vec![Step::Image(AppImage::here(&app.id)?, to.clone())],
        _ => from_system(path, host)?.1,
    };
    let fetch = Step::Fetch(Download {
        repo: release.repo.clone(),
        preview: release.preview.clone(),
        file: file.into(),
        to: to.clone(),
    });
    let steps = std::iter::once(fetch).chain(steps);
    Some((Source::Release, steps.chain([Step::Clear(to)]).collect()))
}

/// Bu makineye uyan dosya ve uzantısı.
fn file_for<'a>(release: &'a Release, host: &InstallHost) -> Option<(&'a str, &'static str)> {
    let tools = &host.tools;
    let dmg = match cfg!(target_arch = "aarch64") {
        true => &release.dmg_arm,
        false => &release.dmg_intel,
    };
    let fits = match host.system {
        System::Windows => return Some((release.exe.as_deref()?, "exe")),
        System::MacOs => return Some((dmg.as_deref()?, "dmg")),
        // openSUSE'nin rpm'i Fedora'nınki değildir.
        _ => [
            (tools.apt, &release.deb, "deb"),
            (tools.dnf, &release.rpm, "rpm"),
            (tools.pacman, &release.pacman, "pacman"),
            (true, &release.flatpak, "flatpak"),
            (runs_images(host), &release.appimage, "AppImage"),
        ],
    };
    let mut fits = fits.into_iter().filter(|(on, ..)| *on);
    fits.find_map(|(_, file, ending)| Some((file.as_deref()?, ending)))
}

/// AppImage burada açılır mı? Kitaplıkları başka yerde duran NixOS'ta ve
/// glibc'siz dağıtımlarda açılmaz. root'un hesabına kurulan uygulama da
/// başkasının menüsüne gelmez.
fn runs_images(host: &InstallHost) -> bool {
    !host.root
        && match host.system {
            System::NixOs => false,
            System::Linux => host.tools.glibc,
            _ => true,
        }
}

/// Kurulu uygulamayı, onu kuran yolla kaldırır. Adı komuta yazılamayacak
/// kadar garipse `None`.
pub fn removal(program: &Program, host: &InstallHost) -> Option<Vec<Step>> {
    let name = program.package.as_str();
    let word = |c: char| c.is_ascii_alphanumeric() || "._+-~@".contains(c);
    let safe = match program.source {
        Source::Folder => name.starts_with('/') && name.ends_with(".app"),
        // winget `/` ile başlayanı da seçenek sayar.
        Source::Registry => !name.starts_with(['-', '/']) && !name.contains(char::is_control),
        _ => !name.starts_with('-') && name.chars().all(word),
    };
    if !safe || name.is_empty() {
        return None;
    }
    Some(match program.source {
        Source::Apt | Source::Release => {
            let argv = ["sudo", "apt", "remove", "-y", name];
            run(InstallMethod::Apt, &argv, host)
        }
        Source::Dnf => {
            let argv = ["sudo", "dnf", "remove", "-y", name];
            run(InstallMethod::Dnf, &argv, host)
        }
        Source::Pacman => {
            let argv = ["sudo", "pacman", "-R", "--noconfirm", name];
            run(InstallMethod::Pacman, &argv, host)
        }
        Source::Zypper => {
            vec![as_root(
                &["zypper", "--non-interactive", "remove", name],
                host,
            )]
        }
        Source::Snap => vec![as_root(&["snap", "remove", name], host)],
        Source::Flatpak => vec![order(&["flatpak", "uninstall", "--user", "-y", name])],
        Source::SystemFlatpak => {
            vec![as_root(
                &["flatpak", "uninstall", "--system", "-y", name],
                host,
            )]
        }
        Source::Brew => vec![in_view(&["brew", "uninstall", "--cask", name])],
        // Silinmez, Çöp Kutusu'na taşınır.
        Source::Folder => vec![order(&[
            "osascript",
            "-e",
            "on run argv",
            "-e",
            "tell application \"Finder\" to delete (POSIX file (item 1 of argv) as alias)",
            "-e",
            "end run",
            name,
        ])],
        // Kaynağı yazılmazsa winget önce Microsoft Store'un koşullarını sorar.
        Source::Winget | Source::Registry => {
            let by: &[&str] = match program.source {
                Source::Winget => &["-e", "--id"],
                _ => &["--product-code"],
            };
            let argv = [&["winget", "uninstall"], by, &[name, "-s", "winget"]].concat();
            vec![in_view(&argv)]
        }
        Source::AppImage => vec![Step::DropImage(AppImage::here(name)?)],
        Source::Appx => {
            let command = format!("Remove-AppxPackage -Package {name}");
            vec![order(&["powershell", "-NoProfile", "-Command", &command])]
        }
    })
}

fn run(method: InstallMethod, argv: &[&str], host: &InstallHost) -> Vec<Step> {
    let steps = host.ready(vec![plan(method, argv)]);
    steps.into_iter().map(Step::Run).collect()
}

fn command(argv: &[&str]) -> Order {
    Order {
        argv: argv.iter().map(|word| word.to_string()).collect(),
        ..Order::default()
    }
}

fn order(argv: &[&str]) -> Step {
    Step::Order(command(argv))
}

/// Parola ya da başka bir şey sorabilen komut.
fn in_view(argv: &[&str]) -> Step {
    Step::Order(Order {
        view: Some(View::Ask),
        ..command(argv)
    })
}

fn as_root(argv: &[&str], host: &InstallHost) -> Step {
    let sudo = (!host.root).then_some("sudo");
    let argv = sudo.into_iter().chain(argv.iter().copied());
    Step::Order(Order {
        argv: argv.map(str::to_string).collect(),
        root: true,
        ..Order::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content;
    use crate::store::host::HostTools;

    fn host(system: System, tools: HostTools) -> InstallHost {
        InstallHost {
            tools,
            arch: system.is_linux().then_some(CpuArch::X86_64),
            ..InstallHost::elsewhere(system)
        }
    }

    fn debian() -> InstallHost {
        host(
            System::Debian,
            HostTools {
                apt: true,
                ..HostTools::default()
            },
        )
    }

    fn told(steps: &[Step]) -> Vec<String> {
        steps.iter().filter_map(Step::shown).collect()
    }

    fn ways(app: &str, host: &InstallHost) -> (Source, Vec<String>) {
        let (source, steps) = install(content::desktop().app(app).unwrap(), host).unwrap();
        (source, told(&steps))
    }

    fn program(source: Source, package: &str) -> Program {
        Program {
            name: "X".into(),
            source,
            package: package.into(),
            app: None,
        }
    }

    #[test]
    fn the_package_of_the_system_comes_first() {
        let expected = (Source::Apt, vec!["sudo apt install -y vlc".to_string()]);
        assert_eq!(ways("vlc", &debian()), expected);
        let root = InstallHost {
            root: true,
            old_lists: true,
            ..debian()
        };
        let commands = ["apt update", "apt install -y vlc"].map(String::from);
        assert_eq!(ways("vlc", &root).1, commands);
        let fedora = InstallHost::elsewhere(System::Fedora);
        assert_eq!(ways("vlc", &fedora).1, ["sudo dnf install -y vlc"]);
        let arch = InstallHost::elsewhere(System::Arch);
        assert_eq!(ways("vlc", &arch).1, ["sudo pacman -S --noconfirm vlc"]);
    }

    #[test]
    fn ubuntu_gets_the_snap_only_where_snap_works() {
        let ubuntu = InstallHost::elsewhere(System::Ubuntu);
        assert_eq!(ways("firefox", &ubuntu).1, ["sudo snap install firefox"]);
        assert_eq!(ways("firefox", &ubuntu).0, Source::Snap);
        // Linux Mint: Ubuntu'nun paketleri, snap yok.
        let tools = HostTools {
            apt: true,
            flatpak: true,
            ..HostTools::default()
        };
        let mint = host(System::Ubuntu, tools);
        assert_eq!(ways("firefox", &mint).0, Source::Flatpak);
    }

    #[test]
    fn the_rest_comes_from_flathub_without_a_password() {
        let with_flatpak = |root| {
            let mut host = debian();
            host.tools.flatpak = true;
            host.root = root;
            host
        };
        let (source, commands) = ways("spotify", &with_flatpak(false));
        assert_eq!(source, Source::Flatpak);
        assert_eq!(
            commands,
            [
                "flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo",
                "flatpak install --user -y flathub com.spotify.Client",
            ]
        );
        // flatpak yoksa önce o kurulur.
        let first = &ways("spotify", &debian()).1[0];
        assert_eq!(first, "sudo apt install -y flatpak");
        // root'un hesabına kurulan uygulamayı kimse açamaz.
        let (source, commands) = ways("spotify", &with_flatpak(true));
        assert_eq!(source, Source::SystemFlatpak);
        assert_eq!(
            commands[1],
            "flatpak install --system -y flathub com.spotify.Client"
        );
        // Flatpak da onu kuracak araç da yoksa Nova kuramaz.
        let bare = host(System::Linux, HostTools::default());
        assert_eq!(
            install(content::desktop().app("spotify").unwrap(), &bare),
            None
        );
    }

    #[test]
    fn apps_without_an_arm_build_are_not_offered_there() {
        let mut arm = debian();
        arm.tools.flatpak = true;
        arm.arch = Some(CpuArch::Aarch64);
        let app = |id| content::desktop().app(id).unwrap();
        assert_eq!(install(app("spotify"), &arm), None);
        assert_eq!(install(app("dilhane"), &arm), None);
        assert!(install(app("brave"), &arm).is_some());
        // Dağıtımın kendi paketi her işlemcide vardır.
        assert!(install(app("blender"), &arm).is_some());
    }

    #[test]
    fn mac_and_windows_use_their_own_managers() {
        let mac = InstallHost::elsewhere(System::MacOs);
        let (source, steps) = install(content::desktop().app("vlc").unwrap(), &mac).unwrap();
        assert_eq!(source, Source::Brew);
        assert_eq!(told(&steps), ["brew install --cask vlc"]);
        // Bazıları parola sorar.
        assert!(steps[0].needs_view());
        let windows = InstallHost::elsewhere(System::Windows);
        let command = "winget install -e --id VideoLAN.VLC -s winget";
        assert_eq!(
            ways("vlc", &windows),
            (Source::Winget, vec![command.into()])
        );
        let none = install(content::desktop().app("gparted").unwrap(), &windows);
        assert_eq!(none, None);
    }

    #[test]
    fn a_release_is_fetched_checked_and_given_to_the_package_manager() {
        let steps = |app, host: &InstallHost| {
            let (source, steps) = install(content::desktop().app(app).unwrap(), host).unwrap();
            assert_eq!(source, Source::Release);
            let Step::Fetch(download) = &steps[0] else {
                panic!("önce indirilir: {steps:?}")
            };
            let cleans = Step::Clear(download.to.clone());
            assert_eq!(steps.last(), Some(&cleans));
            (download.clone(), told(&steps))
        };
        let (download, commands) = steps("dilhane", &debian());
        assert_eq!(download.repo, "Teknoloji-Filozoflari/Dilhane");
        assert_eq!(download.file, "Dilhane-Debian-Ubuntu.deb");
        let file = download.to.to_str().unwrap();
        assert!(file.ends_with("dilhane.deb"), "{file}");
        let command = crate::command_line::join(["sudo", "apt", "install", "-y", file]);
        assert_eq!(commands, [command]);

        let (download, commands) = steps("dilhane", &InstallHost::elsewhere(System::Arch));
        assert!(download.to.ends_with("dilhane.pacman"));
        assert!(commands[0].starts_with("sudo pacman -U --noconfirm "));

        // İzlek'in Arch paketi yok; Flatpak'ı çalışma ortamını Flathub'dan alır.
        let mut arch = InstallHost::elsewhere(System::Arch);
        arch.tools.flatpak = true;
        let (_, commands) = steps("izlek", &arch);
        assert!(commands[0].starts_with("flatpak remote-add --user"));
        assert!(commands[1].starts_with("flatpak install --user -y "));

        let (download, commands) =
            steps("piksel-atolyesi", &InstallHost::elsewhere(System::Windows));
        assert!(download.to.ends_with("piksel-atolyesi.exe"));
        assert_eq!(commands.len(), 1);

        let (download, commands) = steps("izlek", &InstallHost::elsewhere(System::MacOs));
        assert!(download.to.ends_with("izlek.dmg"));
        assert!(commands[0].starts_with("hdiutil attach "));
        assert!(commands[1].ends_with("/Izlek.app /Applications/Izlek.app"));
        assert!(commands[2].starts_with("hdiutil detach "));
    }

    /// Dağıtımın paketi varsa o, yoksa AppImage kurulur.
    #[test]
    fn an_appimage_fills_the_gap_where_there_is_no_package() {
        let steps = |app: &str, host: &InstallHost| {
            let app = content::desktop().app(app).unwrap();
            install(app, host).map(|(source, steps)| {
                assert_eq!(source, Source::Release);
                steps
            })
        };
        let arch = InstallHost::elsewhere(System::Arch);
        for (app, file) in [
            ("piksel-nonogram", "Pixel_Nonograms-*-x86_64.AppImage"),
            ("veri-ufku", "Veri_Ufku-x86_64.AppImage"),
        ] {
            let steps = steps(app, &arch).unwrap();
            let [Step::Fetch(download), Step::Image(image, from), Step::Clear(rest)] = &steps[..]
            else {
                panic!("{steps:?}")
            };
            assert_eq!(download.file, file);
            assert_eq!([from, rest], [&download.to; 2]);
            assert_eq!(image.id, app);
            assert!(!steps.iter().any(Step::uses_sudo));
        }
        assert!(told(&steps("veri-ufku", &debian()).unwrap())[0].contains("apt install"));

        // NixOS'ta ve glibc'siz dağıtımda açılmaz; root'un menüsü yoktur.
        let mut linux = InstallHost::elsewhere(System::Linux);
        assert_eq!(steps("veri-ufku", &linux), None);
        linux.tools.glibc = true;
        assert!(steps("veri-ufku", &linux).is_some());
        assert_eq!(
            steps("veri-ufku", &InstallHost::elsewhere(System::NixOs)),
            None
        );
        let root = InstallHost {
            root: true,
            ..InstallHost::elsewhere(System::Arch)
        };
        assert_eq!(steps("veri-ufku", &root), None);
        let arm = InstallHost {
            arch: Some(CpuArch::Aarch64),
            ..arch
        };
        assert_eq!(steps("veri-ufku", &arm), None);
    }

    #[test]
    fn an_appimage_is_removed_by_nova() {
        let host = InstallHost::elsewhere(System::Arch);
        let steps = removal(&program(Source::AppImage, "veri-ufku"), &host).unwrap();
        assert!(matches!(&steps[..], [Step::DropImage(image)] if image.id == "veri-ufku"));
        assert_eq!(removal(&program(Source::AppImage, "../ev"), &host), None);
    }

    #[test]
    fn a_program_is_removed_the_way_it_came() {
        let here = InstallHost::elsewhere(System::Debian);
        let command = |source, package: &str| {
            let steps = removal(&program(source, package), &here).unwrap();
            told(&steps).join(" && ")
        };
        for (source, package, expected) in [
            (Source::Apt, "vlc", "sudo apt remove -y vlc"),
            (Source::Dnf, "vlc", "sudo dnf remove -y vlc"),
            (Source::Pacman, "vlc", "sudo pacman -R --noconfirm vlc"),
            (
                Source::Zypper,
                "vlc",
                "sudo zypper --non-interactive remove vlc",
            ),
            (Source::Snap, "firefox", "sudo snap remove firefox"),
            (
                Source::Flatpak,
                "org.x.Y",
                "flatpak uninstall --user -y org.x.Y",
            ),
            (
                Source::SystemFlatpak,
                "org.x.Y",
                "sudo flatpak uninstall --system -y org.x.Y",
            ),
            (Source::Brew, "vlc", "brew uninstall --cask vlc"),
            (
                Source::Winget,
                "VideoLAN.VLC",
                "winget uninstall -e --id VideoLAN.VLC -s winget",
            ),
            (
                Source::Registry,
                "{A-1}",
                "winget uninstall --product-code {A-1} -s winget",
            ),
            (
                Source::Appx,
                "A.B_1.0_x64__c",
                "powershell -NoProfile -Command 'Remove-AppxPackage -Package A.B_1.0_x64__c'",
            ),
        ] {
            assert_eq!(command(source, package), expected, "{source:?}");
        }
        let trash = command(Source::Folder, "/Applications/Bir Oyun.app");
        assert!(trash.starts_with("osascript ") && trash.ends_with("'/Applications/Bir Oyun.app'"));
        let root = InstallHost {
            root: true,
            ..here.clone()
        };
        let steps = removal(&program(Source::Snap, "firefox"), &root).unwrap();
        assert_eq!(told(&steps), ["snap remove firefox"]);
    }

    /// Adlar bilgisayardaki dosyalardan okunur; seçenek ya da komut gibi
    /// okunabilecek olanla iş yapılmaz.
    #[test]
    fn a_strange_name_is_never_put_in_a_command() {
        let here = InstallHost::elsewhere(System::Debian);
        for (source, package) in [
            (Source::Apt, "-o=x"),
            (Source::Flatpak, ""),
            (Source::Snap, "a b"),
            (Source::Registry, "/all"),
            (Source::Registry, "--all"),
            (Source::Appx, "x;Remove-Item"),
            (Source::Appx, "x'y"),
            (Source::Folder, "Oyun.app"),
        ] {
            assert_eq!(removal(&program(source, package), &here), None, "{package}");
        }
    }
}
