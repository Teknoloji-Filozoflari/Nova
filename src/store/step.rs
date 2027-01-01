//! Kurma, güncelleme ve kaldırmanın adımları ve çalıştırılmaları.
//!
//! Komutlar ekranda yazdığı gibi, kabuk olmadan çalışır. Arşivi Nova kendisi
//! indirir, doğrular ve kullanıcının klasörüne açar.

use super::host::InstallPlan;
use super::http::{AppDownloader, HttpDownloader};
use super::install::{self, InstallError, InstallOutcome};
use super::manifest::{ConditionalRelease, ReleaseProvider, ReleaseSource, ResolvedRelease};
use super::{native_cli, path, CpuArch, InstallMethod, StoreEntry};
use crate::command_line::join;
use crate::content::settings::View;
use crate::desktop::appimage::AppImage;
use crate::desktop::download::Download;
use crate::detection::resolve;
use crate::process::{command, learn_new_folders, run_in_foreground, spawn_error_message};
use crate::settings::files::{KeyFile, Ready, RootFile};
use crate::settings::section::Section;
use crate::settings::sweep::Folder;
use crate::startup::autostart::Autostart;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Bir işin tek adımı.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Ekranda yazan komut.
    Run(InstallPlan),
    /// Katalogdaki arşivi indirir, doğrular ve açar.
    Unpack(Box<StoreEntry>),
    /// Yeni sürümün arşivini açar; sürüm bilinmiyorsa önce sorar.
    Release(Box<StoreEntry>, Option<Box<ResolvedRelease>>),
    /// Nova'nın açtığı dosyaları siler.
    Discard(Box<StoreEntry>),
    /// Komutlar bitti: program gerçekten yerinde mi?
    Check(Box<StoreEntry>),
    /// Kaldırılan programa verilmiş bağı siler.
    Forget(Box<StoreEntry>),
    /// Ayarların komutu.
    Order(Order),
    /// Sistemin klasörüne ayar dosyası koyar.
    Place(RootFile),
    /// Hesaba SSH anahtarı ekler.
    Keys(KeyFile),
    /// Bir klasörün içini boşaltır.
    Sweep(Folder),
    /// Kabuğun ayar dosyasında Nova'nın bölümünü yazar ya da siler.
    Section(Section),
    /// Oturumla başlayan programı açar ya da kapatır.
    Autostart(Autostart),
    /// Masaüstü uygulamasının paketini indirir ve doğrular.
    Fetch(Download),
    /// İndirilen AppImage'ı yerine koyar, menüye ekler.
    Image(AppImage, PathBuf),
    /// Yerine konmuş AppImage'ı siler.
    DropImage(AppImage),
    /// İndirilen paketi siler.
    Clear(PathBuf),
}

/// Ayarların komutu: hangi çıkış kodunun sorun olduğu ve çıktının nesinin
/// gösterileceği işe göre değişir.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Order {
    pub argv: Vec<String>,
    /// Sıfırdan başka sorun sayılmayan çıkış kodları.
    pub fine: Vec<i32>,
    /// Çıktının yalnızca bunlarla başlayan satırları alınır; boşsa hepsi.
    pub keep: Vec<String>,
    /// Yazdığı imajlar yayın yerlerine sorulur, sonucu gösterilir.
    pub registry: bool,
    /// Terminalde mi çalışır?
    pub view: Option<View>,
    /// Yarıda kesilebilir.
    pub cut: bool,
    /// Yalnızca root çalıştırabilir. root'un ve `sudo` olmayan makinenin
    /// komutunda `sudo` yazmaz.
    pub root: bool,
    /// Ardını toplar; önceki adım olmasa da çalışır.
    pub tidies: bool,
}

/// Adım neden bitmedi?
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Komut bu kodla kapandı; dışarıdan durdurulduysa kodu yoktur.
    Exit(Option<i32>),
    /// Komutlar bitti ama program ortada yok.
    NoProgram,
    /// Kullanıcı durdurdu.
    Stopped,
    Other(String),
}

