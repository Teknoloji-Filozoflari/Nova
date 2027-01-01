//! Mağazadaki bir uygulama bu makineye nasıl kurulur, güncellenir ve
//! kaldırılır?
//!
//! Katalog her kayıtta tek birincil yöntem, notlarda da seçenekler taşır.
//! Burada makinede gerçekten çalışacak komutlar seçilir. Gereken araç (cargo,
//! npm, pipx, go) yoksa önce dağıtımın kendi paketinden o kurulur. Program
//! başka bir yoldan kurulduysa güncelleme ve kaldırma o yoldan yapılır.

use super::host::{self, HostOs, HostTools, InstallPlan, OutdatedPackages};
use super::native_cli::native_install_kind;
use super::{validate_install_command, CpuArch, InstallMethod, StoreEntry};
use crate::machine::System;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Kurulumun yolu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallWay {
    /// Nova indirir, doğrular ve kullanıcının klasörüne açar.
    Archive,
    /// Sırayla çalışacak komutlar; sonuncusu uygulamanın kendisi.
    Steps(Vec<InstallPlan>),
    /// Nova kuramaz; adımları kendi sitesinde.
    Manual,
}

/// Kurulumu etkileyen makine bilgisi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallHost {
    pub system: System,
    pub tools: HostTools,
    /// Nova'nın indirip açabileceği arşivin mimarisi. Başka bir sisteme
    /// bakarken ve Linux dışında yoktur.
    pub arch: Option<CpuArch>,
    /// Nova yönetici olarak mı açık? Öyleyse `sudo` yazılmaz.
    pub root: bool,
    pub sudo: bool,
    /// apt'ın paket listesi hiç alınmamış ya da eski mi?
    pub old_lists: bool,
    /// npm'in ortak klasörüne yazılamıyorsa yerine kullanılan klasör.
    pub npm_prefix: Option<PathBuf>,
    /// Mac'te Homebrew daha kurulmamış mı? Komutlar yine onunla yazılır;
    /// kurulumdan önce o istenir.
    pub no_brew: bool,
}

/// Paket listesi bundan eskiyse önce yenilenir: eski listedeki sürüm depodan
/// kalkmış olabilir ve kurulum "404" ile biter.
const LISTS_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Dağıtımın paketinden kurulabilen araçlar, hafiften ağıra. Hazır ikili
/// getirenler, kurulurken dakikalarca derlenen cargo'dan önce gelir.
const TOOLCHAINS: [InstallMethod; 5] = [
    InstallMethod::Pipx,
    InstallMethod::Uv,
    InstallMethod::Npm,
    InstallMethod::Go,
    InstallMethod::Cargo,
];

impl InstallHost {
    /// Nova'nın açık olduğu makine.
    pub fn here(system: System, mut tools: HostTools) -> Self {
        let no_brew = system == System::MacOs && !tools.brew;
        tools.brew |= no_brew;
        let root = is_root();
        let home = crate::config::home_dir().unwrap_or_default();
        let npm_prefix = if root || cfg!(windows) {
            None
        } else {
            let npm = which::which("npm").ok();
            closed_npm_folder(npm.as_deref(), &home, npm_folder_is_set(&home))
        };
        Self {
            system,
            tools,
            arch: CpuArch::host().filter(|_| unpacks_archives(system)),
            root,
            sudo: which::which("sudo").is_ok(),
            old_lists: tools.apt && lists_are_old(Path::new("/var/lib/apt"), SystemTime::now()),
            npm_prefix,
            no_brew,
        }
    }

    /// Başka bir sistem. Yalnızca kendi paket yöneticisi var sayılır.
    pub fn elsewhere(system: System) -> Self {
        Self {
            system,
            tools: tools_of(system),
            arch: None,
            root: false,
            sudo: true,
            old_lists: false,
            npm_prefix: None,
            no_brew: false,
        }
    }

    fn host_os(&self) -> HostOs {
        match self.system {
            System::Arch => HostOs::Arch,
            System::MacOs => HostOs::MacOs,
            _ => HostOs::Linux,
        }
    }

