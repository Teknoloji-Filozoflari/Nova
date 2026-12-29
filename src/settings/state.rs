//! Bir işin o anki durumu.
//!
//! Metni içerikte `states` altındadır; burada hangisi olduğu ve metindeki
//! yerlere ne yazılacağı belirlenir. Bilinmeyen durum söylenmez.

use super::fill::fill;
use super::seen::{Clock, Daemon, Person, Seen, Trim, Updates, Wall, DAY};
use crate::config::state::Backup;
use crate::content::settings::Task;

/// Bu kadar günden eski yedek eskimiş sayılır.
const BACKUP_KEPT: u64 = 7;
/// Bu yüzdeden sonra diskte yer açmak gerekir.
const FULL_DISK: u8 = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Yapılacak bir şey yok.
    Good,
    Open,
    /// Makine şu anda korunmasız.
    Urgent,
}

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    /// İçerikteki metnin anahtarı.
    pub key: &'static str,
    pub verdict: Verdict,
    /// Metindeki yerlere yazılacaklar.
    pub values: Vec<(&'static str, String)>,
}

impl State {
    pub fn is_good(&self) -> bool {
        self.verdict == Verdict::Good
    }

    /// Durumun yazısı.
    pub fn text(&self, task: &Task, lang: &str) -> Option<String> {
        let value = |name: &str| {
            let found = self.values.iter().find(|(key, _)| *key == name);
            found.map(|(_, value)| value.clone())
        };
        fill(task.state(self.key)?.pick(lang), &value)
    }

    fn with(mut self, name: &'static str, value: impl ToString) -> Self {
        self.values.push((name, value.to_string()));
        self
    }
}

fn new(key: &'static str, verdict: Verdict) -> State {
    State {
        key,
        verdict,
        values: Vec::new(),
    }
}

fn good(key: &'static str) -> State {
    new(key, Verdict::Good)
}

fn open(key: &'static str) -> State {
    new(key, Verdict::Open)
}

fn urgent(key: &'static str) -> State {
    new(key, Verdict::Urgent)
}

/// Olması istenen şey var mı?
fn either(yes: bool, no: &'static str) -> State {
    if yes {
        good("good")
    } else {
        open(no)
    }
}

/// İşin durumu; işin durumu yoksa ya da bilinmiyorsa yoktur.
pub fn state(id: &str, seen: &Seen, backup: Option<&Backup>, now: u64) -> Option<State> {
    let state = match id {
        "update" => updates(seen)?,
        "check-updates" => match updates(seen)? {
            state if !state.is_good() || seen.auto_update == Some(true) => state,
            _ => open("manual"),
        },
        "user" => account(seen)?,
        "ssh-key" => key(seen)?,
        "ssh-password" | "check-ssh" => ssh_password(seen)?,
        "firewall" | "check-firewall" => match seen.wall? {
            Wall::Off => urgent("off"),
            Wall::Ufw | Wall::Firewalld => good("good"),
            // Kendi kuralları olanın üstüne ikinci bir duvar kurulmaz.
            Wall::Other => good("other"),
        },
        "auto-update" => either(seen.auto_update?, "off"),
        "fail2ban" => match seen.fail2ban? {
            Daemon::Running => good("good"),
            Daemon::Stopped => open("stopped"),
            Daemon::Missing => open("none"),
        },
        "clock" => {
            let done = zone(seen)?.is_good() && name(seen)?.is_good();
            let key = if done { good("good") } else { open("open") };
            key.with("zone", seen.zone.as_ref()?)
                .with("name", seen.name.as_ref()?)
        }
        "zone" => zone(seen)?,
        "name" => name(seen)?,
        "backup" | "check-backup" => backed_up(backup, now),
        "monitor" => match seen.monitor {
            Some("btop") => good("good").with("app", "btop"),
            // Başkasını Nova kurmadı; geri almak da onun işi değildir.
            Some(app) => good("other").with("app", app),
            None => open("none"),
        },
        "unused-packages" => counted(seen.unused.as_ref()?.len()),
        "failed-services" | "check-logs" => counted(seen.failed.as_ref()?.len()),
        "package-cache" => sized(seen.cache?),
        "old-logs" => sized(seen.old_logs?),
        "admin" | "check-admins" => {
            let admins = names(seen, |person| person.admin)?;
            match admins.is_empty() {
                true => open("none"),
                false => good("good").with("names", admins),
            }
        }
        "ssh-server" => match (seen.ssh.installed, seen.ssh.active) {
            (false, _) => open("none"),
            (_, true) => good("good").with("ssh_port", ports(seen)),
            // Servisler sorulamıyorsa kapalı olduğu bilinmez.
            _ if !seen.systemd => return None,
            _ => open("stopped"),
        },
        "trim" => match seen.trim? {
            Trim::On => good("good"),
            Trim::Off => open("off"),
            Trim::Unneeded => good("not-needed"),
        },
        "flathub" => either(seen.flathub, "off"),
        "reboot" => either(!seen.reboot, "needed"),
        "disk" => {
            let full = seen.disk?;
            either(full < FULL_DISK, "full").with("n", full)
        }
        "wrong-time" => match seen.clock? {
            Clock::Synced => good("good"),
            Clock::ByHand => open("off"),
            Clock::NoProgram => open("none"),
        },
        "check-accounts" => {
            let people = names(seen, |_| true)?;
            if !seen.rulers.is_empty() {
                urgent("rulers").with("names", seen.rulers.join(", "))
            } else if people.is_empty() {
                open("root-only")
            } else {
                good("good").with("names", people)
            }
        }
        "check-docker" => match seen.docker {
            true => open("some"),
            false => good("none"),
        },
        "docker" => either(seen.docker, "none"),
        "server-dilhane" => either(seen.has("/opt/dilhane/.env"), "none"),
        "server-izlek" => either(seen.has("/opt/izlek/server/.env"), "none"),
        "server-sahife" => either(seen.has("/opt/sahife/.env"), "none"),
        "check-web" => match seen.web.is_empty() {
            true => good("none"),
            false => open("some").with("names", seen.web.join(", ")),
        },
        "check-dns" => {
            let servers = seen.dns.as_ref()?;
            either(!servers.is_empty(), "none").with("names", servers.join(", "))
        }
        "apps-update" => {
            let waiting = seen.apps?;
            either(waiting == 0, "waiting").with("n", waiting)
        }
        // Kapalı duvar öbürlerinden farklı: makine korunmasızdır.
        "system-firewall" if !*seen.switches.get(id)? => urgent("off"),
        _ => either(*seen.switches.get(id)?, "off"),
    };
    Some(state)
}