impl Step {
    /// Ekranda yazan komut. Nova'nın kendi yaptığı işin komutu yoktur.
    pub fn shown(&self) -> Option<String> {
        match self {
            Self::Run(plan) => Some(plan.rendered()),
            Self::Order(order) => Some(join(order.argv.iter().map(String::as_str))),
            _ => None,
        }
    }

    /// Adımın yazdığı dosya.
    pub fn writes(&self) -> Option<String> {
        match self {
            Self::Place(file) => Some(file.path.clone()),
            Self::Autostart(file) => Some(file.path.clone()),
            Self::Section(section) => Some(section.path.display().to_string()),
            Self::Keys(file) => Some(format!("{}/.ssh/authorized_keys", file.home.display())),
            _ => None,
        }
    }

    /// Adımın içini boşalttığı klasör.
    pub fn empties(&self) -> Option<String> {
        match self {
            Self::Sweep(folder) => {
                let path = folder.path.display().to_string();
                let line = if path.contains('\\') { '\\' } else { '/' };
                Some(format!("{path}{line}*"))
            }
            _ => None,
        }
    }

    pub fn uses_sudo(&self) -> bool {
        match self {
            Self::Place(file) => file.sudo,
            _ => self
                .argv()
                .is_some_and(|argv| argv.starts_with(&["sudo".into()])),
        }
    }

    /// Bu adımı yalnızca root mu yapabilir?
    pub fn needs_root(&self) -> bool {
        match self {
            Self::Order(order) => order.root,
            Self::Place(_) => true,
            _ => self.uses_sudo(),
        }
    }

    /// Uygulama bu makinede kaynak koddan mı derlenir?
    pub fn compiles(&self) -> bool {
        self.plan().is_some_and(|plan| {
            matches!(plan.method, InstallMethod::Cargo | InstallMethod::Go)
                && plan.argv.iter().any(|arg| arg == "install")
        })
    }

    /// Yarıda kesilebilir mi? Sistemin paket yöneticisi kesilirse paketler
    /// yarım kalır; onun bitmesi beklenir. Ayarın yarısı da uygulanmaz.
    pub fn can_be_cut(&self) -> bool {
        match self {
            Self::Run(plan) => !plan.uses_sudo() && !plan.method.needs_elevated_tty(),
            Self::Order(order) => order.cut,
            Self::Place(_) | Self::Keys(_) | Self::Autostart(_) | Self::Section(_) => false,
            Self::Image(..) | Self::DropImage(_) => false,
            _ => true,
        }
    }

    /// Bu adım olmasa da sonrakiler denenir mi? Başka bir deponun bozuk
    /// olması `apt update`i hatayla bitirir; eldeki liste yine de yetebilir.
    pub fn may_fail(&self) -> bool {
        self.argv()
            .is_some_and(|argv| argv.ends_with(&["apt".into(), "update".into()]))
    }

    /// Yalnızca paketlerle mi ilgili? Ayarın kendisi henüz değişmemiştir.
    pub fn is_about_packages(&self) -> bool {
        let words = self.argv().unwrap_or_default().iter();
        let mut words = words.map(String::as_str).skip_while(|word| *word == "sudo");
        matches!(words.next(), Some("apt" | "dnf"))
    }

    /// Önceki adımlar olmasa da ardını toplar mı?
    pub fn tidies(&self) -> bool {
        match self {
            Self::Clear(_) => true,
            Self::Order(order) => order.tidies,
            _ => false,
        }
    }

    /// Terminalde soru sorar ya da ekranı kaplar mı?
    pub fn needs_view(&self) -> bool {
        match self {
            Self::Run(plan) => plan.method.asks(),
            Self::Order(order) => order.view.is_some(),
            _ => false,
        }
    }

    /// Komut bu kodla bitince iş olmuş sayılır mı? Ekranı kaplayan programdan
    /// Ctrl+C ile çıkmak hata değildir.
    fn ended_well(&self, code: Option<i32>) -> bool {
        let Self::Order(order) = self else {
            return code == Some(0);
        };
        match code {
            Some(0) => true,
            None | Some(130) if order.view == Some(View::Full) => true,
            Some(code) => order.fine.contains(&code),
            None => false,
        }
    }

