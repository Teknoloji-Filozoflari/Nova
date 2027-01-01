//! Sistemin sürümü ve ondan sonrakine nasıl geçileceği.
//!
//! Yalnızca yolu bilinen ve denenen geçişler söylenir. Sürümü kendine göre
//! ilerleyen (Mint, Raspberry Pi OS, Proxmox, Fedora Silverblue) sistemde bir
//! şey görülmez; iş de gösterilmez.

use super::{Eyes, DAY};

/// Debian'da bilinen geçişler: sürümü, adı, sonrakinin sürümü ve adı.
const DEBIAN: [(&str, &str, &str, &str); 1] = [("12", "bookworm", "13", "trixie")];
/// Ubuntu'nun kendi denetleyicisi yenisi çıkınca buraya yazar.
const UBUNTU: &str = "/var/lib/ubuntu-release-upgrader/release-upgrade-available";
/// Yeni Fedora, eskisinin desteği bitmeden en az bu kadar gün önce çıkmış
/// olur. Daha erken bakılsa deneme sürümü kurulabilirdi.
const FEDORA_OVERLAP: u64 = 180;

/// Kurulu sürüm.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Release {
    /// "Debian 12".
    pub now: String,
    pub next: Option<Next>,
    /// Desteği bitti; güvenlik güncellemesi gelmez.
    pub ended: bool,
}

/// Geçilecek sürüm.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Next {
    /// "Debian 13".
    pub name: String,
    /// "13".
    pub version: String,
    /// Paket kaynaklarında değişecek ad ve yenisi. Yalnızca Debian'da.
    pub codenames: Option<(&'static str, &'static str)>,
    /// O adın geçtiği dosyalar.
    pub sources: Vec<String>,
}

pub(super) fn release(eyes: &dyn Eyes) -> Option<Release> {
    let kernel = eyes
        .read("/proc/sys/kernel/osrelease")
        .unwrap_or_default()
        .to_lowercase();
    // WSL'de sürümü Windows'taki paket belirler.
    if kernel.contains("microsoft") {
        return None;
    }
    let text = eyes.read("/etc/os-release")?;
    let field = |key: &str| os_field(&text, key);
    let version = field("VERSION_ID")?;
    let (name, next, ended) = match field("ID")? {
        "debian" if is_plain_debian(eyes) => ("Debian", debian(eyes, version)?, false),
        "ubuntu" => ("Ubuntu", ubuntu(eyes, version)?, false),
        "fedora" if can_restart_into_it(eyes) => {
            let (next, ended) = fedora(eyes.now() / DAY, version, field("SUPPORT_END")?)?;
            ("Fedora", next, ended)
        }
        _ => return None,
    };
    let next = next.map(|next| Next {
        name: format!("{name} {}", next.version),
        ..next
    });
    Some(Release {
        now: format!("{name} {version}"),
        next,
        ended,
    })
}

/// `/etc/os-release` dosyasındaki bir bilgi.
pub(super) fn os_field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let value = text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name == key).then(|| value.trim().trim_matches('"'))
    });
    value.filter(|value| !value.is_empty())
}

/// openSUSE Tumbleweed'in ve onu bir ay geriden izleyen Slowroll'un kimliği.
pub(super) fn is_rolling(eyes: &dyn Eyes) -> bool {
    let text = eyes.read("/etc/os-release").unwrap_or_default();
    let id = text.lines().find_map(|line| line.strip_prefix("ID="));
    id.is_some_and(|id| id.contains("tumbleweed") || id.contains("slowroll"))
}

/// Yükseltme yeniden başlarken yapılır; kapta systemd, değişmez Fedora'da
/// paket yöneticisinin kendisi yoktur.
fn can_restart_into_it(eyes: &dyn Eyes) -> bool {
    let is_here = |path| eyes.changed(path).is_some();
    eyes.has("dnf5") && is_here("/run/systemd/system") && !is_here("/run/ostree-booted")
}