    /// Sistemin kendi paketinden `method` aracını kuran komut.
    fn toolchain(&self, method: InstallMethod) -> Option<InstallPlan> {
        use InstallMethod::{Apt, Brew, Cargo, Dnf, Go, Npm, Pacman, Pipx, Uv, Winget};
        let manager = [Apt, Dnf, Pacman, Brew, Winget]
            .into_iter()
            .find(|manager| self.tools.supports(*manager))?;
        let package = match (manager, method) {
            (Apt, Uv) => return None,
            (Apt, Go) => "golang-go",
            (Dnf, Go) => "golang",
            // Windows'ta npm'dekiler çalışır; öbürleri çoğu kez derlenmez.
            (Winget, Npm) => "OpenJS.NodeJS.LTS",
            (Winget, _) => return None,
            (Brew, Npm) => "node",
            (Pacman | Brew, Cargo) => "rust",
            (Pacman, Pipx) => "python-pipx",
            (_, Cargo) => "cargo",
            (_, Go) => "go",
            (_, Npm) => "npm",
            (_, Pipx) => "pipx",
            (_, Uv) => "uv",
            _ => return None,
        };
        let argv: &[&str] = match manager {
            Apt => &["sudo", "apt", "install", "-y", package],
            Dnf => &["sudo", "dnf", "install", "-y", package],
            Brew => &["brew", "install", package],
            Winget => &["winget", "install", "-e", "--id", package, "-s", "winget"],
            _ => &["sudo", "pacman", "-S", "--noconfirm", package],
        };
        Some(plan(manager, argv))
    }

    /// Komutları bu makinede yazılması gereken hâline getirir.
    pub(crate) fn ready(&self, mut steps: Vec<InstallPlan>) -> Vec<InstallPlan> {
        let fetches = |step: &InstallPlan| {
            step.method == InstallMethod::Apt && step.argv.iter().any(|arg| arg == "install")
        };
        if self.old_lists && steps.iter().any(fetches) {
            steps.insert(0, plan(InstallMethod::Apt, &["sudo", "apt", "update"]));
        }
        if self.root {
            for step in &mut steps {
                if step.uses_sudo() {
                    step.argv.remove(0);
                }
            }
        }
        steps
    }
}

pub(crate) fn plan(method: InstallMethod, argv: &[&str]) -> InstallPlan {
    InstallPlan {
        method,
        argv: argv.iter().map(|arg| arg.to_string()).collect(),
    }
}

/// Sistemin kendi paket yöneticisi.
pub fn tools_of(system: System) -> HostTools {
    let none = HostTools::default();
    match system {
        System::Debian => HostTools { apt: true, ..none },
        System::Ubuntu => HostTools {
            apt: true,
            snap: true,
            ..none
        },
        System::Fedora => HostTools { dnf: true, ..none },
        System::Arch => HostTools {
            pacman: true,
            ..none
        },
        System::MacOs => HostTools { brew: true, ..none },
        System::Windows => HostTools {
            winget: true,
            ..none
        },
        System::Android => HostTools { pkg: true, ..none },
        System::NixOs => HostTools { nix: true, ..none },
        System::OpenSuse | System::Linux => none,
    }
}

/// Katalogdaki arşivler Linux içindir; Termux'ta ve kütüphaneleri başka yerde
/// duran NixOS'ta çalışacakları kesin değildir.
fn unpacks_archives(system: System) -> bool {
    system.is_linux() && !matches!(system, System::Android | System::NixOs)
}

/// Kayıttaki bütün komutlar; ilki birincil yöntem.
fn options(entry: &StoreEntry) -> Vec<InstallPlan> {
    let first = entry.install_command.as_ref().map(|argv| InstallPlan {
        method: entry.install_method,
        argv: argv.clone(),
    });
    let notes = entry.install_notes.as_deref().unwrap_or_default();
    // Katalog Windows'u ve Termux'u bilmez, Homebrew adlarının da bir bölümü
    // eksiktir; onlar Nova'nın kendisindedir.
    let names = crate::content::packages();
    let winget = names.winget(&entry.id).map(|id| {
        let argv = ["winget", "install", "-e", "--id", id, "-s", "winget"];
        plan(InstallMethod::Winget, &argv)
    });
    let brew = names.brew(&entry.id);
    let brew = brew.map(|name| plan(InstallMethod::Brew, &["brew", "install", name]));
    let pkg = names.pkg(&entry.id);
    let pkg = pkg.map(|name| plan(InstallMethod::Pkg, &["pkg", "install", "-y", name]));
    first
        .into_iter()
        .filter(|plan| validate_install_command(plan.method, &plan.argv).is_ok())
        .chain(host::parse_notes_options(notes))
        .chain(brew)
        .chain(winget)
        .chain(pkg)
        .collect()
}

