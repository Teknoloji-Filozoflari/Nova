//! Kurma, güncelleme ve kaldırmanın adımları ve çalıştırılmaları.
//!
//! Komutlar ekranda yazdığı gibi, kabuk olmadan çalışır. Arşivi Nova kendisi
//! indirir, doğrular ve kullanıcının klasörüne açar.

use super::host::InstallPlan;
use super::http::HttpDownloader;
use super::install::{self, InstallError, InstallOutcome};
use super::manifest::{ConditionalRelease, ReleaseProvider, ReleaseSource, ResolvedRelease};
use super::{native_cli, path, CpuArch, InstallMethod, StoreEntry};
use crate::detection::resolve;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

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
        self.plan().map(InstallPlan::rendered)
    }

    pub fn uses_sudo(&self) -> bool {
        self.plan().is_some_and(InstallPlan::uses_sudo)
    }

    /// Uygulama bu makinede kaynak koddan mı derlenir?
    pub fn compiles(&self) -> bool {
        self.plan().is_some_and(|plan| {
            matches!(plan.method, InstallMethod::Cargo | InstallMethod::Go)
                && plan.argv.iter().any(|arg| arg == "install")
        })
    }

    /// Yarıda kesilebilir mi? Sistemin paket yöneticisi kesilirse paketler
    /// yarım kalır; onun bitmesi beklenir.
    pub fn can_be_cut(&self) -> bool {
        self.plan()
            .is_none_or(|plan| !plan.uses_sudo() && !plan.method.needs_elevated_tty())
    }

    /// Bu adım olmasa da sonrakiler denenir mi? Başka bir deponun bozuk
    /// olması `apt update`i hatayla bitirir; eldeki liste yine de yetebilir.
    pub fn may_fail(&self) -> bool {
        self.plan()
            .is_some_and(|plan| plan.argv.ends_with(&["apt".into(), "update".into()]))
    }

    fn plan(&self) -> Option<&InstallPlan> {
        match self {
            Self::Run(plan) => Some(plan),
            _ => None,
        }
    }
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
        Step::Forget(entry) => {
            // Bağ yoksa ya da silinemezse kaldırma yine de olmuştur.
            let _ = path::remove_path_shim(&entry.executable);
            Ok(None)
        }
    }
}

/// apt, çıktısı bir programa gidince bunu yazar; okuyana bir şey söylemez.
const APT_WARNING: &str = "WARNING: apt does not have a stable CLI interface";

fn run_command(
    plan: &InstallPlan,
    on_line: &mut dyn FnMut(&str),
    stop: &AtomicBool,
) -> Result<(), Problem> {
    let Some((program, args)) = plan.argv.split_first() else {
        return Err(Problem::Other("komut boş".into()));
    };
    let mut useful = |line: &str| {
        if !line.starts_with(APT_WARNING) {
            on_line(line);
        }
    };
    let status =
        crate::progress::run_until(program, args, &environment(plan.method), stop, &mut useful)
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
}
