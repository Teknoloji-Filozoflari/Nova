//! Masaüstü Linux'un parçaları: yazdırma, video çözücüler ve ekran kartı.

use super::release::{is_plain_debian, os_field};
use super::{Daemon, Eyes, Family, Seen, Units};

/// Sistemde tanımlı bütün PCI aygıtları.
const PCI: &str = "/sys/bus/pci/devices";
const NVIDIA: &str = "0x10de";
/// Çekirdeğin açık modüllerinin tanıdığı ilk kart: GTX 16 ve RTX 20.
const OPEN_MODULES: u32 = 0x1e00;
/// Debian'ın kendi deposundaki sürücünün tanıdığı ilk kart ve tanımadığı ilk
/// kart: GTX 750 ile RTX 50 arası.
const DEBIAN_CARDS: std::ops::Range<u32> = 0x1340..0x2900;
/// Son baytı 1 ise bilgisayar yalnızca imzalı modülleri yükler.
const SECURE_BOOT: &str =
    "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
/// Debian'ın özgür olmayan paketlerini de verdiği, Nova'nın ekleyeceği adres.
const DEBIAN: &str = "https://deb.debian.org/debian";

/// Video çözücüler; sonradan okunur.
pub(super) const CODECS: &str = "codecs";

/// NVIDIA kartının sürücüsü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nvidia {
    Working,
    /// Kurulu ama yüklü değil: yeniden başlatmayı bekliyor.
    Waiting,
    Missing,
}

impl Seen {
    pub(super) fn see_desktop(
        &mut self,
        eyes: &dyn Eyes,
        units: &Units,
        family: Family,
        boxed: bool,
    ) {
        let on = |unit: &&str| units.is_enabled(unit) || units.is_active(unit);
        self.printing = units.known.then(|| {
            if eyes.changed("/usr/sbin/cupsd").is_none() && !eyes.has("cupsd") {
                Daemon::Missing
            } else if ["cups.socket", "cups.service"].iter().any(on) {
                Daemon::Running
            } else {
                Daemon::Stopped
            }
        });
        let text = eyes.read("/etc/os-release").unwrap_or_default();
        let id = os_field(&text, "ID").unwrap_or_default();
        // Değişmez Fedora'da paketler böyle kurulmaz.
        if id == "fedora" && eyes.changed("/run/ostree-booted").is_none() {
            self.fedora = os_field(&text, "VERSION_ID").map(str::to_string);
        }
        if boxed {
            return;
        }
        // Kartı olmayanda gerisine bakılmaz.
        let cards = nvidia_cards(eyes);
        if cards.is_empty() {
            return;
        }
        // Sürücü kartların hepsini tanımalı; tanımadığı karanlık kalır.
        let open = cards.iter().all(|card| *card >= OPEN_MODULES);
        let kernel = eyes.read("/proc/sys/kernel/osrelease").unwrap_or_default();
        let kernel = kernel.trim();
        self.lts = kernel.ends_with("-lts");
        let signed_only = || eyes.read(SECURE_BOOT).is_some_and(|t| t.ends_with('\u{1}'));
        let fits = match family {
            // Ubuntu kartı kendi tanır, modülleri de imzalıdır.
            Family::Apt if id == "ubuntu" => true,
            Family::Apt if id == "debian" && is_plain_debian(eyes) => {
                self.suite = os_field(&text, "VERSION_CODENAME").map(str::to_string);
                let sources = debian_sources(eyes);
                // İkisi ayrı depolardan geliyorsa Debian'ınkiler açık değildir.
                self.nonfree = sources.lines().any(|line| {
                    let has = |part: &str| line.split_whitespace().any(|word| word == part);
                    has("non-free") && has("contrib")
                });
                // Aynı adres iki ayrı anahtarla yazılırsa apt hiç çalışmaz.
                let mut words = sources.split_whitespace();
                let same = words.any(|word| word.trim_end_matches('/') == DEBIAN);
                let clash = !self.nonfree && same;
                // Başka bölümden gelen yeni çekirdeğe modül hazırlanmaz. Çekirdeği
                // bilinmeyen sürümde bu ayırt edilemez.
                let own = match self.suite.as_deref() {
                    Some("bookworm") => kernel.starts_with("6.1."),
                    Some("trixie") => kernel.starts_with("6.12."),
                    _ => false,
                };
                let known = kernel.ends_with("-amd64") && own;
                let fits = cards.iter().all(|card| DEBIAN_CARDS.contains(card));
                known && !clash && fits && !signed_only()
            }
            Family::Dnf => self.fedora.is_some() && open && !signed_only(),
            // Hazır modüller yalnızca Arch'ın kendi iki çekirdeği içindir.
            Family::Pacman => {
                let own = self.lts || kernel.contains("-arch");
                own && open && !signed_only()
            }
            _ => false,
        };
        let state = if eyes.changed("/proc/driver/nvidia/version").is_some() {
            Nvidia::Working
        } else if eyes.has("nvidia-smi") {
            Nvidia::Waiting
        } else {
            Nvidia::Missing
        };
        self.nvidia = fits.then_some(state);
    }

