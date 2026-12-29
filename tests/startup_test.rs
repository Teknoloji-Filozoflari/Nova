//! Açılışta başlayanların gerçek makinede okunması, kapatılması ve açılması.
//!
//! Makineye deneme kayıtları koyar; bu yüzden kendiliğinden çalışmaz. CI,
//! atılacak bir makinede çağırır:
//! `cargo test --test startup_test -- --ignored --nocapture`

use nova::machine::System;
use nova::settings::Here;
use nova::startup::{startup, Starter, Startup};
use nova::store::step::run;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::AtomicBool;

const SYSTEM: System = if cfg!(windows) {
    System::Windows
} else if cfg!(target_os = "macos") {
    System::MacOs
} else {
    System::Ubuntu
};

fn look() -> Startup {
    startup(&Here, SYSTEM, "tr")
}

fn find(name: &str) -> Starter {
    let found = look();
    let mut all = found.programs.iter().chain(&found.services);
    let starter = all.find(|one| one.name.to_lowercase() == name.to_lowercase());
    starter
        .cloned()
        .unwrap_or_else(|| panic!("{name}: {found:#?}"))
}

/// Kapatır ve açar; her seferinde makineye yeniden bakar.
fn turn_off_and_on(name: &str) {
    for on in [false, true, false] {
        let step = find(name).step(on, cfg!(unix));
        println!("{name} → {on}: {:?} {:?}", step.shown(), step.writes());
        let done = run(
            &step,
            &mut |line| println!("    {line}"),
            &AtomicBool::new(false),
        );
        assert!(done.is_ok(), "{name}: {done:?}");
        assert_eq!(find(name).on, on, "{name}");
    }
}

#[cfg(not(target_os = "macos"))]
fn order(words: &[&str]) {
    let done = Command::new(words[0]).args(&words[1..]).status();
    assert!(done.is_ok_and(|status| status.success()), "{words:?}");
}

#[cfg(unix)]
fn home() -> PathBuf {
    std::env::var_os("HOME").unwrap().into()
}

#[test]
#[ignore = "makineye deneme kayıtları koyar"]
#[cfg(target_os = "linux")]
fn programs_and_services_are_switched() {
    println!("{:#?}", look());
    let folder = home().join(".config/autostart");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("nova-deneme.desktop");
    let text = "[Desktop Entry]\nType=Application\nName=Nova Deneme\nExec=/bin/true\n";
    std::fs::write(&file, text).unwrap();
    assert!(find("Nova Deneme").on);
    turn_off_and_on("Nova Deneme");
    std::fs::remove_file(&file).unwrap();

    let unit = std::env::temp_dir().join("nova-deneme.service");
    let text = "[Unit]\nDescription=Deneme\n[Service]\nExecStart=/bin/sleep 600\n[Install]\nWantedBy=multi-user.target\n";
    std::fs::write(&unit, text).unwrap();
    let place = "/etc/systemd/system/nova-deneme.service";
    order(&[
        "sudo",
        "install",
        "-m",
        "644",
        unit.to_str().unwrap(),
        place,
    ]);
    order(&["sudo", "systemctl", "daemon-reload"]);
    order(&["sudo", "systemctl", "enable", "--now", "nova-deneme"]);
    let own = find("nova-deneme");
    assert!(own.on && own.about == "Deneme", "{own:?}");
    turn_off_and_on("nova-deneme");
    // Kapatılan servis çalışmaya devam eder.
    order(&["systemctl", "is-active", "nova-deneme"]);
    order(&["sudo", "systemctl", "stop", "nova-deneme"]);
    order(&["sudo", "rm", place]);
    order(&["sudo", "systemctl", "daemon-reload"]);

    let found = look();
    assert!(
        found.parts.iter().any(|name| name.starts_with("systemd-")),
        "{found:#?}"
    );
    for name in ["ssh", "sshd", "cron", "rsyslog"] {
        assert!(found.services.iter().all(|one| one.name != name), "{name}");
    }
}

#[test]
#[ignore = "makineye deneme kayıtları koyar"]
#[cfg(windows)]
fn programs_are_switched() {
    println!("{:#?}", look());
    let run_key = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    let command = "\"C:\\Windows\\System32\\cmd.exe\" /c exit";
    for (hive, name) in [("HKCU", "NovaDeneme"), ("HKLM", "NovaHerkes")] {
        let key = format!("{hive}\\{run_key}");
        order(&["reg", "add", &key, "/v", name, "/d", command, "/f"]);
        assert!(find(name).on);
        turn_off_and_on(name);
        order(&["reg", "delete", &key, "/v", name, "/f"]);
    }
    // Programın kendi adı, kaydınınkinden önce gelir.
    let key = format!("HKCU\\{run_key}");
    let command = "C:\\Windows\\regedit.exe /s";
    order(&["reg", "add", &key, "/v", "xyz_1", "/d", command, "/f"]);
    let named = look().programs;
    let own = named.iter().find(|one| one.id == "RU:xyz_1").unwrap();
    assert!(own.name != "xyz_1", "{own:?}");
    order(&["reg", "delete", &key, "/v", "xyz_1", "/f"]);

    let folder = PathBuf::from(std::env::var_os("APPDATA").unwrap())
        .join("Microsoft\\Windows\\Start Menu\\Programs\\Startup");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("Nova Türkçe.cmd");
    std::fs::write(&file, "exit\r\n").unwrap();
    assert!(find("Nova Türkçe").on);
    turn_off_and_on("Nova Türkçe");
    std::fs::remove_file(&file).unwrap();
}

#[test]
#[ignore = "makineye deneme kayıtları koyar"]
#[cfg(target_os = "macos")]
fn agents_are_switched() {
    println!("{:#?}", look());
    let folder = home().join("Library/LaunchAgents");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("com.nova.deneme.plist");
    let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>com.nova.deneme</string>
<key>ProgramArguments</key><array><string>/usr/bin/true</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#;
    std::fs::write(&file, text).unwrap();
    assert!(find("Nova Deneme").on);
    turn_off_and_on("Nova Deneme");
    std::fs::remove_file(&file).unwrap();
}
