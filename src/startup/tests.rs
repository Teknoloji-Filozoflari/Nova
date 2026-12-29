use super::autostart::Autostart;
use super::*;
use crate::settings::eyes::fake::Fake;
use std::fs;

const HOME: (&str, &str) = ("HOME", "/home/ayse");

fn names(list: &[Starter]) -> Vec<(&str, bool)> {
    list.iter().map(|one| (one.name.as_str(), one.on)).collect()
}

fn argv(step: &Step) -> String {
    match step {
        Step::Order(order) => order.argv.join(" "),
        other => panic!("{other:?}"),
    }
}

// ---------------------------------------------------------------- Masaüstü

/// Klasörlerdeki dosyalar.
fn desktop(files: &[(&'static str, &'static str)], session: &'static str) -> Fake {
    let mut fake = Fake {
        env: vec![HOME, ("XDG_CURRENT_DESKTOP", session)],
        files: files.to_vec(),
        uid: 1000,
        ..Fake::default()
    };
    for folder in ["/home/ayse/.config/autostart", "/etc/xdg/autostart"] {
        let inside = files.iter().filter_map(|(path, _)| {
            let (dir, name) = path.rsplit_once('/')?;
            (dir == folder).then_some(name)
        });
        fake.folders
            .push((folder, inside.collect::<Vec<_>>().leak()));
    }
    fake
}

const DISCORD: &str =
    "[Desktop Entry]\nType=Application\nName=Discord\nExec=/usr/bin/discord --start-minimized\n";

#[test]
fn programs_come_from_both_folders_and_the_users_file_wins() {
    let fake = desktop(
        &[
            ("/home/ayse/.config/autostart/discord.desktop", DISCORD),
            (
                "/etc/xdg/autostart/blueman.desktop",
                "[Desktop Entry]\nType=Application\nName=Blueman Applet\nName[tr]=Bluetooth Simgesi\nExec=blueman-applet\n",
            ),
            (
                "/etc/xdg/autostart/print-applet.desktop",
                "[Desktop Entry]\nType=Application\nName=Print Queue Applet\nExec=system-config-printer-applet\n",
            ),
            (
                "/home/ayse/.config/autostart/print-applet.desktop",
                "[Desktop Entry]\nHidden=true\n",
            ),
        ],
        "XFCE",
    );
    let found = startup(&fake, System::Debian, "tr");
    assert_eq!(
        names(&found.programs),
        [
            ("Bluetooth Simgesi", true),
            ("Discord", true),
            ("Print Queue Applet", false)
        ]
    );
    assert_eq!(
        found.programs[1].about,
        "/usr/bin/discord --start-minimized"
    );
    assert!(!found.programs[1].needs_root());
    assert_eq!(
        found.programs[2].switch,
        Switch::Desktop {
            path: "/home/ayse/.config/autostart/print-applet.desktop".into(),
            from: Some("/etc/xdg/autostart/print-applet.desktop".into()),
        }
    );
    let ids: Vec<&str> = found.programs.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(
        ids,
        ["desktop:blueman", "desktop:discord", "desktop:print-applet"]
    );
}

#[test]
fn parts_of_the_desktop_and_other_desktops_are_left_out() {
    let file = |line: &str| -> &'static str {
        format!("[Desktop Entry]\nType=Application\nName=X\nExec=x\n{line}\n").leak()
    };
    let cases = [
        ("NoDisplay=true", false),
        ("X-GNOME-Autostart-Phase=Initialization", false),
        ("X-KDE-autostart-phase=1", false),
        ("OnlyShowIn=KDE;", false),
        ("OnlyShowIn=ubuntu;GNOME;", true),
        ("NotShowIn=GNOME;", false),
        ("NotShowIn=KDE;", true),
        ("TryExec=yok-boyle", false),
        ("TryExec=var", true),
        ("Type=Link", false),
        ("Comment=a", true),
    ];
    for (line, seen) in cases {
        let mut fake = desktop(
            &[("/etc/xdg/autostart/x.desktop", file(line))],
            "ubuntu:GNOME",
        );
        fake.programs = &["var"];
        let found = startup(&fake, System::Ubuntu, "tr");
        assert_eq!(found.programs.len(), usize::from(seen), "{line}");
    }
    // Kullanıcının kendi koyduğu dosya menüde görünmese de onundur.
    let own = "/home/ayse/.config/autostart/x.desktop";
    let fake = desktop(&[(own, file("NoDisplay=true"))], "GNOME");
    assert_eq!(startup(&fake, System::Ubuntu, "tr").programs.len(), 1);
}

