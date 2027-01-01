//! macOS'a bakış: tercihler, güvenlik duvarı ve Homebrew.

use std::net::IpAddr;

use super::{Eyes, Person, Seen, Text, TimeMachine, ENCRYPTED, LISTS_KEPT};

const WALL: &str = "/usr/libexec/ApplicationFirewall/socketfilterfw";
const TIME_MACHINE: &str = "/Library/Preferences/com.apple.TimeMachine";

impl Seen {
    pub(super) fn see_mac(&mut self, eyes: &dyn Eyes) {
        let me = eyes.text(&["id", "-un"]).unwrap_or_default();
        let groups = eyes.text(&["id", "-Gn"]).unwrap_or_default();
        self.me = me.trim().into();
        let user = match self.root {
            true => eyes.env("SUDO_USER"),
            false => Some(self.me.clone()),
        };
        self.user = user.filter(|name| !name.is_empty());
        let admin = groups.split_whitespace().any(|group| group == "admin");
        self.can_sudo = self.root || admin;
        self.people = self.user.iter().map(|name| account(name, admin)).collect();

        // Hiç yazılmamış tercih macOS'un varsayılanıdır; Nova onu değiştirmiş
        // sayılmaz.
        let is = |domain, name, wanted: [&str; 3]| {
            let (code, text) = eyes.run(&["defaults", "read", domain, name])?;
            let text = text.trim().to_lowercase();
            Some(code == 0 && wanted.contains(&text.as_str()))
        };
        let on = |domain, name| is(domain, name, ["1", "true", "yes"]);
        let off = |domain, name| is(domain, name, ["0", "false", "no"]);
        self.switch("hidden-files", on("com.apple.finder", "AppleShowAllFiles"));
        self.switch(
            "file-extensions",
            on("NSGlobalDomain", "AppleShowAllExtensions"),
        );
        self.switch("path-bar", on("com.apple.finder", "ShowPathbar"));
        self.switch(
            "animations",
            off("NSGlobalDomain", "NSAutomaticWindowAnimationsEnabled"),
        );
        self.switch("fixed-spaces", off("com.apple.dock", "mru-spaces"));
        self.switch("homebrew", Some(eyes.has("brew")));
        self.switch("dock", on("com.apple.dock", "autohide"));
        self.switch("system-firewall", wall(eyes));
        // Uzaktan girişin kendisi yalnızca yöneticiye söylenir; kapısı değil.
        let login = eyes.text(&["netstat", "-an", "-p", "tcp"]).map(|text| {
            let mut lines = text.lines().map(|line| line.split_whitespace().collect());
            lines.any(|words: Vec<&str>| {
                words.last() == Some(&"LISTEN")
                    && words.get(3).is_some_and(|at| at.ends_with(".22"))
            })
        });
        self.ssh.active = login == Some(true);
        self.switch("remote-login", login);
        self.disk = super::disk_from_df(eyes, "/");
    }

    /// Yavaş okunanlar.
    pub(super) fn see_the_rest_of_mac(&mut self, eyes: &dyn Eyes) {
        self.apps = outdated(eyes);
        self.see_networks(eyes);
        // "FileVault is On."; yarım kalan şifrelemede ardından yüzdesi yazar.
        let encrypted = eyes.text(&["fdesetup", "status"]);
        let encrypted = encrypted.map(|text| text.contains("FileVault is On"));
        self.switch(ENCRYPTED, encrypted);
        self.time_machine = time_machine(eyes);
    }

    /// Ağlar ve onlara elle yazılmış DNS sunucuları.
    fn see_networks(&mut self, eyes: &dyn Eyes) {
        let Some(text) = eyes.text(&["networksetup", "-listallnetworkservices"]) else {
            return;
        };
        // İlk satır açıklamadır, kapalı ağın adı yıldızla başlar.
        let names = text.lines().skip(1).map(str::trim);
        let names = names.filter(|name| !name.is_empty() && !name.starts_with('*'));
        self.networks = names.map(str::to_string).collect();
        let written = |name: &String| {
            let text = eyes.text(&["networksetup", "-getdnsservers", name])?;
            // Yazılmamışsa bir cümle gelir.
            let servers = text.lines().map(str::trim);
            let servers = servers.filter(|line| line.parse::<IpAddr>().is_ok());
            Some(servers.map(str::to_string).collect::<Vec<_>>())
        };
        // Ağların yazılanı ayrıysa hepsi görünür; biri bile okunamadıysa
        // "otomatik" denemez.
        let all: Option<Vec<_>> = self.networks.iter().map(written).collect();
        self.dns_set = all.map(|all| {
            let mut servers = Vec::new();
            for server in all.into_iter().flatten() {
                if !servers.contains(&server) {
                    servers.push(server);
                }
            }
            servers
        });
    }
}