/// Uygulama bu makineye nasıl kurulur?
pub fn install_way(entry: &StoreEntry, host: &InstallHost) -> InstallWay {
    let archive = entry.install_method.is_archive() || native_install_kind(entry).is_some();
    if archive && host.arch.is_some_and(|arch| entry.supports_arch(arch)) {
        return InstallWay::Archive;
    }
    let mut options = options(entry);
    if let Some(folder) = &host.npm_prefix {
        for plan in &mut options {
            if plan.method == InstallMethod::Npm {
                use_npm_folder(&mut plan.argv, folder);
            }
        }
    }
    let by = |method: InstallMethod| options.iter().find(|plan| plan.method == method);
    let ready = host::preferred_methods(host.host_os())
        .iter()
        .filter(|method| host.tools.supports(**method))
        .find_map(|method| by(*method));
    if let Some(plan) = ready {
        return InstallWay::Steps(host.ready(vec![plan.clone()]));
    }
    let with_tool = TOOLCHAINS
        .into_iter()
        .find_map(|method| Some(vec![host.toolchain(method)?, by(method)?.clone()]));
    match with_tool {
        Some(steps) => InstallWay::Steps(host.ready(steps)),
        None => InstallWay::Manual,
    }
}

/// Kurulu programın yenisi çıkmış mı?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Newer {
    Yes,
    No,
    /// Kuran yöntem önceden söyleyemiyor; güncellerken anlaşılır.
    Unknown,
}

/// Programı kuran yöntem ve yenisi olup olmadığı. Yöntem bilinmiyorsa `None`.
pub fn newer(
    entry: &StoreEntry,
    host: &InstallHost,
    program: &Path,
    outdated: &OutdatedPackages,
) -> Option<(InstallMethod, Newer)> {
    let (method, argv) = installed_by(entry, host, program)?;
    let package = host::package_name_for_method(method, &argv)?;
    // Eski listeye bakan apt ve başka klasöre bakan npm "yok" diyebilir.
    let looks_elsewhere = match method {
        InstallMethod::Apt => host.old_lists,
        InstallMethod::Npm => host.npm_prefix.is_some(),
        _ => false,
    };
    let newer = match outdated.has(method, &package) {
        Some(true) => Newer::Yes,
        Some(false) if !looks_elsewhere => Newer::No,
        _ => Newer::Unknown,
    };
    Some((method, newer))
}

/// Kurulu programı günceller; `program` bağlantıları izlenmiş yoludur. Nereden
/// geldiği bilinmeyen ya da Nova'nın arşivden kurduğu program için `None`.
pub fn upgrade_steps(
    entry: &StoreEntry,
    host: &InstallHost,
    program: &Path,
) -> Option<Vec<InstallPlan>> {
    let (method, argv) = installed_by(entry, host, program)?;
    let mut argv = host::upgrade_argv(method, &argv)?;
    // cargo yenisi yoksa bir şey yapmaz; `--force` baştan derletirdi.
    argv.retain(|arg| method != InstallMethod::Cargo || arg != "--force");
    if let Some(prefix) = npm_folder_of(program, method) {
        use_npm_folder(&mut argv, &prefix);
    }
    Some(host.ready(vec![InstallPlan { method, argv }]))
}

/// Kurulu programı kaldırır; [`upgrade_steps`] gibi yoluna göre.
pub fn removal_steps(
    entry: &StoreEntry,
    host: &InstallHost,
    program: &Path,
) -> Option<Vec<InstallPlan>> {
    let (method, argv) = installed_by(entry, host, program)?;
    let argv = if method == InstallMethod::Go {
        vec!["rm".into(), program.to_str()?.into()]
    } else {
        host::uninstall_argv(method, &argv)?
    };
    let mut argv = argv;
    if let Some(prefix) = npm_folder_of(program, method) {
        use_npm_folder(&mut argv, &prefix);
    }
    Some(host.ready(vec![InstallPlan { method, argv }]))
}

/// Kurulu programın paketi: onu kuran yöntem ve oradaki adı.
pub fn package_of(
    entry: &StoreEntry,
    host: &InstallHost,
    program: &Path,
) -> Option<(InstallMethod, String)> {
    let (method, argv) = installed_by(entry, host, program)?;
    let package = host::package_name_for_method(method, &argv)?;
    Some((method, package))
}

/// Programı kuran yöntem ve katalogdaki kurulum komutu.
fn installed_by(
    entry: &StoreEntry,
    host: &InstallHost,
    program: &Path,
) -> Option<(InstallMethod, Vec<String>)> {
    let method = owner(program, &host.tools)?;
    let options = options(entry);
    let plan = options.iter().find(|plan| plan.method == method)?;
    Some((method, plan.argv.clone()))
}