    /// Video çözücüler kurulu mu?
    pub(super) fn see_codecs(&mut self, eyes: &dyn Eyes, family: Family) {
        let asked: &[&str] = match family {
            Family::Apt => &[
                "dpkg-query",
                "-W",
                "-f",
                "${db:Status-Status}",
                "gstreamer1.0-libav",
            ],
            Family::Dnf if self.fedora.is_some() => &["rpm", "-q", "ffmpeg-libs"],
            Family::Pacman => &["pacman", "-Q", "gst-libav"],
            Family::Zypper => &["rpm", "-q", "--whatprovides", "libavcodec-full"],
            _ => return,
        };
        let found = eyes.run(asked).map(|(code, text)| match family {
            // Kaldırılan paketin ayarları dururken de 0 döner.
            Family::Apt => code == 0 && text == "installed",
            _ => code == 0,
        });
        self.switch(CODECS, found);
    }
}

/// Bilgisayardaki NVIDIA ekran kartları.
fn nvidia_cards(eyes: &dyn Eyes) -> Vec<u32> {
    let cards = eyes.names(PCI).into_iter().filter_map(|name| {
        let read = |file: &str| eyes.read(&format!("{PCI}/{name}/{file}"));
        // 0x03: ekran aygıtları.
        let shows = read("class")?.starts_with("0x03");
        if !shows || read("vendor")?.trim() != NVIDIA {
            return None;
        }
        u32::from_str_radix(read("device")?.trim().strip_prefix("0x")?, 16).ok()
    });
    cards.collect()
}

/// Paket kaynaklarının kapatılmamış satırları.
fn debian_sources(eyes: &dyn Eyes) -> String {
    let own = eyes.names("/etc/apt/sources.list.d").into_iter();
    let own = own
        // Nova'nın kendi eklediği.
        .filter(|name| name != "nova-nonfree.sources")
        .filter(|name| name.ends_with(".list") || name.ends_with(".sources"))
        .map(|name| format!("/etc/apt/sources.list.d/{name}"));
    let all = own.chain(["/etc/apt/sources.list".into()]);
    let texts: Vec<String> = all.filter_map(|path| eyes.read(&path)).collect();
    let lines = texts.iter().flat_map(|text| text.lines());
    let open = lines.filter(|line| !line.trim_start().starts_with('#'));
    open.fold(String::new(), |all, line| {
        // Girintili satır, üstündeki alanın devamıdır.
        let rest = line.trim_start();
        let goes_on = rest.len() < line.len() && !rest.starts_with("deb");
        all + if goes_on { " " } else { "\n" } + rest
    })
}

#[cfg(test)]
mod tests {
    use super::super::{UNITS, UNIT_FACTS};
    use super::*;
    use crate::settings::eyes::fake::Fake;

    const CARD: &str = "/sys/bus/pci/devices/0000:01:00.0/";

    fn look(eyes: &Fake, family: Family) -> Seen {
        Seen::glance(eyes, family)
    }

    fn with_card(id: &'static str, os: &'static str, kernel: &'static str) -> Fake {
        Fake {
            folders: vec![(PCI, &["0000:00:02.0", "0000:01:00.0", "0000:01:00.1"])],
            files: vec![
                ("/sys/bus/pci/devices/0000:00:02.0/class", "0x030000\n"),
                ("/sys/bus/pci/devices/0000:00:02.0/vendor", "0x8086\n"),
                ("/sys/bus/pci/devices/0000:00:02.0/device", "0x3e98\n"),
                // Kartın ses aygıtı da NVIDIA'nındır.
                ("/sys/bus/pci/devices/0000:01:00.1/class", "0x040300\n"),
                ("/sys/bus/pci/devices/0000:01:00.1/vendor", "0x10de\n"),
                ("/sys/bus/pci/devices/0000:01:00.1/device", "0x0e0f\n"),
                ("/sys/bus/pci/devices/0000:01:00.0/class", "0x030000\n"),
                ("/sys/bus/pci/devices/0000:01:00.0/vendor", "0x10de\n"),
                ("/sys/bus/pci/devices/0000:01:00.0/device", id),
                ("/etc/os-release", os),
                ("/proc/sys/kernel/osrelease", kernel),
            ],
            ..Fake::default()
        }
    }