fn account(name: &str, admin: bool) -> Person {
    Person {
        name: name.into(),
        home: format!("/Users/{name}"),
        admin,
        ..Person::default()
    }
}

/// "Firewall is enabled. (State = 1)": 0 kapalı, 2 her şeyi keser.
fn wall(eyes: &dyn Eyes) -> Option<bool> {
    let text = eyes.text(&[WALL, "--getglobalstate"])?;
    let (_, state) = text.split_once("State = ")?;
    Some(!state.starts_with('0'))
}

/// Son yedeğin tarihi sorulmaz: `tmutil` onu söylemek için diski bağlar.
fn time_machine(eyes: &dyn Eyes) -> Option<TimeMachine> {
    let text = eyes.text(&["tmutil", "destinationinfo"])?;
    // "Name          : Yedek"
    let chosen = text.lines().any(|line| {
        let name = line.split_once(':').map(|(name, _)| name.trim());
        name == Some("ID")
    });
    if !chosen {
        let none = text.contains("No destinations configured");
        return none.then_some(TimeMachine::Off);
    }
    // Tam Disk Erişimi olmayan terminal bunu okuyamaz.
    let by_itself = eyes.text(&["defaults", "read", TIME_MACHINE, "AutoBackup"]);
    let paused = by_itself.is_some_and(|text| text.trim() == "0");
    Some(match paused {
        true => TimeMachine::Paused,
        false => TimeMachine::On,
    })
}

/// Homebrew ile kurulanlardan kaçının yenisi var?
fn outdated(eyes: &dyn Eyes) -> Option<usize> {
    let text = eyes.text(&[
        "env",
        "HOMEBREW_NO_AUTO_UPDATE=1",
        "brew",
        "outdated",
        "--quiet",
    ])?;
    let mut count = super::lines(&text).len();
    if count > 0 {
        // Sabitlenenler de listededir ama `brew upgrade` onlara dokunmaz.
        let held = eyes.text(&["brew", "list", "--pinned"]).unwrap_or_default();
        let held = super::lines(&held);
        let late = super::lines(&text);
        count = late.iter().filter(|name| !held.contains(name)).count();
    }
    // Uzun süredir yenilenmemiş listeye göre "güncel" denmez.
    let home = eyes.env("HOME").unwrap_or_default();
    let list = format!("{home}/Library/Caches/Homebrew/api/formula.jws.json");
    let fresh = eyes
        .changed(&list)
        .is_none_or(|at| at + LISTS_KEPT >= eyes.now());
    (count > 0 || fresh).then_some(count)
}

#[cfg(test)]
mod tests {
    use super::super::super::eyes::fake::{Fake, NOW};
    use super::super::{Seen, TimeMachine, DAY};
    use crate::machine::Family;

    const WALL: &str = "/usr/libexec/ApplicationFirewall/socketfilterfw --getglobalstate";
    const HIDDEN: &str = "defaults read com.apple.finder AppleShowAllFiles";
    const EXTENSIONS: &str = "defaults read NSGlobalDomain AppleShowAllExtensions";
    const DOCK: &str = "defaults read com.apple.dock autohide";
    const PATH_BAR: &str = "defaults read com.apple.finder ShowPathbar";
    const MOTION: &str = "defaults read NSGlobalDomain NSAutomaticWindowAnimationsEnabled";
    const SPACES: &str = "defaults read com.apple.dock mru-spaces";
    const NONE: &str = "The domain/default pair of (com.apple.dock, autohide) does not exist\n";
    const PORTS: &str = "netstat -an -p tcp";
    const BREW: &str = "env HOMEBREW_NO_AUTO_UPDATE=1 brew outdated --quiet";
    const LISTS: &str = "/Users/ayse/Library/Caches/Homebrew/api/formula.jws.json";

