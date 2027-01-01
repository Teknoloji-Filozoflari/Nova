//! Soruların yanına konan seçenekler: şehirler, servisler, takılı diskler.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::eyes::Eyes;
use super::seen::Text as _;
use crate::content::settings;
use crate::content::settings::Ask;
use crate::search::words::fold;

/// Makineden okunan seçenekler.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    pub zones: Vec<String>,
    /// Liste okunamadıysa yoktur.
    pub services: Option<Vec<Service>>,
    pub mounts: Vec<Mount>,
    /// Bildirimler için kimsenin tahmin edemeyeceği bir konu adı.
    pub topic: Option<String>,
    /// Bu makinede bağlantı bekleyen programların kapıları.
    pub programs: Vec<Program>,
}

/// Kapısında bekleyen program. Başkasınınkinin adı görünmez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub port: u16,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    /// Sonundaki ".service" olmadan.
    pub name: String,
    pub about: String,
    pub state: ServiceState,
    /// Açılışta başlıyor mu? Ayarlanamayanda yoktur.
    pub at_boot: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ServiceState {
    Failed,
    Running,
    Stopped,
}

/// Bir klasöre bağlanmış disk ya da ağ klasörü.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub at: String,
    /// Boş yer, bayt.
    pub free: Option<u64>,
    /// Sistemin ve kişisel dosyaların durduğu diskten başka bir yer mi?
    pub apart: Option<bool>,
}

/// Verilen yanıt hakkında makineden öğrenilenler.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Known {
    /// Klasörde daha önce açılmış bir yedek var.
    pub repository: bool,
    /// Klasör, dosyaların asıl durduğu diskte.
    pub same_disk: bool,
    /// Servis işini yapıp kapanıyor; açık kalmıyor.
    pub once: bool,
}

/// Kendi diskinde olması yedeği ayırmayan klasörler: sistem ve yedeklenenler.
const OWN: [&str; 9] = [
    "/", "/boot", "/etc", "/home", "/opt", "/root", "/srv", "/usr", "/var",
];

/// Başka bir makinenin klasörünü bağlayanlar. Bir kullanıcının FUSE ile
/// bağladığına root giremez, o yüzden sayılmaz.
const NETWORK: [&str; 5] = ["nfs", "nfs4", "cifs", "smb3", "ceph"];

impl Choices {
    pub fn find(eyes: &dyn Eyes, ask: Ask) -> Self {
        let mut choices = Self::default();
        match ask {
            Ask::Zone => choices.zones = zones(eyes),
            Ask::Service => choices.services = services(eyes),
            Ask::Place => choices.mounts = mounts(eyes),
            Ask::Phone => choices.topic = topic(eyes),
            Ask::Site => choices.programs = programs(eyes),
            Ask::User
            | Ask::Person
            | Ask::Name
            | Ask::Port
            | Ask::Key
            | Ask::Away
            | Ask::Dns
            | Ask::Host
            | Ask::Device => {}
        }
        choices
    }

    /// Şehrinden, ülkesinden ya da adından bulunan saat dilimleri, en yakını
    /// başta. Makinede liste yoksa bilinen şehirlere bakılır.
    pub fn zones_like(&self, text: &str) -> Vec<&str> {
        let typed = plain(text);
        let known: BTreeMap<&str, &str> = settings().zones().collect();
        let zones: Vec<&str> = match self.zones.as_slice() {
            [] => known.keys().copied().collect(),
            zones => zones.iter().map(String::as_str).chain(["UTC"]).collect(),
        };
        let distance = |zone: &str, city: &str| {
            let names = known.get(zone).copied().unwrap_or_default();
            let names: Vec<String> = names.split(", ").map(plain).collect();
            let inside = |name: &str| {
                let name = format!(" {}", name.replace('-', " "));
                name.contains(&format!(" {typed}"))
            };
            Some(match () {
                () if typed.is_empty() => return None,
                () if city == typed || names.contains(&typed) => 0,
                () if city.starts_with(&typed) || plain(zone).starts_with(&typed) => 1,
                () if inside(city) || names.iter().any(|name| inside(name)) => 2,
                () => return None,
            })
        };
        let mut found: Vec<(u8, String, &str)> = Vec::new();
        for zone in zones {
            let city = plain(city_of(zone));
            found.extend(distance(zone, &city).map(|far| (far, city, zone)));
        }
        found.sort();
        found.into_iter().map(|(_, _, zone)| zone).collect()
    }

