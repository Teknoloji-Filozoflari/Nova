//! Sürümü sabitlenen paketler: hangileri sabit, nasıl sabitlenir, nasıl
//! serbest bırakılır?
//!
//! Sabitlemeyi paket yöneticisinin kendisi tutar; Nova ayrı bir liste
//! tutmaz. Böylece terminalden sabitlenen de görünür ve sistemin kendi
//! güncellemesi de pakete dokunmaz.

use super::host::{HostTools, InstallPlan};
use super::way::plan;
use super::InstallMethod;
use crate::settings::eyes::Eyes;
use serde::Deserialize;
use std::collections::BTreeSet;

/// dnf 5'in kilit listesi; dosya yoksa kilitli paket de yoktur.
const DNF_LOCKS: &str = "/etc/dnf/versionlock.toml";
/// dnf 4'te kilitler bir eklentidedir.
const DNF4_PLUGIN: &str = "/etc/dnf/plugins/versionlock.conf";
const DNF4_LOCKS: &str = "/etc/dnf/plugins/versionlock.list";
const PACMAN_CONF: &str = "/etc/pacman.conf";

/// Bir bakışta bulunan sabit paketler.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    /// Yanıt veren yöntemler.
    known: BTreeSet<InstallMethod>,
    names: BTreeSet<(InstallMethod, String)>,
    /// dnf'in kilit eklentisi kurulu değil; önce o kurulur.
    pub needs_plugin: bool,
}

impl Held {
    /// Makinedeki paket yöneticilerine sorar; hiçbir şeyi değiştirmez.
    pub fn read(eyes: &dyn Eyes, tools: &HostTools) -> Self {
        let mut held = Self::default();
        if tools.apt {
            held.learn(
                InstallMethod::Apt,
                words_of(eyes, &["apt-mark", "showhold"]),
            );
        }
        if tools.dnf {
            held.needs_plugin = !is_dnf5(eyes) && eyes.read(DNF4_PLUGIN).is_none();
            held.learn(InstallMethod::Dnf, Some(dnf_locks(eyes)));
        }
        if tools.pacman {
            let names = words_of(eyes, &["pacman-conf", "IgnorePkg"]);
            held.learn(InstallMethod::Pacman, names);
        }
        if tools.brew {
            held.learn(InstallMethod::Brew, brew_pins(eyes));
        }
        if tools.winget {
            // Kaynak söylenmezse Microsoft Store'un koşulları için onay ister.
            let ask = "winget pin list -s winget --disable-interactivity";
            let asked = eyes.run(&ask.split(' ').collect::<Vec<_>>());
            let names = asked.and_then(|(code, text)| winget_pins(code, &text));
            held.learn(InstallMethod::Winget, names);
        }
        held
    }

    fn learn(&mut self, method: InstallMethod, names: Option<BTreeSet<String>>) {
        let Some(names) = names else {
            return;
        };
        self.known.insert(method);
        let names = names.into_iter().map(|name| (method, name));
        self.names.extend(names);
    }

    /// Paket sabit mi? Yöntem sabitleyemiyorsa ya da yanıt vermediyse `None`.
    pub fn has(&self, method: InstallMethod, package: &str) -> Option<bool> {
        let name = short_name(method, package);
        let known = self.known.contains(&method);
        known.then(|| self.names.contains(&(method, name.into())))
    }

    /// Yeni bakış gelene kadar görünecek hâl.
    pub fn change(&mut self, method: InstallMethod, package: &str, hold: bool) {
        let name = (method, short_name(method, package).to_string());
        if hold {
            self.names.insert(name);
        } else {
            self.names.remove(&name);
        }
    }

    /// Yalnızca bu paketleri sabit sayan bakış.
    #[cfg(test)]
    pub fn with(method: InstallMethod, names: &[&str]) -> Self {
        let mut held = Self::default();
        let names = names.iter().map(|name| name.to_string());
        held.learn(method, Some(names.collect()));
        held
    }
}

