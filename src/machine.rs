//! Nova'nın açık olduğu makine: hangi sistem, adı ne, sunucu mu, şu an ne
//! durumda?
//!
//! Sistem `/etc/os-release` dosyasından, sunucu olup olmadığı kurulu
//! masaüstü oturumlarından anlaşılır. Ölçümler `/proc` ve `statvfs` ile
//! okunur; süreç başlatılmaz. Ölçülemeyen değer `None` kalır ve ekranda
//! yazılmaz.

use std::time::{Duration, Instant};

/// Listelerin ve komutların göre seçildiği sistem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum System {
    Debian,
    Ubuntu,
    Fedora,
    Arch,
    OpenSuse,
    NixOs,
    /// Yukarıdakilerden biri olmayan Linux.
    Linux,
    MacOs,
    Windows,
    /// Android'de Termux.
    Android,
}

/// Ayar komutları aynı olan sistemler. Öbürlerinin ailesi kendisidir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// Debian ve Ubuntu.
    Apt,
    /// Fedora ve akrabaları.
    Dnf,
    /// Arch ve akrabaları: CachyOS, Manjaro, EndeavourOS.
    Pacman,
    /// openSUSE: Leap, Tumbleweed ve akrabaları.
    Zypper,
    /// Ayarları `configuration.nix` dosyasında duran NixOS.
    Nix,
    /// Yalnızca her Linux'ta aynı olan işler gösterilir.
    Other,
    Mac,
    Windows,
    /// Android'de Termux.
    Termux,
}

/// Makinenin işi. Önerileri ve sıralamayı belirler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Server,
    Desktop,
}

/// Tanınan makine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    pub system: System,
    /// Ekranda görünen ad: "Debian 13".
    pub name: String,
    pub role: Role,
}

/// `os-release` dışındaki işaretler. Testler gerçek makineye bakmadan verir.
#[derive(Debug, Clone, Copy, Default)]
pub struct Signs {
    /// `std::env::consts::OS`.
    pub os: &'static str,
    pub termux: bool,
    pub wsl: bool,
    /// Kurulu bir masaüstü oturumu var mı?
    pub desktop_sessions: bool,
}

/// O anki ölçümler.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Readings {
    /// İşlemci kullanımı, yüzde.
    pub cpu: Option<u8>,
    /// Kullanılan ve toplam bellek (bayt).
    pub memory: Option<(u64, u64)>,
    /// Kullanılan ve toplam disk (bayt).
    pub disk: Option<(u64, u64)>,
}

/// Ölçümleri belirli aralıklarla tazeler.
#[derive(Debug, Default)]
pub struct Meter {
    last: Option<Instant>,
    cpu: Option<(u64, u64)>,
    readings: Readings,
}

impl System {
    pub const ALL: [Self; 10] = [
        Self::Debian,
        Self::Ubuntu,
        Self::Fedora,
        Self::Arch,
        Self::OpenSuse,
        Self::NixOs,
        Self::Linux,
        Self::MacOs,
        Self::Windows,
        Self::Android,
    ];

    /// İstem satırında ve kayıtlarda kullanılan kısa ad.
    pub fn id(self) -> &'static str {
        match self {
            Self::Debian => "debian",
            Self::Ubuntu => "ubuntu",
            Self::Fedora => "fedora",
            Self::Arch => "arch",
            Self::OpenSuse => "opensuse",
            Self::NixOs => "nixos",
            Self::Linux => "linux",
            Self::MacOs => "mac",
            Self::Windows => "windows",
            Self::Android => "android",
        }
    }

    /// Ekranda yazan ad.
    pub fn name(self) -> &'static str {
        match self {
            Self::Debian => "Debian",
            Self::Ubuntu => "Ubuntu",
            Self::Fedora => "Fedora",
            Self::Arch => "Arch",
            Self::OpenSuse => "openSUSE",
            Self::NixOs => "NixOS",
            Self::Linux => "Linux",
            Self::MacOs => "macOS",
            Self::Windows => "Windows",
            Self::Android => "Android",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|system| system.id() == id)
    }

    pub fn is_linux(self) -> bool {
        !matches!(self, Self::MacOs | Self::Windows)
    }

    /// Komut bankasındaki işletim sistemi kimliği.
    pub fn bank_os(self) -> &'static str {
        match self {
            Self::MacOs => "macos",
            Self::Windows => "windows",
            _ => "linux",
        }
    }

    pub fn uses_apt(self) -> bool {
        matches!(self, Self::Debian | Self::Ubuntu)
    }

    /// Ayar komutları hangi aileden?
    pub fn family(self) -> Family {
        match self {
            Self::Debian | Self::Ubuntu => Family::Apt,
            Self::Fedora => Family::Dnf,
            Self::Arch => Family::Pacman,
            Self::NixOs => Family::Nix,
            Self::OpenSuse => Family::Zypper,
            Self::Linux => Family::Other,
            Self::MacOs => Family::Mac,
            Self::Windows => Family::Windows,
            Self::Android => Family::Termux,
        }
    }
}

