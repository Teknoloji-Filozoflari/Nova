//! Makineye bakış: hangi ayar ne durumda?
//!
//! Burada hiçbir şey değişmez ve parola sorulmaz. Okunamayan her şey
//! "bilinmiyor" kalır; ekran bilmediğini söylemez, uydurmaz.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use super::Eyes;
use crate::machine::Family;

mod desktop;
mod mac;
mod release;
mod shell;
mod space;
mod termux;
mod windows;

pub use desktop::Nvidia;
pub use release::{Next, Release};
pub use shell::{Shell, Wrote};

/// Bu kadar gün yenilenmemiş paket listesine göre "güncel" denmez.
const LISTS_KEPT: u64 = 7 * DAY;
/// Günlüklerden silinmeyen süre.
const LOGS_KEPT: u64 = 14 * DAY;
pub const DAY: u64 = 24 * 60 * 60;

/// Makinede görülenler.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    /// Yavaş okunanlar da geldi mi?
    pub whole: bool,
    /// Servislerin durumu sorulabiliyor mu? Kapların çoğunda systemd yoktur.
    pub systemd: bool,
    /// Ayarların koşullarında geçen programlardan ve yollardan burada olanlar.
    pub present: BTreeSet<String>,
    pub root: bool,
    /// Nova'yı çalıştıran hesap.
    pub me: String,
    /// Kişinin kendi hesabı. Nova root olarak açıldıysa onu açan kişi; yalnızca
    /// root varsa yoktur.
    pub user: Option<String>,
    pub people: Vec<Person>,
    /// root kadar yetkili öbür hesaplar.
    pub rulers: Vec<String>,
    /// Hesapların ve grupların adları; yeni hesap bunları alamaz.
    pub taken: BTreeSet<String>,
    /// root hesabına tanımlı SSH anahtarları, dosyadaki satırlarıyla.
    pub root_keys: Vec<String>,
    /// `sudo` bu oturumda çalışır görünüyor mu?
    pub can_sudo: bool,
    /// Yetki verilmiş ama bir sonraki girişte başlayacak.
    pub sudo_after_login: bool,
    pub updates: Option<Updates>,
    /// Paket listesi eski; güncelleme görünmemesi "güncel" demek değildir.
    pub old_lists: bool,
    pub reboot: bool,
    /// Kurulu sürüm; yükseltmesinin yolu bilinmiyorsa yoktur.
    pub release: Option<Release>,
    /// openSUSE'nin sürümü olmayan, sürekli yenilenen türü.
    pub rolling: bool,
    pub ssh: Ssh,
    pub wall: Option<Wall>,
    /// Dışarıdan bağlantı bekleyen kapılar.
    pub doors: Vec<Door>,
    pub auto_update: Option<bool>,
    pub fail2ban: Option<Daemon>,
    /// fail2ban'in saldırgana kapattığı kapılar, ilki ve sonuncusuyla. Ayarı
    /// anlaşılmıyorsa yoktur.
    pub guarded: Option<Vec<(u16, u16)>>,
    pub hardened: Option<Hardened>,
    /// Belleğin sıkıştırılan bölümü; okunamadıysa yoktur.
    pub zram: Option<Zram>,
    /// Diskteki takas alanı; okunamadıysa yoktur.
    pub swap: Option<Swap>,
    /// Açılacak takas dosyasının boyu, MB; açılamıyorsa yoktur.
    pub swap_mb: Option<u64>,
    /// Kap ya da sanal makine değil: kendi donanımı var.
    pub real: bool,
    /// Kök disk btrfs.
    pub btrfs: bool,
    pub zone: Option<String>,
    /// Makinenin adı; verilmemişse "localhost" olur.
    pub name: Option<String>,
    pub clock: Option<Clock>,
    /// Kendiliğinden alınan yedek: bu makineye ve başka bir yere.
    pub nightly: Option<Nightly>,
    pub away: Option<Nightly>,
    /// SSH girişinde anahtardan sonra kod soruluyor mu?
    pub second: Option<Second>,
    /// Nova'nın yayınladığı siteler.
    pub sites: Vec<Site>,
    /// Nova'nın kurduğu özel ağ.
    pub net: Option<Net>,
    /// Hata veren servisler.
    pub failed: Option<Vec<String>>,
    /// Kök diskin doluluğu, yüzde.
    pub disk: Option<u8>,
    /// Artık kullanılmayan paketler.
    pub unused: Option<Vec<String>>,
    /// Boşaltılabilecek yer, onu boşaltan işin kimliğiyle. Ölçülemeyen burada
    /// yoktur.
    pub sizes: BTreeMap<&'static str, u64>,
    /// Windows'un geçici dosyaları (`temp`) ve programların bu hesapta
    /// tuttukları (`local`) nerede?
    pub places: BTreeMap<&'static str, String>,
    pub trim: Option<Trim>,
    pub disks: Option<Disks>,
    pub monitor: Option<&'static str>,
    pub flathub: bool,
    /// Yazdırma servisi; sorulamıyorsa yoktur.
    pub printing: Option<Daemon>,
    /// Sürücüsü buradan kurulabilen NVIDIA kartı varsa.
    pub nvidia: Option<Nvidia>,
    /// RPM Fusion'ın paketlerinin uyduğu Fedora sürümü: "45".
    pub fedora: Option<String>,
    /// NVIDIA kartı olan Debian'ın adı: "trixie".
    pub suite: Option<String>,
    /// Debian'ın özgür olmayan paketleri zaten kaynaklarda.
    pub nonfree: bool,
    /// Arch'ın uzun destekli çekirdeği çalışıyor.
    pub lts: bool,
    pub docker: bool,
    pub web: Vec<&'static str>,
    pub dns: Option<Vec<String>>,
    /// Adları systemd-resolved mi çözüyor?
    pub resolved: bool,
    /// Kendiliğinden gelenlerin yerine yazılmış DNS sunucuları; yazılmamışsa
    /// boştur, okunamadıysa yoktur.
    pub dns_set: Option<Vec<String>>,
    /// Linux'ta DNS sunucusunu kim belirliyor? Bilinmiyorsa değiştirilmez.
    pub dns_via: Option<DnsVia>,
    /// Mac'in kendi yedeği; okunamadıysa yoktur.
    pub time_machine: Option<TimeMachine>,
    /// Mac'in ağları: "Wi-Fi" gibi.
    pub networks: Vec<String>,
    /// Dışarıdan bağlanılan adres; bilinmiyorsa yoktur.
    pub address: Option<String>,
    /// Açık ya da kapalı duran ayarlar, işin kimliğiyle: iş yapılmış mı?
    /// Okunamayan burada yoktur.
    pub switches: BTreeMap<&'static str, bool>,
    /// Nova'yı çalıştıran hesabın kabukları; Windows'ta iki PowerShell olabilir.
    pub shells: Vec<Shell>,
    /// Windows PowerShell kendi ayar dosyasını bile çalıştırmıyor.
    pub no_scripts: bool,
    /// Linux dışında yenisi çıkmış uygulama sayısı.
    pub apps: Option<usize>,
}

/// Alan adı ve arkasındaki programın kapısı.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Site {
    pub host: String,
    pub port: String,
}

/// Sunucu ile kişinin cihazları arasındaki özel ağ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Net {
    /// Cihazların sunucuya ulaştığı adres.
    pub host: String,
    /// Adları ve ağdaki adresleri.
    pub devices: Vec<(String, String)>,
    pub running: bool,
    /// SSH yalnızca bu ağdan mı açık?
    pub ssh: Second,
}

/// Time Machine yedek alıyor mu?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeMachine {
    On,
    /// Diski seçilmiş ama kendiliğinden yedek almıyor.
    Paused,
    /// Diski seçilmemiş.
    Off,
}

/// Linux'ta DNS sunucusunu belirleyen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DnsVia {
    Resolved,
    NetworkManager,
}

/// Linux'ta sağlığı sorulabilecek diskler.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Disks {
    /// `/dev/sda` gibi.
    pub names: Vec<String>,
    /// Makinenin sanal diski var; onun sağlığı içeriden görünmez.
    pub virtual_: bool,
}

/// Makinede açılmış bir hesap.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Person {
    pub name: String,
    pub home: String,
    pub admin: bool,
    /// Tanımlı SSH anahtarı sayısı; okunamadıysa yoktur.
    pub keys: Option<usize>,
    /// Parolası yok ve parolasız `sudo` izni de yok. Yalnızca root görebilir.
    pub no_password: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Updates {
    pub all: usize,
    pub security: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ssh {
    pub installed: bool,
    pub active: bool,
    /// SSH'ın dinlediği kapılar.
    pub ports: Vec<u16>,
    /// Parolayla girilebiliyor mu? Sunucunun kendisine sorulur.
    pub password: Option<bool>,
}

/// Nova'nın yazdığı çekirdek ayarları geçerli mi?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hardened {
    Yes,
    /// Dosyası var ama çekirdekte başka değerler duruyor.
    Partly,
    No,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zram {
    /// Nova'nın dosyasıyla açık.
    Nova,
    /// Sistemle açık geldi ya da başka biri açtı.
    Other,
    Off,
}

/// Diskteki takas alanı; boyu bayttır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swap {
    /// Nova'nın dosyası kullanılıyor.
    Nova(u64),
    /// Nova'nın dosyası duruyor ama kullanılmıyor.
    Idle,
    Other(u64),
    Off,
}

/// Nova'nın kurduğu, systemd'nin her gece çalıştırdığı yedek.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Nightly {
    pub on: bool,
    /// Sorunsuz biten son yedeğin zamanı.
    pub at: Option<u64>,
}