/// Bu yoldaki programı hangi yöntem kurdu?
fn owner(program: &Path, tools: &HostTools) -> Option<InstallMethod> {
    use InstallMethod::{Apt, Brew, Cargo, Dnf, Go, Nix, Npm, Pacman, Pipx, Pkg, Uv, Winget};
    let has = |part: &str| has_folders(program, part);
    let by_folder = [
        ("pipx/venvs", Pipx),
        ("uv/tools", Uv),
        ("node_modules", Npm),
        (".cargo/bin", Cargo),
        ("go/bin", Go),
        ("nix/store", Nix),
        ("Cellar", Brew),
        ("Microsoft/WinGet", Winget),
        // winget'in kurucuları çoğunlukla buralara koyar; başkasının
        // kurduğunu da tanır.
        ("Program Files", Winget),
        ("AppData/Local/Programs", Winget),
        ("com.termux/files/usr/bin", Pkg),
    ];
    if let Some((_, method)) = by_folder.into_iter().find(|(folder, _)| has(folder)) {
        return Some(method);
    }
    let of_system = ["/usr", "/bin", "/sbin", "/lib"]
        .iter()
        .any(|folder| program.starts_with(folder))
        && !program.starts_with("/usr/local");
    if !of_system {
        return None;
    }
    [Apt, Dnf, Pacman]
        .into_iter()
        .find(|manager| tools.supports(*manager))
}

/// Yolun ortasında art arda bu klasörler var mı?
fn has_folders(path: &Path, folders: &str) -> bool {
    let wanted: Vec<&OsStr> = folders.split('/').map(OsStr::new).collect();
    let parts: Vec<&OsStr> = path.iter().collect();
    parts.windows(wanted.len()).any(|part| part == wanted)
}

/// npm'in programı kurduğu klasör: `<klasör>/lib/node_modules/…`.
fn npm_folder_of(program: &Path, method: InstallMethod) -> Option<PathBuf> {
    if method != InstallMethod::Npm {
        return None;
    }
    let modules = program
        .ancestors()
        .filter(|path| path.file_name() == Some(OsStr::new("node_modules")))
        .last()?;
    // Windows'ta `lib` yoktur; orada npm kendi klasörünü kullanır.
    let lib = modules.parent().filter(|path| path.ends_with("lib"))?;
    Some(lib.parent()?.to_path_buf())
}

/// `npm install -g PAKET` → `npm install -g --prefix=KLASÖR PAKET`.
fn use_npm_folder(argv: &mut Vec<String>, folder: &Path) {
    let after = argv
        .iter()
        .position(|arg| arg == "-g" || arg == "--global")
        .map_or(2, |global| global + 1)
        .min(argv.len());
    argv.insert(after, format!("--prefix={}", folder.display()));
}

#[cfg(unix)]
fn is_root() -> bool {
    rustix::process::geteuid().is_root()
}

#[cfg(not(unix))]
fn is_root() -> bool {
    false
}

/// apt'ın paket listesi hiç alınmamış ya da [`LISTS_AGE`] süresinden eski mi?
///
/// Listelerin kendi tarihleri depodaki tarihtir; son yenileme klasörün
/// değişme zamanından anlaşılır.
fn lists_are_old(apt: &Path, now: SystemTime) -> bool {
    let lists = apt.join("lists");
    let fetched = std::fs::read_dir(&lists).is_ok_and(|files| {
        files
            .flatten()
            .any(|file| file.file_name().to_string_lossy().contains("Release"))
    });
    if !fetched {
        return true;
    }
    [apt.join("periodic/update-success-stamp"), lists]
        .iter()
        .filter_map(|path| std::fs::metadata(path).ok()?.modified().ok())
        .max()
        .is_none_or(|at| now.duration_since(at).unwrap_or_default() > LISTS_AGE)
}

/// Kullanıcı npm'in klasörünü kendisi ayarlamış mı?
fn npm_folder_is_set(home: &Path) -> bool {
    let in_environment = ["NPM_CONFIG_PREFIX", "npm_config_prefix"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
    in_environment
        || std::fs::read_to_string(home.join(".npmrc")).is_ok_and(|text| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .any(|(key, _)| key.trim() == "prefix")
        })
}