#[test]
fn gnomes_own_switch_only_counts_where_it_is_read() {
    let file = "[Desktop Entry]\nType=Application\nName=Steam\nExec=steam\nX-GNOME-Autostart-enabled=false\n";
    for (session, on) in [("GNOME", false), ("X-Cinnamon", false), ("KDE", true)] {
        let fake = desktop(&[("/home/ayse/.config/autostart/s.desktop", file)], session);
        let found = startup(&fake, System::Fedora, "tr");
        assert_eq!(names(&found.programs), [("Steam", on)], "{session}");
    }
}

#[test]
fn the_config_folders_can_be_elsewhere() {
    let mut fake = desktop(&[], "");
    fake.env = vec![
        HOME,
        ("XDG_CONFIG_HOME", "/veri/ayar"),
        ("XDG_CONFIG_DIRS", "/etc/xdg/xdg-ubuntu:/etc/xdg"),
    ];
    fake.folders = vec![
        ("/veri/ayar/autostart", &["a.desktop"]),
        ("/etc/xdg/xdg-ubuntu/autostart", &["b.desktop"]),
        ("/etc/xdg/autostart", &["b.desktop", "not.txt"]),
    ];
    fake.files = vec![
        ("/veri/ayar/autostart/a.desktop", DISCORD),
        (
            "/etc/xdg/xdg-ubuntu/autostart/b.desktop",
            "[Desktop Entry]\nName=Ilk\nExec=b\n",
        ),
        (
            "/etc/xdg/autostart/b.desktop",
            "[Desktop Entry]\nName=Son\nExec=b\n",
        ),
        ("/etc/xdg/autostart/not.txt", DISCORD),
    ];
    let found = startup(&fake, System::Ubuntu, "tr");
    assert_eq!(names(&found.programs), [("Discord", true), ("Ilk", true)]);
}