    fn argv(&self) -> Option<&[String]> {
        match self {
            Self::Run(plan) => Some(&plan.argv),
            Self::Order(order) => Some(&order.argv),
            _ => None,
        }
    }

    fn plan(&self) -> Option<&InstallPlan> {
        match self {
            Self::Run(plan) => Some(plan),
            _ => None,
        }
    }
}

/// Adımın komutunu doğrudan terminalde çalıştırır: soru sorabilir, ekranı
/// kaplayabilir. Nova'nın ekranı o sırada kapalıdır.
pub fn run_in_view(step: &Step) -> Result<(), Problem> {
    // Hazırlanan dosya, komut bitene kadar yerinde durmalıdır.
    let ready;
    let (argv, method) = match step {
        Step::Place(file) => {
            ready = prepare(file)?;
            match &ready {
                Some(ready) => (&ready.argv[..], InstallMethod::Manual),
                None => return Ok(()),
            }
        }
        Step::Run(plan) => (&plan.argv[..], plan.method),
        _ => (step.argv().unwrap_or_default(), InstallMethod::Manual),
    };
    let Some((program, args)) = argv.split_first() else {
        return Ok(());
    };
    let status = run_in_foreground(command(program).args(args).envs(environment(method)));
    if method == InstallMethod::Winget {
        learn_new_folders();
    }
    match status {
        Ok(status) if step.ended_well(status.code()) => Ok(()),
        Ok(status) => Err(Problem::Exit(status.code())),
        Err(error) => Err(Problem::Other(spawn_error_message(program, &error))),
    }
}

/// Dosyanın hazır hâli; yerindeki zaten böyleyse yoktur.
fn prepare(file: &RootFile) -> Result<Option<Ready>, Problem> {
    let failed = |error| Problem::Other(format!("{}: {error}", file.path));
    file.prepare().map_err(failed)
}