/// SSH'nin ikinci adımı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Second {
    Off,
    /// Açık ama onaylanmadı; süresi dolunca kendiliğinden kapanır.
    Trying,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wall {
    Off,
    Ufw,
    Firewalld,
    /// Elle yazılmış kurallar.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Door {
    pub port: u16,
    pub udp: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Daemon {
    Missing,
    Stopped,
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// Kendiliğinden ayarlanıyor.
    Synced,
    ByHand,
    /// Ayarlayacak program yok.
    NoProgram,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trim {
    On,
    Off,
    /// Disk bunu bilmiyor.
    Unneeded,
}

/// Nova'nın yayınladığı sitelerin ayarları.
const SITES: &str = "/etc/caddy/nova";

/// Durumu tek seferde sorulan birimler.
const UNITS: &str = "ssh.service ssh.socket sshd.service sshd.socket ufw.service \
    firewalld.service nftables.service netfilter-persistent.service fail2ban.service \
    fstrim.timer dnf5-automatic.timer dnf-automatic.timer dnf-automatic-install.timer \
    systemd-resolved.service NetworkManager.service firewall.service nova-backup.timer \
    nova-backup-away.timer nova-docker-wall.service nova-way-back.timer nova-ssh-back.timer \
    wg-quick@nova.service cups.socket \
    cups.service os-update.timer";
const UNIT_FACTS: &str = "--property=Id,ActiveState,UnitFileState,Listen";

/// SSH sunucusuna hangi girişleri kabul ettiğini soran komut. Hiçbir yolu
/// denemez: sunucu reddederken kabul ettiklerini sayar.
const ASK_SSH: &[&str] = &[
    "ssh",
    "-o",
    "PreferredAuthentications=none",
    "-o",
    "BatchMode=yes",
    "-o",
    "StrictHostKeyChecking=no",
    "-o",
    "UserKnownHostsFile=/dev/null",
    "-o",
    "GlobalKnownHostsFile=/dev/null",
    "-o",
    "LogLevel=ERROR",
    "-o",
    "ConnectTimeout=3",
    "-p",
];
/// cloud-init'in ayarı; bulut makinesinin ilk hesabını adıyla yazar.
const CLOUD: &str = "/etc/cloud/cloud.cfg";
/// Nova'nın DNS seçimini yazdığı dosyalar.
const DNS_RESOLVED: &str = "/etc/systemd/resolved.conf.d/nova-dns.conf";
const DNS_MANAGER: &str = "/etc/NetworkManager/conf.d/nova-dns.conf";
/// Mac'in disk şifresi; sonradan okunur.
const ENCRYPTED: &str = "check-encryption";
/// Nova'nın zram ayarı.
const ZRAM: &str = "/etc/systemd/zram-generator.conf.d/nova.conf";
/// Nova'nın takas dosyası.
const SWAP: &str = "/swap.nova/file";
/// Makinenin bir kap olduğunu gösterenler.
const BOXES: [&str; 3] = [
    "/run/systemd/container",
    "/run/.containerenv",
    "/.dockerenv",
];
/// Takas dosyasının açılabildiği dosya sistemleri.
const SWAPS_ON: [&str; 4] = ["ext4", "ext3", "xfs", "btrfs"];
/// SSH girişinde neyin sorulacağı.
const PAM_SSH: &str = "/etc/pam.d/sshd";
/// openSUSE'nin hazır dosyası; `/etc` altındaki yoksa geçerlidir.
const PAM_SSH_OF_SUSE: &str = "/usr/lib/pam.d/sshd";
/// Ayar dosyası okunamayınca en çok bu kadar kapıya sorulur.
const ASKED_DOORS: usize = 5;

impl Seen {
    /// Çabuk okunanlar.
    pub fn glance(eyes: &dyn Eyes, family: Family) -> Self {
        let is_here = |name: &&str| match name.starts_with('/') {
            true => eyes.changed(name).is_some(),
            false => eyes.has(name),
        };
        let conditions = crate::content::settings().conditions().into_iter();
        let conditions = conditions.chain(["su", "sudo"]);
        let mut seen = Self {
            root: eyes.uid() == 0,
            present: conditions.filter(is_here).map(str::to_string).collect(),
            ..Self::default()
        };
        match family {
            Family::Mac => seen.see_mac(eyes),
            Family::Windows => seen.see_windows(eyes),
            Family::Termux => seen.see_termux(eyes),
            _ => seen.see_linux(eyes, family),
        }
        if family != Family::Windows {
            seen.see_shells(eyes, family);
        }
        seen
    }

    fn see_linux(&mut self, eyes: &dyn Eyes, family: Family) {
        let units = Units::ask(eyes);
        let seen = self;
        seen.systemd = units.known;
        seen.see_people(eyes, family);
        seen.doors = doors(&eyes.text(&["ss", "-tulnH"]).unwrap_or_default());
        seen.ssh = Ssh {
            installed: eyes.has("sshd"),
            active: ["ssh.service", "ssh.socket", "sshd.service", "sshd.socket"]
                .iter()
                .any(|unit| units.is_active(unit)),
            ports: ssh_ports(eyes, &units, seen.root),
            password: None,
        };
        seen.wall = wall(eyes, &units, family);
        // openSUSE'de dosyanın adı başkadır.
        let asked = ["/run/reboot-required", "/run/reboot-needed"];
        seen.reboot = asked.iter().any(|path| eyes.changed(path).is_some())
            || match family {
                Family::Pacman => has_lost_its_kernel(eyes),
                _ => has_newer_kernel(eyes),
            };
        seen.release = release::release(eyes);
        seen.rolling = family == Family::Zypper && release::is_rolling(eyes);
        seen.auto_update = auto_update(eyes, &units, family);
        seen.fail2ban = units.known.then(|| {
            if !eyes.has("fail2ban-client") {
                Daemon::Missing
            } else if units.is_active("fail2ban.service") {
                Daemon::Running
            } else {
                Daemon::Stopped
            }
        });
        seen.guarded = guarded(eyes);
        seen.hardened = Some(hardened(eyes));
        seen.zram = eyes.read("/proc/swaps").map(|swaps| {
            let on = swaps.lines().any(|line| line.starts_with("/dev/zram"));
            match on {
                false => Zram::Off,
                true if eyes.read(ZRAM).is_some() => Zram::Nova,
                true => Zram::Other,
            }
        });
        seen.see_time(eyes);
        seen.name = eyes
            .read("/proc/sys/kernel/hostname")
            .map(|name| match name.trim() {
                "" | "(none)" => "localhost".into(),
                name => name.to_string(),
            });
        seen.failed = eyes
            .text(&["systemctl", "--failed", "--plain", "--no-legend"])
            .map(|text| failed(&text));
        let root = eyes.text(&["df", "-B1", "--output=pcent,avail,fstype", "/"]);
        let root = root.as_deref().and_then(root_disk);
        seen.disk = root.map(|root| root.full);
        seen.btrfs = root.is_some_and(|root| root.kind == "btrfs");
        seen.swap = eyes.read("/proc/swaps").map(|swaps| swap(eyes, &swaps));
        // Kabın takas alanı onu çalıştıran makinenindir.
        let boxed = BOXES.iter().any(|path| eyes.changed(path).is_some());
        if units.known && !boxed {
            seen.swap_mb = root.and_then(|root| room_for_swap(eyes, root));
        }
        seen.disks = disks(eyes);
        let hardware = |disks: &Disks| !disks.virtual_ && !disks.names.is_empty();
        seen.real = !boxed && seen.disks.as_ref().is_some_and(hardware);
        seen.trim = units.known.then(|| {
            if units.is_enabled("fstrim.timer") && can_trim(eyes) {
                Trim::On
            } else if can_trim(eyes) {
                Trim::Off
            } else {
                Trim::Unneeded
            }
        });
        seen.weigh_system_files(eyes, family);
        seen.monitor = [
            ("btop", "btop"),
            ("htop", "htop"),
            ("glances", "Glances"),
            ("btm", "bottom"),
        ]
        .into_iter()
        .find_map(|(program, name)| eyes.has(program).then_some(name));
        seen.flathub = eyes
            .read("/var/lib/flatpak/repo/config")
            .is_some_and(|text| text.contains("[remote \"flathub\"]"));
        seen.see_desktop(eyes, &units, family, boxed);
        seen.docker = eyes.has("docker");
        seen.web = [
            ("nginx", "nginx"),
            ("apache2", "Apache"),
            ("httpd", "Apache"),
            ("caddy", "Caddy"),
        ]
        .into_iter()
        .filter_map(|(program, name)| eyes.has(program).then_some(name))
        .collect();
        seen.see_names(eyes, &units);
        seen.address = address(eyes);
        if units.known {
            seen.see_guards(eyes, &units);
        }
    }

    /// Nova'nın kurduğu, systemd'nin çalıştırdığı koruyucular.
    fn see_guards(&mut self, eyes: &dyn Eyes, units: &Units) {
        let nightly = |timer: &str, name: &str| {
            Some(Nightly {
                on: units.is_enabled(timer),
                at: eyes.changed(&format!("/var/lib/{name}/done")),
            })
        };
        self.nightly = nightly("nova-backup.timer", "nova-backup");
        self.away = nightly("nova-backup-away.timer", "nova-backup-away");
        let asks = eyes.read(PAM_SSH).or_else(|| eyes.read(PAM_SSH_OF_SUSE));
        self.second = asks.map(|text| match text.lines().any(asks_for_a_code) {
            false => Second::Off,
            true if units.is_active("nova-way-back.timer") => Second::Trying,
            true => Second::On,
        });
        self.sites = sites(eyes);
        self.net = eyes.read("/etc/nova/net/devices").map(|list| Net {
            host: eyes
                .read("/etc/nova/net/host")
                .unwrap_or_default()
                .trim()
                .into(),
            devices: list
                .lines()
                .filter_map(|line| {
                    let mut words = line.split(' ').map(str::to_string);
                    Some((words.next()?, words.next()?))
                })
                .collect(),
            running: units.is_active("wg-quick@nova.service"),
            ssh: match eyes.changed("/etc/nova/net/closed") {
                None => Second::Off,
                Some(_) if units.is_active("nova-ssh-back.timer") => Second::Trying,
                Some(_) => Second::On,
            },
        });
        let tells = eyes.changed("/etc/systemd/system/nova-tell@.service");
        self.switch("tell-phone", Some(tells.is_some()));
        // Kapların kapıları yalnızca ufw'yi atlar; firewalld'yi Docker sorar.
        let closed = units.is_enabled("nova-docker-wall.service");
        if closed || (self.docker && self.wall == Some(Wall::Ufw)) {
            self.switch("docker-wall", Some(closed));
        }
    }

    /// Yavaş okunanlar: paket yöneticisi ve SSH.
    pub fn finish(&mut self, eyes: &dyn Eyes, family: Family) {
        // PowerShell'in açılması uzun sürer.
        if family == Family::Windows {
            self.see_shells(eyes, family);
        }
        match family {
            Family::Apt => {
                self.updates = eyes
                    .text(&["apt-get", "-s", "--with-new-pkgs", "upgrade"])
                    .map(|text| updates_from_apt(&text));
                self.old_lists = apt_lists_are_old(eyes);
                self.unused = eyes
                    .text(&["apt-get", "-s", "autoremove"])
                    .map(|text| second_words(&text, "Remv "));
            }
            Family::Dnf => {
                // 100: güncelleme var, 0: yok, 1: liste hiç alınmamış.
                match eyes.run(&["dnf", "-q", "-C", "check-upgrade"]) {
                    Some((100, text)) => self.updates = Some(updates_from_dnf(&text)),
                    Some((0, _)) => self.updates = Some(Updates::default()),
                    _ => self.old_lists = true,
                }
                self.unused = eyes
                    .text(&["dnf", "-q", "-C", "repoquery", "--unneeded"])
                    .map(|text| lines(&text));
            }
            Family::Pacman => {
                // İkisi de yazacak bir şey bulamayınca 1 ile biter.
                let listed = |argv: &[&str]| match eyes.run(argv) {
                    Some((0 | 1, text)) => Some(lines(&text)),
                    _ => None,
                };
                self.updates = listed(&["pacman", "-Qu"]).map(|names| Updates {
                    all: names.iter().filter(|n| !n.ends_with("[ignored]")).count(),
                    security: 0,
                });
                self.old_lists = pacman_lists_are_old(eyes);
                self.unused = listed(&["pacman", "-Qdtq"]);
            }
            Family::Zypper => {
                // Listeyi yalnızca root yeniler; burada eldekine bakılır.
                let updates = eyes.text(&["zypper", "--no-refresh", "list-updates"]);
                self.updates = updates.map(|text| Updates {
                    all: rows_of_zypper(&text, "v").len(),
                    security: 0,
                });
                let unused = eyes.text(&["zypper", "--no-refresh", "packages", "--unneeded"]);
                self.unused = unused.map(|text| rows_of_zypper(&text, "i"));
            }
            Family::Nix | Family::Other => {}
            Family::Mac => self.see_the_rest_of_mac(eyes),
            Family::Windows => self.apps = windows::outdated(eyes),
            Family::Termux => self.apps = termux::outdated(eyes),
        }
        self.weigh_the_rest(eyes, family);
        if !family.is_linux() {
            self.whole = true;
            return;
        }
        self.see_codecs(eyes, family);
        if self.ssh.active && eyes.has("ssh") {
            self.ask_ssh(eyes);
        }
        self.whole = true;
    }

    /// Okunabilen açık/kapalı ayar.
    fn switch(&mut self, task: &'static str, done: Option<bool>) {
        self.switches.extend(done.map(|done| (task, done)));
    }

    /// Yavaş okunanlar gelene kadar öncekiler geçerlidir.
    pub fn complete_from(&mut self, old: Self) {
        self.updates = old.updates;
        self.old_lists = old.old_lists;
        self.unused = old.unused;
        self.apps = old.apps;
        self.time_machine = old.time_machine;
        // Mac'te ağlara sonradan bakılır.
        self.dns_set = self.dns_set.take().or(old.dns_set);
        if self.networks.is_empty() {
            self.networks = old.networks;
        }
        for late in [ENCRYPTED, desktop::CODECS] {
            self.switches.extend(old.switches.get_key_value(late));
        }
        self.ssh.password = old.ssh.password;
        self.whole = old.whole;
        for (task, size) in old.sizes {
            self.sizes.entry(task).or_insert(size);
        }
    }

    fn see_people(&mut self, eyes: &dyn Eyes, family: Family) {
        let accounts = eyes.read("/etc/passwd").unwrap_or_default();
        let accounts: Vec<Account> = accounts.lines().filter_map(Account::parse).collect();
        let uid = eyes.uid();
        self.me = accounts
            .iter()
            .find(|account| account.uid == uid)
            .map(|account| account.name.to_string())
            .unwrap_or_default();
        let rulers = accounts
            .iter()
            .filter(|account| account.uid == 0 && account.name != "root");
        self.rulers = rulers.map(|account| account.name.to_string()).collect();
        let groups = eyes.read("/etc/group").unwrap_or_default();
        let named = groups.lines().filter_map(|line| line.split_once(':'));
        let people = accounts.iter().map(|account| account.name);
        let taken = people.chain(named.map(|(name, _)| name));
        self.taken = taken.map(str::to_string).collect();
        let admins = groups.lines().find_map(|line| Group::parse(line, family));
        let shadow = eyes.read("/etc/shadow").unwrap_or_default();
        let rules = eyes.names("/etc/sudoers.d").into_iter();
        let rules = rules.map(|name| format!("/etc/sudoers.d/{name}"));
        let rules: Vec<String> = rules
            .chain(["/etc/sudoers".into()])
            .filter_map(|path| eyes.read(&path))
            .collect();
        let keys = |account: &Account| {
            let own = self.root || account.uid == uid;
            own.then(|| keys_in(eyes, account.home).len())
        };
        let person = |account: &Account| Person {
            name: account.name.to_string(),
            home: account.home.to_string(),
            admin: admins
                .as_ref()
                .is_some_and(|group| group.holds(account.name, account.gid))
                || full_rules(&rules, account.name).next().is_some(),
            keys: keys(account),
            no_password: has_no_password(&shadow, account.name)
                && !full_rules(&rules, account.name).any(|rule| rule.contains("NOPASSWD")),
        };
        self.people = accounts
            .iter()
            .filter(|account| account.is_person())
            .map(person)
            .collect();
        if self.root {
            self.root_keys = keys_in(eyes, "/root");
        }
        self.user = if self.root {
            self.behind_root(eyes, &accounts)
        } else {
            Some(self.me.clone()).filter(|name| !name.is_empty())
        };

        let status = eyes.read("/proc/self/status").unwrap_or_default();
        let joined = admins.as_ref().is_some_and(|group| {
            let ids = status.lines().find_map(|line| line.strip_prefix("Groups:"));
            ids.is_some_and(|ids| ids.split_whitespace().any(|id| id == group.id))
        });
        let listed = self.person().is_some_and(|person| person.admin);
        let sudo = eyes.has("sudo");
        // openSUSE'de sudo herkese açıktır, root'un parolasını sorar.
        let open = family == Family::Zypper;
        self.can_sudo = self.root || (sudo && (joined || open));
        self.sudo_after_login = sudo && listed && !self.can_sudo;
        // Kuralı kendi adına yazılmış hesap yönetici grubunda olmayabilir; o
        // kuralı da yalnızca root okur. Başkası için sorulmaz: sudo, yetkisi
        // olmayanın sorusunu yöneticiye bildirebilir.
        let may_ask = sudo && !self.can_sudo && is_cloud_account(eyes, &self.me);
        if may_ask && eyes.text(&["sudo", "-n", "true"]).is_some() {
            self.sudo_worked();
        }
    }

    /// `sudo` bu hesapla çalıştı: neden çalıştığı okunamasa da yöneticidir.
    pub fn sudo_worked(&mut self) {
        self.can_sudo = true;
        self.sudo_after_login = false;
        let mut people = self.people.iter_mut();
        if let Some(me) = people.find(|person| person.name == self.me) {
            me.admin = true;
        }
    }

    /// root olarak açılan Nova'yı kim açtı?
    fn behind_root(&self, eyes: &dyn Eyes, accounts: &[Account]) -> Option<String> {
        let known = |name: &str| self.people.iter().any(|person| person.name == name);
        if let Some(name) = eyes.env("SUDO_USER").filter(|name| known(name)) {
            return Some(name);
        }
        // Oturumu açan hesap `su` ile değişmez.
        let session = eyes.read("/proc/self/loginuid").unwrap_or_default();
        let session = session.trim().parse::<u32>().ok();
        let opened = accounts
            .iter()
            .find(|account| Some(account.uid) == session)
            .map(|account| account.name)
            .filter(|name| known(name));
        let first = || {
            let admins = || self.people.iter().filter(|person| person.admin);
            // Parolası olmayan yönetici `sudo` kullanamaz; kişininki o değildir.
            let works = admins().find(|person| !person.no_password);
            let person = works.or(admins().next()).or(self.people.first())?;
            Some(person.name.as_str())
        };
        opened.or_else(first).map(str::to_string)
    }

    /// Kişinin kendi hesabı.
    pub fn person(&self) -> Option<&Person> {
        let name = self.user.as_ref()?;
        self.people.iter().find(|person| person.name == *name)
    }

    /// Program ya da yol burada mı?
    pub fn has(&self, condition: &str) -> bool {
        self.present.contains(condition)
    }

    /// Geçilecek yeni bir sürüm var mı?
    pub fn is_behind(&self) -> bool {
        let release = self.release.as_ref();
        release.is_some_and(|release| release.next.is_some())
    }

    pub fn has_person(&self, name: &str) -> bool {
        self.people.iter().any(|person| person.name == name)
    }

    fn see_time(&mut self, eyes: &dyn Eyes) {
        let asked = [
            "timedatectl",
            "show",
            "-p",
            "Timezone",
            "-p",
            "CanNTP",
            "-p",
            "NTP",
        ];
        let Some(text) = eyes.text(&asked) else {
            return;
        };
        let field = |key: &str| {
            let value = text.lines().find_map(|line| line.strip_prefix(key));
            value.map(str::trim).filter(|value| !value.is_empty())
        };
        self.zone = field("Timezone=").map(|zone| {
            let world = [
                "Etc/UTC",
                "UTC",
                "Etc/GMT",
                "GMT",
                "Universal",
                "Etc/Universal",
            ];
            if world.contains(&zone) { "UTC" } else { zone }.to_string()
        });
        self.clock = field("NTP=").map(|on| match (on, field("CanNTP=")) {
            ("yes", _) => Clock::Synced,
            (_, Some("yes")) => Clock::ByHand,
            _ => Clock::NoProgram,
        });
    }

    fn see_names(&mut self, eyes: &dyn Eyes, units: &Units) {
        let servers = |path: &str| {
            let text = eyes.read(path)?;
            let found = text
                .lines()
                .filter_map(|line| line.trim().strip_prefix("nameserver"))
                .map(|server| server.trim().to_string());
            Some(found.collect::<Vec<_>>())
        };
        let shown = servers("/etc/resolv.conf");
        // 127.0.0.53 systemd-resolved'ın kendisidir; asıl sunucular ondadır.
        let inside = shown.as_ref().is_some_and(|list| list == &["127.0.0.53"]);
        self.resolved = inside || units.is_active("systemd-resolved.service");
        self.dns = if inside {
            servers("/run/systemd/resolve/resolv.conf").or(shown)
        } else {
            shown
        };
        // Dosyayı başkası yazıyorsa buradan yapılan seçim işe yaramazdı.
        let by_manager = || {
            let text = eyes.read("/etc/resolv.conf").unwrap_or_default();
            text.contains("Generated by NetworkManager")
                && units.is_active("NetworkManager.service")
        };
        self.dns_via = match () {
            () if inside && units.known => Some(DnsVia::Resolved),
            () if by_manager() => Some(DnsVia::NetworkManager),
            () => None,
        };
        let (file, starts) = match self.dns_via {
            Some(DnsVia::Resolved) => (DNS_RESOLVED, "DNS="),
            Some(DnsVia::NetworkManager) => (DNS_MANAGER, "servers="),
            None => return,
        };
        let text = eyes.read(file).unwrap_or_default();
        let line = text.lines().find_map(|line| line.strip_prefix(starts));
        let found = line.unwrap_or_default().split([' ', ',']);
        let found = found.filter(|server| !server.is_empty());
        self.dns_set = Some(found.map(str::to_string).collect());
    }

    /// Kapıları ve parolayla girişi sunucunun kendisinden öğrenir.
    fn ask_ssh(&mut self, eyes: &dyn Eyes) {
        let name = self.user.as_deref().unwrap_or("root").to_string();
        let heard = |port: u16| self.doors.iter().any(|door| door.port == port && !door.udp);
        // Okunamayan ayar 22 diye varsayılmıştı ama 22'yi dinleyen yok.
        if self.ssh.ports == [22] && !heard(22) && !self.doors.is_empty() {
            let asked = self.doors.iter().filter(|door| !door.udp);
            let found: Vec<(u16, bool)> = asked
                .take(ASKED_DOORS)
                .filter_map(|door| Some((door.port, takes_password(eyes, door.port, &name)?)))
                .collect();
            if !found.is_empty() {
                self.ssh.password = Some(found.iter().any(|(_, password)| *password));
                self.ssh.ports = found.into_iter().map(|(port, _)| port).collect();
                return;
            }
        }
        let first = self.ssh.ports.iter().find(|port| heard(**port));
        let port = first.or(self.ssh.ports.first()).copied().unwrap_or(22);
        self.ssh.password = takes_password(eyes, port, &name);
    }
}

/// `/etc/passwd`'nin bir satırı.
struct Account<'a> {
    name: &'a str,
    uid: u32,
    gid: &'a str,
    home: &'a str,
    shell: &'a str,
}

impl<'a> Account<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let fields: Vec<&str> = line.split(':').collect();
        let [name, _, uid, gid, _, home, shell] = fields[..] else {
            return None;
        };
        Some(Self {
            name,
            uid: uid.parse().ok()?,
            gid,
            home,
            shell,
        })
    }

    /// Bir kişinin hesabı mı, yoksa bir programın mı?
    fn is_person(&self) -> bool {
        let closed = ["nologin", "false", "sync"];
        (1000..60_000).contains(&self.uid)
            && !closed.iter().any(|shell| self.shell.ends_with(shell))
    }
}

