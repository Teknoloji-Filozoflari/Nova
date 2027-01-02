//! Bir işin o anki durumu.
//!
//! Metni içerikte `states` altındadır; burada hangisi olduğu ve metindeki
//! yerlere ne yazılacağı belirlenir. Bilinmeyen durum söylenmez.

use super::fill::fill;
use super::seen::{
    Clock, Daemon, Hardened, Nightly, Nvidia, Person, Second, Seen, Swap, TimeMachine, Trim,
    Updates, Wall, Wrote, Zram, DAY,
};
use crate::config::state::Backup;
use crate::content::settings::Task;

/// Bu kadar günden eski yedek eskimiş sayılır.
const BACKUP_KEPT: u64 = 7;
/// Her gece alınması gereken yedek bundan eskiyse alınmıyordur.
const NIGHT_KEPT: u64 = 2;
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
        let value = |name: &str| match value(name) {
            Some(size) if name == "size" => Some(in_words(&size, lang)),
            value => value,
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
            _ if seen.auto_update.is_none() => good("fresh"),
            _ => open("manual"),
        },
        "user" => account(seen)?,
        "ssh-key" => key(seen)?,
        "ssh-password" | "check-ssh" => ssh_password(seen)?,
        "check-firewall" if seen.switches.contains_key("system-firewall") => {
            return state("system-firewall", seen, backup, now);
        }
        "firewall" | "check-firewall" => match seen.wall? {
            Wall::Off => urgent("off"),
            Wall::Ufw | Wall::Firewalld => good("good"),
            // Kendi kuralları olanın üstüne ikinci bir duvar kurulmaz.
            Wall::Other => good("other"),
        },
        "auto-update" => either(seen.auto_update?, "off"),
        "fail2ban" => match seen.fail2ban? {
            Daemon::Running => match unguarded(seen) {
                ports if ports.is_empty() => good("good"),
                ports => open("other-port").with("ssh_port", ports),
            },
            Daemon::Stopped => open("stopped"),
            Daemon::Missing => open("none"),
        },
        "kernel" => match seen.hardened? {
            Hardened::Yes => good("good"),
            Hardened::Partly => open("partly"),
            Hardened::No => open("none"),
        },
        "release" => {
            let release = seen.release.as_ref()?;
            let state = match &release.next {
                _ if release.ended => urgent("ended"),
                Some(next) => open("next").with("next", &next.name),
                None => good("good"),
            };
            state.with("now", &release.now)
        }
        "shell" => {
            let has = |wrote| seen.shells.iter().any(|shell| shell.wrote == wrote);
            match () {
                () if seen.shells.is_empty() => return None,
                () if has(Wrote::Nothing) => open("none"),
                () if has(Wrote::Older) => open("old"),
                () => good("good"),
            }
        }
        "zram" => match seen.zram? {
            Zram::Nova => good("good"),
            // Açan Nova değilse geri almak da onun işi değildir.
            Zram::Other => good("other"),
            Zram::Off => open("off"),
        },
        "swap-file" => match seen.swap? {
            Swap::Nova(bytes) => good("good").with("size", size(bytes)),
            Swap::Other(bytes) => good("other").with("size", size(bytes)),
            Swap::Idle => urgent("broken"),
            Swap::Off => open("off"),
        },
        "clock" => {
            let done = zone(seen)?.is_good() && name(seen)?.is_good();
            let key = if done { good("good") } else { open("open") };
            key.with("zone", seen.zone.as_ref()?)
                .with("name", seen.name.as_ref()?)
        }
        "zone" => zone(seen)?,
        "name" => name(seen)?,
        "backup" => backed_up([backup.map(|b| b.at), done(seen.nightly)], now),
        "check-backup" if seen.time_machine.is_some() => match seen.time_machine? {
            TimeMachine::On => good("mac"),
            TimeMachine::Paused => open("paused"),
            TimeMachine::Off => open("none"),
        },
        "check-backup" => {
            let at = [backup.map(|b| b.at), done(seen.nightly), done(seen.away)];
            backed_up(at, now)
        }
        "backup-nightly" => nightly(seen, seen.nightly?, "nova-backup", now),
        "backup-away" => nightly(seen, seen.away?, "nova-backup-away", now),
        // Servisler sorulamadıysa siteye ve ağa hiç bakılmamıştır.
        "site" | "private-net" if !seen.systemd => return None,
        "site" if seen.sites.is_empty() => open("none"),
        "site" => {
            let names: Vec<&str> = seen.sites.iter().map(|site| site.host.as_str()).collect();
            good("good").with("names", names.join(", "))
        }
        "private-net" => match &seen.net {
            None => open("none"),
            Some(net) if !net.running => urgent("broken"),
            Some(net) => good("good").with("n", net.devices.len()),
        },
        "net-device" => match &seen.net.as_ref()?.devices[..] {
            [] => open("none"),
            devices => {
                let names: Vec<&str> = devices.iter().map(|(name, _)| name.as_str()).collect();
                good("good").with("names", names.join(", "))
            }
        },
        "ssh-private" => match seen.net.as_ref()?.ssh {
            // Girişi kapatan kurallar duvarla birlikte durur.
            Second::On if seen.wall == Some(Wall::Off) => urgent("unguarded"),
            Second::On => good("good"),
            Second::Trying => good("trying"),
            Second::Off => open("off"),
        },
        "ssh-private-keep" => match seen.net.as_ref()?.ssh {
            Second::On => good("good"),
            Second::Trying => urgent("trying"),
            Second::Off => return None,
        },
        "ssh-second" => match seen.second? {
            Second::On => good("good"),
            // Yapılacak olan onaylamaktır, bir daha kurmak değil.
            Second::Trying => good("trying"),
            Second::Off => open("off"),
        },
        "ssh-second-keep" => match seen.second? {
            Second::On => good("good"),
            Second::Trying => urgent("trying"),
            Second::Off => return None,
        },
        "disk-reader" => either(seen.has("smartctl"), "none"),
        "disk-health" => match seen.disks.as_ref()? {
            disks if !disks.names.is_empty() => return None,
            disks if disks.virtual_ => good("virtual"),
            _ => good("silent"),
        },
        "monitor" => match seen.monitor {
            Some("btop") => good("good").with("app", "btop"),
            // Başkasını Nova kurmadı; geri almak da onun işi değildir.
            Some(app) => good("other").with("app", app),
            None => open("none"),
        },
        "unused-packages" => {
            let state = counted(seen.unused.as_ref()?.len());
            match seen.size_of(id).filter(|size| *size > 0) {
                Some(bytes) if !state.is_good() => State {
                    key: "weighed",
                    ..state.with("size", size(bytes))
                },
                _ => state,
            }
        }
        "failed-services" | "check-logs" => counted(seen.failed.as_ref()?.len()),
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
        "printer" => match seen.printing? {
            Daemon::Running => good("good"),
            Daemon::Stopped => open("stopped"),
            Daemon::Missing => open("none"),
        },
        "nvidia" => match seen.nvidia? {
            Nvidia::Working => good("good"),
            Nvidia::Waiting => urgent("late"),
            Nvidia::Missing => open("none"),
        },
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
        "dns-choose" => match seen.dns_set.as_deref()? {
            [] => open("off"),
            servers => good("good").with("names", super::dns::name(servers)),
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
        _ if seen.size_of(id).is_some() => sized(seen.size_of(id)?),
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

/// fail2ban'in kapatmadığı SSH kapıları.
fn unguarded(seen: &Seen) -> String {
    let Some(guarded) = seen.guarded.as_ref().filter(|_| seen.ssh.installed) else {
        return String::new();
    };
    let is_guarded = |port| {
        guarded
            .iter()
            .any(|(first, last)| (first..=last).contains(&port))
    };
    let ports = seen.ssh.ports.iter().filter(|port| !is_guarded(*port));
    ports.map(u16::to_string).collect::<Vec<_>>().join(", ")
}

fn zone(seen: &Seen) -> Option<State> {
    let zone = seen.zone.as_ref()?;
    Some(either(zone != "UTC", "utc").with("zone", zone))
}

fn name(seen: &Seen) -> Option<State> {
    let name = seen.name.as_ref()?;
    Some(either(!name.starts_with("localhost"), "none").with("name", name))
}

/// Sorunsuz biten son gece yedeği.
fn done(nightly: Option<Nightly>) -> Option<u64> {
    nightly?.at
}

/// Kendiliğinden alınan yedek çalışıyor mu?
fn nightly(seen: &Seen, nightly: Nightly, name: &str, now: u64) -> State {
    let failed = seen.failed.iter().flatten().any(|unit| unit == name);
    let age = nightly.at.map(|at| now.saturating_sub(at) / DAY);
    match age {
        _ if !nightly.on => open("none"),
        _ if failed => urgent("broken"),
        None => urgent("broken"),
        Some(days) if days > NIGHT_KEPT => urgent("late").with("n", days),
        Some(_) => good("good"),
    }
}

/// Yedeklerin en yenisi ne kadar eski?
fn backed_up<const N: usize>(at: [Option<u64>; N], now: u64) -> State {
    // Klasörü açılmış ama içine daha yazılmamış yedek, yedek değildir.
    let Some(at) = at.into_iter().flatten().max().filter(|at| *at > 0) else {
        return open("none");
    };
    match now.saturating_sub(at) / DAY {
        0 => good("today"),
        days => either(days <= BACKUP_KEPT, "old").with("n", days),
    }
}

/// Bu işler yapılınca açılacak yer, bayt. Ölçülemeyen sayılmaz.
pub fn weight(seen: &Seen, tasks: &[&String]) -> Option<u64> {
    let sizes = tasks.iter().filter_map(|id| seen.size_of(id));
    sizes.fold(None, |sum, size| Some(sum.unwrap_or(0) + size))
}

/// Birkaç temizlik işinin ortak durumu. Boyutların yarısı yavaş ölçülür; hepsi
/// gelmeden toplam söylenmez.
pub fn cleaned(seen: &Seen, tasks: &[&String]) -> Option<State> {
    let bytes = weight(seen, tasks).filter(|_| seen.whole)?;
    let left = |id: &&String| state(id, seen, None, 0).is_some_and(|state| !state.is_good());
    // Boyutu bilinmeyen bir iş kaldıysa ne "temiz" ne de "0 KB" denir.
    (bytes > 0 || !tasks.iter().any(left)).then(|| sized(bytes))
}

fn counted(count: usize) -> State {
    either(count == 0, "some").with("n", count)
}

fn sized(bytes: u64) -> State {
    either(bytes == 0, "some").with("size", size(bytes))
}

/// "512 MB", "3.2 GB", "20 GB". Ayracı [`in_words`] dile çevirir.
pub fn size(bytes: u64) -> String {
    const MB: u64 = 1_000_000;
    match bytes {
        0..MB => format!("{} KB", bytes.div_ceil(1000)),
        _ if bytes < 1000 * MB => format!("{} MB", bytes / MB),
        _ if bytes < 10_000 * MB => {
            let tenths = bytes / (100 * MB);
            format!("{}.{} GB", tenths / 10, tenths % 10)
        }
        _ => format!("{} GB", bytes / MB / 1000),
    }
}

/// Boyutun o dildeki yazılışı: İngilizceden başka dillerde "3,2 GB".
pub fn in_words(size: &str, lang: &str) -> String {
    match lang {
        "en" => size.into(),
        _ => size.replace('.', ","),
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
    use super::super::seen::Shell;
    use std::collections::BTreeSet;

    use super::super::seen::{Disks, Net, Next, Release, Site, Ssh};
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
            hardened: Some(Hardened::Yes),
            zram: Some(Zram::Nova),
            swap: Some(Swap::Nova(2_147_479_552)),
            shells: vec![shell(Wrote::Same)],
            release: on("Debian 13", None, false),
            zone: Some("Europe/Istanbul".into()),
            name: Some("evsunucu".into()),
            clock: Some(Clock::Synced),
            failed: Some(vec![]),
            disk: Some(30),
            unused: Some(vec![]),
            sizes: [("package-cache", 0), ("old-logs", 0)].into(),
            trim: Some(Trim::On),
            monitor: Some("btop"),
            flathub: true,
            printing: Some(Daemon::Running),
            nvidia: Some(Nvidia::Working),
            dns: Some(vec!["1.1.1.1".into()]),
            dns_set: Some(vec!["1.1.1.1".into()]),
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
            hardened: Some(Hardened::No),
            zram: Some(Zram::Off),
            swap: Some(Swap::Off),
            release: on("Fedora 43", Some("Fedora 45"), true),
            zone: Some("UTC".into()),
            name: Some("localhost".into()),
            clock: Some(Clock::ByHand),
            failed: Some(vec!["nginx".into(), "foo.mount".into()]),
            disk: Some(93),
            unused: Some(vec!["a".into(), "b".into()]),
            sizes: [("package-cache", 24_337_082), ("old-logs", 104_000_000)].into(),
            trim: Some(Trim::Off),
            monitor: None,
            flathub: false,
            printing: Some(Daemon::Missing),
            nvidia: Some(Nvidia::Missing),
            docker: true,
            web: vec!["nginx", "Caddy"],
            dns: Some(vec![]),
            dns_set: Some(vec![]),
            ..cared_for()
        }
    }

    fn on(now: &str, next: Option<&str>, ended: bool) -> Option<Release> {
        Some(Release {
            now: now.into(),
            next: next.map(|name| Next {
                name: name.into(),
                ..Next::default()
            }),
            ended,
        })
    }

    #[test]
    fn a_release_without_support_is_urgent() {
        let seen = |release| Seen {
            release,
            ..cared_for()
        };
        let old = seen(on("Fedora 43", Some("Fedora 45"), true));
        let old = said("release", &old, None).unwrap();
        assert_eq!(
            old,
            ("Fedora 43 artık güncelleme almıyor".into(), Verdict::Urgent)
        );
        let next = seen(on("Debian 12", Some("Debian 13"), false));
        let next = said("release", &next, None).unwrap();
        assert_eq!(next, ("Debian 13 çıktı".into(), Verdict::Open));
        assert_eq!(said("release", &seen(None), None), None);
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
        let state = state_of(id, seen, backup.as_ref())?;
        let task = settings().task(id).unwrap();
        let text = state.text(task, "tr");
        Some((
            text.unwrap_or_else(|| panic!("{id}: {state:?}")),
            state.verdict,
        ))
    }

    /// Birkaç işi birden yapanın durumu parçalarından çıkar.
    fn state_of(id: &str, seen: &Seen, backup: Option<&Backup>) -> Option<State> {
        let sums: Vec<&String> = settings().task(id)?.sums.iter().collect();
        match sums.is_empty() {
            true => state(id, seen, backup, NOW),
            false => cleaned(seen, &sums),
        }
    }

    /// Linux olmayan bir sistem: bütün ayarları yapılmış ya da yapılmamış.
    fn another(done: bool) -> Seen {
        let ids = [
            "codecs",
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
            "web-search",
            "end-task",
            "ad-id",
            "long-paths",
            "wsl",
            "path-bar",
            "animations",
            "fixed-spaces",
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

    const EVERY_SIZE: [&str; 11] = [
        "dev-caches",
        "package-cache",
        "flatpak-unused",
        "old-logs",
        "unused-packages",
        "thumbnails",
        "temp-files",
        "error-reports",
        "xcode-leftovers",
        "trash",
        "docker-unused",
    ];

    /// Durumları birbirinden ayrı makineler.
    fn shell(wrote: Wrote) -> Shell {
        Shell {
            file: "/home/ayse/.bashrc".into(),
            lines: &[],
            wrote,
        }
    }

    #[test]
    fn a_shell_is_ready_when_every_file_has_novas_lines() {
        let said = |wrote: &[Wrote]| {
            let seen = Seen {
                shells: wrote.iter().map(|wrote| shell(*wrote)).collect(),
                ..Seen::default()
            };
            state_of("shell", &seen, None).map(|state| (state.key, state.is_good()))
        };
        use Wrote::{Nothing, Older, Same};
        assert_eq!(said(&[]), None);
        assert_eq!(said(&[Same]), Some(("good", true)));
        assert_eq!(said(&[Nothing]), Some(("none", false)));
        assert_eq!(said(&[Same, Older]), Some(("old", false)));
        assert_eq!(said(&[Older, Nothing]), Some(("none", false)));
    }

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
                    seen.hardened = Some(Hardened::Partly);
                    seen.zram = Some(Zram::Other);
                    seen.swap = Some(Swap::Other(1_073_737_728));
                    seen.shells = vec![shell(Wrote::Older)];
                    seen.release = on("Debian 12", Some("Debian 13"), false);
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
                    seen.shells = vec![shell(Wrote::Same), shell(Wrote::Nothing)];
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
            (change(&|seen| seen.guarded = Some(vec![(80, 80)])), None),
            (change(&|seen| seen.swap = Some(Swap::Idle)), None),
            (change(&|seen| seen.printing = Some(Daemon::Stopped)), None),
            (change(&|seen| seen.nvidia = Some(Nvidia::Waiting)), None),
            (
                change(&|seen| {
                    seen.time_machine = Some(TimeMachine::On);
                    seen.switches.insert("check-encryption", true);
                }),
                None,
            ),
            (
                change(&|seen| {
                    seen.time_machine = Some(TimeMachine::Paused);
                    seen.switches.insert("check-encryption", false);
                }),
                None,
            ),
            // Arch: güncel, ama kendiliğinden güncellenmek diye bir şey yok.
            (
                change(&|seen| {
                    seen.updates = Some(Updates::default());
                    seen.auto_update = None;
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
            (
                change(&|seen| {
                    seen.unused = Some(vec!["a".into(), "b".into()]);
                    seen.sizes = EVERY_SIZE.map(|id| (id, 2_500_000_000)).into();
                }),
                None,
            ),
            (
                change(&|seen| seen.sizes = EVERY_SIZE.map(|id| (id, 0)).into()),
                None,
            ),
            (
                change(&|seen| {
                    seen.present.insert("smartctl".into());
                    seen.disks = Some(Disks::default());
                }),
                None,
            ),
            (
                change(&|seen| {
                    seen.present.remove("smartctl");
                    seen.disks = Some(Disks {
                        names: Vec::new(),
                        virtual_: true,
                    });
                }),
                None,
            ),
            (
                change(&|seen| seen.net = Some(net(Second::On, &["telefon"]))),
                None,
            ),
            (
                change(&|seen| seen.net = Some(net(Second::Trying, &["telefon"]))),
                None,
            ),
            (
                change(&|seen| {
                    seen.net = Some(net(Second::On, &["telefon"]));
                    seen.wall = Some(Wall::Off);
                }),
                None,
            ),
            (
                change(&|seen| {
                    let host = "ornek.com".into();
                    let port = "3000".into();
                    seen.sites = vec![Site { host, port }];
                    seen.net = Some(net(Second::Off, &[]));
                }),
                None,
            ),
            (
                change(&|seen| {
                    let broken = Net {
                        running: false,
                        ..net(Second::Off, &[])
                    };
                    seen.net = Some(broken);
                }),
                None,
            ),
            (another(true), None),
            (another(false), None),
            (change(&|seen| guard(seen, Second::On, 0)), None),
            (change(&|seen| guard(seen, Second::Trying, 9)), None),
            (change(&|seen| seen.second = Some(Second::Off)), None),
            (
                change(&|seen| seen.nightly = Some(Nightly::default())),
                None,
            ),
            (change(&|seen| seen.away = Some(Nightly::default())), None),
            (
                change(&|seen| {
                    seen.failed = Some(vec!["nova-backup".into(), "nova-backup-away".into()]);
                    let night = Some(Nightly { on: true, at: None });
                    (seen.nightly, seen.away) = (night, night);
                    seen.switches.insert("tell-phone", false);
                    seen.switches.insert("docker-wall", false);
                }),
                None,
            ),
        ]
    }

    fn net(ssh: Second, devices: &[&str]) -> Net {
        let device = |name: &&str| (name.to_string(), "10.86.77.2".to_string());
        Net {
            host: "203.0.113.7".into(),
            devices: devices.iter().map(device).collect(),
            running: true,
            ssh,
        }
    }

    /// Koruyucuların hepsi kurulu, son gece yedeği `days` gün önce.
    fn guard(seen: &mut Seen, second: Second, days: u64) {
        let night = Nightly {
            on: true,
            at: Some(NOW - days * DAY),
        };
        (seen.nightly, seen.away, seen.second) = (Some(night), Some(night), Some(second));
        for name in ["tell-phone", "docker-wall"] {
            seen.switches.insert(name, true);
        }
    }

    #[test]
    fn every_state_has_its_text_and_every_text_its_state() {
        let mut met = BTreeSet::new();
        for (seen, days) in samples() {
            let backup = days.map(backup);
            for task in settings().tasks() {
                let Some(state) = state_of(&task.id, &seen, backup.as_ref()) else {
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
    fn everything_safe_is_added_up() {
        let mut seen = cared_for();
        seen.sizes = [("package-cache", 3_000_000_000), ("trash", 9_000_000_000)].into();
        seen.sizes.insert("thumbnails", 250_000_000);
        let said = |seen: &Seen| said("clean-all", seen, None);
        let text = |text: &str, verdict| Some((text.to_string(), verdict));
        assert_eq!(said(&seen), text("3,2 GB yer açılır", Verdict::Open));
        seen.whole = false;
        assert_eq!(said(&seen), None, "yarısı ölçülmedi");
        seen.whole = true;
        seen.sizes = [("package-cache", 0), ("trash", 5)].into();
        assert_eq!(said(&seen), text("Temiz", Verdict::Good));
        seen.unused = Some(vec!["a".into()]);
        assert_eq!(said(&seen), None, "paketin boyutu bilinmiyor");
        seen.sizes.clear();
        assert_eq!(said(&seen), None);
    }

    #[test]
    fn a_size_is_written_the_way_people_say_it() {
        for (bytes, tr, en) in [
            (0, "0 KB", "0 KB"),
            (1, "1 KB", "1 KB"),
            (999_999_999, "999 MB", "999 MB"),
            (1_000_000_000, "1,0 GB", "1.0 GB"),
            (3_290_000_000, "3,2 GB", "3.2 GB"),
            (20_900_000_000, "20 GB", "20 GB"),
        ] {
            let written = size(bytes);
            assert_eq!(in_words(&written, "tr"), tr);
            assert_eq!(in_words(&written, "en"), en);
        }
    }

    #[test]
    fn a_cared_for_server_has_nothing_left() {
        for id in &settings().setup {
            let (text, verdict) = said(id, &cared_for(), Some(0)).unwrap();
            assert_eq!(verdict, Verdict::Good, "{id}: {text}");
        }
        // Disk şifresine yalnızca Mac'te bakılır.
        let mac = |id: &&String| *id == "check-encryption";
        for id in settings().checks.iter().filter(|id| !mac(id)) {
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
    fn a_closed_ssh_is_open_again_without_the_firewall() {
        let mut seen = cared_for();
        seen.net = Some(net(Second::On, &["telefon"]));
        let verdict = |seen: &Seen| said("ssh-private", seen, None).unwrap().1;
        assert_eq!(verdict(&seen), Verdict::Good);
        seen.wall = Some(Wall::Off);
        assert_eq!(verdict(&seen), Verdict::Urgent);
        seen.wall = None;
        assert_eq!(verdict(&seen), Verdict::Good, "duvara bakılamadı");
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

    /// Çalışan ama SSH'ın kapısını bilmeyen fail2ban bitmiş iş değildir.
    #[test]
    fn a_fail2ban_that_misses_the_ssh_port_is_not_done() {
        let mut seen = cared_for();
        let said = |seen: &Seen| said("fail2ban", seen, None).unwrap();
        seen.ssh.ports = vec![22, 2222, 2205];
        seen.guarded = Some(vec![(22, 22), (2200, 2210)]);
        assert_eq!(
            said(&seen),
            ("2222 kapısını korumuyor".into(), Verdict::Open)
        );
        let good = ("fail2ban çalışıyor".to_string(), Verdict::Good);
        seen.guarded = Some(vec![(0, 65535)]);
        assert_eq!(said(&seen), good);
        // Anlaşılmayan ayara bir şey denmez.
        seen.guarded = None;
        assert_eq!(said(&seen), good);
        seen.guarded = Some(vec![(80, 80)]);
        seen.ssh.installed = false;
        assert_eq!(said(&seen), good);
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
            "disk-reader",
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
