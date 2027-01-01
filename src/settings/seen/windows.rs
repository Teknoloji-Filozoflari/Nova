//! Windows'a bakış: kayıt defteri, servisler ve winget.
//!
//! Komutların yazdığı metin Windows'un dilindedir; yalnızca sayılara ve
//! değişmeyen adlara bakılır.

use super::{Eyes, Person, Seen, Text};
use crate::store::host::{winget_rows, WINGET_ASKS};

impl Seen {
    pub(super) fn see_windows(&mut self, eyes: &dyn Eyes) {
        // Yöneticinin izniyle açılan pencerenin "High" ya da "System" düzeyi.
        let groups = eyes.text(&["whoami", "/groups"]).unwrap_or_default();
        self.root = groups.contains("S-1-16-12288") || groups.contains("S-1-16-16384");
        self.can_sudo = self.root;
        if let Some(me) = eyes.env("USERNAME").filter(|name| !name.is_empty()) {
            self.people = vec![Person {
                name: me.clone(),
                home: eyes.env("USERPROFILE").unwrap_or_default(),
                admin: self.root,
                ..Person::default()
            }];
            (self.me, self.user) = (me.clone(), Some(me));
        }
        // Hiç yazılmamış değer Windows'un varsayılanıdır: uzantılar gizli,
        // görünüm açık renk.
        let explorer = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
        let colors = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
        let power = r"HKLM\SYSTEM\CurrentControlSet\Control\Power";
        let is_off = |key, value| Some(!number(eyes, key, value)?.is_some_and(|on| on != 0));
        let changed = |key, value| Some(number(eyes, key, value)? == Some(0));
        self.switch("file-extensions", changed(explorer, "HideFileExt"));
        self.switch("dark-mode", changed(colors, "AppsUseLightTheme"));
        self.switch("hibernation", is_off(power, "HibernateEnabled"));
        let search = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Search";
        let taskbar = format!(r"{explorer}\TaskbarDeveloperSettings");
        let ads = r"HKCU\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo";
        let files = r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem";
        let turned_on = |key, value| Some(number(eyes, key, value)? == Some(1));
        self.switch("web-search", changed(search, "BingSearchEnabled"));
        self.switch("end-task", turned_on(&taskbar, "TaskbarEndTask"));
        self.switch("ad-id", changed(ads, "Enabled"));
        self.switch("long-paths", turned_on(files, "LongPathsEnabled"));
        // `wsl` kendisine sorulmaz: kurulu değilken kurmayı önerip yanıt
        // bekleyebilir.
        let linux = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss";
        let linux = eyes.run(&["reg", "query", linux, "/v", "DefaultDistribution"]);
        self.switch("wsl", linux.map(|(code, _)| code == 0));
        self.switch("system-firewall", wall(eyes));
        if let Some((code, text)) = eyes.run(&["sc.exe", "query", "sshd"]) {
            self.ssh.installed = code == 0;
            self.ssh.active = code == 0 && is_running(&text);
            self.switch("remote-login", Some(self.ssh.active));
        }
        self.disk = disk(eyes);
        self.dns_set = dns(eyes);
        let places = [("temp", "TEMP"), ("local", "LOCALAPPDATA")];
        let places = places.map(|(name, variable)| Some((name, self.place(eyes, variable)?)));
        self.places = places.into_iter().flatten().collect();
    }

    /// Değişkendeki klasör. Kullanıcının klasörünün kendisi ya da onu da içine
    /// alan bir yer (`C:\\`) boşaltılamaz; öyleyse yoktur.
    fn place(&self, eyes: &dyn Eyes, variable: &str) -> Option<String> {
        let path = eyes.env(variable)?;
        let path = path.trim().trim_end_matches(['\\', '/']);
        let (drive, inside) = path.split_once(":\\")?;
        let home = self.home()?.to_lowercase();
        let around = format!("{}\\", path.to_lowercase());
        let safe = drive.len() == 1 && !inside.is_empty();
        let safe = safe && !format!("{home}\\").starts_with(&around);
        safe.then(|| path.to_string())
    }
}

/// Kayıt defterindeki sayı. Dıştaki boşluk "sorulamadı", içteki "yazılmamış".
fn number(eyes: &dyn Eyes, key: &str, value: &str) -> Option<Option<u32>> {
    let (code, text) = eyes.run(&["reg", "query", key, "/v", value])?;
    if code != 0 {
        return Some(None);
    }
    let hex = text.split_whitespace().last()?.strip_prefix("0x")?;
    Some(Some(u32::from_str_radix(hex, 16).ok()?))
}

/// Üç ağ türünde de duvar açık mı?
fn wall(eyes: &dyn Eyes) -> Option<bool> {
    let mut on = true;
    for profile in ["Public", "Standard", "Domain"] {
        let key = format!(
            r"HKLM\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\{profile}Profile"
        );
        on &= number(eyes, &key, "EnableFirewall")?? != 0;
    }
    Some(on)
}