    /// Yanıtın bu makinedeki hâli.
    pub fn known(&self, eyes: &dyn Eyes, ask: Ask, answer: &str) -> Known {
        let mut known = Known::default();
        match ask {
            Ask::Place => {
                known.repository = eyes.changed(&format!("{answer}/config")).is_some();
                known.same_disk = self.is_apart(answer) == Some(false);
            }
            Ask::Service => known.once = closes_by_itself(eyes, answer),
            Ask::User
            | Ask::Person
            | Ask::Name
            | Ask::Zone
            | Ask::Port
            | Ask::Key
            | Ask::Away
            | Ask::Phone
            | Ask::Dns
            | Ask::Site
            | Ask::Host
            | Ask::Device => {}
        }
        known
    }

    /// Bu klasör dosyaların asıl durduğu diskten başka bir yerde mi?
    /// Bilinmiyorsa yoktur.
    pub fn is_apart(&self, place: &str) -> Option<bool> {
        self.mount_of(place)?.apart
    }

    /// Bu klasörün durduğu yerdeki boşluk, bayt.
    pub fn free(&self, place: &str) -> Option<u64> {
        self.mount_of(place)?.free
    }

    fn mount_of(&self, place: &str) -> Option<&Mount> {
        let above = |mount: &&Mount| Path::new(place).starts_with(&mount.at);
        let nearest = self.mounts.iter().filter(above);
        nearest.max_by_key(|mount| mount.at.len())
    }
}

/// Çekirdeğin her okunuşta yenisini verdiği rastgele addan bir konu.
fn topic(eyes: &dyn Eyes) -> Option<String> {
    let text = eyes.read("/proc/sys/kernel/random/uuid")?;
    let letters: String = text.chars().filter(char::is_ascii_hexdigit).collect();
    letters.get(..16).map(|start| format!("nova-{start}"))
}

/// Yalnızca bu makineden ulaşılanlar da içinde: önüne site konacak program
/// çoğu zaman dışarıya kapalıdır.
fn programs(eyes: &dyn Eyes) -> Vec<Program> {
    let text = eyes.text(&["ss", "-Hltnp"]).unwrap_or_default();
    let mut found = BTreeMap::new();
    for line in text.lines() {
        let mut words = line.split_whitespace().skip(3);
        let port = words
            .next()
            .and_then(|at| at.rsplit_once(':')?.1.parse().ok());
        // users:(("node",pid=812,fd=18))
        let name = line.split('"').nth(1).unwrap_or_default();
        if let Some(port) = port {
            let known: &mut String = found.entry(port).or_default();
            if known.is_empty() {
                *known = name.into();
            }
        }
    }
    found
        .into_iter()
        .map(|(port, name)| Program { port, name })
        .collect()
}

/// "America/New_York" → "New_York".
pub fn city_of(zone: &str) -> &str {
    zone.rsplit('/').next().unwrap_or(zone)
}