fn updates(seen: &Seen) -> Option<State> {
    Some(match seen.updates {
        Some(Updates { all, security }) if security > 0 => {
            urgent("security").with("n", all).with("s", security)
        }
        Some(Updates { all, .. }) if all > 0 => open("waiting").with("n", all),
        // Eski listede yenisi görünmez; bu güncel demek değildir.
        _ if seen.old_lists => open("old"),
        updates => {
            updates?;
            good("good")
        }
    })
}

fn account(seen: &Seen) -> Option<State> {
    let Some(person) = seen.person() else {
        let alone = seen.root && seen.user.is_none();
        return alone.then(|| open("root-only"));
    };
    let state = match person {
        person if !person.admin => open("not-admin"),
        person if person.no_password => open("no-password"),
        _ => good("good"),
    };
    Some(state.with("user", &person.name))
}

fn key(seen: &Seen) -> Option<State> {
    let own = match seen.person() {
        Some(person) => person.keys?,
        None if seen.root => 0,
        None => return None,
    };
    Some(match own {
        0 if !seen.root_keys.is_empty() => open("root-only"),
        0 => open("none"),
        own => good("good").with("n", own),
    })
}

fn ssh_password(seen: &Seen) -> Option<State> {
    match (seen.ssh.installed, seen.ssh.active) {
        (true, true) => {}
        (true, false) if !seen.systemd => return None,
        _ => return Some(good("no-ssh")),
    }
    Some(match seen.ssh.password? {
        true => urgent("open"),
        false => good("good"),
    })
}

fn zone(seen: &Seen) -> Option<State> {
    let zone = seen.zone.as_ref()?;
    Some(either(zone != "UTC", "utc").with("zone", zone))
}

fn name(seen: &Seen) -> Option<State> {
    let name = seen.name.as_ref()?;
    Some(either(!name.starts_with("localhost"), "none").with("name", name))
}

fn backed_up(backup: Option<&Backup>, now: u64) -> State {
    // Klasörü açılmış ama içine daha yazılmamış yedek, yedek değildir.
    let Some(backup) = backup.filter(|backup| backup.at > 0) else {
        return open("none");
    };
    match now.saturating_sub(backup.at) / DAY {
        0 => good("today"),
        days => either(days <= BACKUP_KEPT, "old").with("n", days),
    }
}

fn counted(count: usize) -> State {
    either(count == 0, "some").with("n", count)
}