/// npm ortak klasörüne yazamıyorsa kullanılacak klasör.
///
/// Dağıtımın npm'i `/usr` altına yazar ve sıradan kullanıcıda "EACCES" ile
/// durur. npm'i çalıştırıp sormak yavaştır; klasörü programın yerinden bilinir.
fn closed_npm_folder(npm: Option<&Path>, home: &Path, configured: bool) -> Option<PathBuf> {
    if configured {
        return None;
    }
    // Bağlantı izlenmez: npm `<klasör>/bin/npm` olarak durur.
    let open = npm
        .and_then(|npm| npm.parent()?.parent())
        .is_some_and(|folder| can_write(&folder.join("lib/node_modules")));
    (!open).then(|| home.join(".local"))
}

#[cfg(unix)]
fn can_write(folder: &Path) -> bool {
    rustix::fs::access(folder, rustix::fs::Access::WRITE_OK).is_ok()
}

#[cfg(not(unix))]
fn can_write(_folder: &Path) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use std::sync::OnceLock;

    fn app(id: &str) -> StoreEntry {
        static STORE: OnceLock<Store> = OnceLock::new();
        STORE
            .get_or_init(|| crate::store::loader::load_builtin_store().unwrap())
            .get_by_id(id)
            .unwrap_or_else(|| panic!("{id} mağazada yok"))
            .clone()
    }

    fn host(system: System) -> InstallHost {
        InstallHost {
            system,
            tools: tools_of(system),
            arch: unpacks_archives(system).then_some(CpuArch::X86_64),
            root: false,
            sudo: true,
            old_lists: false,
            npm_prefix: None,
            no_brew: false,
        }
    }

    fn rendered(steps: &[InstallPlan]) -> Vec<String> {
        steps.iter().map(InstallPlan::rendered).collect()
    }

    fn commands(id: &str, host: &InstallHost) -> Vec<String> {
        match install_way(&app(id), host) {
            InstallWay::Steps(steps) => rendered(&steps),
            other => panic!("{id}: {other:?}"),
        }
    }

    #[test]
    fn a_package_of_the_system_is_one_command() {
        let debian = host(System::Debian);
        assert_eq!(commands("htop", &debian), ["sudo apt install -y htop"]);
        // Katalogdaki ilk yöntem başka bir dağıtımınki olsa da.
        assert_eq!(app("restic").install_method, InstallMethod::Pacman);
        assert_eq!(commands("restic", &debian), ["sudo apt install -y restic"]);
        assert_eq!(
            commands("restic", &host(System::Fedora)),
            ["sudo dnf install -y restic"]
        );
        assert_eq!(
            commands("restic", &host(System::MacOs)),
            ["brew install restic"]
        );
    }

    #[test]
    fn a_missing_tool_is_installed_first() {
        let mut debian = host(System::Debian);
        assert_eq!(
            commands("aichat", &debian),
            ["sudo apt install -y cargo", "cargo install aichat"]
        );
        assert_eq!(
            commands("glow", &debian),
            [
                "sudo apt install -y golang-go",
                "go install github.com/charmbracelet/glow@latest"
            ]
        );
        assert_eq!(
            commands("lazysql", &host(System::Fedora)),
            [
                "sudo dnf install -y golang",
                "go install github.com/jorgerojas26/lazysql@latest"
            ]
        );
        debian.tools.cargo = true;
        assert_eq!(commands("aichat", &debian), ["cargo install aichat"]);
    }

    #[test]
    fn prebuilt_beats_compiling_when_both_need_a_new_tool() {
        assert_eq!(
            commands("ast-grep", &host(System::Debian)),
            ["sudo apt install -y npm", "npm install -g @ast-grep/cli"]
        );
    }

    #[test]
    fn nothing_that_cannot_run_here_is_suggested() {
        let unknown = host(System::Linux);
        assert_eq!(install_way(&app("htop"), &unknown), InstallWay::Manual);
        assert_eq!(install_way(&app("aichat"), &unknown), InstallWay::Manual);
        // Homebrew ve pacman komutları Debian'da işe yaramaz.
        let debian = host(System::Debian);
        assert_eq!(install_way(&app("doctl"), &debian), InstallWay::Manual);
        assert_eq!(install_way(&app("ollama"), &debian), InstallWay::Manual);
        // Bilinmeyen dağıtımda bile kurulu araç kullanılır.
        let with_cargo = InstallHost {
            tools: HostTools {
                cargo: true,
                ..HostTools::default()
            },
            ..unknown
        };
        assert_eq!(commands("aichat", &with_cargo), ["cargo install aichat"]);
    }

    #[test]
    fn every_system_uses_its_own_packages() {
        let windows = host(System::Windows);
        assert_eq!(
            commands("ripgrep", &windows),
            ["winget install -e --id BurntSushi.ripgrep.MSVC -s winget"]
        );
        assert_eq!(
            commands("ripgrep", &host(System::Android)),
            ["pkg install -y ripgrep"]
        );
        assert_eq!(
            commands("ripgrep", &host(System::NixOs)),
            ["nix --extra-experimental-features 'nix-command flakes' profile install nixpkgs#ripgrep"]
        );
        // Katalogda Homebrew adı olmayan uygulama Mac'te elle kurulmaz.
        assert_eq!(
            commands("ripgrep", &host(System::MacOs)),
            ["brew install ripgrep"]
        );
        // Kendi paketi olmayan ama npm'de olan uygulama için önce Node gelir.
        assert_eq!(
            commands("wrangler", &windows),
            [
                "winget install -e --id OpenJS.NodeJS.LTS -s winget",
                "npm install -g wrangler"
            ]
        );
        assert_eq!(
            commands("wrangler", &host(System::MacOs)),
            ["brew install node", "npm install -g wrangler"]
        );
        // cargo ile derlenen programların çoğu Windows'ta derlenmez.
        assert_eq!(install_way(&app("kmon"), &windows), InstallWay::Manual);
    }

    /// Yeni alınmış Mac'te Homebrew yoktur; uygulamalar "elle" kalmasın.
    #[test]
    fn a_new_mac_plans_with_homebrew_and_knows_it_is_missing() {
        let new = InstallHost::here(System::MacOs, HostTools::default());
        assert!(new.no_brew);
        assert_eq!(commands("bat", &new), ["brew install bat"]);
        let ready = InstallHost::here(System::MacOs, tools_of(System::MacOs));
        assert!(!ready.no_brew);
        assert!(!InstallHost::here(System::Debian, HostTools::default()).no_brew);
    }

    /// Katalogdaki arşivler Linux içindir.
    #[test]
    fn a_linux_archive_is_never_unpacked_elsewhere() {
        for system in [System::Windows, System::MacOs, System::Android] {
            assert!(!unpacks_archives(system), "{system:?}");
        }
    }

    #[test]
    fn winget_and_termux_programs_are_renewed_and_removed_there() {
        let windows = host(System::Windows);
        let bat = app("bat");
        let program = Path::new(
            "/c/Users/ayse/AppData/Local/Microsoft/WinGet/Packages/sharkdp.bat_x/bat.exe",
        );
        assert_eq!(
            rendered(&upgrade_steps(&bat, &windows, program).unwrap()),
            ["winget upgrade -e --id sharkdp.bat -s winget"]
        );
        assert_eq!(
            rendered(&removal_steps(&bat, &windows, program).unwrap()),
            ["winget uninstall -e --id sharkdp.bat -s winget"]
        );
        let outdated = OutdatedPackages {
            winget: ["sharkdp.bat".to_string()].into(),
            ..OutdatedPackages::default()
        };
        assert_eq!(
            newer(&bat, &windows, program, &outdated),
            Some((InstallMethod::Winget, Newer::Yes))
        );

        let phone = host(System::Android);
        let program = Path::new("/data/data/com.termux/files/usr/bin/bat");
        assert_eq!(
            rendered(&upgrade_steps(&bat, &phone, program).unwrap()),
            ["pkg install -y bat"]
        );
        assert_eq!(
            rendered(&removal_steps(&bat, &phone, program).unwrap()),
            ["pkg uninstall -y bat"]
        );
    }

    /// Windows'ta `lib` klasörü yoktur; yanlış klasör yazılırsa npm programı
    /// bulamaz.
    #[test]
    fn npm_on_windows_keeps_its_own_folder() {
        let program = Path::new("/c/Users/ayse/AppData/Roaming/npm/node_modules/@openai/codex/x");
        let steps = upgrade_steps(&app("codex"), &host(System::Windows), program).unwrap();
        assert_eq!(rendered(&steps), ["npm update -g @openai/codex"]);
    }

    #[test]
    fn nova_unpacks_archives_itself_on_linux() {
        let lazygit = app("lazygit");
        assert_eq!(
            install_way(&lazygit, &host(System::Debian)),
            InstallWay::Archive
        );
        // Başka bir sistemin listesine bakarken oranın komutu yazar.
        let away = InstallHost {
            arch: None,
            ..host(System::Fedora)
        };
        assert_eq!(commands("lazygit", &away), ["sudo dnf install -y lazygit"]);
        let away = InstallHost {
            arch: None,
            ..host(System::Debian)
        };
        assert_eq!(install_way(&lazygit, &away), InstallWay::Manual);
    }

    #[test]
    fn root_needs_no_sudo() {
        let root = InstallHost {
            root: true,
            ..host(System::Debian)
        };
        assert_eq!(
            commands("aichat", &root),
            ["apt install -y cargo", "cargo install aichat"]
        );
    }

    #[test]
    fn old_package_lists_are_fetched_first() {
        let old = InstallHost {
            old_lists: true,
            ..host(System::Debian)
        };
        assert_eq!(
            commands("htop", &old),
            ["sudo apt update", "sudo apt install -y htop"]
        );
        let ready = InstallHost {
            tools: HostTools {
                cargo: true,
                ..old.tools
            },
            ..old
        };
        assert_eq!(commands("aichat", &ready), ["cargo install aichat"]);
    }

    #[test]
    fn npm_uses_the_home_folder_when_its_own_is_closed() {
        let closed = InstallHost {
            tools: HostTools {
                npm: true,
                ..tools_of(System::Debian)
            },
            npm_prefix: Some("/home/ayse/.local".into()),
            ..host(System::Debian)
        };
        assert_eq!(
            commands("codex", &closed),
            ["npm install -g --prefix=/home/ayse/.local @openai/codex"]
        );
    }

    #[test]
    fn every_suggested_command_passes_the_store_rules() {
        let store = crate::store::loader::load_builtin_store().unwrap();
        for system in System::ALL {
            for old_lists in [false, true] {
                let host = InstallHost {
                    old_lists,
                    npm_prefix: Some("/home/ayse/.local".into()),
                    ..host(system)
                };
                for entry in store.entries() {
                    let InstallWay::Steps(steps) = install_way(entry, &host) else {
                        continue;
                    };
                    assert!(!steps.is_empty(), "{}", entry.id);
                    for step in &steps {
                        crate::store::validate_install_command(step.method, &step.argv)
                            .unwrap_or_else(|e| panic!("{}: {e}", entry.id));
                    }
                }
            }
        }
    }

    #[test]
    fn an_app_is_updated_the_way_it_was_installed() {
        let debian = host(System::Debian);
        let update = |id: &str, program: &str| {
            upgrade_steps(&app(id), &debian, Path::new(program)).map(|steps| rendered(&steps))
        };
        assert_eq!(
            update("bat", "/usr/bin/batcat").unwrap(),
            ["sudo apt install --only-upgrade -y bat"]
        );
        assert_eq!(
            // `--force` yenisi yokken de baştan derlerdi.
            update("bat", "/home/ayse/.cargo/bin/bat").unwrap(),
            ["cargo install bat"]
        );
        assert_eq!(
            update(
                "httpie",
                "/home/ayse/.local/share/pipx/venvs/httpie/bin/http"
            )
            .unwrap(),
            ["pipx upgrade httpie"]
        );
        assert_eq!(
            update(
                "codex",
                "/home/ayse/.local/lib/node_modules/@openai/codex/bin/codex.js"
            )
            .unwrap(),
            ["npm update -g --prefix=/home/ayse/.local @openai/codex"]
        );
        assert_eq!(
            update("glow", "/home/ayse/go/bin/glow").unwrap(),
            ["go install github.com/charmbracelet/glow@latest"]
        );
        // Elle kurulan programın nereden geldiği bilinmez.
        assert_eq!(update("bat", "/usr/local/bin/bat"), None);
        assert_eq!(update("bat", "/opt/bat/bat"), None);
        // Katalogda o yolun komutu yoksa paketin adı da bilinmez.
        assert_eq!(update("codex", "/usr/bin/codex"), None);
    }

    #[test]
    fn an_app_is_removed_the_way_it_was_installed() {
        let debian = host(System::Debian);
        let remove = |id: &str, program: &str| {
            removal_steps(&app(id), &debian, Path::new(program)).map(|steps| rendered(&steps))
        };
        assert_eq!(
            remove("htop", "/usr/bin/htop").unwrap(),
            ["sudo apt remove -y htop"]
        );
        assert_eq!(
            remove("bat", "/home/ayse/.cargo/bin/bat").unwrap(),
            ["cargo uninstall bat"]
        );
        assert_eq!(
            remove(
                "codex",
                "/home/ayse/.local/lib/node_modules/@openai/codex/bin/codex.js"
            )
            .unwrap(),
            ["npm uninstall -g --prefix=/home/ayse/.local @openai/codex"]
        );
        // go'nun kaldırma komutu yoktur; tek dosya silinir.
        assert_eq!(
            remove("glow", "/home/ayse/go/bin/glow").unwrap(),
            ["rm /home/ayse/go/bin/glow"]
        );
        assert_eq!(remove("htop", "/usr/local/bin/htop"), None);
        let root = InstallHost {
            root: true,
            ..host(System::Fedora)
        };
        let steps = removal_steps(&app("htop"), &root, Path::new("/usr/bin/htop"));
        assert_eq!(rendered(&steps.unwrap()), ["dnf remove -y htop"]);
    }

    #[test]
    fn only_the_manager_that_installed_it_says_what_is_new() {
        use InstallMethod::{Apt, Cargo, Npm};
        let mut outdated = OutdatedPackages::empty();
        outdated.apt.insert("bat".into());
        outdated.npm.insert("@openai/codex".into());
        // Birincil yöntemin "belki"si apt'tan kurulana bulaşmaz.
        outdated.optimistic_cargo = true;
        let mut debian = host(System::Debian);
        let ask = |host: &InstallHost, outdated: &OutdatedPackages, id: &str, program: &str| {
            newer(&app(id), host, Path::new(program), outdated)
        };
        let see = |id, program| ask(&debian, &outdated, id, program);
        assert_eq!(see("bat", "/usr/bin/batcat"), Some((Apt, Newer::Yes)));
        assert_eq!(see("htop", "/usr/bin/htop"), Some((Apt, Newer::No)));
        assert_eq!(
            see("bat", "/home/ayse/.cargo/bin/bat"),
            Some((Cargo, Newer::Unknown))
        );
        let codex = "/home/ayse/.local/lib/node_modules/@openai/codex/bin/codex.js";
        assert_eq!(see("codex", codex), Some((Npm, Newer::Yes)));
        assert_eq!(see("bat", "/usr/local/bin/bat"), None);

        debian.old_lists = true;
        debian.npm_prefix = Some("/home/ayse/.local".into());
        assert_eq!(
            ask(&debian, &outdated, "htop", "/usr/bin/htop"),
            Some((Apt, Newer::Unknown))
        );
        outdated.npm.clear();
        assert_eq!(
            ask(&debian, &outdated, "codex", codex),
            Some((Npm, Newer::Unknown))
        );
        // Yanıt alınamadıysa "yenisi yok" denmez.
        let fedora = host(System::Fedora);
        outdated.unsure.insert(InstallMethod::Dnf);
        assert_eq!(
            ask(&fedora, &outdated, "htop", "/usr/bin/htop"),
            Some((InstallMethod::Dnf, Newer::Unknown))
        );
    }

    #[test]
    fn package_lists_age() {
        let dir = std::env::temp_dir().join(format!("nova-apt-{}", std::process::id()));
        let lists = dir.join("lists");
        std::fs::create_dir_all(lists.join("partial")).unwrap();
        let now = SystemTime::now();
        assert!(lists_are_old(&dir, now), "liste hiç alınmamış");
        std::fs::write(lists.join("deb.debian.org_dists_trixie_InRelease"), "x").unwrap();
        assert!(!lists_are_old(&dir, now));
        assert!(lists_are_old(&dir, now + Duration::from_secs(25 * 3600)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn npm_folder_is_checked_without_running_npm() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("nova-npm-{}", std::process::id()));
        let home = dir.join("home");
        let bin = dir.join("node/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(dir.join("node/lib/node_modules")).unwrap();
        let npm = bin.join("npm");
        std::fs::write(&npm, "#!/bin/sh\n").unwrap();
        let ours = Some(home.join(".local"));
        // Kendi klasöründeki (nvm gibi) npm'e dokunulmaz.
        assert_eq!(closed_npm_folder(Some(&npm), &home, false), None);
        // Dağıtımın npm'i sistem klasörüne yazar.
        assert_eq!(
            closed_npm_folder(Some(Path::new("/usr/bin/npm")), &home, false),
            ours
        );
        assert_eq!(closed_npm_folder(None, &home, false), ours);
        // Kullanıcı kendi klasörünü ayarlamış.
        assert_eq!(closed_npm_folder(None, &home, true), None);
        std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