/// Karşılaştırılan hâli: "New_York" → "new york".
fn plain(name: &str) -> String {
    let name = fold(name).replace('_', " ");
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn zones(eyes: &dyn Eyes) -> Vec<String> {
    let list = eyes.read("/usr/share/zoneinfo/zone.tab");
    let list = list.unwrap_or_default();
    let lines = list.lines().filter(|line| !line.starts_with('#'));
    let zones = lines.filter_map(|line| line.split('\t').nth(2));
    zones.map(str::to_string).collect()
}

/// Hata verenler, çalışanlar, kapalı olanlar; kendi içlerinde ada göre.
fn services(eyes: &dyn Eyes) -> Option<Vec<Service>> {
    let list = |what: &[&str]| {
        let how = ["--type=service", "--plain", "--no-legend"];
        let (code, text) = eyes.run(&[&["systemctl"], what, &how].concat())?;
        (code == 0).then_some(text)
    };
    let mut found = BTreeMap::new();
    let service = |name: &str| Service {
        name: name.into(),
        about: String::new(),
        state: ServiceState::Stopped,
        at_boot: None,
    };
    for line in list(&["list-unit-files"])?.lines() {
        let mut words = line.split_whitespace();
        let Some(name) = words.next().and_then(name_of) else {
            continue;
        };
        let at_boot = match words.next() {
            Some("enabled") => Some(true),
            Some("disabled" | "enabled-runtime") => Some(false),
            Some("static" | "indirect" | "generated") => None,
            _ => continue,
        };
        let new = Service {
            at_boot,
            ..service(name)
        };
        found.insert(name.to_string(), new);
    }
    for line in list(&["list-units", "--all"])?.lines() {
        let mut words = line.split_whitespace();
        let (name, load) = (words.next().and_then(name_of), words.next());
        let (Some(name), Some("loaded")) = (name, load) else {
            continue;
        };
        let state = match (words.next(), words.next()) {
            (Some("failed"), _) | (_, Some("auto-restart")) => ServiceState::Failed,
            (Some("active" | "reloading" | "activating"), _) => ServiceState::Running,
            _ => ServiceState::Stopped,
        };
        let unit = found
            .entry(name.to_string())
            .or_insert_with(|| service(name));
        unit.state = state;
        unit.about = words.collect::<Vec<_>>().join(" ");
    }
    let mut services: Vec<Service> = found.into_values().collect();
    services.sort_by_key(|service| (service.state, service.name.to_lowercase()));
    Some(services)
}

/// Servis işini bitirince kapanıyor mu? Zamanlanmış görevler böyledir.
fn closes_by_itself(eyes: &dyn Eyes, name: &str) -> bool {
    let unit = format!("{name}.service");
    let asked = [
        "systemctl",
        "show",
        "--property=Type,RemainAfterExit",
        &unit,
    ];
    let text = eyes.run(&asked).map(|(_, text)| text).unwrap_or_default();
    let has = |wanted: &str| text.lines().any(|line| line == wanted);
    has("Type=oneshot") && has("RemainAfterExit=no")
}

/// "ssh.service" → "ssh". Kalıplar (`getty@`) kendi başına çalışmaz.
fn name_of(unit: &str) -> Option<&str> {
    let name = unit.strip_suffix(".service")?;
    (!name.ends_with('@')).then_some(name)
}

/// Bağlı diskler ve klasörler.
fn mounts(eyes: &dyn Eyes) -> Vec<Mount> {
    let disks = disks(eyes);
    let is_own = |disk: &Disk| disk.iter().any(|(at, _)| OWN.contains(&at.as_str()));
    let known = disks.iter().flatten().any(|(at, _)| at == "/");
    let list = eyes.read("/proc/self/mounts").unwrap_or_default();
    let mounts = list.lines().filter_map(|line| {
        let fields: Vec<&str> = line.split(' ').collect();
        let [_, at, kind, options, ..] = fields[..] else {
            return None;
        };
        let at = unescaped(at);
        let on = |disk: &&Disk| disk.iter().any(|(own, _)| *own == at);
        let disk = disks.iter().find(on);
        let free = disk.and_then(|disk| disk.iter().find(|(own, _)| *own == at)?.1);
        let apart = match kind {
            _ if options.split(',').any(|word| word == "ro") => None,
            // Yeniden başlatınca silinir.
            "tmpfs" | "ramfs" | "devtmpfs" => Some(false),
            _ if NETWORK.contains(&kind) => Some(true),
            _ => disk.filter(|_| known).map(|disk| !is_own(disk)),
        };
        Some(Mount { at, free, apart })
    });
    mounts.collect()
}

/// Bir diskin bütün bölümlerinin bağlandığı yerler ve boş yerleri.
type Disk = Vec<(String, Option<u64>)>;

fn disks(eyes: &dyn Eyes) -> Vec<Disk> {
    let asked = ["lsblk", "-J", "-b", "-o", "NAME,TYPE,FSAVAIL,MOUNTPOINTS"];
    let text = eyes.run(&asked).filter(|(code, _)| *code == 0);
    let list = text.and_then(|(_, text)| serde_json::from_str::<Value>(&text).ok());
    let list = list.unwrap_or_default();
    let disks = list["blockdevices"].as_array().into_iter().flatten();
    disks
        .filter(|device| device["type"] == "disk")
        .map(|device| {
            let mut disk = Vec::new();
            mounted(device, &mut disk);
            disk
        })
        .collect()
}

fn mounted(device: &Value, disk: &mut Disk) {
    let free = &device["fsavail"];
    // Eski lsblk sayıyı tırnak içinde yazar.
    let free = free
        .as_u64()
        .or_else(|| free.as_str().and_then(|text| text.parse().ok()));
    let places = device["mountpoints"].as_array().into_iter().flatten();
    disk.extend(places.filter_map(|at| Some((at.as_str()?.to_string(), free))));
    for part in device["children"].as_array().into_iter().flatten() {
        mounted(part, disk);
    }
}

/// `/proc/self/mounts` boşluğu `\040` diye yazar.
fn unescaped(text: &str) -> String {
    let mut parts = text.split('\\');
    let mut whole = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (code, rest) = part.split_at_checked(3).unwrap_or((part, ""));
        match u8::from_str_radix(code, 8) {
            Ok(letter) => whole.extend([char::from(letter)]),
            Err(_) => whole.extend(["\\", code]),
        }
        whole.push_str(rest);
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::super::eyes::fake::{Fake, NOW};
    use super::*;

    const UNITS: &str = "systemctl list-units --all --type=service --plain --no-legend";
    const FILES: &str = "systemctl list-unit-files --type=service --plain --no-legend";
    const DISKS: &str = "lsblk -J -b -o NAME,TYPE,FSAVAIL,MOUNTPOINTS";

    fn mount(at: &str, free: Option<u64>, apart: Option<bool>) -> Mount {
        Mount {
            at: at.into(),
            free,
            apart,
        }
    }

    #[test]
    fn cities_come_from_the_machine() {
        let eyes = Fake {
            files: vec![(
                "/usr/share/zoneinfo/zone.tab",
                "# yorum\n#country-\nAD\t+4230+00131\tEurope/Andorra\n\
                 AR\t-3436-05827\tAmerica/Argentina/Buenos_Aires\tBuenos Aires (BA, CF)\n\
                 TR\t+4101+02858\tEurope/Istanbul\nbozuk satır\n",
            )],
            ..Fake::default()
        };
        let choices = Choices::find(&eyes, Ask::Zone);
        let zones = [
            "Europe/Andorra",
            "America/Argentina/Buenos_Aires",
            "Europe/Istanbul",
        ];
        assert_eq!(choices.zones, zones);
        assert_eq!((choices.services, choices.mounts.len()), (None, 0));
        assert_eq!(
            Choices::find(&Fake::default(), Ask::Zone),
            Choices::default()
        );
    }

    #[test]
    fn a_city_is_found_by_any_of_its_names() {
        let zones = [
            "America/Argentina/Buenos_Aires",
            "America/New_York",
            "America/Port-au-Prince",
            "Europe/Istanbul",
            "Europe/Isle_of_Man",
            "Europe/Berlin",
            "Europe/London",
        ];
        let choices = Choices {
            zones: zones.map(str::to_string).into(),
            ..Choices::default()
        };
        for (typed, wanted) in [
            ("istan", vec!["Europe/Istanbul"]),
            (" İSTANBUL ", vec!["Europe/Istanbul"]),
            ("ist", vec!["Europe/Istanbul"]),
            (
                "is",
                vec!["Europe/Isle_of_Man", "Europe/Istanbul", "Europe/London"],
            ),
            ("izmir", vec!["Europe/Istanbul"]),
            ("almanya", vec!["Europe/Berlin"]),
            ("new york", vec!["America/New_York"]),
            ("New_York", vec!["America/New_York"]),
            ("york", vec!["America/New_York"]),
            ("buenos a", vec!["America/Argentina/Buenos_Aires"]),
            ("prince", vec!["America/Port-au-Prince"]),
            ("europe/ist", vec!["Europe/Istanbul"]),
            ("dünya saati", vec!["UTC"]),
            ("utc", vec!["UTC"]),
            ("xyz", vec![]),
            ("", vec![]),
        ] {
            assert_eq!(choices.zones_like(typed), wanted, "{typed:?}");
        }
        // Adı tam olan, adı onunla başlayandan önce gelir.
        let rome = Choices {
            zones: ["Asia/Romeo", "Europe/Rome"].map(str::to_string).into(),
            ..Choices::default()
        };
        assert_eq!(rome.zones_like("rome")[0], "Europe/Rome");
        // Öbür adı tam yazılan, adı öyle başlayandan önce gelir.
        let other = Choices {
            zones: ["Asia/Romabad", "Europe/Rome"].map(str::to_string).into(),
            ..Choices::default()
        };
        assert_eq!(other.zones_like("roma"), ["Europe/Rome", "Asia/Romabad"]);
        assert_eq!(rome.zones_like("rom"), ["Europe/Rome", "Asia/Romeo"]);
        assert_eq!(rome.zones_like("roma"), ["Europe/Rome"]);
    }

    /// Saat dilimi dosyaları olmayan makinede bilinen şehirler vardır.
    #[test]
    fn known_cities_are_enough_without_the_files() {
        let choices = Choices::default();
        assert_eq!(choices.zones_like("ankara"), ["Europe/Istanbul"]);
        for (zone, names) in settings().zones() {
            for name in names.split(", ") {
                let found = choices.zones_like(name);
                let at = found.iter().position(|found| *found == zone);
                assert!(at.is_some_and(|at| at < 6), "{name}: {found:?}");
            }
        }
    }

    #[test]
    fn services_say_how_they_are() {
        let eyes = Fake {
            answers: vec![
                (
                    UNITS,
                    0,
                    "auditd.service       not-found inactive   dead         auditd.service\n\
                     bozuk.service        loaded    failed     failed       Bozuk deneme servisi\n\
                     cryptdisks.service   masked    inactive   dead         cryptdisks.service\n\
                     cokuyor.service      loaded    activating auto-restart Durmadan çöken\n\
                     getty@tty1.service   loaded    active     running      Getty on tty1\n\
                     ssh.service          loaded    active     running      OpenBSD Secure Shell server\n\
                     ufw.service          loaded    active     exited       Uncomplicated firewall\n\
                     user@1000.service    loaded    active     running      User Manager for UID 1000\n",
                ),
                (
                    FILES,
                    0,
                    "autovt@.service      alias           -\n\
                     bozuk.service        disabled        enabled\n\
                     cokuyor.service      enabled         enabled\n\
                     console-getty.service enabled-runtime disabled\n\
                     cryptdisks.service   masked          enabled\n\
                     getty@.service       enabled         enabled\n\
                     kmod.service         alias           -\n\
                     nginx.service        disabled        enabled\n\
                     ssh.service          disabled        enabled\n\
                     sysupdate.service    indirect        enabled\n\
                     systemd-logind.service static        -\n\
                     ufw.service          enabled         enabled\n",
                ),
            ],
            ..Fake::default()
        };
        let services = Choices::find(&eyes, Ask::Service).services.unwrap();
        let found: Vec<_> = services
            .iter()
            .map(|service| (service.name.as_str(), service.state, service.at_boot))
            .collect();
        use ServiceState::{Failed, Running, Stopped};
        assert_eq!(
            found,
            [
                ("bozuk", Failed, Some(false)),
                ("cokuyor", Failed, Some(true)),
                ("getty@tty1", Running, None),
                ("ssh", Running, Some(false)),
                ("ufw", Running, Some(true)),
                ("user@1000", Running, None),
                // Yalnızca yeniden başlatmaya kadar açık.
                ("console-getty", Stopped, Some(false)),
                ("nginx", Stopped, Some(false)),
                ("systemd-logind", Stopped, None),
                ("sysupdate", Stopped, None),
            ]
        );
        assert_eq!(services[0].about, "Bozuk deneme servisi");
        assert_eq!(services[3].about, "OpenBSD Secure Shell server");
        assert_eq!(
            services[7].about, "",
            "hiç açılmamış servisin açıklaması yok"
        );
    }

    /// systemd olmayan ya da yanıt vermeyen makinede ad yazılır.
    #[test]
    fn a_silent_machine_has_no_service_list() {
        assert_eq!(Choices::find(&Fake::default(), Ask::Service).services, None);
        let eyes = Fake {
            answers: vec![
                (
                    UNITS,
                    1,
                    "System has not been booted with systemd as init system\n",
                ),
                (FILES, 0, "ssh.service enabled enabled\n"),
            ],
            ..Fake::default()
        };
        assert_eq!(Choices::find(&eyes, Ask::Service).services, None);
    }

    /// Sistem bir SSD'de, /home öbür diskte, yedek diski USB'de; ağdaki
    /// klasör de bağlı.
    fn server() -> Fake {
        Fake {
            answers: vec![(
                DISKS,
                0,
                r#"{ "blockdevices": [
                    {"name":"loop0","type":"loop","fsavail":0,"mountpoints":["/snap/core/1"]},
                    {"name":"sda","type":"disk","fsavail":null,"mountpoints":[null],"children":[
                        {"name":"sda1","type":"part","fsavail":500000000,"mountpoints":["/boot/efi"]},
                        {"name":"sda2","type":"part","fsavail":null,"mountpoints":["[SWAP]"]},
                        {"name":"sda3","type":"part","fsavail":null,"mountpoints":[null],"children":[
                            {"name":"vg-kok","type":"lvm","fsavail":20000000000,"mountpoints":["/"]},
                            {"name":"vg-ek","type":"lvm","fsavail":9000000000,"mountpoints":["/ek"]}
                        ]}
                    ]},
                    {"name":"sdb","type":"disk","fsavail":null,"mountpoints":[null],"children":[
                        {"name":"sdb1","type":"part","fsavail":"70000000000","mountpoints":["/home"]},
                        {"name":"sdb2","type":"part","fsavail":"60000000000","mountpoints":["/mnt/ayni"]}
                    ]},
                    {"name":"sdc","type":"disk","fsavail":"900000000000","mountpoints":["/mnt/usb disk","/srv/ikinci"]},
                    {"name":"sdd","type":"disk","fsavail":null,"mountpoints":[null]},
                    {"name":"sr0","type":"rom","fsavail":"0","mountpoints":["/media/cd"]}
                ] }"#,
            )],
            files: vec![(
                "/proc/self/mounts",
                "/dev/mapper/vg-kok / ext4 rw 0 0\n\
                 proc /proc proc rw 0 0\n\
                 tmpfs /run tmpfs rw 0 0\n\
                 /dev/sda1 /boot/efi vfat rw 0 0\n\
                 /dev/loop0 /snap/core/1 squashfs ro 0 0\n\
                 /dev/mapper/vg-ek /ek ext4 rw 0 0\n\
                 /dev/sdb1 /home ext4 rw 0 0\n\
                 /dev/sdb2 /mnt/ayni ext4 rw 0 0\n\
                 /dev/sdc /srv/ikinci ext4 rw 0 0\n\
                 /dev/sr0 /media/cd iso9660 ro 0 0\n\
                 /dev/sdc /mnt/usb\\040disk ext4 rw 0 0\n\
                 nas:/yedek /mnt/nas nfs4 rw 0 0\n\
                 ayse@ev: /mnt/ev fuse.sshfs rw 0 0\n\
                 //nas/arsiv /mnt/arsiv cifs ro,relatime 0 0\n",
            )],
            ..Fake::default()
        }
    }

    #[test]
    fn a_backup_goes_to_another_disk() {
        let choices = Choices::find(&server(), Ask::Place);
        let apart: Vec<_> = choices
            .mounts
            .iter()
            .filter(|mount| mount.apart == Some(true))
            .cloned()
            .collect();
        assert_eq!(
            apart,
            [
                mount("/srv/ikinci", Some(900_000_000_000), Some(true)),
                mount("/mnt/usb disk", Some(900_000_000_000), Some(true)),
                mount("/mnt/nas", None, Some(true)),
            ],
            "yazılamayan, CD, snap ve root'un giremediği klasör önerilmez"
        );
    }

    #[test]
    fn the_disk_of_a_folder_is_the_nearest_one_above() {
        let choices = Choices::find(&server(), Ask::Place);
        for (place, apart) in [
            ("/mnt/usb disk", Some(true)),
            ("/mnt/usb disk/yedek/ev", Some(true)),
            ("/mnt/nas/yedek", Some(true)),
            ("/mnt/ev/yedek", None),
            ("/mnt/arsiv/yedek", None),
            ("/yedek", Some(false)),
            ("/ek/yedek", Some(false)),
            ("/home/ayse/yedek", Some(false)),
            ("/mnt/ayni/yedek", Some(false)),
            // "/mnt/nas" ile başlar ama onun içinde değildir.
            ("/mnt/nas2/yedek", Some(false)),
            // Yeniden başlatınca silinir.
            ("/run/yedek", Some(false)),
        ] {
            assert_eq!(choices.is_apart(place), apart, "{place}");
        }
        for (place, free) in [
            ("/mnt/usb disk/yedek", Some(900_000_000_000)),
            ("/mnt/nas/yedek", None),
            ("/yedek", Some(20_000_000_000)),
            ("/home/ayse/yedek", Some(70_000_000_000)),
        ] {
            assert_eq!(choices.free(place), free, "{place}");
        }
    }

    #[test]
    fn an_answer_is_looked_up_on_the_machine() {
        let mut eyes = server();
        eyes.changed = vec![("/mnt/usb disk/yedek/config", NOW)];
        eyes.answers.extend([
            (
                "systemctl show --property=Type,RemainAfterExit certbot.service",
                0,
                "Type=oneshot\nRemainAfterExit=no\n",
            ),
            (
                "systemctl show --property=Type,RemainAfterExit ufw.service",
                0,
                "Type=oneshot\nRemainAfterExit=yes\n",
            ),
            (
                "systemctl show --property=Type,RemainAfterExit ssh.service",
                0,
                "Type=notify\nRemainAfterExit=no\n",
            ),
        ]);
        let choices = Choices::find(&eyes, Ask::Place);
        let known = |ask, answer| choices.known(&eyes, ask, answer);
        let nothing = Known::default();
        let repository = Known {
            repository: true,
            ..nothing
        };
        let same_disk = Known {
            same_disk: true,
            ..nothing
        };
        assert_eq!(known(Ask::Place, "/mnt/usb disk/yedek"), repository);
        assert_eq!(known(Ask::Place, "/yedek"), same_disk);
        assert_eq!(known(Ask::Place, "/mnt/nas/yedek"), nothing);
        // Hangi diskte olduğu okunamayan yer aynı diskte sayılmaz.
        assert_eq!(Choices::default().known(&eyes, Ask::Place, "/x"), nothing);
        for (service, once) in [
            ("certbot", true),
            // Kuralları kurar, kapanınca da açık sayılır.
            ("ufw", false),
            ("ssh", false),
            ("yok", false),
        ] {
            assert_eq!(known(Ask::Service, service), Known { once, ..nothing });
        }
        assert_eq!(known(Ask::Name, "certbot"), nothing);
    }

    /// Kapta kök bir diskte görünmez; hangi diskin başka olduğu bilinemez.
    #[test]
    fn a_container_has_no_other_disk() {
        let eyes = Fake {
            answers: vec![(
                DISKS,
                0,
                r#"{"blockdevices":[{"name":"vda","type":"disk","fsavail":22681149440,
                    "mountpoints":["/etc/resolv.conf","/etc/hosts","/tmp"]}]}"#,
            )],
            files: vec![(
                "/proc/self/mounts",
                "overlay / overlay rw 0 0\n/dev/vda /tmp ext4 rw 0 0\n",
            )],
            ..Fake::default()
        };
        let choices = Choices::find(&eyes, Ask::Place);
        assert!(choices.mounts.iter().all(|mount| mount.apart != Some(true)));
        assert_eq!(choices.is_apart("/mnt/yedek"), None);
        assert_eq!(choices.is_apart("/tmp/yedek"), None);
    }

    /// Eski ya da eksik araçta uyarı da öneri de yoktur; yol yine yazılır.
    #[test]
    fn a_machine_without_lsblk_knows_nothing() {
        for answers in [
            vec![],
            vec![(DISKS, 1, "lsblk: unknown column: MOUNTPOINTS")],
        ] {
            let eyes = Fake {
                answers,
                ..Fake::default()
            };
            let choices = Choices::find(&eyes, Ask::Place);
            assert_eq!(choices.is_apart("/mnt/yedek"), None);
            assert!(choices.mounts.is_empty());
        }
    }

    /// Adı görünmeyen program da sunulur; iki adreste bekleyen bir kez.
    #[test]
    fn programs_waiting_for_a_site_are_found() {
        let text = "LISTEN 0 511 127.0.0.1:3000 0.0.0.0:* users:((\"node\",pid=812,fd=18))\n\
                    LISTEN 0 511 [::1]:3000 [::]:*\n\
                    LISTEN 0 128 *:22 *:*\n";
        let eyes = Fake {
            answers: vec![("ss -Hltnp", 0, text)],
            ..Fake::default()
        };
        let program = |port, name: &str| Program {
            port,
            name: name.into(),
        };
        assert_eq!(
            Choices::find(&eyes, Ask::Site).programs,
            [program(22, ""), program(3000, "node")]
        );
    }

    #[test]
    fn nothing_is_read_for_the_other_questions() {
        for ask in [
            Ask::User,
            Ask::Person,
            Ask::Name,
            Ask::Port,
            Ask::Key,
            Ask::Host,
        ] {
            assert_eq!(Choices::find(&server(), ask), Choices::default(), "{ask:?}");
        }
    }
}