/// Adımı yapar; komutun yazdıklarını satır satır verir.
pub fn run(
    step: &Step,
    on_line: &mut dyn FnMut(&str),
    stop: &AtomicBool,
) -> Result<Option<InstallOutcome>, Problem> {
    let own = |result: Result<InstallOutcome, InstallError>| {
        result
            .map(Some)
            .map_err(|error| Problem::Other(error.to_string()))
    };
    match step {
        Step::Run(plan) => {
            let never = AtomicBool::new(false);
            let stop = if step.can_be_cut() { stop } else { &never };
            run_command(plan, on_line, stop).map(|()| None)
        }
        Step::Unpack(entry) => own(unpack(entry)),
        Step::Release(entry, release) => own(renew(entry, release.as_deref())),
        Step::Discard(entry) => own(install::uninstall_archive_app(entry)),
        Step::Check(entry) => check(entry).map(|()| None),
        Step::Order(order) => {
            let mut images = Vec::new();
            let mut show = |line: &str| {
                if order.registry {
                    return images.push(line.to_string());
                }
                if order.keep.is_empty() {
                    return on_line(line);
                }
                let line = line.trim_start();
                // Yeni OpenSSH aynı adları büyük harfle başlatarak yazar.
                let named = |start: &String| {
                    line.get(..start.len())
                        .is_some_and(|head| head.eq_ignore_ascii_case(start))
                };
                if order.keep.iter().any(named) {
                    on_line(line);
                }
            };
            let envs = environment(InstallMethod::Manual);
            let never = AtomicBool::new(false);
            let stop = if order.cut { stop } else { &never };
            match run_argv(&order.argv, &envs, &mut show, stop) {
                Err(Problem::Exit(code)) if step.ended_well(code) => {}
                // Komut olmadıysa yazdığı imaj değil, nedenidir.
                Err(problem) => {
                    images.iter().for_each(|line| on_line(line));
                    return Err(problem);
                }
                Ok(()) => super::registry::ask(&images, on_line, stop),
            }
            Ok(None)
        }
        Step::Place(file) => {
            if let Some(ready) = prepare(file)? {
                let never = AtomicBool::new(false);
                run_argv(
                    &ready.argv,
                    &environment(InstallMethod::Manual),
                    on_line,
                    &never,
                )?;
            }
            Ok(None)
        }
        Step::Keys(file) => {
            let folder = file.home.join(".ssh");
            let failed = |error| Problem::Other(format!("{}: {error}", folder.display()));
            file.add().map_err(failed)?;
            // Fedora'da SELinux, etiketi yanlış dosyayı sshd'ye okutmaz.
            let folder = folder.display().to_string();
            let _ = crate::progress::capture("restorecon", &["-R", &folder], &[], LABEL_LIMIT);
            Ok(None)
        }
        Step::Sweep(folder) => {
            let failed = |error| Problem::Other(format!("{}: {error}", folder.path.display()));
            folder.sweep().map_err(failed)?;
            Ok(None)
        }
        Step::Autostart(file) => {
            let failed = |error| Problem::Other(format!("{}: {error}", file.path));
            file.write().map_err(failed)?;
            Ok(None)
        }
        Step::Section(section) => {
            let failed = |error| Problem::Other(format!("{}: {error}", section.path.display()));
            section.write().map_err(failed)?;
            Ok(None)
        }
        Step::Fetch(download) => {
            let fetched = download.fetch(&AppDownloader { stop });
            fetched.map_err(|error| Problem::Other(error.to_string()))?;
            Ok(None)
        }
        Step::Image(image, from) => {
            image.install(from).map_err(Problem::Other)?;
            Ok(None)
        }
        Step::DropImage(image) => {
            image.remove().map_err(Problem::Other)?;
            Ok(None)
        }
        Step::Clear(file) => {
            // Kalsa da bir zararı yoktur; bir sonraki kurulum üstüne yazar.
            let _ = std::fs::remove_file(file);
            Ok(None)
        }
        Step::Forget(entry) => {
            // Bağ yoksa ya da silinemezse kaldırma yine de olmuştur.
            let _ = path::remove_path_shim(&entry.executable);
            Ok(None)
        }
    }
}

/// Etiketleri düzelten komut bundan uzun sürerse beklenmez.
const LABEL_LIMIT: Duration = Duration::from_secs(10);

/// apt, çıktısı bir programa gidince bunu yazar; okuyana bir şey söylemez.
const APT_WARNING: &str = "WARNING: apt does not have a stable CLI interface";

fn run_command(
    plan: &InstallPlan,
    on_line: &mut dyn FnMut(&str),
    stop: &AtomicBool,
) -> Result<(), Problem> {
    run_argv(&plan.argv, &environment(plan.method), on_line, stop)
}

fn run_argv(
    argv: &[String],
    envs: &[(&str, &str)],
    on_line: &mut dyn FnMut(&str),
    stop: &AtomicBool,
) -> Result<(), Problem> {
    let Some((program, args)) = argv.split_first() else {
        return Err(Problem::Other("komut boş".into()));
    };
    let mut useful = |line: &str| {
        if !line.starts_with(APT_WARNING) {
            on_line(line);
        }
    };
    let status = crate::progress::run_until(program, args, envs, stop, &mut useful)
        .map_err(Problem::Other)?;
    if status.success() {
        Ok(())
    } else {
        Err(Problem::Exit(status.code()))
    }
}

/// Komutların ortamı. İngilizce çıktıdan hatanın nedeni anlaşılır; okuyan da
/// aynı yazıyı aratıp bulur.
pub fn environment(method: InstallMethod) -> Vec<(&'static str, &'static str)> {
    let mut values = vec![
        ("LC_ALL", "C.UTF-8"),
        ("NO_COLOR", "1"),
        ("CARGO_TERM_COLOR", "never"),
        ("CARGO_TERM_PROGRESS_WHEN", "never"),
        ("USE_EMOJI", "false"),
    ];
    if method == InstallMethod::Npm {
        // Bazı paketler programlarını isteğe bağlı bağımlılıkla getirir;
        // kullanıcının ayarı onları kapatmışsa boş paket kurulurdu.
        values.extend([
            ("npm_config_optional", "true"),
            ("npm_config_ignore_scripts", "false"),
        ]);
    }
    values
}