#[test]
fn turning_off_writes_a_closed_copy_and_turning_on_opens_it() {
    let dir = std::env::temp_dir().join(format!("nova-autostart-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let system = dir.join("sistem.desktop");
    let text = "# not\n[Desktop Entry]\nName=A\nHidden=false\nExec=a\n\n[Desktop Action Yeni]\nName=B\nExec=a -b\n";
    fs::write(&system, text).unwrap();
    let own = dir.join("ayar/autostart/a.desktop");
    let turn = |on| {
        let job = Autostart {
            path: own.display().to_string(),
            from: Some(system.display().to_string()),
            on,
        };
        job.write().unwrap();
        fs::read_to_string(&own).unwrap()
    };
    let off = "# not\n[Desktop Entry]\nName=A\nExec=a\nHidden=true\nX-GNOME-Autostart-enabled=false\n\n[Desktop Action Yeni]\nName=B\nExec=a -b\n";
    assert_eq!(turn(false), off);
    assert_eq!(turn(false), off, "ikinci kez aynısı");
    let on = off
        .replace("Hidden=true", "Hidden=false")
        .replace("enabled=false", "enabled=true");
    assert_eq!(turn(true), on);
    assert_eq!(fs::read_to_string(&system).unwrap(), text);
    // Klasörde başka bir şey kalmaz.
    assert_eq!(fs::read_dir(own.parent().unwrap()).unwrap().count(), 1);

    // Yalnızca "kapalı" yazan dosya açılınca içi sistemden gelir.
    fs::write(&own, "[Desktop Entry]\nHidden=true\n").unwrap();
    assert!(turn(true).contains("Exec=a\n"));

    // Menüdeki dosyaya bağsa menü değişmez.
    #[cfg(unix)]
    {
        fs::remove_file(&own).unwrap();
        std::os::unix::fs::symlink(&system, &own).unwrap();
        assert!(turn(false).contains("Hidden=true"));
        assert_eq!(fs::read_to_string(&system).unwrap(), text);
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_program_that_is_gone_is_not_invented() {
    let job = Autostart {
        path: "/yok/boyle/bir.desktop".into(),
        from: None,
        on: false,
    };
    assert!(job.write().is_err());
}

#[test]
fn nova_opened_as_root_does_not_touch_the_programs_of_root() {
    let mut fake = desktop(&[("/etc/xdg/autostart/d.desktop", DISCORD)], "XFCE");
    assert_eq!(startup(&fake, System::Debian, "tr").programs.len(), 1);
    fake.uid = 0;
    assert!(startup(&fake, System::Debian, "tr").programs.is_empty());
}

// ---------------------------------------------------------------- Servisler

const LIST: &str = "systemctl list-unit-files --type=service,socket,path --state=enabled,disabled --plain --no-legend --no-pager";
const SHOW: &str = "systemctl show --property=Id,Description,FragmentPath,ActiveState,DefaultDependencies,Before --no-pager -- ";

/// Servis: adı, dosyasının durduğu yer, durumu ve başka özellikleri.
fn shown(name: &str, folder: &str, active: &str, more: &str) -> String {
    let more = if more.is_empty() {
        "DefaultDependencies=yes\nBefore=multi-user.target shutdown.target".into()
    } else {
        more.to_string()
    };
    format!("Id={name}\nDescription={name} servisi\nFragmentPath={folder}/{name}\nActiveState={active}\n{more}\n\n")
}

fn server(listed: &str, asked: &str, shown: String) -> Fake {
    Fake {
        env: vec![HOME],
        programs: &["systemctl"],
        changed: vec![("/run/systemd/system", 1)],
        answers: vec![
            (LIST, 0, listed.to_string().leak()),
            (format!("{SHOW}{asked}").leak(), 0, shown.leak()),
        ],
        ..Fake::default()
    }
}

const LIB: &str = "/usr/lib/systemd/system";
const ETC: &str = "/etc/systemd/system";

#[test]
fn what_you_installed_stands_apart_from_the_parts_of_the_system() {
    let listed = "\
apache2.service disabled enabled
cron.service enabled enabled
docker.service enabled enabled
docker.socket enabled enabled
fail2ban.service enabled enabled
getty@.service enabled enabled
nginx.service enabled enabled
rsync.service disabled enabled
ssh.service enabled enabled
systemd-pstore.service enabled enabled
tailscaled.service enabled enabled
unattended-upgrades.service enabled enabled
yeni-paket.service enabled enabled
";
    let asked = "apache2.service docker.service docker.socket fail2ban.service nginx.service rsync.service yeni-paket.service";
    let shown = [
        shown("apache2.service", LIB, "inactive", ""),
        shown("docker.service", LIB, "active", ""),
        shown("docker.socket", LIB, "active", ""),
        shown("fail2ban.service", LIB, "failed", ""),
        shown("nginx.service", LIB, "active", ""),
        shown("rsync.service", LIB, "inactive", ""),
        shown("yeni-paket.service", LIB, "active", ""),
    ]
    .concat();
    let found = startup(&server(listed, asked, shown), System::Debian, "tr");
    let services: Vec<_> = found
        .services
        .iter()
        .map(|one| (one.name.as_str(), one.on, one.state.unwrap(), &*one.about))
        .collect();
    assert_eq!(
        services,
        [
            ("apache2", false, State::Stopped, "web sunucusu"),
            (
                "docker",
                true,
                State::Running,
                "kaplarda çalışan uygulamalar"
            ),
            (
                "fail2ban",
                true,
                State::Failed,
                "parola deneyenleri engeller"
            ),
            ("nginx", true, State::Running, "web sunucusu"),
        ]
    );
    // Tanınmayan servis sistemin sayılır; kapalı olanı sayılmaz.
    assert_eq!(
        found.parts,
        [
            "cron",
            "getty",
            "ssh",
            "systemd-pstore",
            "tailscaled",
            "unattended-upgrades",
            "yeni-paket"
        ]
    );
}

#[test]
fn a_service_goes_off_together_with_its_socket() {
    let listed = "docker.service enabled enabled\ndocker.socket enabled enabled\n";
    let both = [
        shown("docker.service", LIB, "active", ""),
        shown("docker.socket", LIB, "active", ""),
    ];
    let fake = server(listed, "docker.service docker.socket", both.concat());
    let found = startup(&fake, System::Debian, "tr");
    let docker = &found.services[0];
    assert!(docker.needs_root() && docker.is_service());
    assert_eq!(
        argv(&docker.step(false, true)),
        "sudo systemctl disable docker.service docker.socket"
    );
    assert_eq!(
        argv(&docker.step(true, false)),
        "systemctl enable docker.service"
    );

    // Servisi kapalı, soketi açık: yine de başlar.
    let listed = "docker.service disabled disabled\ndocker.socket enabled enabled\n";
    let both = [
        shown("docker.service", LIB, "inactive", ""),
        shown("docker.socket", LIB, "active", ""),
    ];
    let fake = server(listed, "docker.service docker.socket", both.concat());
    let found = startup(&fake, System::Fedora, "tr");
    let docker = &found.services[0];
    assert_eq!((docker.on, docker.state), (true, Some(State::Waiting)));
    assert_eq!(
        argv(&docker.step(false, true)),
        "sudo systemctl disable docker.socket"
    );
}

#[test]
fn a_service_that_only_has_a_socket_is_seen() {
    let listed = "cockpit.socket disabled disabled\n";
    let shown = shown("cockpit.socket", LIB, "inactive", "");
    let found = startup(
        &server(listed, "cockpit.socket", shown),
        System::Fedora,
        "en",
    );
    let cockpit = &found.services[0];
    assert_eq!(names(&found.services), [("cockpit", false)]);
    assert_eq!(cockpit.state, Some(State::Stopped));
    assert_eq!(cockpit.about, "manage the server from a browser");
    assert_eq!(
        argv(&cockpit.step(true, true)),
        "sudo systemctl enable cockpit.socket"
    );
}

#[test]
fn a_service_written_by_hand_is_yours_unless_the_system_leans_on_it() {
    let early = "DefaultDependencies=no\nBefore=sysinit.target";
    let network = "DefaultDependencies=yes\nBefore=network.target shutdown.target";
    for (name, more, yours) in [
        ("bot.service", "", true),
        ("bot.service", early, false),
        ("bot.service", network, false),
        ("cloudflared.service", "", false),
        ("wg-quick@ev.service", "", false),
    ] {
        let listed: &str = format!("{name} enabled enabled\n").leak();
        let shown = shown(name, ETC, "active", more);
        let found = startup(&server(listed, name, shown), System::Debian, "tr");
        assert_eq!(found.services.len(), usize::from(yours), "{name} {more}");
        assert_eq!(found.parts.len(), usize::from(!yours), "{name} {more}");
        if yours {
            assert_eq!(found.services[0].about, "bot.service servisi");
        }
    }
}

#[test]
fn there_are_no_services_without_systemd() {
    let mut fake = server(
        "nginx.service enabled enabled\n",
        "nginx.service",
        String::new(),
    );
    fake.changed.clear();
    assert_eq!(startup(&fake, System::Debian, "tr"), Startup::default());
    assert_eq!(startup(&fake, System::Android, "tr"), Startup::default());
}

// ---------------------------------------------------------------- Windows

#[test]
fn windows_programs_are_named_and_switched_like_the_task_manager() {
    let listed = "\
RU\tOneDrive\t02\tMicrosoft OneDrive\t\"C:\\Users\\ayse\\OneDrive.exe\" /background\r
RU\tcom.squirrel.slack.slack\t\t\tC:\\Users\\ayse\\slack\\Update.exe --processStart slack.exe\r
RU\tDiscord\t03\tUpdate\tC:\\Users\\ayse\\Discord\\Update.exe --processStart Discord.exe\r
RU\tMicrosoftEdgeAutoLaunch_0A1B\t02\tMicrosoft Edge\t\"C:\\Edge\\msedge.exe\" --no-startup-window\r
RM\tSecurityHealth\t02\tWindows Security notification icon\t%windir%\\system32\\SecurityHealthSystray.exe\r
R3\tCloneAgent\t06\tClone Agent\tC:\\Program Files (x86)\\Clone\\agent.exe\r
FU\tNotlar.lnk\t\tNotlar\tC:\\Notlar.exe\r
FM\tdesktop.ini\t\t\t\r
bozuk satır\r
";
    let fake = Fake {
        answers: vec![(super::windows::question().leak(), 0, listed)],
        ..Fake::default()
    };
    let found = startup(&fake, System::Windows, "tr");
    assert_eq!(
        names(&found.programs),
        [
            ("Clone Agent", true),
            ("Discord", false),
            ("Microsoft Edge", true),
            ("Microsoft OneDrive", true),
            ("Notlar", true),
            ("slack", true),
        ]
    );
    assert_eq!(found.guards, ["Windows Security notification icon"]);
    let approved = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved";
    let discord = &found.programs[1];
    assert_eq!(
        argv(&discord.step(true, false)),
        format!(
            "reg add HKCU\\{approved}\\Run /v Discord /t REG_BINARY /d 020000000000000000000000 /f"
        )
    );
    assert!(!discord.needs_root());
    let clone = &found.programs[0];
    assert!(clone.needs_root());
    assert_eq!(
        argv(&clone.step(false, true)),
        format!("reg add HKLM\\{approved}\\Run32 /v CloneAgent /t REG_BINARY /d 030000000000000000000000 /f")
    );
    let notes = &found.programs[4];
    assert_eq!(
        notes.switch,
        Switch::Registry {
            key: format!("HKCU\\{approved}\\StartupFolder"),
            name: "Notlar.lnk".into(),
        }
    );
}

#[test]
fn guards_are_known_by_whole_words() {
    for name in [
        "SecurityHealth",
        "ESET Security",
        "Malwarebytes Tray App",
        "com.crowdstrike.falcon",
    ] {
        assert!(is_guard(&[name]), "{name}");
    }
    for name in ["Preset Manager", "Resetter", "Discord", "Panda3D"] {
        assert!(!is_guard(&[name]), "{name}");
    }
}

// ---------------------------------------------------------------- macOS

#[test]
fn mac_agents_and_daemons_are_listed_without_apples() {
    let fake = Fake {
        env: vec![HOME],
        uid: 501,
        folders: vec![
            (
                "/home/ayse/Library/LaunchAgents",
                &["com.spotify.webhelper.plist", "homebrew.mxcl.postgresql@17.plist", ".DS_Store"],
            ),
            (
                "/Library/LaunchAgents",
                &["com.google.keystone.agent.plist", "com.apple.x.plist"],
            ),
            (
                "/Library/LaunchDaemons",
                &["com.docker.vmnetd.plist", "com.sophos.scan.plist", "com.tailscale.tailscaled.plist"],
            ),
        ],
        files: vec![(
            "/Library/LaunchAgents/com.google.keystone.agent.plist",
            "<plist><dict><key>Label</key>\n\t<string>com.google.keystone.user</string></dict></plist>",
        )],
        answers: vec![
            (
                "launchctl print-disabled gui/501",
                0,
                "\tdisabled services = {\n\t\t\"com.spotify.webhelper\" => disabled\n\t\t\"com.google.keystone.user\" => enabled\n\t}\n",
            ),
            (
                "launchctl print-disabled system",
                0,
                "\tdisabled services = {\n\t\t\"com.docker.vmnetd\" => true\n\t}\n",
            ),
        ],
        ..Fake::default()
    };
    let found = startup(&fake, System::MacOs, "tr");
    assert_eq!(
        names(&found.programs),
        [
            ("Docker Vmnetd", false),
            ("Google Keystone User", true),
            ("postgresql@17", true),
            ("Spotify Webhelper", false),
            ("Tailscale Tailscaled", true),
        ]
    );
    assert_eq!(found.guards, ["Sophos Scan"]);
    let [docker, google, _, spotify, _] = &found.programs[..] else {
        panic!()
    };
    assert_eq!(google.about, "com.google.keystone.user");
    assert_eq!(
        argv(&spotify.step(true, false)),
        "launchctl enable gui/501/com.spotify.webhelper"
    );
    assert!(docker.needs_root() && !spotify.needs_root());
    assert_eq!(
        argv(&docker.step(false, true)),
        "sudo launchctl disable system/com.docker.vmnetd"
    );
}