    const UBUNTU: &str = "ID=ubuntu\nVERSION_ID=\"24.04\"\n";
    const DEBIAN_13: &str = "ID=debian\nVERSION_ID=\"13\"\nVERSION_CODENAME=trixie\n";
    const FEDORA: &str = "ID=fedora\nVERSION_ID=45\n";
    const ARCH: &str = "ID=arch\n";

    #[test]
    fn the_driver_is_offered_only_where_it_fits_the_card() {
        let offered = |id, os, kernel, family| look(&with_card(id, os, kernel), family).nvidia;
        let missing = Some(Nvidia::Missing);
        let gtx_1060 = "0x1c03\n";
        let rtx_3060 = "0x2503\n";
        let rtx_5090 = "0x2b85\n";
        for (os, kernel, family, cards) in [
            (
                UBUNTU,
                "6.8.0-90-generic\n",
                Family::Apt,
                [true, true, true],
            ),
            (
                DEBIAN_13,
                "6.12.57+deb13-amd64\n",
                Family::Apt,
                [true, true, false],
            ),
            (
                "ID=debian\nVERSION_CODENAME=forky\n",
                "7.0.5+deb14-amd64\n",
                Family::Apt,
                [false; 3],
            ),
            (DEBIAN_13, "6.12.57+deb13-arm64\n", Family::Apt, [false; 3]),
            (DEBIAN_13, "6.17.8+deb13-amd64\n", Family::Apt, [false; 3]),
            (
                FEDORA,
                "6.19.0-300.fc45.x86_64\n",
                Family::Dnf,
                [false, true, true],
            ),
            ("ID=\"almalinux\"\n", "6.12.0\n", Family::Dnf, [false; 3]),
            (
                ARCH,
                "7.3.11-arch1-2\n",
                Family::Pacman,
                [false, true, true],
            ),
            (ARCH, "6.18.9-1-lts\n", Family::Pacman, [false, true, true]),
            (
                "ID=cachyos\n",
                "7.3.11-1-cachyos\n",
                Family::Pacman,
                [false; 3],
            ),
            (
                "ID=\"linuxmint\"\n",
                "6.8.0-90-generic\n",
                Family::Apt,
                [false; 3],
            ),
        ] {
            let found = [gtx_1060, rtx_3060, rtx_5090].map(|id| offered(id, os, kernel, family));
            assert_eq!(
                found,
                cards.map(|fits| missing.filter(|_| fits)),
                "{os}{kernel}"
            );
        }
        // Eski kart uyar, yanındaki yeni uymaz.
        let mut two = with_card(gtx_1060, DEBIAN_13, "6.12.57+deb13-amd64\n");
        two.files.retain(|(path, _)| !path.contains("0000:00:02.0"));
        two.files.extend([
            ("/sys/bus/pci/devices/0000:00:02.0/class", "0x030000\n"),
            ("/sys/bus/pci/devices/0000:00:02.0/vendor", "0x10de\n"),
            ("/sys/bus/pci/devices/0000:00:02.0/device", rtx_5090),
        ]);
        assert_eq!(look(&two, Family::Apt).nvidia, None);
        let mut amd = with_card(rtx_3060, UBUNTU, "6.8.0-90-generic\n");
        amd.files.retain(|(path, _)| !path.starts_with(CARD));
        assert_eq!(look(&amd, Family::Apt).nvidia, None, "kart yok");
    }

    /// İmzasız modül yüklenmez; kurmak ekranı karartabilirdi.
    #[test]
    fn secure_boot_leaves_only_signed_drivers() {
        let locked = |on, os, kernel, family| {
            let mut eyes = with_card("0x2503\n", os, kernel);
            eyes.files.push((SECURE_BOOT, on));
            look(&eyes, family).nvidia.is_some()
        };
        let (on, off) = ("\u{6}\0\0\0\u{1}", "\u{6}\0\0\0\0");
        for (os, kernel, family) in [
            (FEDORA, "6.19.0-300.fc45.x86_64\n", Family::Dnf),
            (ARCH, "7.3.11-arch1-2\n", Family::Pacman),
            (DEBIAN_13, "6.12.57+deb13-amd64\n", Family::Apt),
        ] {
            assert!(!locked(on, os, kernel, family) && locked(off, os, kernel, family));
        }
        assert!(locked(on, UBUNTU, "6.8.0-90-generic\n", Family::Apt));
    }

    #[test]
    fn the_driver_waits_for_a_restart() {
        let mut eyes = with_card("0x2503\n", ARCH, "7.3.11-arch1-2\n");
        eyes.programs = &["nvidia-smi"];
        assert_eq!(look(&eyes, Family::Pacman).nvidia, Some(Nvidia::Waiting));
        eyes.changed.push(("/proc/driver/nvidia/version", 1));
        assert_eq!(look(&eyes, Family::Pacman).nvidia, Some(Nvidia::Working));
        // Kap, onu çalıştıran makinenin kartını görür.
        eyes.changed.push(("/.dockerenv", 1));
        assert_eq!(look(&eyes, Family::Pacman).nvidia, None);
    }