/// Yöneticilerin grubu.
struct Group<'a> {
    id: &'a str,
    members: Vec<&'a str>,
}

impl<'a> Group<'a> {
    fn parse(line: &'a str, family: Family) -> Option<Self> {
        let fields: Vec<&str> = line.split(':').collect();
        let [name, _, id, members] = fields[..] else {
            return None;
        };
        (name == family.admins()).then(|| Self {
            id,
            members: members.split(',').collect(),
        })
    }

    fn holds(&self, name: &str, gid: &str) -> bool {
        self.id == gid || self.members.contains(&name)
    }
}

/// `systemctl show` yanıtı; birimin adıyla.
struct Units {
    known: bool,
    facts: BTreeMap<String, Unit>,
}

#[derive(Default)]
struct Unit {
    active: bool,
    enabled: bool,
    listens: Vec<u16>,
}

impl Units {
    fn ask(eyes: &dyn Eyes) -> Self {
        let mut asked = vec!["systemctl", "show", UNIT_FACTS];
        asked.extend(UNITS.split_whitespace());
        let Some(text) = eyes.text(&asked) else {
            return Self {
                known: false,
                facts: BTreeMap::new(),
            };
        };
        let mut facts = BTreeMap::new();
        for block in text.split("\n\n") {
            let mut unit = Unit::default();
            let mut name = "";
            for line in block.lines() {
                match line.split_once('=') {
                    Some(("Id", id)) => name = id,
                    Some(("ActiveState", state)) => unit.active = state == "active",
                    Some(("UnitFileState", state)) => unit.enabled = state.starts_with("enabled"),
                    Some(("Listen", place)) => unit.listens.extend(port_of(place)),
                    _ => {}
                }
            }
            facts.insert(name.to_string(), unit);
        }
        Self { known: true, facts }
    }

    fn unit(&self, name: &str) -> Option<&Unit> {
        // Sorulmayan birim hep kapalı görünürdü.
        debug_assert!(UNITS.split_whitespace().any(|unit| unit == name), "{name}");
        self.facts.get(name)
    }

    fn is_active(&self, name: &str) -> bool {
        self.unit(name).is_some_and(|unit| unit.active)
    }

    fn is_enabled(&self, name: &str) -> bool {
        self.unit(name).is_some_and(|unit| unit.enabled)
    }

    /// Açık soketlerin dinlediği kapılar.
    fn ssh_sockets(&self) -> impl Iterator<Item = u16> + '_ {
        ["ssh.socket", "sshd.socket"]
            .into_iter()
            .filter_map(|name| self.unit(name))
            .filter(|unit| unit.active)
            .flat_map(|unit| unit.listens.iter().copied())
    }
}

/// Nova'nın yazdığı, telefondaki kodu soran satır mı?
fn asks_for_a_code(line: &str) -> bool {
    line.starts_with("auth ")
        && line.contains("pam_google_authenticator.so")
        && line.trim_end().ends_with("# nova")
}

/// Sıfırla biten komutun yazdıkları.
pub(super) trait Text {
    fn text(&self, argv: &[&str]) -> Option<String>;
}

impl Text for dyn Eyes + '_ {
    fn text(&self, argv: &[&str]) -> Option<String> {
        self.run(argv)
            .and_then(|(code, text)| (code == 0).then_some(text))
    }
}

/// `df`nin son satırından doluluk. macOS'ta bir disk birkaç birime bölünür ve
/// boş yer hepsinindir; bu yüzden kendi yüzdesi değil, kalan yer sayılır.
fn disk_from_df(eyes: &dyn Eyes, place: &str) -> Option<u8> {
    let text = eyes.text(&["df", "-Pk", place])?;
    let words: Vec<&str> = text.lines().last()?.split_whitespace().collect();
    percent_used(words.get(3)?.parse().ok()?, words.get(1)?.parse().ok()?)
}

fn percent_used(free: u64, size: u64) -> Option<u8> {
    let used = size.checked_sub(free)?;
    u8::try_from((u128::from(used) * 100).checked_div(u128::from(size))?).ok()
}

fn lines(text: &str) -> Vec<String> {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.map(str::to_string).collect()
}

/// `Remv paket [1.2]` satırlarındaki paket adları.
fn second_words(text: &str, start: &str) -> Vec<String> {
    let rest = text.lines().filter_map(|line| line.strip_prefix(start));
    rest.filter_map(|rest| rest.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

/// Hata veren birimlerin adları; servis olanlarda `.service` yazılmaz.
fn failed(text: &str) -> Vec<String> {
    let names = text
        .lines()
        .filter_map(|line| line.split_whitespace().next());
    names
        .map(|name| name.strip_suffix(".service").unwrap_or(name).to_string())
        .collect()
}

fn updates_from_apt(text: &str) -> Updates {
    let mut updates = Updates::default();
    for line in text.lines().filter(|line| line.starts_with("Inst ")) {
        updates.all += 1;
        updates.security += usize::from(line.contains("-security"));
    }
    updates
}

/// `paket.mimari  sürüm  depo` satırları.
fn updates_from_dnf(text: &str) -> Updates {
    let is_package = |line: &&str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.len() == 3 && words[0].contains('.')
    };
    Updates {
        all: text.lines().filter(is_package).count(),
        security: 0,
    }
}

fn apt_lists_are_old(eyes: &dyn Eyes) -> bool {
    let lists = "/var/lib/apt/lists";
    if !eyes
        .names(lists)
        .iter()
        .any(|name| name.contains("Release"))
    {
        return true;
    }
    ["/var/lib/apt/periodic/update-success-stamp", lists]
        .into_iter()
        .filter_map(|path| eyes.changed(path))
        .max()
        .is_none_or(|at| at + LISTS_KEPT < eyes.now())
}

/// Veritabanlarının tarihi sunucudakidir; ne zaman alındıklarını klasör söyler.
fn pacman_lists_are_old(eyes: &dyn Eyes) -> bool {
    let lists = "/var/lib/pacman/sync";
    let taken = eyes.names(lists).iter().any(|name| name.ends_with(".db"));
    let at = eyes.changed(lists).filter(|_| taken);
    at.is_none_or(|at| at + LISTS_KEPT < eyes.now())
}

/// Güncelleme çalışan çekirdeğin parçalarını kaldırdı mı? Yeni takılan bir
/// aygıt yeniden başlatana kadar çalışmayabilir.
fn has_lost_its_kernel(eyes: &dyn Eyes) -> bool {
    let kernels = eyes.names("/usr/lib/modules");
    let running = eyes.read("/proc/sys/kernel/osrelease");
    let gone = |running: String| !kernels.iter().any(|name| name == running.trim());
    !kernels.is_empty() && running.is_some_and(gone)
}

/// `/boot`'ta çalışandan yeni bir çekirdek var mı?
fn has_newer_kernel(eyes: &dyn Eyes) -> bool {
    let Some(running) = eyes.read("/proc/sys/kernel/osrelease") else {
        return false;
    };
    let running = release_numbers(running.trim());
    eyes.names("/boot")
        .iter()
        .filter_map(|name| name.strip_prefix("vmlinuz-"))
        .any(|release| release_numbers(release).cmp(&running) == Ordering::Greater)
}

/// "6.17.7-300.fc43.x86_64" → [6, 17, 7, 300]: ilk harfe kadarki sayılar.
fn release_numbers(release: &str) -> Vec<u64> {
    let end = release.find(|c: char| c.is_ascii_alphabetic());
    release[..end.unwrap_or(release.len())]
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|number| number.parse().ok())
        .collect()
}

/// Zypper'ın tablosunda durumu bu harfle başlayan satırların paket adları:
/// "v  | repo-oss | bash | 5.2-1 | 5.3-1 | x86_64".
fn rows_of_zypper(text: &str, state: &str) -> Vec<String> {
    let name = |line: &str| {
        let mut fields = line.split('|').map(str::trim);
        let same = fields.next()?.starts_with(state);
        same.then(|| fields.nth(1).map(str::to_string))?
    };
    text.lines().filter_map(name).collect()
}

fn auto_update(eyes: &dyn Eyes, units: &Units, family: Family) -> Option<bool> {
    match family {
        Family::Apt => {
            let asked = ["apt-config", "dump", "APT::Periodic::Unattended-Upgrade"];
            let text = eyes.text(&asked)?;
            let every = text.split('"').nth(1).unwrap_or("0");
            Some(every != "0" && eyes.has("unattended-upgrade"))
        }
        Family::Dnf => units.known.then(|| {
            // Zamanlayıcı tek başına yalnızca indirir.
            let installs = eyes
                .read("/etc/dnf/automatic.conf")
                .unwrap_or_default()
                .lines()
                .filter_map(|line| line.split_once('='))
                .any(|(key, value)| key.trim() == "apply_updates" && value.trim() == "yes");
            let timer =
                units.is_enabled("dnf5-automatic.timer") || units.is_enabled("dnf-automatic.timer");
            units.is_enabled("dnf-automatic-install.timer") || (timer && installs)
        }),
        Family::Zypper => units.known.then(|| units.is_enabled("os-update.timer")),
        _ => None,
    }
}