impl Family {
    pub const ALL: [Self; 9] = [
        Self::Apt,
        Self::Dnf,
        Self::Pacman,
        Self::Zypper,
        Self::Nix,
        Self::Other,
        Self::Mac,
        Self::Windows,
        Self::Termux,
    ];

    /// `any` altındaki ortak komutlar burada da çalışır mı? Termux Linux
    /// çekirdeğini kullanır ama programları başkadır.
    pub fn is_linux(self) -> bool {
        matches!(
            self,
            Self::Apt | Self::Dnf | Self::Pacman | Self::Zypper | Self::Nix | Self::Other
        )
    }

    /// Üyelerinin `sudo` kullanabildiği grup.
    pub fn admins(self) -> &'static str {
        match self {
            Self::Apt => "sudo",
            Self::Mac => "admin",
            _ => "wheel",
        }
    }
}

impl Role {
    pub const ALL: [Self; 2] = [Self::Server, Self::Desktop];

    /// Ayar dosyasındaki adı.
    pub fn id(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Desktop => "desktop",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.id() == id)
    }
}

impl Machine {
    pub fn detect() -> Self {
        let text = std::fs::read_to_string("/etc/os-release")
            .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
            .ok();
        Self::from_parts(text.as_deref(), Signs::read())
    }

    pub fn from_parts(os_release: Option<&str>, signs: Signs) -> Self {
        if signs.termux || signs.os == "android" {
            return Self::fixed(System::Android, "Android");
        }
        match signs.os {
            "windows" => return Self::fixed(System::Windows, "Windows"),
            "macos" => return Self::fixed(System::MacOs, "macOS"),
            _ => {}
        }
        let text = os_release.unwrap_or_default();
        let system = crate::commands::install_line::distro_from_os_release(text)
            .and_then(|id| System::parse(&id))
            .unwrap_or(System::Linux);
        let role = if signs.desktop_sessions || signs.wsl {
            Role::Desktop
        } else {
            Role::Server
        };
        Self {
            system,
            name: distribution_name(text),
            role,
        }
    }

    fn fixed(system: System, name: &str) -> Self {
        Self {
            system,
            name: name.into(),
            role: Role::Desktop,
        }
    }
}

impl Signs {
    /// Gerçek makinenin işaretleri.
    fn read() -> Self {
        Self {
            os: std::env::consts::OS,
            termux: std::env::var_os("TERMUX_VERSION").is_some(),
            wsl: std::env::var_os("WSL_DISTRO_NAME").is_some(),
            desktop_sessions: ["/usr/share/xsessions", "/usr/share/wayland-sessions"]
                .iter()
                .any(|dir| std::fs::read_dir(dir).is_ok_and(|mut files| files.next().is_some())),
        }
    }
}

/// "Debian GNU/Linux" + "13" → "Debian 13"; "Alpine Linux" + "3.22.1" →
/// "Alpine 3.22".
fn distribution_name(os_release: &str) -> String {
    let field = |key: &str| {
        os_release
            .lines()
            .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
            .map(|value| value.trim().trim_matches(['"', '\'']).trim().to_string())
            .filter(|value| !value.is_empty())
    };
    let Some(full) = field("NAME") else {
        return "Linux".into();
    };
    let name = full
        .strip_suffix(" GNU/Linux")
        .or_else(|| full.strip_suffix(" Linux"))
        .unwrap_or(&full);
    match field("VERSION_ID") {
        Some(version) => {
            let short: Vec<&str> = version.split('.').take(2).collect();
            format!("{name} {}", short.join("."))
        }
        None => name.to_string(),
    }
}

impl Meter {
    /// En çok iki saniyede bir okur.
    pub const EVERY: Duration = Duration::from_secs(2);

    /// Verilen ölçümleri gösterir; belgelerin ekran görüntüleri hep aynı çıkar.
    pub fn showing(readings: Readings) -> Self {
        Self {
            readings,
            ..Self::default()
        }
    }