/// Paketi sabitleyen ya da serbest bırakan komutlar. Yöntemin böyle bir yolu
/// yoksa `None`.
pub fn hold_commands(
    method: InstallMethod,
    package: &str,
    hold: bool,
    needs_plugin: bool,
) -> Option<Vec<InstallPlan>> {
    let name = short_name(method, package);
    let pick = |on: &'static str, off: &'static str| if hold { on } else { off };
    let step = |argv: &[&str]| plan(method, argv);
    Some(match method {
        InstallMethod::Apt => {
            vec![step(&["sudo", "apt-mark", pick("hold", "unhold"), name])]
        }
        InstallMethod::Dnf => {
            let plugin = ["sudo", "dnf", "install", "-y", "dnf-command(versionlock)"];
            let lock = ["sudo", "dnf", "versionlock", pick("add", "delete"), name];
            let mut steps = vec![step(&lock)];
            if needs_plugin && hold {
                steps.insert(0, step(&plugin));
            }
            steps
        }
        InstallMethod::Pacman => {
            vec![step(&[
                "sudo",
                "sed",
                "-i",
                "-E",
                &pacman_edit(name, hold),
                PACMAN_CONF,
            ])]
        }
        InstallMethod::Brew => vec![step(&["brew", pick("pin", "unpin"), name])],
        InstallMethod::Winget => vec![step(&[
            "winget",
            "pin",
            pick("add", "remove"),
            "-e",
            "--id",
            name,
            "-s",
            "winget",
            "--disable-interactivity",
        ])],
        _ => return None,
    })
}

/// pacman'da sabitleme `[options]` altında bir satırdır. Serbest bırakırken
/// adı elle yazılmış uzun satırdan da çıkarır, öbür adlara dokunmaz.
fn pacman_edit(name: &str, hold: bool) -> String {
    if hold {
        return format!(r"0,/^\[options\]/s//&\nIgnorePkg = {name}/");
    }
    let name = name.replace('+', r"\+").replace('.', r"\.");
    format!(r"/^\s*IgnorePkg\s*=\s*{name}\s*$/d;/^\s*IgnorePkg\s*=/s/([= ]){name}( |$)/\1/")
}

/// Kayıttaki adın, yöneticinin kendi listesinde yazdığı hâli.
fn short_name(method: InstallMethod, package: &str) -> &str {
    let short = match method {
        InstallMethod::Apt => package.split(['/', ':']).next(),
        InstallMethod::Brew => package.rsplit('/').next(),
        _ => None,
    };
    short.unwrap_or(package)
}

fn words_of(eyes: &dyn Eyes, argv: &[&str]) -> Option<BTreeSet<String>> {
    let (code, text) = eyes.run(argv)?;
    let method = match argv[0] {
        "apt-mark" => InstallMethod::Apt,
        _ => InstallMethod::Pacman,
    };
    let names = text.split_whitespace();
    let names = names.map(|name| short_name(method, name).to_string());
    (code == 0).then(|| names.collect())
}

fn is_dnf5(eyes: &dyn Eyes) -> bool {
    eyes.has("dnf5")
}

fn dnf_locks(eyes: &dyn Eyes) -> BTreeSet<String> {
    #[derive(Deserialize, Default)]
    struct Locks {
        #[serde(default)]
        packages: Vec<Lock>,
    }
    #[derive(Deserialize)]
    struct Lock {
        name: String,
    }
    if is_dnf5(eyes) {
        let text = eyes.read(DNF_LOCKS).unwrap_or_default();
        let locks: Locks = toml::from_str(&text).unwrap_or_default();
        return locks.packages.into_iter().map(|lock| lock.name).collect();
    }
    let text = eyes.read(DNF4_LOCKS).unwrap_or_default();
    let lines = text.lines().map(str::trim);
    lines.filter_map(dnf4_lock).collect()
}

/// `htop-0:3.2.1-1.el9.*` → `htop`. `!` ile başlayan, sürümü tutmaz; ondan
/// kaçınır.
fn dnf4_lock(line: &str) -> Option<String> {
    if line.is_empty() || line.starts_with(['#', '!']) {
        return None;
    }
    let (name, version) = line.rsplit_once('-')?.0.rsplit_once('-')?;
    let epoch = version.split(':').next()?;
    epoch.parse::<u32>().ok()?;
    Some(name.into())
}