/// `sc query`: satır adları Windows'un dilindedir, sırası değişmez; ilk değer
/// servisin türü, ikincisi durumudur.
fn is_running(text: &str) -> bool {
    const RUNNING: &str = "4";
    let values = text.lines().filter_map(|line| {
        let (_, value) = line.split_once(" : ")?;
        let value = value.split_whitespace().next()?;
        value
            .chars()
            .all(|c| c.is_ascii_hexdigit())
            .then_some(value)
    });
    values.into_iter().nth(1) == Some(RUNNING)
}

/// İnternete çıkan ağlara elle yazılmış DNS sunucuları. VPN'in kendi yazdığı
/// sayılmaz; onun ağ geçidi yoktur.
fn dns(eyes: &dyn Eyes) -> Option<Vec<String>> {
    let networks = r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces";
    let text = eyes.text(&["reg", "query", networks, "/s"])?;
    let (mut goes_out, mut servers) = (false, Vec::new());
    for line in text.lines() {
        if line.starts_with("HKEY_") {
            if goes_out && !servers.is_empty() {
                break;
            }
            (goes_out, servers) = (false, Vec::new());
            continue;
        }
        let mut words = line.split_whitespace();
        let (name, _) = (words.next(), words.next());
        // Kayıtta adresler virgülle de boşlukla da ayrılabilir.
        let values = words.flat_map(|word| word.split(','));
        let values: Vec<&str> = values.filter(|value| !value.is_empty()).collect();
        if values.is_empty() {
            continue;
        }
        match name {
            Some("DefaultGateway" | "DhcpDefaultGateway") => goes_out = true,
            Some("NameServer") => servers = values.into_iter().map(str::to_string).collect(),
            _ => {}
        }
    }
    Some(if goes_out { servers } else { Vec::new() })
}

fn disk(eyes: &dyn Eyes) -> Option<u8> {
    let ask = "$d = [IO.DriveInfo]$env:SystemDrive; $d.TotalFreeSpace; $d.TotalSize";
    let text = eyes.text(&["powershell", "-NoProfile", "-Command", ask])?;
    let mut sizes = text.lines().filter_map(|line| line.trim().parse().ok());
    super::percent_used(sizes.next()?, sizes.next()?)
}

/// `winget upgrade --all` kaç uygulamayı yeniler?
pub(super) fn outdated(eyes: &dyn Eyes) -> Option<usize> {
    let (code, text) = eyes.run(&WINGET_ASKS)?;
    Some(winget_rows(code, &text)?.len())
}

#[cfg(test)]
mod tests {
    use super::super::super::eyes::fake::Fake;
    use super::super::Seen;
    use crate::machine::Family;

    const EXTENSIONS: &str = "reg query HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced /v HideFileExt";
    const LIGHT: &str = "reg query HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize /v AppsUseLightTheme";
    const HIBERNATE: &str =
        "reg query HKLM\\SYSTEM\\CurrentControlSet\\Control\\Power /v HibernateEnabled";
    const BING: &str =
        "reg query HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Search /v BingSearchEnabled";
    const END_TASK: &str = "reg query HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\TaskbarDeveloperSettings /v TaskbarEndTask";
    const AD_ID: &str =
        "reg query HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo /v Enabled";
    const LONG_PATHS: &str =
        "reg query HKLM\\SYSTEM\\CurrentControlSet\\Control\\FileSystem /v LongPathsEnabled";
    /// Kurulu bir Linux var mı? `wsl` kurulu değilken ona sorulmaz: kurmayı
    /// önerip yanıt bekleyebilir.
    const LINUX: &str =
        "reg query HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Lxss /v DefaultDistribution";
    const PUBLIC: &str = "reg query HKLM\\SYSTEM\\CurrentControlSet\\Services\\SharedAccess\\Parameters\\FirewallPolicy\\PublicProfile /v EnableFirewall";
    const PRIVATE: &str = "reg query HKLM\\SYSTEM\\CurrentControlSet\\Services\\SharedAccess\\Parameters\\FirewallPolicy\\StandardProfile /v EnableFirewall";
    const DOMAIN: &str = "reg query HKLM\\SYSTEM\\CurrentControlSet\\Services\\SharedAccess\\Parameters\\FirewallPolicy\\DomainProfile /v EnableFirewall";
    const ON: &str = "\r\nHKEY_LOCAL_MACHINE\\...\r\n    Ad    REG_DWORD    0x1\r\n\r\n";
    const OFF: &str = "\r\nHKEY_LOCAL_MACHINE\\...\r\n    Ad    REG_DWORD    0x0\r\n\r\n";
    /// Değer yok; ileti Windows'un dilindedir.
    const NONE: &str = "HATA: Sistem belirtilen kayıt anahtarını veya değerini bulamadı.\r\n";
    const DISK: &str = "powershell -NoProfile -Command $d = [IO.DriveInfo]$env:SystemDrive; $d.TotalFreeSpace; $d.TotalSize";
    const UPGRADE: &str = "winget upgrade --disable-interactivity";
    const TABLE: &str = "\r   - \r                    \rName        Id              Version  Available Source\r\n----------------------------------------------------\r\nGit         Git.Git         2.44.0   2.45.1    winget\r\nPowerToys … Microsoft.Power… 0.79.0  0.80.0    winget\r\n2 upgrades available.\r\n\r\nThe following packages have an upgrade available, but require explicit targeting for upgrade:\r\nName    Id              Version  Available Source\r\n-------------------------------------------------\r\nDiscord Discord.Discord 1.0.9    1.0.10    winget\r\n";