    pub fn tick(&mut self, now: Instant) {
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < Self::EVERY)
        {
            return;
        }
        self.last = Some(now);
        let read = |path: &str| std::fs::read_to_string(path).ok();
        let cpu = read("/proc/stat").as_deref().and_then(parse_cpu);
        // İlk okumada kıyaslanacak değer yoktur; yüzde ikinci okumada gelir.
        self.readings.cpu = match (self.cpu, cpu) {
            (Some(before), Some(after)) => cpu_percent(before, after).or(self.readings.cpu),
            _ => None,
        };
        self.cpu = cpu;
        self.readings.memory = read("/proc/meminfo").as_deref().and_then(parse_memory);
        self.readings.disk = disk_use();
    }

    pub fn readings(&self) -> &Readings {
        &self.readings
    }
}

/// `/proc/stat` ilk satırından (meşgul, toplam) sayaçları.
fn parse_cpu(text: &str) -> Option<(u64, u64)> {
    let numbers = text
        .lines()
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        .take(8)
        .map(|n| n.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    if numbers.len() < 5 {
        return None;
    }
    let total: u64 = numbers.iter().sum();
    // Boşta ve disk bekleme süresi iş sayılmaz.
    Some((total - numbers[3] - numbers[4], total))
}

/// İki sayaç arasındaki kullanım yüzdesi.
fn cpu_percent(before: (u64, u64), after: (u64, u64)) -> Option<u8> {
    let busy = after.0.checked_sub(before.0)?;
    let total = after.1.checked_sub(before.1).filter(|t| *t > 0)?;
    u8::try_from((busy * 100 + total / 2) / total).ok()
}

/// `/proc/meminfo` içinden (kullanılan, toplam) bayt.
fn parse_memory(text: &str) -> Option<(u64, u64)> {
    let field = |name: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
            .map(|kilobytes| kilobytes * 1024)
    };
    let total = field("MemTotal:")?;
    let available = field("MemAvailable:")?;
    Some((total.checked_sub(available)?, total))
}

/// Ana diskin (kullanılan, toplam) baytı. Termux'ta ev dizininin diski.
#[cfg(unix)]
fn disk_use() -> Option<(u64, u64)> {
    let home = crate::config::home_dir();
    let place = if cfg!(target_os = "android") {
        home.as_deref()?
    } else {
        std::path::Path::new("/")
    };
    let disk = rustix::fs::statvfs(place).ok()?;
    let total = disk.f_blocks.checked_mul(disk.f_frsize)?;
    let free = disk.f_bfree.checked_mul(disk.f_frsize)?;
    (total > 0).then_some((total.checked_sub(free)?, total))
}