fn wall(eyes: &dyn Eyes, units: &Units, family: Family) -> Option<Wall> {
    let ufw = eyes.read("/etc/ufw/ufw.conf");
    let on = |text: &String| text.lines().any(|line| line.trim() == "ENABLED=yes");
    // Arch'ta paket servisi açmaz; o olmadan duvar açılışta kurulmaz.
    let starts = family != Family::Pacman || !units.known || units.is_enabled("ufw.service");
    if starts && ufw.as_ref().is_some_and(on) {
        return Some(Wall::Ufw);
    }
    if units.is_active("firewalld.service") {
        return Some(Wall::Firewalld);
    }
    // NixOS duvarı kendi servisiyle ya da nftables ile kurar.
    let of_nix = ["firewall.service", "nftables.service"];
    if family == Family::Nix && of_nix.iter().any(|unit| units.is_active(unit)) {
        return Some(Wall::Other);
    }
    // Debian'ın hazır nftables dosyası her şeye izin verir.
    let own_rules = units.is_active("nftables.service")
        && eyes
            .read("/etc/nftables.conf")
            .is_some_and(|text| text.contains("drop") || text.contains("reject"));
    if own_rules || units.is_active("netfilter-persistent.service") {
        return Some(Wall::Other);
    }
    units.known.then_some(Wall::Off)
}

/// `ss -tulnH` satırlarından dışarıya açık kapılar.
fn doors(text: &str) -> Vec<Door> {
    let door = |line: &str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let udp = *words.first()? == "udp";
        let place = *words.get(4)?;
        let port = port_of(place)?;
        let inside = place.starts_with("127.") || place.starts_with("[::1]");
        (!inside && !(udp && is_everyday_udp(port))).then_some(Door { port, udp })
    };
    let mut doors: Vec<Door> = text.lines().filter_map(door).collect();
    doors.sort_unstable();
    doors.dedup();
    doors
}

/// Bir servisin değil, ağın kendisinin ya da o an iş yapan bir programın
/// kapısı. Güvenlik duvarları bunları zaten bozmaz.
fn is_everyday_udp(port: u16) -> bool {
    const DHCP: [u16; 2] = [68, 546];
    const MDNS: u16 = 5353;
    const WIREGUARD: u16 = 51_820;
    DHCP.contains(&port) || port == MDNS || (port >= 32_768 && port != WIREGUARD)
}

/// "0.0.0.0:22 (Stream)", "[::]:22", "*:22" → 22.
fn port_of(place: &str) -> Option<u16> {
    place.split(' ').next()?.rsplit(':').next()?.parse().ok()
}

/// SSH'ın ayarlarda yazan, soketinin dinlediği ve şu an kullanılan kapıları.
fn ssh_ports(eyes: &dyn Eyes, units: &Units, root: bool) -> Vec<u16> {
    let ports_in = |text: &str| -> Vec<u16> {
        text.lines()
            .filter_map(|line| line.trim().split_once(char::is_whitespace))
            .filter(|(key, _)| key.eq_ignore_ascii_case("port"))
            .filter_map(|(_, port)| port.trim().parse().ok())
            .collect()
    };
    let mut ports: Vec<u16> = units.ssh_sockets().collect();
    let asked = if root {
        eyes.text(&["sshd", "-T"])
    } else {
        None
    };
    if let Some(text) = asked {
        ports.extend(ports_in(&text));
    } else {
        let folder = "/etc/ssh/sshd_config.d";
        let files = eyes.names(folder).into_iter();
        let files = files.filter(|name| name.ends_with(".conf"));
        let mut paths: Vec<String> = files.map(|name| format!("{folder}/{name}")).collect();
        paths.push("/etc/ssh/sshd_config".into());
        for path in paths {
            ports.extend(ports_in(&eyes.read(&path).unwrap_or_default()));
        }
    }
    ports.extend(connection(eyes).map(|connection| connection.port));
    if ports.is_empty() {
        ports.push(22);
    }
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// fail2ban'in SSH'a saldıranlara kapattığı kapılar. Dosyalar onun okuduğu
/// sırayla okunur; sonra gelen öncekini ezer.
fn guarded(eyes: &dyn Eyes) -> Option<Vec<(u16, u16)>> {
    const FOLDER: &str = "/etc/fail2ban/jail.d";
    let mut names = eyes.names(FOLDER);
    names.sort();
    let ending = |end: &'static str| names.iter().filter(move |name| name.ends_with(end));
    let inside = |name: &String| format!("{FOLDER}/{name}");
    let own = "/etc/fail2ban/jail.local".to_string();
    let first = ending(".conf").map(inside);
    let paths = first.chain([own]).chain(ending(".local").map(inside));
    let (mut port, mut everywhere) = ("ssh".to_string(), false);
    for text in paths.filter_map(|path| eyes.read(&path)) {
        let mut section = "";
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[') {
                section = name.split(']').next().unwrap_or_default();
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            // Satır sonundaki açıklama değerden sayılmaz.
            let value = value.split(" #").next().unwrap_or_default().trim();
            match (section, key.trim()) {
                ("sshd", "port") => port = value.into(),
                ("sshd", "action") => return None,
                ("sshd" | "DEFAULT", "banaction") => {
                    everywhere = value.contains("allports") || value == "ufw";
                }
                _ => {}
            }
        }
    }
    if everywhere {
        return Some(vec![(0, u16::MAX)]);
    }
    let number = |text: &str| match text {
        "ssh" => Some(22),
        text => text.parse().ok(),
    };
    let ports = port.split([',', ' ']).filter(|part| !part.is_empty());
    ports
        .map(|part| match part.split_once(':') {
            Some((first, last)) => Some((number(first)?, number(last)?)),
            None => number(part).map(|port| (port, port)),
        })
        .collect()
}

/// Nova'nın yazdığı çekirdek ayarları.
const HARDENING: &str = "/etc/sysctl.d/99-nova.conf";

/// Dosyadaki değerler çekirdekte de geçerli mi?
fn hardened(eyes: &dyn Eyes) -> Hardened {
    let Some(text) = eyes.read(HARDENING) else {
        return Hardened::No;
    };
    let wanted = text.lines().filter_map(|line| line.split_once('='));
    let holds = |(key, value): (&str, &str)| {
        let (path, value) = (key.trim().replace('.', "/"), value.trim());
        // Yıldız bütün ağ kartlarıdır; ikisi şimdikilere ve sonrakilere yeter.
        ["all", "default"].iter().all(|card| {
            let path = format!("/proc/sys/{}", path.replace('*', card));
            // Bu çekirdekte olmayan ayar eksik sayılmaz.
            eyes.read(&path).is_none_or(|now| {
                let number = |text: &str| text.trim().parse::<i64>().ok();
                match (number(&now), number(value)) {
                    // Daha sıkısı da olur.
                    (Some(now), Some(value)) if value > 0 => now >= value,
                    (now, value) => now == value,
                }
            })
        })
    };
    match wanted.into_iter().all(holds) {
        true => Hardened::Yes,
        false => Hardened::Partly,
    }
}

/// Nova'nın içinde çalıştığı SSH bağlantısı.
struct Connection {
    client: IpAddr,
    server: IpAddr,
    port: u16,
}

fn connection(eyes: &dyn Eyes) -> Option<Connection> {
    let text = eyes.env("SSH_CONNECTION")?;
    let fields: Vec<&str> = text.split_whitespace().collect();
    let [client, _, server, port] = fields[..] else {
        return None;
    };
    let address = |text: &str| text.split('%').next()?.parse().ok();
    Some(Connection {
        client: address(client)?,
        server: address(server)?,
        port: port.parse().ok()?,
    })
}

/// Sunucu parola kabul ediyor mu? SSH değilse ya da yanıt okunamadıysa yoktur.
fn takes_password(eyes: &dyn Eyes, port: u16, name: &str) -> Option<bool> {
    let port = port.to_string();
    let place = format!("{name}@127.0.0.1");
    let mut asked = ASK_SSH.to_vec();
    asked.extend([port.as_str(), place.as_str(), "true"]);
    let (_, text) = eyes.run(&asked)?;
    let ways = text
        .split("Permission denied (")
        .nth(1)?
        .split(')')
        .next()?;
    let mut ways = ways.split(',');
    Some(ways.any(|way| ["password", "keyboard-interactive"].contains(&way)))
}

/// Sanal diskin yapımcı ya da model adında geçenler.
const VIRTUAL: &[&str] = &[
    "qemu",
    "vmware",
    "vbox",
    "virtual",
    "msft",
    "google",
    "persistentdisk",
    "amazon",
    "nvme_card",
];

/// Diskler: hangilerinin sağlığı sorulabilir? Çıkarılabilen belleklerin ve
/// hafıza kartlarının ölçümü yoktur.
fn disks(eyes: &dyn Eyes) -> Option<Disks> {
    let mut found = Disks::default();
    let names = eyes.names("/sys/block");
    if names.is_empty() {
        return None;
    }
    for name in names {
        if ["vd", "xvd"].iter().any(|start| name.starts_with(start)) {
            found.virtual_ = true;
            continue;
        }
        let read = |file: &str| eyes.read(&format!("/sys/block/{name}/{file}"));
        if !["sd", "hd", "nvme"]
            .iter()
            .any(|start| name.starts_with(start))
            || read("removable").is_some_and(|text| text.trim() == "1")
        {
            continue;
        }
        let maker = ["device/vendor", "device/model"]
            .iter()
            .filter_map(|file| read(file));
        let maker = maker.collect::<String>().to_lowercase();
        if VIRTUAL.iter().any(|known| maker.contains(known)) {
            found.virtual_ = true;
        } else {
            found.names.push(format!("/dev/{name}"));
        }
    }
    found.names.sort();
    Some(found)
}

/// Disklerden biri boş alan bildirimini biliyor mu?
fn can_trim(eyes: &dyn Eyes) -> bool {
    let disks = eyes.names("/sys/block").into_iter();
    let mut real =
        disks.filter(|name| !["loop", "ram", "zram"].iter().any(|s| name.starts_with(s)));
    real.any(|name| {
        let limit = eyes.read(&format!("/sys/block/{name}/queue/discard_max_bytes"));
        limit.is_some_and(|text| text.trim().parse::<u64>().is_ok_and(|bytes| bytes > 0))
    })
}

/// Hesaba tanımlı anahtarlar.
fn keys_in(eyes: &dyn Eyes, home: &str) -> Vec<String> {
    let text = eyes.read(&format!("{home}/.ssh/authorized_keys"));
    keys_of(&text.unwrap_or_default())
}

/// `authorized_keys` içindeki anahtarların satırları.
fn keys_of(text: &str) -> Vec<String> {
    let is_key = |line: &&str| {
        let kinds = ["ssh-", "ecdsa-sha2-", "sk-ssh-", "sk-ecdsa-"];
        let mut words = line.split_whitespace();
        !line.starts_with('#')
            // Bulut kalıbı root'a "ubuntu ile gir" diyen bir satır koyar.
            && !line.contains("Please login as the user")
            && words.any(|word| kinds.iter().any(|kind| word.starts_with(kind)))
    };
    let lines = text.lines().map(str::trim);
    lines.filter(is_key).map(str::to_string).collect()
}

/// `/etc/shadow`'da parola yok ya da kilitli.
fn has_no_password(shadow: &str, name: &str) -> bool {
    let mut lines = shadow.lines().map(|line| line.split(':'));
    let secret = lines.find_map(|mut fields| {
        (fields.next() == Some(name)).then(|| fields.next().unwrap_or_default().to_string())
    });
    secret.is_some_and(|secret| secret.is_empty() || secret.starts_with(['!', '*']))
}

/// Bu hesaba bütün komutlar için verilmiş `sudo` kuralları; tek bir komuta izin
/// veren sayılmaz.
fn full_rules<'a>(rules: &'a [String], name: &'a str) -> impl Iterator<Item = &'a str> {
    let lines = rules.iter().flat_map(|text| text.lines());
    lines
        .map(str::trim_end)
        .filter(move |line| line.split_whitespace().next() == Some(name) && line.ends_with("ALL"))
}

/// Bulut makinesinin ilk hesabı mı? cloud-init ona parolasız `sudo` verir.
fn is_cloud_account(eyes: &dyn Eyes, name: &str) -> bool {
    let config = eyes.read(CLOUD).unwrap_or_default();
    let mut lines = config.lines().map(str::trim);
    lines.find(|line| *line == "default_user:");
    let named = lines.find_map(|line| line.strip_prefix("name:"));
    named.is_some_and(|known| known.trim() == name)
}

/// `df`in kök disk için yazdığı satır.
#[derive(Debug, Clone, Copy)]
struct RootDisk<'a> {
    /// Yüzde.
    full: u8,
    /// Boş yer, bayt.
    free: u64,
    /// Dosya sistemi.
    kind: &'a str,
}

fn root_disk(text: &str) -> Option<RootDisk<'_>> {
    let mut words = text.lines().last()?.split_whitespace();
    Some(RootDisk {
        full: words.next()?.strip_suffix('%')?.parse().ok()?,
        free: words.next()?.parse().ok()?,
        kind: words.next()?,
    })
}

/// `/proc/swaps`taki alanlar; zram bellektedir, sayılmaz.
fn swap(eyes: &dyn Eyes, swaps: &str) -> Swap {
    let rows = swaps.lines().skip(1).map(|line| {
        let mut words = line.split_whitespace();
        let name = words.next().unwrap_or_default();
        let size: u64 = words.nth(1).and_then(|size| size.parse().ok()).unwrap_or(0);
        (name, size * 1024)
    });
    let rows: Vec<(&str, u64)> = rows
        .filter(|(name, _)| !name.is_empty() && !name.starts_with("/dev/zram"))
        .collect();
    let ours = rows.iter().find(|(name, _)| *name == SWAP);
    match (ours, rows.iter().map(|(_, size)| size).sum()) {
        (Some((_, size)), _) => Swap::Nova(*size),
        _ if eyes.changed(SWAP).is_some() => Swap::Idle,
        (None, 0) => Swap::Off,
        (None, size) => Swap::Other(size),
    }
}