    /// Yeni alınmış bir Mac.
    fn new() -> Fake {
        Fake {
            answers: vec![
                ("id -un", 0, "ayse\n"),
                ("id -Gn", 0, "staff everyone localaccounts admin _lpadmin\n"),
                (WALL, 0, "Firewall is disabled. (State = 0)\n"),
                (HIDDEN, 1, NONE),
                (EXTENSIONS, 1, NONE),
                (DOCK, 1, NONE),
                (PATH_BAR, 1, NONE),
                (MOTION, 1, NONE),
                (SPACES, 1, NONE),
                (PORTS, 0, "Active Internet connections\ntcp4  0  0  *.445  *.*  LISTEN\ntcp4  0  0  10.0.0.2.51022  1.2.3.4.22  ESTABLISHED\n"),
                ("df -Pk /", 0, "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s1s1 480000000 11000000 120000000 9% /\n"),
                (BREW, 0, "git\nripgrep\nfirefox\n"),
            ],
            changed: vec![(LISTS, NOW - 60)],
            programs: &["brew", "sudo", "su", "defaults"],
            env: vec![("HOME", "/Users/ayse")],
            uid: 501,
            ..Fake::default()
        }
    }

    fn look(eyes: &Fake) -> Seen {
        let mut seen = Seen::glance(eyes, Family::Mac);
        seen.finish(eyes, Family::Mac);
        seen
    }

    fn answer(eyes: &mut Fake, command: &'static str, code: i32, text: &'static str) {
        eyes.answers.retain(|(asked, ..)| *asked != command);
        eyes.answers.push((command, code, text));
    }

    #[test]
    fn a_new_mac_is_read() {
        let seen = look(&new());
        assert!(seen.whole && !seen.root && seen.can_sudo);
        assert_eq!(
            (seen.me.as_str(), seen.user.as_deref()),
            ("ayse", Some("ayse"))
        );
        assert!(seen.person().unwrap().admin);
        let switches: Vec<(&str, bool)> = seen.switches.iter().map(|(k, v)| (*k, *v)).collect();
        assert_eq!(
            switches,
            [
                ("animations", false),
                ("dock", false),
                ("file-extensions", false),
                ("fixed-spaces", false),
                ("hidden-files", false),
                ("homebrew", true),
                ("path-bar", false),
                ("remote-login", false),
                ("system-firewall", false),
            ]
        );
        assert_eq!(seen.disk, Some(75), "yer bütün birimlerin ortağıdır");
        assert_eq!(seen.apps, Some(3));
    }

    #[test]
    fn a_cared_for_mac_is_read() {
        let mut eyes = new();
        answer(
            &mut eyes,
            WALL,
            0,
            "Firewall is blocking all non-essential incoming connections. (State = 2)\n",
        );
        // Aynı değer yazanına göre başka görünür.
        answer(&mut eyes, HIDDEN, 0, "TRUE\n");
        answer(&mut eyes, EXTENSIONS, 0, "1\n");
        answer(&mut eyes, DOCK, 0, "YES\n");
        answer(&mut eyes, PATH_BAR, 0, "1\n");
        answer(&mut eyes, MOTION, 0, "0\n");
        answer(&mut eyes, SPACES, 0, "false\n");
        answer(&mut eyes, PORTS, 0, "tcp6  0  0  *.22  *.*  LISTEN\n");
        answer(&mut eyes, BREW, 0, "");
        let seen = look(&eyes);
        assert!(
            seen.switches.values().all(|done| *done),
            "{:?}",
            seen.switches
        );
        assert!(seen.ssh.active);
        assert_eq!(seen.apps, Some(0));
        // Eski listeye göre "güncel" denmez.
        eyes.changed = vec![(LISTS, NOW - 8 * DAY)];
        assert_eq!(look(&eyes).apps, None);
    }