fn brew_pins(eyes: &dyn Eyes) -> Option<BTreeSet<String>> {
    let (code, text) = eyes.run(&["brew", "list", "--pinned"])?;
    (code == 0).then(|| text.split_whitespace().map(str::to_string).collect())
}

/// `winget pin list` tablosundaki kimlikler; yanıt alınamadıysa yoktur.
///
/// Sütunların yeri değişir, kimlikte boşluk olmaz: satırdaki bütün sözcükler
/// alınır. Kısaltılmış kimlik aranana benzemez, "sabit değil" denemez.
fn winget_pins(code: i32, text: &str) -> Option<BTreeSet<String>> {
    if code != 0 {
        return None;
    }
    let is_rule = |line: &&str| line.len() > 20 && line.chars().all(|c| c == '-');
    let mut lines = text.lines().map(str::trim_end);
    lines.find(is_rule);
    let rows: Vec<&str> = lines.take_while(|line| !line.is_empty()).collect();
    if rows.iter().any(|row| row.contains('…')) {
        return None;
    }
    let words = rows.iter().flat_map(|row| row.split_whitespace());
    Some(words.map(str::to_string).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::eyes::fake::Fake;

    fn tools(set: fn(&mut HostTools)) -> HostTools {
        let mut tools = HostTools::default();
        set(&mut tools);
        tools
    }

    fn shown(method: InstallMethod, name: &str, hold: bool, plugin: bool) -> Vec<String> {
        let steps = hold_commands(method, name, hold, plugin).unwrap();
        steps.iter().map(InstallPlan::rendered).collect()
    }

    #[test]
    fn each_manager_holds_in_its_own_way() {
        use InstallMethod::{Apt, Brew, Dnf, Winget};
        assert_eq!(shown(Apt, "htop", true, false), ["sudo apt-mark hold htop"]);
        assert_eq!(
            shown(Apt, "htop", false, false),
            ["sudo apt-mark unhold htop"]
        );
        assert_eq!(
            shown(Dnf, "htop", true, false),
            ["sudo dnf versionlock add htop"]
        );
        assert_eq!(
            shown(Dnf, "htop", true, true),
            [
                "sudo dnf install -y 'dnf-command(versionlock)'",
                "sudo dnf versionlock add htop"
            ]
        );
        assert_eq!(
            shown(Dnf, "htop", false, false),
            ["sudo dnf versionlock delete htop"]
        );
        assert_eq!(shown(Brew, "a/b/htop", true, false), ["brew pin htop"]);
        assert_eq!(
            shown(Winget, "Git.Git", false, false),
            ["winget pin remove -e --id Git.Git -s winget --disable-interactivity"]
        );
        for method in [
            InstallMethod::Npm,
            InstallMethod::Cargo,
            InstallMethod::Pkg,
            InstallMethod::Nix,
        ] {
            assert_eq!(hold_commands(method, "htop", true, false), None);
        }
    }

    /// sed'in kendisiyle: eklenen satır çıkarılınca dosya eski hâline döner.
    #[cfg(target_os = "linux")]
    #[test]
    fn pacman_keeps_the_rest_of_its_file() {
        let name = format!("nova-held-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("pacman.conf");
        let edit = |name: &str, hold: bool| {
            let done = std::process::Command::new("sed")
                .args(["-i", "-E", &pacman_edit(name, hold)])
                .arg(&path)
                .status();
            assert!(done.unwrap().success());
            std::fs::read_to_string(&path).unwrap()
        };
        let first = "#\n# [options]\n[options]\nHoldPkg     = pacman glibc\n#IgnorePkg   =\n\n[core]\nInclude = /etc/pacman.d/mirrorlist\n";
        std::fs::write(&path, first).unwrap();
        let held = edit("libstdc++5", true);
        assert_eq!(
            held,
            first.replacen("\n[options]\n", "\n[options]\nIgnorePkg = libstdc++5\n", 1)
        );
        assert_eq!(edit("libstdc++5", false), first);
        // Elle yazılmış uzun satırdan yalnızca bu ad çıkar.
        for (line, left) in [
            ("IgnorePkg   = htop vim", "IgnorePkg   = vim"),
            ("IgnorePkg = vim htop", "IgnorePkg = vim "),
            ("IgnorePkg=vim htop htop-vim", "IgnorePkg=vim htop-vim"),
        ] {
            std::fs::write(&path, format!("[options]\n{line}\n")).unwrap();
            assert_eq!(edit("htop", false), format!("[options]\n{left}\n"));
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn held_packages_are_read_from_the_manager_itself() {
        use InstallMethod::{Apt, Brew, Dnf, Npm, Pacman, Winget};
        let eyes = Fake {
            answers: vec![
                ("apt-mark showhold", 0, "htop\nlibc6:i386\n"),
                ("pacman-conf IgnorePkg", 0, "linux\nhtop\n"),
                ("brew list --pinned", 0, "git\n"),
                (
                    "winget pin list -s winget --disable-interactivity",
                    0,
                    "\r   - \r\nName Id      Version  Source Pin type\r\n----------------------------------------\r\nGit  Git.Git 2.56.1.2 winget Pinning\r\n",
                ),
            ],
            files: vec![(
                DNF_LOCKS,
                "version = \"1.0\"\n[[packages]]\nname = \"bash\"\n[[packages.conditions]]\nkey = \"evr\"\ncomparator = \"=\"\nvalue = \"5.3.15-2.fc45\"\n",
            )],
            programs: &["dnf5"],
            ..Fake::default()
        };
        let every = tools(|tools| {
            tools.apt = true;
            tools.dnf = true;
            tools.pacman = true;
            tools.brew = true;
            tools.winget = true;
        });
        let held = Held::read(&eyes, &every);
        assert!(!held.needs_plugin);
        for (method, name) in [
            (Apt, "htop"),
            (Apt, "libc6"),
            (Pacman, "htop"),
            (Brew, "git"),
            (Dnf, "bash"),
            (Winget, "Git.Git"),
        ] {
            assert_eq!(held.has(method, name), Some(true), "{method:?} {name}");
            assert_eq!(held.has(method, "btop"), Some(false), "{method:?}");
        }
        assert_eq!(held.has(Npm, "htop"), None);
    }

    #[test]
    fn dnf4_needs_its_plugin_first() {
        let dnf = tools(|tools| tools.dnf = true);
        let bare = Held::read(&Fake::default(), &dnf);
        assert!(bare.needs_plugin);
        assert_eq!(bare.has(InstallMethod::Dnf, "htop"), Some(false));
        let eyes = Fake {
            files: vec![
                (DNF4_PLUGIN, "[main]\nenabled = 1\n"),
                (
                    DNF4_LOCKS,
                    "\n# Added locks on Thu Dec 31 12:00:00 2026\nhtop-0:3.2.1-1.el9.*\n!vim-common-2:8.2.2637-20.el9_1.*\n",
                ),
            ],
            ..Fake::default()
        };
        let held = Held::read(&eyes, &dnf);
        assert!(!held.needs_plugin);
        assert_eq!(held.has(InstallMethod::Dnf, "htop"), Some(true));
        assert_eq!(held.has(InstallMethod::Dnf, "vim-common"), Some(false));
    }

    #[test]
    fn a_manager_that_does_not_answer_is_not_guessed() {
        let every = tools(|tools| {
            tools.apt = true;
            tools.winget = true;
        });
        let held = Held::read(&Fake::default(), &every);
        assert_eq!(held.has(InstallMethod::Apt, "htop"), None);
        // Mağazanın koşulları daha kabul edilmemiş.
        assert_eq!(winget_pins(-1978335162, "msstore"), None);
        assert_eq!(
            winget_pins(0, "There are no pins configured.\r\n"),
            Some(BTreeSet::new())
        );
        let cut = "----------------------------------------\nGit  Micr…  1  winget Pinning\n";
        assert_eq!(winget_pins(0, cut), None);
    }
}