/// Takas dosyasının boyu, MB: bellek kadar, 2 ile 4 GB arasında. Boş yerin
/// dörtte birinden çoğunu almaz; 1 GB'a yer yoksa hiç açılmaz.
fn room_for_swap(eyes: &dyn Eyes, root: RootDisk) -> Option<u64> {
    const GB: u64 = 1024 * 1024 * 1024;
    let memory = eyes.read("/proc/meminfo")?;
    let total = memory
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?;
    let total: u64 = total.split_whitespace().next()?.parse().ok()?;
    let wanted = (total * 1024).div_ceil(GB).clamp(2, 4);
    let size = wanted.min(root.free / 4 / GB);
    (size > 0 && SWAPS_ON.contains(&root.kind)).then_some(size * 1024)
}

/// Her sitenin kendi dosyası vardır: `ornek.com {`, altında programı.
fn sites(eyes: &dyn Eyes) -> Vec<Site> {
    let mut names = eyes.names(SITES);
    names.sort();
    let hosts = names.iter().filter_map(|name| name.strip_suffix(".caddy"));
    let sites = hosts.filter_map(|host| {
        let text = eyes.read(&format!("{SITES}/{host}.caddy"))?;
        let (_, rest) = text.split_once("reverse_proxy localhost:")?;
        let port = rest.split_whitespace().next()?;
        Some(Site {
            host: host.into(),
            port: port.into(),
        })
    });
    sites.collect()
}

/// Makineye dışarıdan bağlanılan adres.
fn address(eyes: &dyn Eyes) -> Option<String> {
    if let Some(connection) = connection(eyes) {
        // Bulutta makine yalnızca iç adresini bilir; o adresle bağlanılmaz.
        let hidden = is_private(&connection.server) && !is_private(&connection.client);
        return (!hidden).then(|| connection.server.to_string());
    }
    let text = eyes.text(&["ip", "-br", "address"])?;
    let virtual_cards = [
        "lo", "docker", "br-", "veth", "virbr", "podman", "cni", "nova",
    ];
    let cards = text.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        let name = words.next()?;
        let up = words.next()? != "DOWN";
        let real = !virtual_cards.iter().any(|start| name.starts_with(start));
        (up && real).then(|| words.collect::<Vec<_>>())
    });
    let mut found = cards
        .flatten()
        .filter_map(|place| place.split('/').next()?.parse::<IpAddr>().ok())
        .filter(|address| !is_local(address));
    let first = found.next()?;
    let best = if first.is_ipv4() {
        first
    } else {
        found.find(IpAddr::is_ipv4).unwrap_or(first)
    };
    Some(best.to_string())
}

/// Yalnızca o ağın içinde geçerli adres.
pub fn is_private(address: &IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
    }
}