    /// Yeni kurulmuş, yönetici olmadan açılmış Windows.
    fn new() -> Fake {
        Fake {
            answers: vec![
                (
                    "whoami /groups",
                    0,
                    "Everyone  S-1-1-0\r\nMandatory Label\\Medium  Label  S-1-16-8192\r\n",
                ),
                (EXTENSIONS, 1, NONE),
                (LIGHT, 1, NONE),
                (HIBERNATE, 0, ON),
                (BING, 1, NONE),
                (END_TASK, 1, NONE),
                (AD_ID, 0, ON),
                (LONG_PATHS, 0, OFF),
                (LINUX, 1, NONE),
                (PUBLIC, 0, ON),
                (PRIVATE, 0, ON),
                (DOMAIN, 0, OFF),
                ("sc.exe query sshd", 1060, "[SC] OpenService 1060:\r\n"),
                (DISK, 0, "60000000000\r\n240000000000\r\n"),
                (UPGRADE, 0, TABLE),
            ],
            programs: &["winget", "powershell", "reg"],
            env: vec![("USERNAME", "ayse"), ("USERPROFILE", "C:\\Users\\ayse")],
            uid: u32::MAX,
            ..Fake::default()
        }
    }

    fn look(eyes: &Fake) -> Seen {
        let mut seen = Seen::glance(eyes, Family::Windows);
        seen.finish(eyes, Family::Windows);
        seen
    }

    /// `eyes` bu komuta şimdi böyle yanıt verir.
    fn answer(eyes: &mut Fake, command: &'static str, code: i32, text: &'static str) {
        eyes.answers.retain(|(asked, ..)| *asked != command);
        eyes.answers.push((command, code, text));
    }

    #[test]
    fn a_new_windows_is_read() {
        let seen = look(&new());
        assert!(seen.whole && !seen.root && !seen.can_sudo);
        assert_eq!(
            (seen.me.as_str(), seen.user.as_deref()),
            ("ayse", Some("ayse"))
        );
        assert_eq!(seen.people[0].home, "C:\\Users\\ayse");
        let switches: Vec<(&str, bool)> = seen.switches.iter().map(|(k, v)| (*k, *v)).collect();
        assert_eq!(
            switches,
            [
                ("ad-id", false),
                ("dark-mode", false),
                ("end-task", false),
                ("file-extensions", false),
                ("hibernation", false),
                ("long-paths", false),
                ("remote-login", false),
                ("system-firewall", false),
                ("web-search", false),
                ("wsl", false),
            ]
        );
        assert!(!seen.ssh.installed);
        assert_eq!(seen.disk, Some(75));
        assert_eq!(seen.apps, Some(2), "--all bunları yeniler");
        assert!(seen.has("winget"));
    }

    #[test]
    fn a_cared_for_windows_is_read() {
        let mut eyes = new();
        answer(
            &mut eyes,
            "whoami /groups",
            0,
            "Mandatory Label\\High  S-1-16-12288\r\n",
        );
        answer(&mut eyes, EXTENSIONS, 0, OFF);
        answer(&mut eyes, LIGHT, 0, OFF);
        answer(&mut eyes, HIBERNATE, 0, OFF);
        answer(&mut eyes, BING, 0, OFF);
        answer(&mut eyes, END_TASK, 0, ON);
        answer(&mut eyes, AD_ID, 0, OFF);
        answer(&mut eyes, LONG_PATHS, 0, ON);
        let ubuntu = "\r\nHKEY_CURRENT_USER\\...\r\n    DefaultDistribution    REG_SZ    {5f0b1c3a-0000-4000-8000-000000000000}\r\n";
        answer(&mut eyes, LINUX, 0, ubuntu);
        answer(&mut eyes, DOMAIN, 0, ON);
        // Türkçe Windows: "DURUM".
        let running = "\r\nHİZMET_ADI: sshd \r\n        TÜR                : 10  WIN32_OWN_PROCESS  \r\n        DURUM              : 4  RUNNING \r\n";
        answer(&mut eyes, "sc.exe query sshd", 0, running);
        answer(
            &mut eyes,
            UPGRADE,
            -1_978_335_212,
            "No installed package found.\r\n",
        );
        let seen = look(&eyes);
        assert!(seen.root && seen.can_sudo);
        assert!(
            seen.switches.values().all(|done| *done),
            "{:?}",
            seen.switches
        );
        assert!(seen.ssh.installed && seen.ssh.active);
        assert_eq!(seen.apps, Some(0));
    }