    #[test]
    fn dns_servers_typed_in_are_seen() {
        const NETWORKS: &str = "networksetup -listallnetworkservices";
        const WIFI: &str = "networksetup -getdnsservers Wi-Fi";
        const LAN: &str = "networksetup -getdnsservers USB 10/100 LAN";
        const NO: &str = "There aren't any DNS Servers set on Wi-Fi.\n";
        let mut eyes = new();
        assert_eq!(look(&eyes).dns_set, None);
        answer(&mut eyes, NETWORKS, 0, "An asterisk (*) denotes that a network service is disabled.\nWi-Fi\n*Thunderbolt Bridge\nUSB 10/100 LAN\n");
        assert_eq!(look(&eyes).dns_set, None, "ağlar yanıt vermedi");
        answer(&mut eyes, WIFI, 0, NO);
        answer(&mut eyes, LAN, 0, NO);
        let seen = look(&eyes);
        assert_eq!(seen.networks, ["Wi-Fi", "USB 10/100 LAN"]);
        assert_eq!(seen.dns_set, Some(vec![]));
        answer(&mut eyes, LAN, 0, "9.9.9.9\n2620:fe::fe\n");
        let found = look(&eyes).dns_set.unwrap();
        assert_eq!(found, ["9.9.9.9", "2620:fe::fe"]);
        answer(&mut eyes, WIFI, 0, "192.168.1.5\n9.9.9.9\n");
        let found = look(&eyes).dns_set.unwrap();
        assert_eq!(found, ["192.168.1.5", "9.9.9.9", "2620:fe::fe"]);
    }

    #[test]
    fn the_safety_of_a_mac_is_seen() {
        const LOCK: &str = "fdesetup status";
        const DISK: &str = "tmutil destinationinfo";
        const BY_ITSELF: &str =
            "defaults read /Library/Preferences/com.apple.TimeMachine AutoBackup";
        let mut eyes = new();
        let seen = look(&eyes);
        assert_eq!(seen.switches.get("check-encryption"), None);
        assert_eq!(seen.time_machine, None);
        answer(&mut eyes, LOCK, 0, "FileVault is Off.\n");
        answer(&mut eyes, DISK, 0, "tmutil: No destinations configured.\n");
        let seen = look(&eyes);
        assert_eq!(seen.switches.get("check-encryption"), Some(&false));
        assert_eq!(seen.time_machine, Some(TimeMachine::Off));
        answer(
            &mut eyes,
            LOCK,
            0,
            "FileVault is On.\nEncryption in progress: Percent completed = 12\n",
        );
        answer(&mut eyes, DISK, 0, "====================================================\nName          : Yedek\nKind          : Local\nMount Point   : /Volumes/Yedek\nID            : 1A2B\n");
        let seen = look(&eyes);
        assert_eq!(seen.switches.get("check-encryption"), Some(&true));
        assert_eq!(
            seen.time_machine,
            Some(TimeMachine::On),
            "ayarı okunamayan açık sayılır"
        );
        answer(&mut eyes, BY_ITSELF, 0, "0\n");
        assert_eq!(look(&eyes).time_machine, Some(TimeMachine::Paused));
        // Bir daha bakarken eskisi durur.
        let mut again = Seen::glance(&eyes, Family::Mac);
        assert_eq!(again.time_machine, None);
        again.complete_from(look(&eyes));
        assert_eq!(again.time_machine, Some(TimeMachine::Paused));
        assert_eq!(again.switches.get("check-encryption"), Some(&true));
    }

    #[test]
    fn an_everyday_account_is_not_an_admin() {
        let mut eyes = new();
        answer(&mut eyes, "id -Gn", 0, "staff everyone _lpadmin\n");
        assert!(!look(&eyes).can_sudo);
        eyes.uid = 0;
        answer(&mut eyes, "id -un", 0, "root\n");
        eyes.env.push(("SUDO_USER", "ayse"));
        let seen = look(&eyes);
        assert!(seen.root && seen.can_sudo);
        assert_eq!(seen.user.as_deref(), Some("ayse"));
    }

    #[test]
    fn what_a_mac_does_not_answer_stays_unknown() {
        let seen = look(&Fake {
            uid: 501,
            ..Fake::default()
        });
        assert_eq!(seen.switches, [("homebrew", false)].into());
        assert!(seen.whole);
        assert_eq!((seen.disk, seen.apps, seen.user), (None, None, None));
    }
}