fn sized(bytes: u64) -> State {
    either(bytes == 0, "some").with("size", size(bytes))
}

/// "512 MB", "20 GB".
pub fn size(bytes: u64) -> String {
    const MB: u64 = 1_000_000;
    match bytes {
        0..MB => format!("{} KB", bytes.div_ceil(1000)),
        _ if bytes < 10_000 * MB => format!("{} MB", bytes / MB),
        _ => format!("{} GB", bytes / MB / 1000),
    }
}

/// Seçilen hesapların adları; hesaplar okunamadıysa yoktur.
fn names(seen: &Seen, chosen: impl Fn(&Person) -> bool) -> Option<String> {
    let people = seen.people.iter().filter(|person| chosen(person));
    let names: Vec<&str> = people.map(|person| person.name.as_str()).collect();
    (!seen.me.is_empty()).then(|| names.join(", "))
}

/// SSH'ın kapıları: "22, 2222".
pub fn ports(seen: &Seen) -> String {
    let ports: Vec<String> = seen.ssh.ports.iter().map(u16::to_string).collect();
    ports.join(", ")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::super::seen::Ssh;
    use super::*;
    use crate::content::settings;

    const NOW: u64 = 1_800_000_000;

    fn person(name: &str, admin: bool, keys: usize) -> Person {
        Person {
            name: name.into(),
            home: format!("/home/{name}"),
            admin,
            keys: Some(keys),
            no_password: false,
        }
    }

    /// Kurulumu bitmiş, bakımlı bir sunucu.
    fn cared_for() -> Seen {
        Seen {
            whole: true,
            systemd: true,
            me: "ayse".into(),
            user: Some("ayse".into()),
            people: vec![person("ayse", true, 1)],
            can_sudo: true,
            updates: Some(Updates::default()),
            ssh: Ssh {
                installed: true,
                active: true,
                ports: vec![22],
                password: Some(false),
            },
            wall: Some(Wall::Ufw),
            auto_update: Some(true),
            fail2ban: Some(Daemon::Running),
            zone: Some("Europe/Istanbul".into()),
            name: Some("evsunucu".into()),
            clock: Some(Clock::Synced),
            failed: Some(vec![]),
            disk: Some(30),
            unused: Some(vec![]),
            cache: Some(0),
            old_logs: Some(0),
            trim: Some(Trim::On),
            monitor: Some("btop"),
            flathub: true,
            dns: Some(vec!["1.1.1.1".into()]),
            ..Seen::default()
        }
    }

    /// Yeni kurulmuş, hiçbir şeyi yapılmamış bir sunucu.
    fn fresh() -> Seen {
        Seen {
            root: true,
            me: "root".into(),
            user: None,
            people: vec![],
            updates: Some(Updates {
                all: 14,
                security: 13,
            }),
            reboot: true,
            ssh: Ssh {
                installed: true,
                active: true,
                ports: vec![22, 2222],
                password: Some(true),
            },
            wall: Some(Wall::Off),
            auto_update: Some(false),
            fail2ban: Some(Daemon::Missing),
            zone: Some("UTC".into()),
            name: Some("localhost".into()),
            clock: Some(Clock::ByHand),
            failed: Some(vec!["nginx".into(), "foo.mount".into()]),
            disk: Some(93),
            unused: Some(vec!["a".into(), "b".into()]),
            cache: Some(24_337_082),
            old_logs: Some(104_000_000),
            trim: Some(Trim::Off),
            monitor: None,
            flathub: false,
            docker: true,
            web: vec!["nginx", "Caddy"],
            dns: Some(vec![]),
            ..cared_for()
        }
    }

    fn backup(days: u64) -> Backup {
        Backup {
            place: "/mnt/yedek".into(),
            at: NOW - days * DAY - 60,
        }
    }

    /// Durumun yazısı ve ağırlığı.
    fn said(id: &str, seen: &Seen, days: Option<u64>) -> Option<(String, Verdict)> {
        let backup = days.map(backup);
        let state = state(id, seen, backup.as_ref(), NOW)?;
        let task = settings().task(id).unwrap();
        let text = state.text(task, "tr");
        Some((
            text.unwrap_or_else(|| panic!("{id}: {state:?}")),
            state.verdict,
        ))
    }

    /// Linux olmayan bir sistem: bütün ayarları yapılmış ya da yapılmamış.
    fn another(done: bool) -> Seen {
        let ids = [
            "system-firewall",
            "file-extensions",
            "hidden-files",
            "dark-mode",
            "dock",
            "hibernation",
            "remote-login",
            "phone-files",
            "ssh-client",
            "homebrew",
        ];
        Seen {
            switches: ids.map(|id| (id, done)).into(),
            apps: Some(if done { 0 } else { 9 }),
            ..Seen::default()
        }
    }

    #[test]
    fn switches_say_whether_it_is_done() {
        for id in another(true).switches.keys() {
            assert_eq!(said(id, &another(true), None).unwrap().1, Verdict::Good);
            let wanted = match *id {
                "system-firewall" => Verdict::Urgent,
                _ => Verdict::Open,
            };
            assert_eq!(said(id, &another(false), None).unwrap().1, wanted, "{id}");
        }
        let apps = said("apps-update", &another(false), None).unwrap();
        assert_eq!(apps, ("9 uygulamanın yenisi var".into(), Verdict::Open));
    }

    /// Sunucuya kurulan uygulamalar ve kurucularının en son yazdığı dosya.
    const SERVER_APPS: [(&str, &str); 3] = [
        ("server-dilhane", "/opt/dilhane/.env"),
        ("server-izlek", "/opt/izlek/server/.env"),
        ("server-sahife", "/opt/sahife/.env"),
    ];

    /// Durumları birbirinden ayrı makineler.
    fn samples() -> Vec<(Seen, Option<u64>)> {
        let change = |change: &dyn Fn(&mut Seen)| {
            let mut seen = cared_for();
            change(&mut seen);
            seen
        };
        vec![
            (cared_for(), Some(0)),
            (cared_for(), Some(3)),
            (cared_for(), Some(40)),
            (fresh(), None),
            (
                change(&|seen| {
                    seen.updates = Some(Updates {
                        all: 2,
                        security: 0,
                    });
                    seen.people = vec![person("ayse", false, 0)];
                    seen.auto_update = Some(false);
                    seen.wall = Some(Wall::Other);
                    seen.ssh.active = false;
                    seen.fail2ban = Some(Daemon::Stopped);
                    seen.clock = Some(Clock::NoProgram);
                    seen.trim = Some(Trim::Unneeded);
                    seen.monitor = Some("htop");
                    seen.rulers = vec!["toor".into()];
                }),
                None,
            ),
            (
                change(&|seen| {
                    seen.updates = Some(Updates::default());
                    seen.auto_update = Some(false);
                    seen.root = true;
                    seen.people[0].no_password = true;
                    seen.people[0].keys = Some(0);
                    seen.root_keys = vec!["ssh-ed25519 AAAA".into()];
                    seen.ssh = Ssh::default();
                }),
                None,
            ),
            (
                change(&|seen| {
                    seen.updates = None;
                    seen.old_lists = true;
                }),
                None,
            ),
            (
                change(&|seen| {
                    let files = SERVER_APPS.map(|(_, file)| file.to_string());
                    seen.present.extend(files);
                }),
                None,
            ),
            (another(true), None),
            (another(false), None),
        ]
    }

    #[test]
    fn every_state_has_its_text_and_every_text_its_state() {
        let mut met = BTreeSet::new();
        for (seen, days) in samples() {
            let backup = days.map(backup);
            for task in settings().tasks() {
                let Some(state) = state(&task.id, &seen, backup.as_ref(), NOW) else {
                    continue;
                };
                for lang in ["tr", "en"] {
                    let text = state.text(task, lang);
                    let text = text.unwrap_or_else(|| panic!("{}: {state:?}", task.id));
                    assert!(!text.contains('{') && !text.is_empty(), "{text}");
                }
                met.insert((task.id.clone(), state.key.to_string()));
            }
        }
        for task in settings().tasks() {
            for key in task.states.keys() {
                let known = (task.id.clone(), key.clone());
                assert!(met.contains(&known), "{}: {key} hiç söylenmiyor", task.id);
            }
        }
    }

    #[test]
    fn a_cared_for_server_has_nothing_left() {
        for id in &settings().setup {
            let (text, verdict) = said(id, &cared_for(), Some(0)).unwrap();
            assert_eq!(verdict, Verdict::Good, "{id}: {text}");
        }
        for id in &settings().checks {
            let (text, verdict) = said(id, &cared_for(), Some(0)).unwrap();
            assert_eq!(verdict, Verdict::Good, "{id}: {text}");
        }
    }

    #[test]
    fn a_fresh_server_says_what_is_urgent() {
        let urgent: Vec<&str> = settings()
            .setup
            .iter()
            .chain(&settings().checks)
            .filter(|id| said(id, &fresh(), None).is_some_and(|(_, v)| v == Verdict::Urgent))
            .map(String::as_str)
            .collect();
        let expected = [
            "update",
            "ssh-password",
            "firewall",
            "check-updates",
            "check-ssh",
            "check-firewall",
        ];
        assert_eq!(urgent, expected);
        let text = |id| said(id, &fresh(), None).unwrap().0;
        assert_eq!(text("update"), "14 güncelleme, 13 tanesi güvenlik");
        assert_eq!(text("user"), "Yalnızca root var");
        assert_eq!(text("ssh-key"), "Anahtar yok");
        assert_eq!(text("clock"), "UTC, localhost");
        assert_eq!(text("name"), "Adı yok");
        assert_eq!(text("ssh-server"), "Açık, kapı 22, 2222");
        assert_eq!(text("package-cache"), "24 MB yer kaplıyor");
        assert_eq!(text("check-web"), "nginx, Caddy kurulu, ayarına bak");
        assert_eq!(text("failed-services"), "2 serviste hata var");
        assert_eq!(text("disk"), "%93 dolu, yer aç");
    }

    #[test]
    fn a_login_without_a_key_is_not_done() {
        let mut seen = cared_for();
        seen.people[0].keys = Some(0);
        assert_eq!(said("ssh-key", &seen, None).unwrap().0, "Anahtar yok");
        seen.people[0].keys = None;
        assert_eq!(said("ssh-key", &seen, None), None);
        seen.people[0].admin = false;
        let (text, verdict) = said("user", &seen, None).unwrap();
        assert_eq!(text, "ayse yönetici değil");
        assert_eq!(verdict, Verdict::Open);
    }

    #[test]
    fn another_ruler_is_urgent() {
        let mut seen = cared_for();
        seen.rulers = vec!["toor".into()];
        let (text, verdict) = said("check-accounts", &seen, None).unwrap();
        assert_eq!(text, "root yetkili başka hesap: toor");
        assert_eq!(verdict, Verdict::Urgent);
    }

    #[test]
    fn a_server_app_is_there_once_it_is_set_up() {
        let mut seen = cared_for();
        let is_good = |id: &str, seen: &Seen| said(id, seen, None).unwrap().1 == Verdict::Good;
        assert!(!is_good("docker", &seen) && is_good("docker", &fresh()));
        for (id, file) in SERVER_APPS {
            // Klasör inmiş ama kurulum yarım kalmış olabilir.
            seen.present.insert(file.rsplit_once('/').unwrap().0.into());
            assert!(!is_good(id, &seen), "{id}");
            seen.present.insert(file.into());
            assert!(is_good(id, &seen), "{id}");
        }
    }

    #[test]
    fn a_backup_gets_old() {
        let on = |days| said("backup", &cared_for(), Some(days)).unwrap();
        assert_eq!(on(0), ("Son yedek bugün".into(), Verdict::Good));
        assert_eq!(on(7), ("Son yedek 7 gün önce".into(), Verdict::Good));
        assert_eq!(on(8), ("Son yedek 8 gün önce".into(), Verdict::Open));
        // Saat geri alındıysa yedek gelecekte görünür; bugünden sayılır.
        let ahead = Backup {
            place: "/mnt".into(),
            at: NOW + DAY,
        };
        let found = state("backup", &cared_for(), Some(&ahead), NOW).unwrap();
        assert_eq!(found.key, "today");
    }

    /// Hiçbir şey okunamadıysa hiçbir şey söylenmez.
    #[test]
    fn what_is_unknown_is_not_said() {
        // Nova'nın kendi kaydı ya da programın olup olmadığı her zaman bilinir.
        let known = [
            "backup",
            "check-backup",
            "monitor",
            "ssh-server",
            "ssh-password",
            "check-ssh",
            "flathub",
            "reboot",
            "check-docker",
            "check-web",
            "docker",
            "server-dilhane",
            "server-izlek",
            "server-sahife",
        ];
        for task in settings().tasks() {
            let found = state(&task.id, &Seen::default(), None, NOW);
            if !known.contains(&task.id.as_str()) {
                assert_eq!(found, None, "{}", task.id);
            }
        }
        // SSH kurulu ama servisi sorulamıyor: "kapalı" denmez.
        let seen = Seen {
            ssh: Ssh {
                installed: true,
                ..Ssh::default()
            },
            ..Seen::default()
        };
        for id in ["ssh-server", "ssh-password", "check-ssh"] {
            assert_eq!(state(id, &seen, None, NOW), None, "{id}");
        }
    }
}