    #[test]
    fn a_folder_around_your_files_is_never_emptied() {
        let places = |temp| {
            let mut eyes = new();
            eyes.env.push(("TEMP", temp));
            look(&eyes).places
        };
        let good = r"C:\Users\ayse\AppData\Local\Temp";
        assert_eq!(places(good), [("temp", good.to_string())].into());
        assert_eq!(
            places(r"D:\Temp\"),
            [("temp", r"D:\Temp".to_string())].into()
        );
        for bad in [
            "",
            "Temp",
            r"C:\",
            "C:",
            r"C:\Users",
            r"c:\users\AYSE\",
            r"\\nas\ayse",
        ] {
            assert!(places(bad).is_empty(), "{bad}");
        }
    }

    #[test]
    fn dns_servers_typed_in_are_seen() {
        const ASK: &str =
            r"reg query HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces /s";
        let mut eyes = new();
        assert_eq!(look(&eyes).dns_set, None);
        let vpn = "\r\nHKEY_LOCAL_MACHINE\\...\\{1}\r\n    NameServer    REG_SZ    10.2.0.1\r\n";
        answer(&mut eyes, ASK, 0, vpn);
        assert_eq!(look(&eyes).dns_set, Some(vec![]), "VPN'inki sayılmaz");
        let automatic = "\r\nHKEY_LOCAL_MACHINE\\...\\{1}\r\n    NameServer    REG_SZ    10.2.0.1\r\n\r\nHKEY_LOCAL_MACHINE\\...\\{2}\r\n    NameServer    REG_SZ    \r\n    DhcpDefaultGateway    REG_MULTI_SZ    192.168.1.1\r\n";
        answer(&mut eyes, ASK, 0, automatic);
        assert_eq!(look(&eyes).dns_set, Some(vec![]));
        let typed = "\r\nHKEY_LOCAL_MACHINE\\...\\{2}\r\n    NameServer    REG_SZ    1.1.1.1,1.0.0.1\r\n    DhcpDefaultGateway    REG_MULTI_SZ    192.168.1.1\r\n\r\nHKEY_LOCAL_MACHINE\\...\\{3}\r\n    Domain    REG_SZ    \r\n";
        answer(&mut eyes, ASK, 0, typed);
        let found = look(&eyes).dns_set.unwrap();
        assert_eq!(found, ["1.1.1.1", "1.0.0.1"]);
        let spaced = "\r\nHKEY_LOCAL_MACHINE\\...\\{2}\r\n    NameServer    REG_SZ    1.1.1.1, 1.0.0.1 9.9.9.9\r\n    DefaultGateway    REG_MULTI_SZ    192.168.1.1\r\n";
        answer(&mut eyes, ASK, 0, spaced);
        let found = look(&eyes).dns_set.unwrap();
        assert_eq!(found, ["1.1.1.1", "1.0.0.1", "9.9.9.9"]);
    }

    #[test]
    fn a_stopped_ssh_server_is_not_running() {
        let mut eyes = new();
        let stopped = "SERVICE_NAME: sshd\r\n  TYPE  : 10  WIN32_OWN_PROCESS\r\n  STATE : 1  STOPPED\r\n  WIN32_EXIT_CODE : 0  (0x0)\r\n  SERVICE_EXIT_CODE : 4  (0x4)\r\n";
        answer(&mut eyes, "sc.exe query sshd", 0, stopped);
        let seen = look(&eyes);
        assert!(seen.ssh.installed && !seen.ssh.active);
        assert_eq!(seen.switches.get("remote-login"), Some(&false));
    }

    /// Kaynağın sözleşmesi onaylanmadıysa ya da komut yoksa bir şey denmez.
    #[test]
    fn what_windows_does_not_answer_stays_unknown() {
        let mut eyes = new();
        answer(
            &mut eyes,
            UPGRADE,
            -1_978_335_160,
            "The source requires agreement\r\n",
        );
        assert_eq!(look(&eyes).apps, None);
        let seen = look(&Fake::default());
        assert!(seen.switches.is_empty() && seen.whole);
        assert_eq!((seen.disk, seen.apps, seen.user), (None, None, None));
    }
}