fn folder_of(entry: &StoreEntry) -> Result<PathBuf, InstallError> {
    super::store_app_dir(&entry.id)
        .ok_or_else(|| InstallError::Internal("kurulum klasörü bulunamadı (HOME yok)".into()))
}

fn unpack(entry: &StoreEntry) -> Result<InstallOutcome, InstallError> {
    if native_cli::native_install_kind(entry).is_some() {
        return native_cli::install_claude_native(entry);
    }
    install::install_app(entry, &folder_of(entry)?, &HttpDownloader::new())
}

fn renew(
    entry: &StoreEntry,
    known: Option<&ResolvedRelease>,
) -> Result<InstallOutcome, InstallError> {
    let release = match (known, source_of(entry)) {
        (Some(release), _) => release.clone(),
        (None, Some(source)) => latest(&source)?,
        // Sürümü izlenmeyen uygulamada katalogdaki sürüm yeniden açılır.
        (None, None) => return unpack(entry),
    };
    install::install_release(entry, &folder_of(entry)?, &release, &HttpDownloader::new())
}

fn source_of(entry: &StoreEntry) -> Option<ReleaseSource> {
    match CpuArch::host() {
        Some(arch) => entry.release_source_for(arch),
        None => entry.release.clone(),
    }
}

fn latest(source: &ReleaseSource) -> Result<ResolvedRelease, InstallError> {
    let provider = super::github::GitHubReleaseProvider::new();
    match provider.resolve(source, None) {
        Ok(ConditionalRelease::Fresh { release, .. }) => Ok(release),
        Ok(ConditionalRelease::NotModified) => {
            Err(InstallError::Download("yeni sürüm okunamadı".into()))
        }
        Err(error) => Err(InstallError::Download(error)),
    }
}