/// Yalnızca o kablonun ucunda geçerli adres.
fn is_local(address: &IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unicast_link_local(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::eyes::fake::{Fake, NOW};
    use super::*;

    fn look(eyes: &Fake, family: Family) -> Seen {
        let mut seen = Seen::glance(eyes, family);
        seen.finish(eyes, family);
        seen
    }

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash\n\
        daemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin\n\
        nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin\n\
        sync:x:4:65534:sync:/bin:/bin/sync\n\
        ayse:x:1000:1000:Ayşe,,,:/home/ayse:/bin/bash\n\
        yedekci:x:1002:1002::/srv/yedekci:/usr/sbin/nologin\n\
        mehmet:x:1001:1001::/home/mehmet:/bin/bash\n";
    const UBUNTU_UNITS: &str = "Id=ssh.service\nActiveState=inactive\nUnitFileState=disabled\n\n\
        Listen=0.0.0.0:22 (Stream)\nListen=[::]:22 (Stream)\nId=ssh.socket\nActiveState=active\nUnitFileState=enabled\n\n\
        Id=sshd.service\nActiveState=inactive\nUnitFileState=\n\n\
        Id=fail2ban.service\nActiveState=active\nUnitFileState=enabled\n\n\
        Id=fstrim.timer\nActiveState=inactive\nUnitFileState=enabled\n";
    const UPGRADE: &str = "Reading package lists...\nThe following packages will be upgraded:\n  login openssl\n\
        Inst login [1:4.13+dfsg1-4ubuntu3.2] (1:4.13+dfsg1-4ubuntu3.3 Ubuntu:24.04/noble-updates, Ubuntu:24.04/noble-security [amd64])\n\
        Conf login (1:4.13+dfsg1-4ubuntu3.3 Ubuntu:24.04/noble-updates [amd64])\n\
        Inst tzdata [2025a] (2025b Ubuntu:24.04/noble-updates [all])\n\
        Inst libssl3t64 [3.5.1-1] (3.5.1-1+deb13u1 Debian-Security:13/stable-security [amd64])\n";
    const APT_UPGRADE: &str = "apt-get -s --with-new-pkgs upgrade";
    const LISTS: &[&str] = &["archive.ubuntu.com_ubuntu_dists_noble_InRelease", "lock"];

    fn probe(port: u16) -> &'static str {
        match port {
            22 => "ssh -o PreferredAuthentications=none -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o GlobalKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=3 -p 22 ayse@127.0.0.1 true",
            2222 => "ssh -o PreferredAuthentications=none -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o GlobalKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=3 -p 2222 ayse@127.0.0.1 true",
            _ => unreachable!(),
        }
    }

    fn units() -> String {
        format!("systemctl show --property=Id,ActiveState,UnitFileState,Listen {UNITS}")
    }

    /// Yeni kurulmuş, SSH'ı soketle açılan bir Ubuntu.
    fn ubuntu() -> Fake {
        Fake {
            answers: vec![
                (units().leak(), 0, UBUNTU_UNITS),
                ("systemctl --failed --plain --no-legend", 0, ""),
                ("ss -tulnH", 0, "tcp LISTEN 0      4096   0.0.0.0:22 0.0.0.0:*\nudp UNCONN 0 0 127.0.0.53%lo:53 0.0.0.0:*\n"),
                ("timedatectl show -p Timezone -p CanNTP -p NTP", 0, "Timezone=Etc/UTC\nCanNTP=yes\nNTP=yes\n"),
                ("df -B1 --output=pcent,avail,fstype /", 0, "Use%       Avail Type\n 64% 13958643712 ext4\n"),
                ("ip -br address", 0, "lo               UNKNOWN        127.0.0.1/8 ::1/128 \neth0@if30        UP             172.17.0.2/16 fe80::42/64 \n"),
                ("apt-config dump APT::Periodic::Unattended-Upgrade", 0, "APT::Periodic::Unattended-Upgrade \"1\";\n"),
                (APT_UPGRADE, 0, UPGRADE),
                ("apt-get -s autoremove", 0, "Remv libfoo1 [1.2-3]\nRemv libbar2 [0.9]\n"),
                (probe(22), 255, "ayse@127.0.0.1: Permission denied (publickey,password).\n"),
            ],
            files: vec![
                ("/etc/passwd", PASSWD),
                ("/etc/group", "root:x:0:\nsudo:x:27:ubuntu,ayse\nayse:x:1000:\n"),
                ("/proc/self/status", "Name:\tnova\nGroups:\t27 1000 \n"),
                ("/etc/ufw/ufw.conf", "# ayar\nENABLED=no\nLOGLEVEL=low\n"),
                ("/etc/ssh/sshd_config", "Include /etc/ssh/sshd_config.d/*.conf\n#Port 22\nKbdInteractiveAuthentication no\n"),
                ("/proc/sys/kernel/hostname", "evsunucu\n"),
                ("/etc/resolv.conf", "nameserver 127.0.0.53\noptions edns0\n"),
                ("/run/sshd", ""),
                ("/run/systemd/resolve/resolv.conf", "# yazı\nnameserver 192.168.1.1\nnameserver 1.1.1.1\n"),
            ],
            folders: vec![("/var/lib/apt/lists", LISTS)],
            changed: vec![("/var/lib/apt/lists", NOW - DAY)],
            sizes: vec![
                ("/var/cache/apt/archives", "btop_1.3.deb", 600, NOW),
                ("/var/cache/apt/archives", "lock", 5, NOW),
                ("/var/log/journal", "system@0001.journal", 4000, NOW - 20 * DAY),
                ("/var/log/journal", "system@0002.journal", 300, NOW - 2 * DAY),
                ("/var/log/journal", "user-1000.journal", 80, NOW - 30 * DAY),
            ],
            programs: &["sudo", "sshd", "ssh", "ufw", "unattended-upgrade", "fail2ban-client", "htop"],
            env: vec![],
            uid: 1000,
        }
    }

    #[test]
    fn dns_is_set_where_it_is_decided() {
        let seen = |resolv: &'static str, own: Option<(&'static str, &'static str)>| {
            let mut eyes = ubuntu();
            eyes.files.retain(|(path, _)| *path != "/etc/resolv.conf");
            eyes.files.push(("/etc/resolv.conf", resolv));
            eyes.files.extend(own);
            let more = format!("{UBUNTU_UNITS}\n{MANAGER_ON}");
            eyes.answers[0].2 = Box::leak(more.into_boxed_str());
            let seen = look(&eyes, Family::Apt);
            (seen.dns_via, seen.dns_set)
        };
        const MANAGER_ON: &str =
            "Id=NetworkManager.service\nActiveState=active\nUnitFileState=enabled\n";
        let stub = "nameserver 127.0.0.53\n";
        let written = "# Generated by NetworkManager\nnameserver 192.168.1.1\n";
        let resolved = Some(DnsVia::Resolved);
        let manager = Some(DnsVia::NetworkManager);
        let list = |servers: &[&str]| Some(servers.iter().map(|s| s.to_string()).collect());
        assert_eq!(seen(stub, None), (resolved, Some(vec![])));
        assert_eq!(seen(written, None), (manager, Some(vec![])));
        assert_eq!(
            seen("nameserver 1.1.1.1\n", None),
            (None, None),
            "elle yazılmış"
        );
        let own = "[Resolve]\nDNS=1.1.1.1 1.0.0.1\nDomains=~.\n";
        assert_eq!(
            seen(stub, Some((DNS_RESOLVED, own))),
            (resolved, list(&["1.1.1.1", "1.0.0.1"]))
        );
        let own = "[global-dns]\n\n[global-dns-domain-*]\nservers=9.9.9.9,1.1.1.1\n";
        assert_eq!(
            seen(written, Some((DNS_MANAGER, own))),
            (manager, list(&["9.9.9.9", "1.1.1.1"]))
        );
    }

    #[test]
    fn what_nova_opened_to_the_world_is_read() {
        let bare = look(&ubuntu(), Family::Apt);
        assert_eq!((bare.sites, bare.net), (vec![], None));

        let mut eyes = ubuntu();
        let names: &[&str] = &["ornek.com.caddy", "blog.ornek.com.caddy", "notlar.txt"];
        eyes.folders.push((SITES, names));
        for (path, text) in [
            (
                "/etc/caddy/nova/ornek.com.caddy",
                "ornek.com {\n\treverse_proxy localhost:3000\n}\n",
            ),
            (
                "/etc/caddy/nova/blog.ornek.com.caddy",
                "blog.ornek.com {\n\treverse_proxy localhost:8080\n}\n",
            ),
            ("/etc/nova/net/host", "203.0.113.7\n"),
            (
                "/etc/nova/net/devices",
                "telefon 10.86.77.2 abc=\ntablet 10.86.77.3 def=\n",
            ),
        ] {
            eyes.files.push((path, text));
        }
        let site = |host: &str, port: &str| Site {
            host: host.into(),
            port: port.into(),
        };
        let seen = look(&eyes, Family::Apt);
        let sites = [site("blog.ornek.com", "8080"), site("ornek.com", "3000")];
        assert_eq!(seen.sites, sites);
        let device = |name: &str, address: &str| (name.to_string(), address.to_string());
        let net = Net {
            host: "203.0.113.7".into(),
            devices: vec![
                device("telefon", "10.86.77.2"),
                device("tablet", "10.86.77.3"),
            ],
            running: false,
            ssh: Second::Off,
        };
        assert_eq!(seen.net, Some(net));

        eyes.changed.push(("/etc/nova/net/closed", NOW));
        let on = "Id=wg-quick@nova.service\nActiveState=active\nUnitFileState=enabled\n";
        let back = "Id=nova-ssh-back.timer\nActiveState=active\nUnitFileState=enabled\n";
        let units = eyes.answers[0].2;
        for (more, ssh) in [
            (on.into(), Second::On),
            (format!("{on}\n{back}"), Second::Trying),
        ] {
            eyes.answers[0].2 = Box::leak(format!("{units}\n{more}").into_boxed_str());
            let net = look(&eyes, Family::Apt).net.unwrap();
            assert_eq!((net.running, net.ssh), (true, ssh));
        }
    }

    #[test]
    fn the_guards_nova_set_up_are_read() {
        let bare = look(&ubuntu(), Family::Apt);
        let night = Nightly {
            on: false,
            at: None,
        };
        assert_eq!((bare.nightly, bare.away), (Some(night), Some(night)));
        assert_eq!(bare.second, None, "PAM dosyası yoksa bilinmez");
        assert_eq!(bare.switches.get("tell-phone"), Some(&false));
        assert!(!bare.switches.contains_key("docker-wall"), "Docker yok");

        let with = |pam: &'static str, more: &str| {
            let mut eyes = ubuntu();
            let units = format!("{UBUNTU_UNITS}\n{more}");
            eyes.answers[0].2 = Box::leak(units.into_boxed_str());
            eyes.files.push((PAM_SSH, pam));
            eyes.changed.push(("/var/lib/nova-backup/done", NOW - DAY));
            look(&eyes, Family::Apt)
        };
        const ASKS: &str = "@include common-auth\n\
            auth required pam_google_authenticator.so nullok # nova\n";
        const BACK: &str = "Id=nova-way-back.timer\nActiveState=active\nUnitFileState=\n";
        const NIGHT: &str = "Id=nova-backup.timer\nActiveState=active\nUnitFileState=enabled\n";
        assert_eq!(with("@include common-auth\n", "").second, Some(Second::Off));
        assert_eq!(with(ASKS, "").second, Some(Second::On));
        assert_eq!(with(ASKS, BACK).second, Some(Second::Trying));
        // Kişinin kendi kurduğu ikinci adım Nova'nınki sayılmaz.
        let own = "auth required pam_google_authenticator.so\n";
        assert_eq!(with(own, "").second, Some(Second::Off));
        let on = Nightly {
            on: true,
            at: Some(NOW - DAY),
        };
        assert_eq!(with("", NIGHT).nightly, Some(on));
    }

    #[test]
    fn a_fresh_ubuntu_server_is_read() {
        let seen = look(&ubuntu(), Family::Apt);
        assert!(seen.whole && !seen.root && seen.can_sudo && seen.systemd);
        assert!(seen.has("sshd") && seen.has("/run/sshd"));
        assert!(!seen.has("dnf5") && !seen.has("/etc/sudoers"));
        assert_eq!(
            (seen.me.as_str(), seen.user.as_deref()),
            ("ayse", Some("ayse"))
        );
        let names: Vec<&str> = seen.people.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["ayse", "mehmet"], "sistem hesapları sayılmaz");
        for name in ["ayse", "yedekci", "daemon", "sudo"] {
            assert!(seen.taken.contains(name), "{name} adı alınmış");
        }
        assert!(!seen.taken.contains("zeynep") && !seen.taken.contains(""));
        assert!(seen.people[0].admin && !seen.people[1].admin);
        assert_eq!(seen.people[0].keys, Some(0), "dosya yoksa anahtar da yok");
        assert_eq!(seen.people[1].keys, None, "başkasının klasörü okunmaz");
        assert_eq!(
            seen.updates,
            Some(Updates {
                all: 3,
                security: 2
            })
        );
        assert!(!seen.old_lists && !seen.reboot);
        assert!(seen.ssh.installed && seen.ssh.active);
        assert_eq!(seen.ssh.ports, [22]);
        assert_eq!(seen.ssh.password, Some(true));
        assert_eq!(seen.wall, Some(Wall::Off));
        assert_eq!(
            seen.doors,
            [Door {
                port: 22,
                udp: false
            }],
            "içeriyi dinleyen sayılmaz"
        );
        assert_eq!(seen.auto_update, Some(true));
        assert_eq!(seen.fail2ban, Some(Daemon::Running));
        assert_eq!(seen.zone.as_deref(), Some("UTC"));
        assert_eq!(seen.name.as_deref(), Some("evsunucu"));
        assert_eq!(seen.clock, Some(Clock::Synced));
        assert_eq!(seen.failed, Some(vec![]));
        assert_eq!(seen.disk, Some(64));
        assert_eq!(seen.unused, Some(vec!["libfoo1".into(), "libbar2".into()]));
        assert_eq!(seen.size_of("package-cache"), Some(600));
        assert_eq!(
            seen.size_of("old-logs"),
            Some(4000),
            "açık günlük ve yeniler sayılmaz"
        );
        assert_eq!(seen.trim, Some(Trim::Unneeded));
        assert_eq!(seen.monitor, Some("htop"));
        assert_eq!(seen.dns, Some(vec!["192.168.1.1".into(), "1.1.1.1".into()]));
        assert!(seen.resolved);
        assert_eq!(seen.address.as_deref(), Some("172.17.0.2"));
        assert!(!seen.docker && !seen.flathub && seen.web.is_empty());
    }

    /// Fedora ve CachyOS zram'i açık getirir; onu Nova açmış sayılmaz.
    #[test]
    fn who_turned_zram_on_is_told_by_its_file() {
        let seen = |swaps: Option<&'static str>, nova| {
            let mut eyes = ubuntu();
            eyes.files.extend(swaps.map(|text| ("/proc/swaps", text)));
            if nova {
                eyes.files.push((ZRAM, "# Nova\n[zram0]\n"));
            }
            look(&eyes, Family::Apt).zram
        };
        const HEAD: &str = "Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n";
        const DISK: &str = "Filename Type Size Used Priority\n/swap.img file 2097148 0 -2\n";
        const ON: &str = "Filename Type Size Used Priority\n/swap.img file 2097148 0 -2\n/dev/zram0 partition 1004540 0 100\n";
        assert_eq!(seen(None, false), None);
        assert_eq!(seen(Some(HEAD), false), Some(Zram::Off));
        assert_eq!(seen(Some(DISK), true), Some(Zram::Off), "dosya yetmez");
        assert_eq!(seen(Some(ON), false), Some(Zram::Other));
        assert_eq!(seen(Some(ON), true), Some(Zram::Nova));
    }

    #[test]
    fn a_machine_with_its_own_hardware_is_known() {
        let mut eyes = ubuntu();
        eyes.folders.retain(|(path, _)| *path != "/sys/block");
        assert!(!look(&eyes, Family::Apt).real);
        eyes.folders.push(("/sys/block", &["nvme0n1", "loop0"]));
        assert!(look(&eyes, Family::Apt).real);
        eyes.files.push(("/run/systemd/container", "lxc"));
        assert!(!look(&eyes, Family::Apt).real);
    }

    #[test]
    fn a_swap_file_is_offered_where_it_can_work() {
        let seen = |changes: &dyn Fn(&mut Fake)| {
            let mut eyes = ubuntu();
            eyes.files
                .push(("/proc/meminfo", "MemTotal:  981204 kB\nMemFree: 1 kB\n"));
            changes(&mut eyes);
            look(&eyes, Family::Apt)
        };
        let df = |eyes: &mut Fake, text| {
            eyes.answers
                .retain(|(command, ..)| !command.starts_with("df "));
            let command = "df -B1 --output=pcent,avail,fstype /";
            eyes.answers.push((command, 0, text));
        };
        let small = seen(&|_| {});
        assert_eq!((small.swap, small.swap_mb), (None, Some(2048)));
        assert_eq!(small.disk, Some(64));
        assert!(!small.btrfs);
        let big = seen(&|eyes| {
            eyes.files.retain(|(path, _)| *path != "/proc/meminfo");
            eyes.files
                .push(("/proc/meminfo", "MemTotal: 32614380 kB\n"));
            df(eyes, "Use% Avail Type\n 10% 429496729600 btrfs\n");
        });
        assert_eq!((big.swap_mb, big.btrfs), (Some(4096), true));
        let full = seen(&|eyes| df(eyes, "Use% Avail Type\n 97% 3000000000 ext4\n"));
        assert_eq!((full.swap_mb, full.disk), (None, Some(97)));
        let zfs = seen(&|eyes| df(eyes, "Use% Avail Type\n 10% 429496729600 zfs\n"));
        assert_eq!(zfs.swap_mb, None);
        let boxed = seen(&|eyes| eyes.files.push(("/run/systemd/container", "lxc")));
        assert_eq!(boxed.swap_mb, None);

        const HEAD: &str = "Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n";
        const ZRAM_ONLY: &str =
            "Filename Type Size Used Priority\n/dev/zram0 partition 1004540 0 100\n";
        const DISK: &str = "Filename Type Size Used Priority\n/dev/sda2 partition 1048572 0 -2\n/dev/zram0 partition 1004540 0 100\n";
        const OURS: &str = "Filename Type Size Used Priority\n/swap.nova/file file 2097148 0 -2\n";
        let swap = |text: &'static str, there: bool| {
            let seen = seen(&|eyes| {
                eyes.files.push(("/proc/swaps", text));
                if there {
                    eyes.files.push((SWAP, ""));
                }
            });
            seen.swap
        };
        assert_eq!(swap(HEAD, false), Some(Swap::Off));
        assert_eq!(swap(ZRAM_ONLY, false), Some(Swap::Off));
        assert_eq!(swap(DISK, false), Some(Swap::Other(1048572 * 1024)));
        assert_eq!(swap(HEAD, true), Some(Swap::Idle));
        assert_eq!(swap(OURS, true), Some(Swap::Nova(2097148 * 1024)));
    }

    #[test]
    fn the_slow_facts_come_later() {
        let eyes = ubuntu();
        let seen = Seen::glance(&eyes, Family::Apt);
        assert!(!seen.whole);
        assert_eq!(seen.wall, Some(Wall::Off));
        assert_eq!(
            (seen.updates, seen.ssh.password, seen.unused),
            (None, None, None)
        );
    }

    /// Barındırıcının makinesi: yalnızca root ve anahtarı.
    #[test]
    fn a_rented_server_has_only_root() {
        let mut eyes = ubuntu();
        eyes.uid = 0;
        eyes.files.retain(|(path, _)| *path != "/etc/passwd");
        eyes.files
            .push(("/etc/passwd", "root:x:0:0:root:/root:/bin/bash\n"));
        eyes.files.push((
            "/root/.ssh/authorized_keys",
            "# barındırıcı\nssh-ed25519 AAAAC3Nza ben@ev\n\n",
        ));
        let seen = look(&eyes, Family::Apt);
        assert!(seen.root && seen.can_sudo);
        assert_eq!((seen.me.as_str(), &seen.user), ("root", &None));
        assert!(seen.people.is_empty());
        assert_eq!(seen.root_keys, ["ssh-ed25519 AAAAC3Nza ben@ev"]);
    }

    /// ayse yönetici grubunda değil.
    fn without_the_group() -> Fake {
        let mut eyes = ubuntu();
        let of_groups = ["/etc/group", "/proc/self/status"];
        eyes.files.retain(|(path, _)| !of_groups.contains(path));
        eyes.files
            .push(("/etc/group", "sudo:x:27:\nayse:x:1000:\n"));
        eyes
    }

    /// Bazı bulut kalıplarının hesabı yönetici grubunda değildir; `sudo`yu
    /// kendi adına yazılmış parolasız kuralla kullanır.
    #[test]
    fn the_account_of_a_cloud_image_is_an_admin() {
        let mut eyes = without_the_group();
        eyes.answers.push(("sudo -n true", 0, ""));
        // Başkası için sorulmaz: sudo, yetkisi olmayanın sorusunu yöneticiye
        // bildirebilir.
        for config in [None, Some("mehmet"), Some("ayse2")] {
            let text =
                config.map(|name| format!("system_info:\n  default_user:\n    name: {name}\n"));
            eyes.files.retain(|(path, _)| *path != CLOUD);
            eyes.files
                .extend(text.map(|text| (CLOUD, text.leak() as &str)));
            let seen = look(&eyes, Family::Apt);
            assert!(!seen.can_sudo && !seen.people[0].admin, "{config:?}");
        }
        eyes.files.retain(|(path, _)| *path != CLOUD);
        eyes.files.push((
            CLOUD,
            "users:\n  - default\nsystem_info:\n  distro: rocky\n  default_user:\n    gecos: Bulut\n    name: ayse\n    lock_passwd: true\n",
        ));
        let seen = look(&eyes, Family::Apt);
        assert!(seen.can_sudo && seen.people[0].admin && !seen.sudo_after_login);
        assert!(!seen.people[1].admin);
        // Kural sonradan kaldırılmış olabilir.
        eyes.answers
            .retain(|(command, ..)| *command != "sudo -n true");
        let seen = look(&eyes, Family::Apt);
        assert!(!seen.can_sudo && !seen.people[0].admin);
    }

    /// `visudo` ile kendi adına yazılan kuralı root okur.
    #[test]
    fn root_reads_the_rules_written_for_an_account() {
        let mut eyes = without_the_group();
        eyes.uid = 0;
        for (path, rules, wanted) in [
            (
                "/etc/sudoers",
                "root ALL=(ALL:ALL) ALL\nayse ALL=(ALL:ALL) ALL\n",
                true,
            ),
            ("/etc/sudoers.d/ayse", "ayse ALL=(ALL) NOPASSWD:ALL\n", true),
            ("/etc/sudoers.d/ayse", "# ayse ALL=(ALL) ALL\n", false),
            // Yalnızca bir komuta izin veren kural yönetici yapmaz.
            (
                "/etc/sudoers.d/ayse",
                "ayse ALL=(root) NOPASSWD: /usr/bin/rsync\n",
                false,
            ),
        ] {
            eyes.folders.retain(|(dir, _)| *dir != "/etc/sudoers.d");
            eyes.folders.push(("/etc/sudoers.d", &["ayse"]));
            eyes.files
                .retain(|(path, _)| !path.starts_with("/etc/sudoers"));
            eyes.files.push((path, rules));
            let seen = look(&eyes, Family::Apt);
            assert_eq!(seen.people[0].admin, wanted, "{rules}");
            assert!(!seen.people[1].admin, "{rules}");
        }
    }

    /// sudo çalıştıysa hesap yöneticidir; kuralını okuyamasak da.
    #[test]
    fn an_account_that_used_sudo_is_an_admin() {
        let mut seen = look(&without_the_group(), Family::Apt);
        assert!(!seen.can_sudo);
        seen.sudo_worked();
        assert!(seen.can_sudo && seen.people[0].admin && !seen.sudo_after_login);

        // Yetkisi görülen, makinedeki ilk hesap değil, bu hesaptır.
        let mut eyes = without_the_group();
        eyes.uid = 1001;
        let mut seen = look(&eyes, Family::Apt);
        seen.sudo_worked();
        assert_eq!((seen.me.as_str(), seen.people[1].admin), ("mehmet", true));
        assert!(!seen.people[0].admin);
    }

    /// Nova root olarak açıldığında onu kimin açtığı bulunur.
    #[test]
    fn the_person_behind_root_is_found() {
        let mut eyes = ubuntu();
        eyes.uid = 0;
        assert_eq!(
            look(&eyes, Family::Apt).user.as_deref(),
            Some("ayse"),
            "ilk yönetici"
        );
        eyes.files.push(("/proc/self/loginuid", "1001"));
        assert_eq!(
            look(&eyes, Family::Apt).user.as_deref(),
            Some("mehmet"),
            "girişi yapan"
        );
        eyes.env.push(("SUDO_USER", "ayse"));
        assert_eq!(
            look(&eyes, Family::Apt).user.as_deref(),
            Some("ayse"),
            "sudo ile açan"
        );
        eyes.env = vec![("SUDO_USER", "yok")];
        assert_eq!(look(&eyes, Family::Apt).user.as_deref(), Some("mehmet"));
    }

    /// Hazır gelen `ubuntu` hesabının parolası yoktur. Kişi kendine yeni bir
    /// hesap açınca öbür adımlar artık onun içindir.
    #[test]
    fn an_account_that_can_work_comes_before_a_ready_made_one() {
        let user = |shadow| {
            let mut eyes = ubuntu();
            eyes.uid = 0;
            let groups = eyes.files.iter_mut().find(|file| file.0 == "/etc/group");
            groups.unwrap().1 = "sudo:x:27:ayse,mehmet\n";
            eyes.files.push(("/etc/shadow", shadow));
            look(&eyes, Family::Apt).user
        };
        let open = "ayse:!:20000::::::\nmehmet:$y$j9T$abc:20000::::::\n";
        assert_eq!(user(open).as_deref(), Some("mehmet"));
        let none = "ayse:!:20000::::::\nmehmet:!:20000::::::\n";
        assert_eq!(user(none).as_deref(), Some("ayse"));
    }

    #[test]
    fn root_sees_who_has_no_password() {
        let mut eyes = ubuntu();
        eyes.uid = 0;
        eyes.files.push((
            "/etc/shadow",
            "root:*:1::::::\nayse:!:20000:0:99999:7:::\nmehmet:$y$j9T$abc:20000::::::\n",
        ));
        let seen = look(&eyes, Family::Apt);
        assert!(seen.people[0].no_password && !seen.people[1].no_password);
        // Bulut kalıbında parola yoktur ama sudo parola da istemez.
        eyes.folders
            .push(("/etc/sudoers.d", &["90-cloud-init-users"]));
        eyes.files.push((
            "/etc/sudoers.d/90-cloud-init-users",
            "# kural\nayse ALL=(ALL) NOPASSWD:ALL\n",
        ));
        assert!(!look(&eyes, Family::Apt).people[0].no_password);
    }

    #[test]
    fn another_account_with_root_power_is_seen() {
        let mut eyes = ubuntu();
        eyes.files[0].1 = "root:x:0:0:root:/root:/bin/bash\ntoor:x:0:0::/root:/bin/sh\n";
        assert_eq!(look(&eyes, Family::Apt).rulers, ["toor"]);
    }

    /// Yetki `/etc/group`'ta var, oturumda yok: yeniden girince başlar.
    #[test]
    fn a_new_right_starts_at_the_next_login() {
        let mut eyes = ubuntu();
        eyes.files[2].1 = "Groups:\t1000 \n";
        let seen = look(&eyes, Family::Apt);
        assert!(!seen.can_sudo && seen.sudo_after_login);
        eyes.files[1].1 = "sudo:x:27:\n";
        let seen = look(&eyes, Family::Apt);
        assert!(!seen.can_sudo && !seen.sudo_after_login && !seen.people[0].admin);
        eyes.files[2].1 = "Groups:\t27 1000 \n";
        eyes.programs = &["sshd"];
        assert!(!look(&eyes, Family::Apt).can_sudo, "sudo kurulu değil");
    }

    #[test]
    fn a_fedora_server_is_read() {
        let eyes = Fake {
            answers: vec![
                (units().leak(), 0, "Id=sshd.service\nActiveState=active\nUnitFileState=enabled\n\nId=firewalld.service\nActiveState=active\nUnitFileState=enabled\n\nId=dnf5-automatic.timer\nActiveState=active\nUnitFileState=enabled\n"),
                ("dnf -q -C check-upgrade", 100, "kernel.x86_64    6.17.8-300.fc43   updates\nopenssl.x86_64   1:3.5.4-1.fc43   updates\n"),
                ("dnf -q -C repoquery --unneeded", 0, "libfoo-0:1.2-3.fc43.x86_64\n"),
                ("ssh -o PreferredAuthentications=none -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o GlobalKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=3 -p 22 ayse@127.0.0.1 true", 255, "ayse@127.0.0.1: Permission denied (publickey,gssapi-keyex,gssapi-with-mic).\n"),
            ],
            files: vec![
                ("/etc/passwd", PASSWD),
                ("/etc/group", "wheel:x:10:ayse\nsudo:x:27:mehmet\n"),
                ("/proc/self/status", "Groups:\t10 1000 \n"),
                ("/etc/dnf/automatic.conf", "[commands]\nupgrade_type = security\napply_updates = yes\n"),
                ("/proc/sys/kernel/osrelease", "6.17.7-300.fc43.x86_64\n"),
            ],
            folders: vec![("/boot", &["vmlinuz-6.17.7-300.fc43.x86_64", "vmlinuz-6.17.10-300.fc43.x86_64", "vmlinuz-0-rescue-1f2e", "grub2"])],
            programs: &["sudo", "sshd", "ssh", "dnf", "dnf5", "firewall-cmd"],
            uid: 1000,
            ..Fake::default()
        };
        let seen = look(&eyes, Family::Dnf);
        assert!(
            seen.people[0].admin && !seen.people[1].admin,
            "wheel sayılır, sudo değil"
        );
        assert_eq!(
            seen.updates,
            Some(Updates {
                all: 2,
                security: 0
            })
        );
        assert_eq!(seen.unused, Some(vec!["libfoo-0:1.2-3.fc43.x86_64".into()]));
        assert_eq!(seen.wall, Some(Wall::Firewalld));
        assert_eq!(seen.auto_update, Some(true));
        assert_eq!(seen.fail2ban, Some(Daemon::Missing));
        assert_eq!(seen.ssh.password, Some(false));
        assert!(seen.reboot, "6.17.10, 6.17.7'den yenidir");
    }

    /// Güncel ve servisleri açık bir Arch masaüstü.
    fn arch() -> Fake {
        Fake {
            answers: vec![
                (units().leak(), 0, "Id=ufw.service\nActiveState=active\nUnitFileState=enabled\n"),
                ("pacman -Qu", 0, "linux 6.18.1.arch1-1 -> 6.18.2.arch1-1\nopenssl 3.6.0-1 -> 3.6.1-1 [ignored]\nzlib 1:1.3.1-2 -> 1:1.3.2-1\n"),
                ("pacman -Qdtq", 0, "go\npython-foo\n"),
            ],
            files: vec![
                ("/etc/passwd", PASSWD),
                ("/etc/group", "wheel:x:998:ayse\n"),
                ("/proc/self/status", "Groups:\t998 1000 \n"),
                ("/proc/sys/kernel/osrelease", "6.18.1-arch1-1\n"),
                ("/etc/ufw/ufw.conf", "ENABLED=yes\n"),
            ],
            folders: vec![
                ("/usr/lib/modules", &["6.18.1-arch1-1"]),
                ("/var/lib/pacman/sync", &["core.db", "extra.db"]),
            ],
            changed: vec![("/var/lib/pacman/sync", NOW - DAY)],
            programs: &["sudo", "pacman", "ufw"],
            uid: 1000,
            ..Fake::default()
        }
    }

    /// Yeni kurulmuş bir openSUSE Tumbleweed: `wheel` grubu yoktur, `sudo`
    /// ayarı `/usr/etc` altındadır ve herkese root'un parolasını sorar.
    fn suse() -> Fake {
        const UPDATES: &str = "Loading repository data...\nReading installed packages...\n\
            S  | Repository | Name | Current Version | Available Version | Arch\n\
            ---+------------+------+-----------------+-------------------+-------\n\
            v  | repo-oss   | bash | 5.3.8-1.1       | 5.3.9-1.1         | x86_64\n\
            v  | repo-oss   | vim  | 9.1.1-1.1       | 9.1.2-1.1         | x86_64\n";
        const UNNEEDED: &str = "S  | Repository | Name    | Version | Arch\n\
            ---+------------+---------+---------+-------\n\
            i  | repo-oss   | libfoo1 | 1.0-1.1 | x86_64\n";
        Fake {
            answers: vec![
                (units().leak(), 0, "Id=firewalld.service\nActiveState=active\nUnitFileState=enabled\n\nId=os-update.timer\nActiveState=active\nUnitFileState=enabled\n"),
                ("zypper --no-refresh list-updates", 0, UPDATES),
                ("zypper --no-refresh packages --unneeded", 0, UNNEEDED),
            ],
            files: vec![
                ("/etc/os-release", "NAME=\"openSUSE Tumbleweed\"\nID=\"opensuse-tumbleweed\"\n"),
                ("/etc/passwd", PASSWD),
                ("/etc/group", "root:x:0:\nayse:x:1000:\n"),
                ("/proc/self/status", "Groups:\t1000 \n"),
                (PAM_SSH_OF_SUSE, "auth substack common-auth\n"),
            ],
            programs: &["sudo", "zypper", "sshd"],
            uid: 1000,
            ..Fake::default()
        }
    }

    #[test]
    fn an_opensuse_is_read() {
        let mut eyes = suse();
        let seen = look(&eyes, Family::Zypper);
        let waiting = Updates {
            all: 2,
            security: 0,
        };
        assert_eq!(seen.updates, Some(waiting));
        assert_eq!(seen.unused, Some(vec!["libfoo1".into()]));
        assert_eq!(seen.auto_update, Some(true));
        assert_eq!(seen.wall, Some(Wall::Firewalld));
        assert_eq!(seen.second, Some(Second::Off));
        assert!(seen.rolling && !seen.reboot);
        assert!(seen.can_sudo, "sudo herkese açıktır");
        assert!(!seen.people[0].admin, "ama kendi parolası yetmez");

        eyes.changed.push(("/run/reboot-needed", NOW));
        assert!(look(&eyes, Family::Zypper).reboot);
    }

    #[test]
    fn an_arch_desktop_is_read() {
        let mut eyes = arch();
        let seen = look(&eyes, Family::Pacman);
        assert!(seen.people[0].admin && seen.can_sudo);
        let waiting = |all| Some(Updates { all, security: 0 });
        assert_eq!(seen.updates, waiting(2), "tutulan paket beklemez");
        assert!(!seen.old_lists && !seen.reboot);
        assert_eq!(seen.unused, Some(vec!["go".into(), "python-foo".into()]));
        assert_eq!(seen.wall, Some(Wall::Ufw));
        assert_eq!(seen.auto_update, None, "Arch'ta böyle bir ayar yok");

        // Bekleyen ya da sahipsiz paket yoksa pacman 1 ile biter.
        eyes.answers[1] = ("pacman -Qu", 1, "");
        eyes.answers[2] = ("pacman -Qdtq", 1, "");
        let seen = look(&eyes, Family::Pacman);
        assert_eq!(seen.updates, waiting(0));
        assert_eq!(seen.unused, Some(Vec::new()));

        eyes.changed[0].1 = NOW - 8 * DAY;
        assert!(look(&eyes, Family::Pacman).old_lists);
        eyes.changed[0].1 = NOW;
        eyes.folders.truncate(1);
        assert!(look(&eyes, Family::Pacman).old_lists, "hiç alınmamış");
    }

    /// Arch çekirdeği güncellerken çalışanın parçalarını siler.
    #[test]
    fn arch_waits_for_a_restart_when_the_running_kernel_is_gone() {
        let mut eyes = arch();
        eyes.folders[0].1 = &["6.18.2-arch1-1"];
        assert!(look(&eyes, Family::Pacman).reboot);
        eyes.folders.remove(0);
        assert!(!look(&eyes, Family::Pacman).reboot, "kapta çekirdek yoktur");
    }

    /// ufw açık dese de servisi kapalıysa makine açılınca duvar kurulmaz.
    #[test]
    fn on_arch_the_firewall_needs_its_service() {
        let mut eyes = arch();
        eyes.answers[0].2 = "Id=ufw.service\nActiveState=inactive\nUnitFileState=disabled\n";
        assert_eq!(look(&eyes, Family::Pacman).wall, Some(Wall::Off));
    }

    #[test]
    fn nixos_builds_its_own_firewall() {
        let mut eyes = Fake {
            answers: vec![(
                units().leak(),
                0,
                "Id=firewall.service\nActiveState=active\n",
            )],
            ..Fake::default()
        };
        assert_eq!(look(&eyes, Family::Nix).wall, Some(Wall::Other));
        eyes.answers[0].2 = "Id=firewall.service\nActiveState=inactive\n";
        assert_eq!(look(&eyes, Family::Nix).wall, Some(Wall::Off));
    }

    #[test]
    fn automatic_updates_must_also_install() {
        let mut eyes = ubuntu();
        eyes.programs = &["sudo"];
        assert_eq!(
            look(&eyes, Family::Apt).auto_update,
            Some(false),
            "program silinmiş"
        );
        let units = units().leak();
        let on = "Id=dnf5-automatic.timer\nActiveState=active\nUnitFileState=enabled\n";
        let mut fedora = Fake {
            answers: vec![(units, 0, on)],
            programs: &["dnf5"],
            ..Fake::default()
        };
        assert_eq!(
            look(&fedora, Family::Dnf).auto_update,
            Some(false),
            "yalnızca indirir"
        );
        fedora
            .files
            .push(("/etc/dnf/automatic.conf", "apply_updates=yes\n"));
        assert_eq!(look(&fedora, Family::Dnf).auto_update, Some(true));
        fedora.answers[0].2 = "Id=dnf-automatic-install.timer\nUnitFileState=enabled\n";
        fedora.files.clear();
        assert_eq!(look(&fedora, Family::Dnf).auto_update, Some(true), "dnf 4");
    }

    #[test]
    fn an_old_list_is_not_up_to_date() {
        let mut eyes = ubuntu();
        eyes.changed = vec![("/var/lib/apt/lists", NOW - 8 * DAY)];
        assert!(look(&eyes, Family::Apt).old_lists);
        eyes.changed
            .push(("/var/lib/apt/periodic/update-success-stamp", NOW - DAY));
        assert!(!look(&eyes, Family::Apt).old_lists);
        eyes.folders.clear();
        assert!(look(&eyes, Family::Apt).old_lists, "liste hiç alınmamış");
        let empty = Fake {
            answers: vec![(
                "dnf -q -C check-upgrade",
                1,
                "Cache-only enabled but no cache for repository \"updates\"\n",
            )],
            ..Fake::default()
        };
        let seen = look(&empty, Family::Dnf);
        assert_eq!(seen.updates, None);
        assert!(seen.old_lists);
    }

    #[test]
    fn a_new_kernel_waits_for_a_restart() {
        let running = |release: &'static str, boot: &'static [&'static str]| {
            let eyes = Fake {
                files: vec![("/proc/sys/kernel/osrelease", release)],
                folders: vec![("/boot", boot)],
                ..Fake::default()
            };
            look(&eyes, Family::Apt).reboot
        };
        let two = &[
            "vmlinuz-6.12.48+deb13-amd64",
            "vmlinuz-6.12.57+deb13-amd64",
            "initrd.img-6.12.57+deb13-amd64",
        ];
        assert!(running("6.12.48+deb13-amd64\n", two));
        assert!(!running("6.12.57+deb13-amd64\n", two));
        // Aynı sürümün başka türü yeni sayılmaz.
        let kinds = &[
            "vmlinuz-6.12.57+deb13-amd64",
            "vmlinuz-6.12.57+deb13-cloud-amd64",
        ];
        assert!(!running("6.12.57+deb13-amd64\n", kinds));
        assert!(!running("6.18.44-microvm\n", &[]), "kapta çekirdek yoktur");
        let mut eyes = Fake::default();
        eyes.files.push(("/run/reboot-required", ""));
        assert!(look(&eyes, Family::Apt).reboot);
    }

    /// fail2ban'in ayarı birkaç dosyadan okunur; sonraki öncekini ezer.
    #[test]
    fn the_doors_fail2ban_guards_are_read() {
        let guarded = |names: &'static [&str], files: &[(&'static str, &'static str)]| {
            let mut eyes = ubuntu();
            eyes.folders.push(("/etc/fail2ban/jail.d", names));
            eyes.files.extend(files);
            look(&eyes, Family::Apt).guarded
        };
        const NOVA: &str = "/etc/fail2ban/jail.d/nova.local";
        const OWN: &str = "/etc/fail2ban/jail.local";
        const DEBIAN: &str = "/etc/fail2ban/jail.d/defaults-debian.conf";
        let old = "[sshd]\nenabled = true\nbackend = systemd\n";
        assert_eq!(guarded(&[], &[]), Some(vec![(22, 22)]));
        assert_eq!(
            guarded(
                &["defaults-debian.conf", "nova.local"],
                &[
                    (NOVA, old),
                    (
                        DEBIAN,
                        "[DEFAULT]\nbanaction = nftables\n[sshd]\nenabled = true\n"
                    )
                ]
            ),
            Some(vec![(22, 22)])
        );
        let own = (
            OWN,
            "# port = 1\n[sshd]\nport=ssh, 2200:2210 # ev\n[nginx]\nport = 80\n",
        );
        assert_eq!(guarded(&[], &[own]), Some(vec![(22, 22), (2200, 2210)]));
        let new = (NOVA, "[sshd]\nenabled = true\nport = 22,2222\n");
        assert_eq!(
            guarded(&["nova.local"], &[new, own]),
            Some(vec![(22, 22), (2222, 2222)]),
            "jail.d'deki .local en son okunur"
        );
        // Bütün kapıları kapatan ve ne kapattığı anlaşılmayan ayarlar.
        for whole in [
            "[DEFAULT]\nbanaction = nftables[type=allports]\n",
            "[DEFAULT]\nbanaction = iptables-allports\n",
            "[sshd]\nbanaction = ufw\n",
            "[sshd]\nport = 0:65535\n",
        ] {
            assert_eq!(
                guarded(&[], &[(OWN, whole)]),
                Some(vec![(0, 65535)]),
                "{whole}"
            );
        }
        for unknown in ["[sshd]\nport = %(kapi)s\n", "[sshd]\naction = kendi[x=1]\n"] {
            assert_eq!(guarded(&[], &[(OWN, unknown)]), None, "{unknown}");
        }
    }

    /// Dosya ne istiyorsa çekirdekte o mu var?
    #[test]
    fn a_hardened_kernel_is_noticed() {
        const FILE: &str = "/etc/sysctl.d/99-nova.conf";
        let wanted = "# Nova\nnet.ipv4.conf.*.send_redirects = 0\nkernel.kptr_restrict = 1\n\
            kernel.yama.ptrace_scope=1\n";
        let all = "/proc/sys/net/ipv4/conf/all/send_redirects";
        let new = "/proc/sys/net/ipv4/conf/default/send_redirects";
        let kernel = "/proc/sys/kernel/kptr_restrict";
        let hardened = |files: &[(&'static str, &'static str)]| {
            let mut eyes = ubuntu();
            eyes.files.extend(files);
            look(&eyes, Family::Apt).hardened
        };
        let live = [(all, "0\n"), (new, "0\n"), (kernel, "1\n")];
        // Dosya yoksa değerler yeniden başlayınca kalmaz.
        assert_eq!(hardened(&live), Some(Hardened::No));
        // Bu çekirdekte olmayan ayar (yama) eksik sayılmaz.
        let done = [&live[..], &[(FILE, wanted)]].concat();
        assert_eq!(hardened(&done), Some(Hardened::Yes));
        // Başkası daha da sıktıysa Nova gevşek demez.
        let tighter = [(kernel, "2\n"), (all, "0\n"), (new, "0\n"), (FILE, wanted)];
        assert_eq!(hardened(&tighter), Some(Hardened::Yes));
        for loose in [(all, "1\n"), (new, "1\n"), (kernel, "0\n")] {
            let files: Vec<_> = done
                .iter()
                .map(|file| if file.0 == loose.0 { loose } else { *file })
                .collect();
            assert_eq!(hardened(&files), Some(Hardened::Partly), "{}", loose.0);
        }
    }

    #[test]
    fn every_ssh_port_is_known() {
        let mut eyes = ubuntu();
        eyes.folders
            .push(("/etc/ssh/sshd_config.d", &["10-kapi.conf", "notlar.txt"]));
        eyes.files
            .push(("/etc/ssh/sshd_config.d/10-kapi.conf", "port 2222\n"));
        eyes.files
            .push(("/etc/ssh/sshd_config.d/notlar.txt", "Port 9999\n"));
        assert_eq!(look(&eyes, Family::Apt).ssh.ports, [22, 2222]);
        eyes.env
            .push(("SSH_CONNECTION", "203.0.113.7 51000 198.51.100.4 2200"));
        assert_eq!(look(&eyes, Family::Apt).ssh.ports, [22, 2200, 2222]);
    }

    /// Ayar dosyası okunamıyorsa dinleyen kapıların kendisine sorulur.
    #[test]
    fn a_hidden_ssh_port_is_found_by_asking() {
        let eyes = Fake {
            answers: vec![
                (
                    units().leak(),
                    0,
                    "Id=sshd.service\nActiveState=active\nUnitFileState=enabled\n",
                ),
                (
                    "ss -tulnH",
                    0,
                    "tcp LISTEN 0 128 0.0.0.0:80 0.0.0.0:*\ntcp LISTEN 0 128 *:2222 *:*\n",
                ),
                (
                    probe(2222),
                    255,
                    "ayse@127.0.0.1: Permission denied (publickey).\n",
                ),
            ],
            files: vec![("/etc/passwd", PASSWD)],
            programs: &["sshd", "ssh"],
            uid: 1000,
            ..Fake::default()
        };
        let seen = look(&eyes, Family::Dnf);
        assert_eq!(seen.ssh.ports, [2222]);
        assert_eq!(seen.ssh.password, Some(false));
    }

    #[test]
    fn an_unreadable_answer_is_not_a_guess() {
        let mut eyes = ubuntu();
        eyes.answers.retain(|(command, ..)| *command != probe(22));
        eyes.answers.push((
            probe(22),
            255,
            "kex_exchange_identification: read: Connection reset by peer\n",
        ));
        assert_eq!(look(&eyes, Family::Apt).ssh.password, None);
        eyes.answers.last_mut().unwrap().2 =
            "ayse@127.0.0.1: Permission denied (publickey,keyboard-interactive).\n";
        assert_eq!(look(&eyes, Family::Apt).ssh.password, Some(true));
    }

    #[test]
    fn walls_are_told_apart() {
        let mut eyes = ubuntu();
        eyes.files[3].1 = "ENABLED=yes\n";
        assert_eq!(look(&eyes, Family::Apt).wall, Some(Wall::Ufw));
        eyes.files[3].1 = "ENABLED=no\n";
        eyes.answers[0].2 = "Id=nftables.service\nActiveState=active\nUnitFileState=enabled\n";
        assert_eq!(
            look(&eyes, Family::Apt).wall,
            Some(Wall::Off),
            "Debian'ın boş kural dosyası"
        );
        eyes.files.push((
            "/etc/nftables.conf",
            "chain input { type filter hook input priority 0; policy drop; }",
        ));
        assert_eq!(look(&eyes, Family::Apt).wall, Some(Wall::Other));
        eyes.answers[0].2 = "Id=netfilter-persistent.service\nActiveState=active\n";
        assert_eq!(look(&eyes, Family::Apt).wall, Some(Wall::Other));
    }

    #[test]
    fn doors_open_to_the_outside_are_listed() {
        let mut eyes = ubuntu();
        eyes.answers[2].2 =
            "tcp LISTEN 0 511 0.0.0.0:80 0.0.0.0:*\ntcp LISTEN 0 511 [::]:80 [::]:*\n\
            tcp LISTEN 0 244 127.0.0.1:5432 0.0.0.0:*\ntcp LISTEN 0 4096 [::1]:631 [::]:*\n\
            tcp LISTEN 0 4096 *:22 *:*\nudp UNCONN 0 0 0.0.0.0:51820 0.0.0.0:*\n\
            udp UNCONN 0 0 0.0.0.0:68 0.0.0.0:*\nudp UNCONN 0 0 [fe80::1]%eth0:546 [::]:*\n";
        let doors = look(&eyes, Family::Apt).doors;
        let door = |port, udp| Door { port, udp };
        assert_eq!(doors, [door(22, false), door(80, false), door(51820, true)]);
    }

    #[test]
    fn the_address_is_the_one_you_connect_to() {
        let at = |connection: &'static str| {
            let mut eyes = ubuntu();
            eyes.env.push(("SSH_CONNECTION", connection));
            look(&eyes, Family::Apt).address
        };
        assert_eq!(
            at("203.0.113.7 51000 198.51.100.4 22").as_deref(),
            Some("198.51.100.4")
        );
        assert_eq!(
            at("192.168.1.5 51000 192.168.1.20 22").as_deref(),
            Some("192.168.1.20")
        );
        assert_eq!(
            at("203.0.113.7 51000 10.0.0.4 22"),
            None,
            "bulut iç adresini gösterir"
        );
        assert_eq!(at("bozuk").as_deref(), Some("172.17.0.2"));
        let mut eyes = ubuntu();
        eyes.answers[5].2 = "lo UNKNOWN 127.0.0.1/8\ndocker0 DOWN 172.17.0.1/16\nbr-1a2b UP 172.18.0.1/16\nenp1s0 UP 192.168.1.20/24\n";
        assert_eq!(
            look(&eyes, Family::Apt).address.as_deref(),
            Some("192.168.1.20")
        );
    }

    #[test]
    fn small_facts_are_read() {
        let mut eyes = ubuntu();
        eyes.answers[1].2 = "nginx.service loaded failed failed A high performance web server\nfoo.mount loaded failed failed Foo\n";
        eyes.answers[3].2 = "Timezone=Europe/Istanbul\nCanNTP=no\nNTP=no\n";
        eyes.files[5].1 = "localhost\n";
        eyes.folders
            .push(("/sys/block", &["loop0", "sda", "zram0"]));
        eyes.files
            .push(("/sys/block/sda/queue/discard_max_bytes", "2147450880\n"));
        eyes.files
            .push(("/sys/block/zram0/queue/discard_max_bytes", "4096\n"));
        eyes.files.push((
            "/var/lib/flatpak/repo/config",
            "[core]\n[remote \"flathub\"]\nurl=x\n",
        ));
        eyes.programs = &["docker", "nginx", "caddy", "btop", "htop"];
        let seen = look(&eyes, Family::Apt);
        assert_eq!(seen.failed, Some(vec!["nginx".into(), "foo.mount".into()]));
        assert_eq!(seen.zone.as_deref(), Some("Europe/Istanbul"));
        assert_eq!(seen.clock, Some(Clock::NoProgram));
        assert_eq!(seen.name.as_deref(), Some("localhost"));
        assert_eq!(seen.trim, Some(Trim::On));
        assert!(seen.flathub && seen.docker);
        assert_eq!(seen.web, ["nginx", "Caddy"]);
        assert_eq!(seen.monitor, Some("btop"));
        eyes.answers[0].2 = "Id=fstrim.timer\nActiveState=inactive\nUnitFileState=disabled\n";
        eyes.answers[3].2 = "Timezone=\nCanNTP=yes\nNTP=no\n";
        let seen = look(&eyes, Family::Apt);
        assert_eq!(seen.trim, Some(Trim::Off));
        assert_eq!((seen.zone, seen.clock), (None, Some(Clock::ByHand)));
    }

    #[test]
    fn only_real_keys_are_counted() {
        let text = "# yorum\nssh-ed25519 AAAA ben@ev\n\n\
            from=\"10.0.0.1\" ssh-rsa AAAAB3 is\nsk-ssh-ed25519@openssh.com AAAA x\n\
            ecdsa-sha2-nistp256 AAAA y\nboş satır değil ama anahtar da değil\n\
            no-pty,command=\"echo 'Please login as the user \\\"ubuntu\\\"'\" ssh-rsa AAAA bulut\n";
        assert_eq!(
            keys_of(text).len(),
            4,
            "barındırıcının uyarı satırı anahtar değildir"
        );
        assert!(keys_of("").is_empty());
    }

    /// Hiçbir şey yanıt vermezse ekran bir şey uydurmaz.
    #[test]
    fn a_silent_machine_stays_unknown() {
        for family in Family::ALL {
            let seen = look(&Fake::default(), family);
            assert!(seen.whole && !seen.systemd && seen.present.is_empty());
            assert_eq!(
                (seen.updates, seen.wall, seen.auto_update),
                (None, None, None)
            );
            assert_eq!((&seen.zone, &seen.name, seen.clock), (&None, &None, None));
            assert_eq!(
                (&seen.failed, seen.disk, &seen.unused),
                (&None, None, &None)
            );
            assert_eq!(
                (seen.ssh.password, seen.trim, &seen.dns),
                (None, None, &None)
            );
            assert_eq!((&seen.address, seen.user), (&None, None));
        }
    }
}