    #[test]
    fn debian_sources_are_read_before_adding_one() {
        let seen = |list: &'static str| {
            let mut eyes = with_card("0x2503\n", DEBIAN_13, "6.12.57+deb13-amd64\n");
            eyes.files.push(("/etc/apt/sources.list", list));
            look(&eyes, Family::Apt)
        };
        let plain = seen("deb http://deb.debian.org/debian/ trixie main non-free-firmware\n");
        assert!(plain.nvidia.is_some() && !plain.nonfree);
        assert_eq!(plain.suite.as_deref(), Some("trixie"));
        let full = seen("deb https://deb.debian.org/debian trixie main contrib non-free\n");
        assert!(full.nvidia.is_some() && full.nonfree);
        let clash = seen("deb https://deb.debian.org/debian trixie main\n");
        assert_eq!(clash.nvidia, None);
        let closed = seen("deb http://deb.debian.org/debian trixie main\n # deb https://deb.debian.org/debian trixie contrib non-free\n");
        assert!(closed.nvidia.is_some() && !closed.nonfree);
        let security = seen("deb http://deb.debian.org/debian trixie main\ndeb https://deb.debian.org/debian-security trixie-security main\n");
        assert!(security.nvidia.is_some());
        let slash = seen("deb https://deb.debian.org/debian/ trixie main\n");
        assert_eq!(slash.nvidia, None);
        let others = seen("deb http://deb.debian.org/debian trixie main\ndeb https://a.example/debian trixie contrib\ndeb https://b.example trixie main non-free\n");
        assert!(others.nvidia.is_some() && !others.nonfree);
        let folded = seen("Types: deb\nURIs: https://deb.debian.org/debian\nSuites: trixie\nComponents: main contrib\n# kapalı\n non-free\n");
        assert!(folded.nvidia.is_some() && folded.nonfree);
        let indented = seen("deb http://deb.debian.org/debian trixie contrib\n deb https://b.example trixie non-free\n");
        assert!(indented.nvidia.is_some() && !indented.nonfree);
    }

    #[test]
    fn printing_is_on_when_its_service_starts() {
        let on = "Id=cups.service\nActiveState=inactive\nUnitFileState=enabled\n";
        let off = "Id=cups.service\nActiveState=inactive\nUnitFileState=disabled\n";
        let units: Vec<&str> = UNITS.split_whitespace().collect();
        let asked = format!("systemctl show {UNIT_FACTS} {}", units.join(" "));
        let asked: &'static str = Box::leak(asked.into_boxed_str());
        let seen = |units: &'static str, here: bool| {
            let mut eyes = Fake {
                answers: vec![(asked, 0, units)],
                ..Fake::default()
            };
            if here {
                eyes.changed.push(("/usr/sbin/cupsd", 1));
            }
            look(&eyes, Family::Apt).printing
        };
        assert_eq!(seen(on, true), Some(Daemon::Running));
        assert_eq!(seen(off, true), Some(Daemon::Stopped));
        assert_eq!(seen(off, false), Some(Daemon::Missing));
        assert_eq!(look(&Fake::default(), Family::Apt).printing, None);
    }

    #[test]
    fn codecs_are_told_by_their_package() {
        let seen = |family, answer, fedora: bool| {
            let eyes = Fake {
                answers: vec![answer],
                ..Fake::default()
            };
            let mut seen = Seen {
                fedora: fedora.then(|| "45".into()),
                ..Seen::default()
            };
            seen.see_codecs(&eyes, family);
            seen.switches.get("codecs").copied()
        };
        let dpkg = "dpkg-query -W -f ${db:Status-Status} gstreamer1.0-libav";
        assert_eq!(seen(Family::Apt, (dpkg, 0, "installed"), false), Some(true));
        assert_eq!(
            seen(Family::Apt, (dpkg, 0, "config-files"), false),
            Some(false)
        );
        assert_eq!(seen(Family::Apt, (dpkg, 1, ""), false), Some(false));
        let rpm = ("rpm -q ffmpeg-libs", 0, "ffmpeg-libs-8.0");
        assert_eq!(seen(Family::Dnf, rpm, true), Some(true));
        assert_eq!(seen(Family::Dnf, rpm, false), None, "Red Hat'ta bu yol yok");
        let full = "rpm -q --whatprovides libavcodec-full";
        assert_eq!(
            seen(Family::Zypper, (full, 1, "no package"), false),
            Some(false)
        );
        assert_eq!(
            seen(Family::Pacman, ("pacman -Q gst-libav", 0, ""), false),
            Some(true)
        );
    }
}