/// Komutlar bitti; program çalışacak durumda mı? Kabuğun aramadığı bir
/// klasöre ya da başka bir adla kurulduysa `~/.local/bin` altına bağ koyar.
fn check(entry: &StoreEntry) -> Result<(), Problem> {
    let name = &entry.executable;
    let program = resolve(name).1.ok_or(Problem::NoProgram)?;
    if path::is_broken_cli_placeholder(&program) {
        return Err(Problem::NoProgram);
    }
    if which::which(name).is_err() {
        // Bağ kurulamasa da program kuruludur ve Nova'dan açılır.
        let _ = path::shim_installed_executable(name, &program);
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn leaving_a_full_screen_program_is_not_a_failure() {
        let order = |view, fine: &[i32]| {
            Step::Order(Order {
                view,
                fine: fine.into(),
                ..Order::default()
            })
        };
        let log = order(Some(View::Full), &[]);
        // Ctrl+C programı sinyalle ya da 130 koduyla bitirir.
        assert!(log.ended_well(None) && log.ended_well(Some(130)) && log.ended_well(Some(0)));
        assert!(!log.ended_well(Some(1)));
        // Yarıda kesilen soru yanıtlanmamıştır.
        let asks = order(Some(View::Ask), &[1]);
        assert!(!asks.ended_well(None) && !asks.ended_well(Some(130)));
        assert!(asks.ended_well(Some(1)) && !asks.ended_well(Some(2)));
    }

    #[test]
    fn a_step_runs_in_the_terminal_with_its_own_rules() {
        let order = |script: &str, fine: &[i32]| {
            Step::Order(Order {
                argv: ["sh", "-c", script].map(String::from).into(),
                fine: fine.into(),
                ..Order::default()
            })
        };
        assert_eq!(run_in_view(&order("exit 0", &[])), Ok(()));
        assert_eq!(run_in_view(&order("exit 3", &[3])), Ok(()));
        let failed = Err(Problem::Exit(Some(4)));
        assert_eq!(run_in_view(&order("exit 4", &[3])), failed);
    }

    /// Dosya, onu yerine koyacak komut bitene kadar silinmez. Ayar dosyası
    /// yalnızca Linux'ta yazılır; macOS'un `install` komutu klasör açmaz.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_is_placed_in_the_terminal() {
        let folder = std::env::temp_dir().join(format!("nova-view-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("ayar.conf");
        let file = RootFile {
            path: path.display().to_string(),
            lines: vec!["bir = 1".into()],
            swap: None,
            sudo: false,
            private: false,
        };
        assert_eq!(run_in_view(&Step::Place(file)), Ok(()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "bir = 1\n");
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(folder).unwrap();
    }

    fn command(method: InstallMethod, argv: &[&str]) -> Step {
        Step::Run(InstallPlan {
            method,
            argv: argv.iter().map(|arg| arg.to_string()).collect(),
        })
    }

    #[test]
    fn apts_warning_for_scripts_is_not_shown() {
        let output = "\nWARNING: apt does not have a stable CLI interface. \
                      Use with caution in scripts.\n\nE: olmadı\n";
        let mut lines = Vec::new();
        run(
            &command(InstallMethod::Apt, &["printf", output]),
            &mut |line| lines.push(line.to_string()),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(lines, ["E: olmadı"]);
    }

    fn order(argv: &[&str]) -> Order {
        Order {
            argv: argv.iter().map(|arg| arg.to_string()).collect(),
            ..Order::default()
        }
    }

    fn output(step: &Step) -> (Result<(), Problem>, Vec<String>) {
        let mut lines = Vec::new();
        let stop = AtomicBool::new(false);
        let ended = run(step, &mut |line| lines.push(line.to_string()), &stop);
        (ended.map(|_| ()), lines)
    }

    #[test]
    fn an_order_knows_which_code_and_which_lines_matter() {
        let mut look = order(&["printf", "port 22\nx11 yes\nusedns no\n"]);
        assert_eq!(output(&Step::Order(look.clone())).1.len(), 3);
        look.keep = vec!["port ".into(), "usedns ".into()];
        assert_eq!(
            output(&Step::Order(look.clone())).1,
            ["port 22", "usedns no"]
        );
        look.argv = vec!["echo".into(), "Port 22".into()];
        assert_eq!(output(&Step::Order(look)).1, ["Port 22"]);
        // macOS'ta `ifconfig` adres satırlarını sekmeyle başlatır.
        let mut look = order(&["printf", "en0: flags\n\tinet 192.168.1.5\n"]);
        look.keep = vec!["inet ".into()];
        assert_eq!(output(&Step::Order(look)).1, ["inet 192.168.1.5"]);

        let mut fails = order(&["false"]);
        assert_eq!(
            output(&Step::Order(fails.clone())).0,
            Err(Problem::Exit(Some(1)))
        );
        fails.fine = vec![1];
        assert_eq!(output(&Step::Order(fails)).0, Ok(()));
    }

    #[test]
    fn an_order_is_shown_as_it_runs() {
        let step = Step::Order(order(&["sudo", "useradd", "-c", "Ayşe Y", "ayse"]));
        assert_eq!(
            step.shown().as_deref(),
            Some("sudo useradd -c 'Ayşe Y' ayse")
        );
        assert!(step.uses_sudo() && !step.can_be_cut() && !step.may_fail());
        assert!(Step::Order(order(&["apt", "update"])).may_fail());
        let mut look = order(&["ping", "1.1.1.1"]);
        assert!(!Step::Order(look.clone()).can_be_cut());
        look.cut = true;
        assert!(Step::Order(look).can_be_cut());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_step_puts_the_file_and_says_so() {
        let dir = std::env::temp_dir().join(format!("nova-step-{}", std::process::id()));
        let path = dir.join("a/00-nova.conf");
        let mut file = RootFile {
            path: path.display().to_string(),
            lines: vec!["a no".into()],
            swap: None,
            sudo: false,
            private: false,
        };
        let step = Step::Place(file.clone());
        assert_eq!(step.shown(), None);
        assert!(!step.uses_sudo() && !step.can_be_cut());
        assert_eq!(output(&step), (Ok(()), vec![]));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a no\n");
        file.sudo = true;
        assert!(Step::Place(file.clone()).uses_sudo());
        // Klasörün yerinde dosya varsa konamaz; nedeni yazılır.
        file.sudo = false;
        file.path = format!("{}/altinda", path.display());
        let (ended, lines) = output(&Step::Place(file));
        assert_eq!(ended, Err(Problem::Exit(Some(1))));
        assert!(!lines.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keys_are_added_by_a_step() {
        let home = std::env::temp_dir().join(format!("nova-step-ev-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let file = KeyFile {
            home: home.clone(),
            keys: vec!["ssh-ed25519 AAAAbir ben".into()],
        };
        let step = Step::Keys(file.clone());
        assert!(!step.uses_sudo() && !step.can_be_cut() && step.shown().is_none());
        assert_eq!(output(&step).0, Ok(()));
        let text = std::fs::read_to_string(home.join(".ssh/authorized_keys"));
        assert_eq!(text.unwrap(), "ssh-ed25519 AAAAbir ben\n");
        std::fs::remove_dir_all(&home).unwrap();
        let ended = output(&Step::Keys(file)).0;
        assert!(matches!(ended, Err(Problem::Other(why)) if why.contains(".ssh")));
    }

    #[test]
    fn a_shell_file_is_written_by_nova_itself() {
        let path = std::env::temp_dir().join(format!("nova-adim-rc-{}", std::process::id()));
        std::fs::write(&path, "a\n").unwrap();
        let step = |lines: &[&str]| {
            Step::Section(Section {
                path: path.clone(),
                lines: lines.iter().map(|line| line.to_string()).collect(),
            })
        };
        let write = step(&["x"]);
        assert!(!write.needs_root() && !write.can_be_cut() && write.shown().is_none());
        assert_eq!(write.writes(), Some(path.display().to_string()));
        assert_eq!(output(&write).0, Ok(()));
        assert!(std::fs::read_to_string(&path).unwrap().contains("\nx\n"));
        assert_eq!(output(&step(&[])).0, Ok(()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a\n");
        std::fs::write(&path, "# >>> nova >>>\n").unwrap();
        let name = path.display().to_string();
        assert!(matches!(output(&write).0, Err(Problem::Other(why)) if why.starts_with(&name)));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn the_package_manager_of_the_system_is_never_cut() {
        let stop = AtomicBool::new(true);
        // Kök kullanıcıda komutun başında `sudo` yoktur; kural yine geçer.
        for method in [
            InstallMethod::Apt,
            InstallMethod::Dnf,
            InstallMethod::Pacman,
        ] {
            let step = command(method, &["sleep", "0.3"]);
            assert!(!step.can_be_cut(), "{method:?}");
            let ended = run(&step, &mut |_| {}, &stop);
            assert!(matches!(ended, Ok(None)), "{method:?}: {ended:?}");
        }
        assert!(!command(InstallMethod::Manual, &["sudo", "true"]).can_be_cut());

        let step = command(InstallMethod::Cargo, &["sleep", "30"]);
        assert!(step.can_be_cut());
        let ended = run(&step, &mut |_| {}, &stop);
        assert!(matches!(ended, Err(Problem::Exit(None))), "{ended:?}");
    }

    /// winget'in koşullarını ve Windows'un iznini kişi kendisi onaylar.
    #[test]
    fn winget_runs_where_the_person_can_answer() {
        let step = |method, program: &str| {
            Step::Run(InstallPlan {
                method,
                argv: vec![program.into(), "install".into(), "bat".into()],
            })
        };
        assert!(step(InstallMethod::Winget, "winget").needs_view());
        assert!(!step(InstallMethod::Pkg, "pkg").needs_view());
        assert!(!step(InstallMethod::Brew, "brew").needs_view());
    }
}