/// Üstüne kurulan sistemler kendine de "debian" der; kaynakları başkadır.
pub(super) fn is_plain_debian(eyes: &dyn Eyes) -> bool {
    let sources = eyes.names("/etc/apt/sources.list.d");
    let raspberry = sources.iter().any(|name| name.starts_with("raspi."));
    let proxmox = ["pveversion", "proxmox-backup-manager", "pmgversion"];
    let nas = eyes.read("/etc/openmediavault/config.xml").is_some();
    !raspberry && !proxmox.iter().any(|name| eyes.has(name)) && !nas
}

/// Dıştaki boşluk "bilinmiyor", içteki "yenisi yok" demektir.
fn debian(eyes: &dyn Eyes, version: &str) -> Option<Option<Next>> {
    if DEBIAN.iter().any(|(.., last, _)| *last == version) {
        return Some(None);
    }
    let known = DEBIAN.iter().find(|(old, ..)| *old == version)?;
    let (_, codename, next, next_codename) = *known;
    // Başkasının deposunda yeni sürümün paketleri daha olmayabilir.
    let is_debians = |text: &str| {
        let line_is = |line: &str| {
            let parts = ["-updates", "-security", "-backports"];
            let part = parts
                .iter()
                .any(|p| line.contains(&format!("{codename}{p}")));
            part || line.contains(".debian.org")
        };
        let lines = || text.lines().filter(|line| !line.trim().starts_with('#'));
        lines().any(line_is) && lines().any(|line| line.contains(codename))
    };
    let mut files: Vec<String> = eyes
        .names("/etc/apt/sources.list.d")
        .into_iter()
        .filter(|name| name.ends_with(".list") || name.ends_with(".sources"))
        .map(|name| format!("/etc/apt/sources.list.d/{name}"))
        .chain(["/etc/apt/sources.list".into()])
        .collect();
    files.retain(|path| eyes.read(path).is_some_and(|text| is_debians(&text)));
    files.sort();
    Some(Some(Next {
        version: next.into(),
        codenames: Some((codename, next_codename)),
        sources: files,
        ..Next::default()
    }))
}

/// "New release '26.04.1 LTS' available."
fn ubuntu(eyes: &dyn Eyes, version: &str) -> Option<Option<Next>> {
    let told = eyes.read(UBUNTU)?;
    let next = told.split('\'').nth(1);
    // Yükseltmeden sonra haber bir süre daha yerinde durur.
    let next = next.filter(|next| !next.starts_with(version));
    Some(next.map(|next| Next {
        version: next.into(),
        ..Next::default()
    }))
}

/// Geçilecek Fedora ve bunun desteğinin bitip bitmediği.
fn fedora(today: u64, version: &str, end: &str) -> Option<(Option<Next>, bool)> {
    let (version, end): (u32, u64) = (version.parse().ok()?, day(end)?);
    let ended = today > end;
    let next = match () {
        // Sürümün desteği, iki sonrası çıktıktan sonra biter. Fedora birini
        // atlamaya izin verir.
        () if ended => version + 2,
        () if today + FEDORA_OVERLAP >= end => version + 1,
        () => return Some((None, false)),
    };
    let next = Next {
        version: next.to_string(),
        ..Next::default()
    };
    Some((Some(next), ended))
}