#[cfg(not(unix))]
fn disk_use() -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEBIAN: &str = "PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nNAME=\"Debian GNU/Linux\"\nVERSION_ID=\"13\"\nVERSION=\"13 (trixie)\"\nID=debian\n";
    const FEDORA: &str =
        "NAME=\"Fedora Linux\"\nVERSION=\"43 (Server Edition)\"\nID=fedora\nVERSION_ID=43\n";
    const MINT: &str =
        "NAME=\"Linux Mint\"\nVERSION_ID=\"22\"\nID=linuxmint\nID_LIKE=\"ubuntu debian\"\n";
    const ALPINE: &str = "NAME=\"Alpine Linux\"\nID=alpine\nVERSION_ID=3.22.1\n";

    fn linux() -> Signs {
        Signs {
            os: "linux",
            ..Signs::default()
        }
    }

    #[test]
    fn a_debian_without_a_desktop_session_is_a_server() {
        let m = Machine::from_parts(Some(DEBIAN), linux());
        assert_eq!(m.system, System::Debian);
        assert_eq!(m.name, "Debian 13");
        assert_eq!(m.role, Role::Server);
    }

    #[test]
    fn a_desktop_session_makes_it_a_desktop() {
        let signs = Signs {
            desktop_sessions: true,
            ..linux()
        };
        assert_eq!(Machine::from_parts(Some(DEBIAN), signs).role, Role::Desktop);
    }

    #[test]
    fn wsl_is_a_desktop() {
        let signs = Signs {
            wsl: true,
            ..linux()
        };
        assert_eq!(Machine::from_parts(Some(DEBIAN), signs).role, Role::Desktop);
    }

    #[test]
    fn names_are_short_and_keep_the_version() {
        let name = |text| Machine::from_parts(Some(text), linux()).name;
        assert_eq!(name(FEDORA), "Fedora 43");
        assert_eq!(name(MINT), "Linux Mint 22");
        assert_eq!(name(ALPINE), "Alpine 3.22");
    }

    #[test]
    fn a_derived_distribution_follows_its_parent() {
        let system = |text| Machine::from_parts(Some(text), linux()).system;
        assert_eq!(system(MINT), System::Ubuntu);
        assert_eq!(system(FEDORA), System::Fedora);
        assert_eq!(system(ALPINE), System::Linux);
        assert_eq!(system("ID=cachyos\nID_LIKE=arch\n"), System::Arch);
        assert_eq!(system("ID=nixos\nVERSION_ID=\"26.11\"\n"), System::NixOs);
    }

    #[test]
    fn other_operating_systems_do_not_need_os_release() {
        let of = |os| {
            Machine::from_parts(
                None,
                Signs {
                    os,
                    ..Signs::default()
                },
            )
        };
        assert_eq!(of("windows").system, System::Windows);
        assert_eq!(of("windows").name, "Windows");
        assert_eq!(of("windows").role, Role::Desktop);
        assert_eq!(of("macos").system, System::MacOs);
        assert_eq!(of("macos").name, "macOS");
        assert_eq!(of("android").system, System::Android);
        assert_eq!(of("linux").system, System::Linux);
        assert_eq!(of("linux").name, "Linux");
    }

    #[test]
    fn termux_is_android_even_when_the_binary_was_built_for_linux() {
        let signs = Signs {
            termux: true,
            ..linux()
        };
        let m = Machine::from_parts(None, signs);
        assert_eq!(m.system, System::Android);
        assert_eq!(m.name, "Android");
        assert_eq!(m.role, Role::Desktop);
    }

    #[test]
    fn ids_round_trip() {
        for system in System::ALL {
            assert_eq!(System::parse(system.id()), Some(system));
        }
        assert_eq!(System::parse("amiga"), None);
    }

    #[test]
    fn systems_know_their_command_bank_and_package_manager() {
        assert_eq!(System::Fedora.bank_os(), "linux");
        assert_eq!(System::Android.bank_os(), "linux");
        assert_eq!(System::MacOs.bank_os(), "macos");
        assert_eq!(System::Windows.bank_os(), "windows");
        assert!(System::Ubuntu.uses_apt() && System::Debian.uses_apt());
        assert!(!System::Fedora.uses_apt());
        assert!(System::Android.is_linux() && !System::MacOs.is_linux());
    }

    /// Her sistemin ayarları vardır; Linux'un ortak komutları öbürlerine geçmez.
    #[test]
    fn every_system_has_a_family() {
        for (system, family, linux) in [
            (System::Ubuntu, Family::Apt, true),
            (System::Fedora, Family::Dnf, true),
            (System::Arch, Family::Pacman, true),
            (System::NixOs, Family::Nix, true),
            (System::OpenSuse, Family::Zypper, true),
            (System::MacOs, Family::Mac, false),
            (System::Windows, Family::Windows, false),
            (System::Android, Family::Termux, false),
        ] {
            assert_eq!(system.family(), family);
            assert_eq!(family.is_linux(), linux, "{family:?}");
            assert!(Family::ALL.contains(&family));
        }
    }

    #[test]
    fn cpu_use_is_the_busy_share_between_two_samples() {
        // user nice system idle iowait irq softirq steal
        let before = parse_cpu("cpu  100 0 100 700 100 0 0 0 0 0\ncpu0 1 2 3\n").unwrap();
        let after = parse_cpu("cpu  130 0 120 740 110 0 0 0 0 0\n").unwrap();
        assert_eq!(cpu_percent(before, after), Some(50));
    }

    #[test]
    fn cpu_use_needs_time_to_pass() {
        assert_eq!(cpu_percent((10, 20), (10, 20)), None);
        // Sayaç geri giderse (kap taşınması) değer uydurulmaz.
        assert_eq!(cpu_percent((10, 20), (5, 10)), None);
    }

    #[test]
    fn memory_in_use_is_total_minus_available() {
        let text = "MemTotal:        4000000 kB\nMemFree:          500000 kB\nMemAvailable:    2800000 kB\n";
        assert_eq!(
            parse_memory(text),
            Some((1_200_000 * 1024, 4_000_000 * 1024))
        );
    }

    #[test]
    fn unreadable_measurements_stay_empty() {
        assert_eq!(parse_cpu(""), None);
        assert_eq!(parse_cpu("cpu  a b c d"), None);
        assert_eq!(parse_memory("MemTotal: 10 kB\n"), None);
        assert_eq!(parse_memory("çöp"), None);
    }

    #[test]
    fn the_meter_reads_at_most_every_two_seconds() {
        let mut meter = Meter::default();
        let start = Instant::now();
        meter.tick(start);
        assert_eq!(meter.last, Some(start));
        meter.tick(start + Duration::from_secs(1));
        assert_eq!(meter.last, Some(start));
        meter.tick(start + Duration::from_secs(2));
        assert_eq!(meter.last, Some(start + Duration::from_secs(2)));
    }
}