/// "2026-12-02": 1 Ocak 1970'ten bu yana geçen gün.
fn day(date: &str) -> Option<u64> {
    let mut parts = date.splitn(3, '-').map(|part| part.parse::<u64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Yıl martta başlarsa artık gün en sona düşer.
    let (year, month) = match month {
        1 | 2 => (year - 1, month + 9),
        _ => (year, month - 3),
    };
    let leaps = year / 4 - year / 100 + year / 400;
    Some(year * 365 + leaps + (month * 153 + 2) / 5 + day - 719_469)
}

#[cfg(test)]
mod tests {
    use super::super::super::eyes::fake::{Fake, NOW};
    use super::*;

    const OS: &str = "/etc/os-release";
    const BOOKWORM: &str = "PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\nNAME=\"Debian GNU/Linux\"\nVERSION_ID=\"12\"\nVERSION_CODENAME=bookworm\nID=debian\n";
    const NOBLE: &str = "NAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nID=ubuntu\nID_LIKE=debian\n";

    fn machine(os: &'static str) -> Fake {
        Fake {
            files: vec![(OS, os)],
            programs: &["dnf5"],
            ..Fake::default()
        }
    }

    fn fedora(version: &str, end: &str) -> Fake {
        let text = format!("NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID={version}\nSUPPORT_END={end}\nVARIANT_ID=server\n");
        Fake {
            changed: vec![("/run/systemd/system", 1)],
            ..machine(text.leak())
        }
    }

    fn next(eyes: &Fake) -> Option<String> {
        release(eyes)?.next.map(|next| next.name)
    }

    #[test]
    fn tumbleweed_has_no_releases() {
        for (id, rolls) in [
            ("ID=\"opensuse-tumbleweed\"\n", true),
            (
                "NAME=\"openSUSE Tumbleweed-Slowroll\"\nID=\"opensuse-slowroll\"\n",
                true,
            ),
            (
                "NAME=\"openSUSE Leap\"\nID=\"opensuse-leap\"\nVERSION_ID=\"16.0\"\n",
                false,
            ),
            ("", false),
        ] {
            assert_eq!(is_rolling(&machine(id)), rolls, "{id}");
        }
    }

    #[test]
    fn debian_changes_only_its_own_sources() {
        let mut eyes = machine(BOOKWORM);
        eyes.files.extend([
            ("/etc/apt/sources.list", "# deb cdrom:[bookworm]/ bookworm main\n"),
            (
                "/etc/apt/sources.list.d/debian.sources",
                "Types: deb\nURIs: http://deb.debian.org/debian\nSuites: bookworm bookworm-updates\n",
            ),
            // Bulut kalıbı: adresi başka dosyadadır, sürüm adı ele verir.
            (
                "/etc/apt/sources.list.d/bulut.list",
                "deb mirror+file:///etc/apt/mirrors/debian.list bookworm-updates main\n",
            ),
            (
                "/etc/apt/sources.list.d/docker.list",
                "deb https://download.docker.com/linux/debian bookworm stable\n",
            ),
            ("/etc/apt/sources.list.d/debian.sources.save", "http://deb.debian.org bookworm"),
        ]);
        eyes.folders.push((
            "/etc/apt/sources.list.d",
            &[
                "docker.list",
                "debian.sources",
                "bulut.list",
                "debian.sources.save",
            ],
        ));
        let seen = release(&eyes).unwrap();
        assert_eq!((seen.now.as_str(), seen.ended), ("Debian 12", false));
        let next = seen.next.unwrap();
        assert_eq!(
            (next.name.as_str(), next.version.as_str()),
            ("Debian 13", "13")
        );
        assert_eq!(next.codenames, Some(("bookworm", "trixie")));
        assert_eq!(
            next.sources,
            [
                "/etc/apt/sources.list.d/bulut.list",
                "/etc/apt/sources.list.d/debian.sources"
            ]
        );
    }

    /// Yolu bilinmeyen sürümde "yükseltme gerekmiyor" da denmez.
    #[test]
    fn a_release_without_a_known_way_is_not_shown() {
        for os in [
            "ID=debian\nVERSION_CODENAME=sid\n",
            "ID=debian\nVERSION_ID=\"11\"\n",
            "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\nVERSION_ID=\"22\"\n",
            "ID=\"almalinux\"\nID_LIKE=\"rhel centos fedora\"\nVERSION_ID=\"10.1\"\n",
            "ID=fedora\nVERSION_ID=43\n",
            "",
        ] {
            assert_eq!(release(&machine(os)), None, "{os}");
        }
        let trixie = machine("ID=debian\nVERSION_ID=\"13\"\n");
        let seen = release(&trixie).unwrap();
        assert_eq!((seen.now.as_str(), seen.next), ("Debian 13", None));
    }

    /// Debian gibi görünen ama kendi yolu olan sistemler.
    #[test]
    fn what_is_built_on_debian_goes_its_own_way() {
        let mut pi = machine(BOOKWORM);
        pi.folders
            .push(("/etc/apt/sources.list.d", &["raspi.list"]));
        assert_eq!(release(&pi), None);
        let mut proxmox = machine(BOOKWORM);
        proxmox.programs = &["pveversion"];
        assert_eq!(release(&proxmox), None);
        let mut nas = machine(BOOKWORM);
        nas.files.push(("/etc/openmediavault/config.xml", ""));
        assert_eq!(release(&nas), None);
    }

    /// NOW: 15 Ocak 2027.
    #[test]
    fn fedora_moves_when_the_next_one_is_surely_out() {
        const { assert!(NOW == 1_800_000_000) };
        assert_eq!(next(&fedora("45", "2027-11-24")), None);
        assert_eq!(next(&fedora("44", "2027-07-15")), None, "181 gün kala");
        let next_of = |version, end| next(&fedora(version, end)).unwrap();
        assert_eq!(next_of("44", "2027-07-14"), "Fedora 45", "180 gün kala");
        assert_eq!(next_of("44", "2027-01-15"), "Fedora 45", "son gün");
        assert!(!release(&fedora("44", "2027-01-15")).unwrap().ended);
        // Desteği biten sürümün iki sonrası da çıkmıştır; Fedora birini
        // atlamaya izin verir.
        assert_eq!(next_of("43", "2027-01-14"), "Fedora 45");
        assert!(release(&fedora("43", "2027-01-14")).unwrap().ended);
        assert_eq!(release(&fedora("43", "yakında")), None);
    }

    #[test]
    fn a_fedora_that_updates_as_a_whole_is_left_alone() {
        let mut eyes = fedora("43", "2026-12-02");
        assert!(release(&eyes).is_some());
        eyes.programs = &[];
        assert_eq!(release(&eyes), None, "eski dnf");
        eyes.programs = &["dnf5"];
        eyes.changed.push(("/run/ostree-booted", 1));
        assert_eq!(release(&eyes), None);
        eyes.changed.clear();
        assert_eq!(release(&eyes), None, "kap");
    }

    #[test]
    fn ubuntu_says_it_itself() {
        let with = |text: Option<&'static str>| {
            let mut eyes = machine(NOBLE);
            eyes.files.extend(text.map(|text| (UBUNTU, text)));
            release(&eyes)
        };
        assert_eq!(with(None), None, "hiç bakılmamış");
        assert_eq!(with(Some("")).unwrap().next, None);
        let told =
            "New release '26.04.1 LTS' available.\nRun 'do-release-upgrade' to upgrade to it.\n\n";
        let seen = with(Some(told)).unwrap();
        assert_eq!(seen.now, "Ubuntu 24.04");
        let next = seen.next.unwrap();
        assert_eq!(
            (next.name.as_str(), next.sources.len()),
            ("Ubuntu 26.04.1 LTS", 0)
        );
        // Yükseltmeden sonra haber bir süre daha yerinde durur.
        let stale = "New release '24.04.5 LTS' available.\n";
        assert_eq!(with(Some(stale)).unwrap().next, None);
    }

    #[test]
    fn dates_are_counted_in_days() {
        assert_eq!(day("1970-01-01"), Some(0));
        assert_eq!(day("2024-02-29"), Some(19_782));
        assert_eq!(day("2024-03-01"), Some(19_783));
        assert_eq!(day("2027-01-15"), Some(NOW / DAY));
        for wrong in ["", "2027", "2027-13-01", "2027-01-32", "yarın", "0-1-1"] {
            assert_eq!(day(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn linux_inside_windows_is_left_alone() {
        let mut eyes = machine(BOOKWORM);
        let kernel = "6.6.87.2-microsoft-standard-WSL2\n";
        eyes.files.push(("/proc/sys/kernel/osrelease", kernel));
        assert_eq!(release(&eyes), None);
    }
}
