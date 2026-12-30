//! Dış programları platformdan bağımsız bulma.
//!
//! Windows'ta `std::process::Command::new("npm")` yalnızca `npm.exe` arar;
//! oysa npm, yarn, pnpm, pipx gibi araçlar Windows'ta `npm.cmd` biçiminde
//! gelir ve "program not found" hatası verir. Burada ad, `which` ile
//! `PATHEXT` uzantıları da denenerek tam yola çözülür. Rust standart
//! kütüphanesi `.cmd`/`.bat` dosyalarını argümanları güvenle kaçırarak
//! çalıştırır; kabuk (`cmd /C`) ile metin birleştirme yapılmaz.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Once};
use std::time::Duration;

/// Program adını çalıştırılabilir yola çözer.
///
/// - İçinde yol ayırıcı olan ad (`./x`, `C:\x\y.exe`) olduğu gibi döner.
/// - PATH'te bulunursa tam yol döner (Windows'ta `.cmd`/`.bat` dahil).
/// - Bulunamazsa ad olduğu gibi döner; `spawn` hatası anlaşılır kalır.
pub fn resolve_program(name: &str) -> PathBuf {
    let has_separator = name.contains('/') || (cfg!(windows) && name.contains('\\'));
    if name.is_empty() || has_separator {
        return PathBuf::from(name);
    }
    which::which(name).unwrap_or_else(|_| PathBuf::from(name))
}

/// Programı başlatacak komut.
///
/// PowerShell 7, modüllerinin klasörünü içinden açılan her programa geçirir.
/// Windows'la gelen PowerShell oradakileri açamaz ve `Get-ExecutionPolicy`
/// gibi kendi komutlarını bulamaz; değişken yoksa kendi klasörlerine bakar.
pub fn command(program: &str) -> Command {
    let mut command = Command::new(resolve_program(program));
    if program == "powershell" {
        command.env_remove("PSModulePath");
    }
    command
}

/// Yönetici programlarının klasörleri.
///
/// Homebrew yeni Mac'lerde kendi klasörüne kurulur; terminal ayar dosyasına
/// eklenene kadar PATH'te değildir.
const SYSTEM_FOLDERS: &[&str] = &["/usr/local/sbin", "/usr/sbin", "/sbin", "/opt/homebrew/bin"];

/// Yönetici programlarını da bulunur yapar.
///
/// Debian'da `sshd`, `ufw` ve `useradd` sıradan kullanıcının PATH'inde
/// değildir; `su` ile root olunca da PATH eskisi gibi kalır.
pub fn find_system_programs() {
    if cfg!(unix) {
        let path = std::env::var("PATH").unwrap_or_default();
        let exists = |folder: &str| std::path::Path::new(folder).is_dir();
        std::env::set_var("PATH", with_system_folders(&path, exists));
    }
}

fn with_system_folders(path: &str, exists: impl Fn(&str) -> bool) -> String {
    let mut folders: Vec<&str> = path.split(':').filter(|dir| !dir.is_empty()).collect();
    for folder in SYSTEM_FOLDERS {
        if !folders.contains(folder) && exists(folder) {
            folders.push(folder);
        }
    }
    folders.join(":")
}

/// Kullanıcının ve makinenin yazılı PATH'i. Değişkenler (`%USERPROFILE%`)
/// açılmış gelir; UTF-8 istenmezse `Ayşe` gibi klasör adları bozulur.
const WRITTEN_PATH: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
    [Environment]::GetEnvironmentVariable('Path', 'User'); \
    [Environment]::GetEnvironmentVariable('Path', 'Machine')";

/// Kurucunun PATH'e eklediği klasörleri açık olan Nova'ya da tanıtır.
///
/// Windows yeni PATH'i yalnızca sonradan açılan programlara verir; Nova yeni
/// kurulanı bulamaz, sıradaki adım da çalışmazdı.
pub fn learn_new_folders() {
    if !cfg!(windows) {
        return;
    }
    let args = ["-NoProfile", "-NonInteractive", "-Command", WRITTEN_PATH];
    let limit = Duration::from_secs(20);
    let Some((0, written)) = crate::progress::capture("powershell", &args, &[], limit) else {
        return;
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    if let Some(path) = with_written_folders(&path, &written) {
        std::env::set_var("PATH", path);
    }
}

/// PATH'te olmayıp yazılı olan klasörler sona eklenir.
fn with_written_folders(path: &OsStr, written: &str) -> Option<OsString> {
    let mut folders: Vec<PathBuf> = std::env::split_paths(path).collect();
    for line in written.trim_start_matches('\u{feff}').lines() {
        for folder in std::env::split_paths(line.trim()) {
            if folder.is_absolute() && !folders.contains(&folder) {
                folders.push(folder);
            }
        }
    }
    std::env::join_paths(folders).ok()
}

/// Nova'nın kendi dosyası.
pub fn nova_file() -> Option<PathBuf> {
    let file = std::env::current_exe().ok()?;
    Some(renewed(file, Path::exists))
}

/// Nova açıkken yenilendiyse sistem, çalışan dosyanın yoluna silindiğini de
/// yazar; yeni dosya aynı yerdedir.
fn renewed(file: PathBuf, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let deleted = file
        .to_str()
        .and_then(|text| text.strip_suffix(" (deleted)"));
    match deleted {
        Some(place) if !exists(&file) => place.into(),
        _ => file,
    }
}

/// `su --shell nova root` ile açılan Nova'da `$SHELL` Nova'nın kendisidir.
/// Kabuk açan programlar (tmux, yazi, vim) onun yerine gerçeğini bulmalıdır.
pub fn leave_the_shell_to_others() {
    let real = |path: PathBuf| path.canonicalize().unwrap_or(path);
    let shell = std::env::var_os("SHELL").map(|shell| real(shell.into()));
    let nova = nova_file().map(real);
    if let (Some(shell), Some(nova)) = (shell, nova) {
        let exists = |path: &str| Path::new(path).is_file();
        if let Some(shell) = shell_instead(&shell, &nova, exists) {
            std::env::set_var("SHELL", shell);
        }
    }
}

fn shell_instead(shell: &Path, nova: &Path, exists: impl Fn(&str) -> bool) -> Option<&'static str> {
    let instead = || match exists("/bin/bash") {
        true => "/bin/bash",
        false => "/bin/sh",
    };
    (shell == nova).then(instead)
}

/// `spawn` hatasını kullanıcıya sade bir cümleye çevirir.
pub fn spawn_error_message(program: &str, err: &std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::NotFound {
        format!("'{program}' bu bilgisayarda bulunamadı (PATH içinde yok)")
    } else {
        format!("'{program}' başlatılamadı: {err}")
    }
}

/// Programı ön planda çalıştırır ve bitmesini bekler.
///
/// Terminal Ctrl+C'yi ön plandaki bütün programlara gönderir; burada yalnızca
/// çalışan program durur, Nova kapanmaz.
pub fn run_in_foreground(command: &mut Command) -> std::io::Result<ExitStatus> {
    catch_interrupts();
    command.status()
}

/// Değer yaşadıkça Ctrl+C verilen işareti koyar.
pub struct Watch(Option<signal_hook::SigId>);

/// Bu sırada basılan Ctrl+C Nova'yı kapatmaz, işareti koyar.
pub fn watch_interrupts(flag: &Arc<AtomicBool>) -> Watch {
    catch_interrupts();
    let watch = signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(flag));
    Watch(watch.ok())
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            signal_hook::low_level::unregister(id);
        }
    }
}

/// Kesme sinyallerini bundan sonra yakalar ve bir şey yapmaz.
///
/// Program biterken geç kalan ikinci Ctrl+C de Nova'yı kapatmasın diye eski
/// hâline dönülmez; Nova'nın kendi ekranında Ctrl+C sinyal değil, tuştur.
/// Sinyal yok sayılmaz: yok sayma ayarı başlatılan programa da geçerdi ve
/// program Ctrl+C ile durmazdı.
fn catch_interrupts() {
    use signal_hook::consts;

    static CATCHING: Once = Once::new();
    #[cfg(unix)]
    let signals = [consts::SIGINT, consts::SIGQUIT];
    #[cfg(not(unix))]
    let signals = [consts::SIGINT];
    CATCHING.call_once(|| {
        for signal in signals {
            // Kurulamazsa Ctrl+C eskisi gibi Nova'yı da kapatır.
            let _ = signal_hook::flag::register(signal, Arc::default());
        }
    });
}

/// Windows'un çözülmüş yolların başına koyduğu öneki kaldırır.
pub(crate) fn plain_path(path: PathBuf) -> PathBuf {
    let Some(rest) = path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) else {
        return path;
    };
    match rest.strip_prefix(r"UNC\") {
        Some(shared) => format!(r"\\{shared}").into(),
        None => rest.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn an_interrupt_stops_the_program_not_nova() {
        use std::os::unix::process::ExitStatusExt;

        let _alone = ONE_AT_A_TIME.lock().unwrap();
        let script = "kill -INT $PPID; kill -INT $$; exit 0";
        let status = run_in_foreground(Command::new("sh").args(["-c", script])).unwrap();
        assert_eq!(status.signal(), Some(2), "program durmalı");
        // Program durduktan sonra bir kez daha basılan Ctrl+C.
        let late = Command::new("sh").args(["-c", "kill -INT $PPID"]).status();
        assert!(late.unwrap().success());
    }

    /// `su --shell nova`, `$SHELL` olarak Nova'yı bırakır.
    #[test]
    fn a_renewed_nova_is_found_where_it_was() {
        let there = |path: &str| {
            let path = path.to_string();
            move |file: &Path| file == Path::new(&path)
        };
        let own = |file: &str, exists: &str| {
            let file = renewed(file.into(), there(exists));
            file.display().to_string()
        };
        assert_eq!(own("/usr/bin/nova", "/usr/bin/nova"), "/usr/bin/nova");
        // Paket yenilenince çalışan dosya silinir, yenisi aynı yere gelir.
        assert_eq!(
            own("/usr/bin/nova (deleted)", "/usr/bin/nova"),
            "/usr/bin/nova"
        );
        let odd = "/opt/nova (deleted)";
        assert_eq!(own(odd, odd), odd, "adı gerçekten böyle olabilir");
    }

    #[test]
    fn nova_is_never_the_shell_of_other_programs() {
        let nova = Path::new("/usr/local/bin/nova");
        let bash = |path: &str| path == "/bin/bash";
        assert_eq!(shell_instead(nova, nova, bash), Some("/bin/bash"));
        assert_eq!(shell_instead(nova, nova, |_| false), Some("/bin/sh"));
        assert_eq!(shell_instead(Path::new("/bin/zsh"), nova, bash), None);
    }

    /// Sinyal bütün sürece gider; bu testler birbirini beklemelidir.
    #[cfg(unix)]
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[cfg(unix)]
    #[test]
    fn an_interrupt_sets_the_flag_only_while_watched() {
        use std::sync::atomic::Ordering;
        use std::time::{Duration, Instant};

        let _alone = ONE_AT_A_TIME.lock().unwrap();
        let interrupt = || {
            let sent = Command::new("sh").args(["-c", "kill -INT $PPID"]).status();
            assert!(sent.unwrap().success());
        };
        let stop = Arc::new(AtomicBool::new(false));
        let watch = watch_interrupts(&stop);
        interrupt();
        let sent = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            assert!(sent.elapsed() < Duration::from_secs(10), "Ctrl+C görülmedi");
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(watch);
        stop.store(false, Ordering::Relaxed);
        interrupt();
        std::thread::sleep(Duration::from_millis(100));
        assert!(!stop.load(Ordering::Relaxed), "artık izlenmiyor");
    }

    /// `cmd` ve Windows Terminal, önekli klasörde açılamaz.
    #[test]
    fn a_path_is_given_the_way_programs_know_it() {
        let plain = |path: &str| plain_path(path.into()).display().to_string();
        assert_eq!(plain(r"\\?\C:\Users\ayse"), r"C:\Users\ayse");
        assert_eq!(plain(r"\\?\UNC\pc\ortak"), r"\\pc\ortak");
        assert_eq!(plain("/home/ayse"), "/home/ayse");
    }

    #[test]
    fn system_folders_are_added_once_and_last() {
        let all = |_: &str| true;
        let path = with_system_folders("/usr/local/bin:/usr/bin", all);
        assert_eq!(
            path,
            "/usr/local/bin:/usr/bin:/usr/local/sbin:/usr/sbin:/sbin:/opt/homebrew/bin"
        );
        assert_eq!(with_system_folders(&path, all), path);
        let here = with_system_folders("/usr/sbin:/usr/bin", |dir| dir == "/usr/local/sbin");
        assert_eq!(here, "/usr/sbin:/usr/bin:/usr/local/sbin");
        assert_eq!(with_system_folders("", |dir| dir == "/sbin"), "/sbin");
    }

    #[test]
    fn paths_are_kept_as_is() {
        assert_eq!(resolve_program("./yerel"), PathBuf::from("./yerel"));
        assert_eq!(
            resolve_program("/usr/bin/env"),
            PathBuf::from("/usr/bin/env")
        );
    }

    #[test]
    fn folders_written_by_an_installer_are_added_once() {
        let folder = |name: &str| std::env::temp_dir().join(name);
        let joined =
            |names: &[&str]| std::env::join_paths(names.iter().map(|n| folder(n))).unwrap();
        let written = format!(
            "\u{feff}{}\r\n{}\r\n\r\n",
            joined(&["Ayşe", "eski"]).to_str().unwrap(),
            joined(&["yeni", "Ayşe"]).to_str().unwrap()
        );
        assert_eq!(
            with_written_folders(&joined(&["eski", "ilk"]), &written),
            Some(joined(&["eski", "ilk", "Ayşe", "yeni"]))
        );
        // Göreli klasör, Nova'nın açıldığı yere göre değişirdi.
        assert_eq!(
            with_written_folders(&joined(&["eski"]), "bin"),
            Some(joined(&["eski"]))
        );
    }

    /// PowerShell 7'nin modül klasörleri Windows'la gelen PowerShell'e
    /// geçerse o, kendi komutlarının bir kısmını bulamaz.
    #[test]
    fn the_powershell_of_windows_gets_its_own_modules() {
        let changed = |program: &str| {
            let command = command(program);
            let envs = command.get_envs();
            envs.map(|(name, value)| (name.to_owned(), value.map(OsStr::to_owned)))
                .collect::<Vec<_>>()
        };
        assert_eq!(changed("powershell"), [("PSModulePath".into(), None)]);
        assert_eq!(changed("winget"), []);
        assert_eq!(changed("pwsh"), []);
    }

    #[test]
    fn unknown_program_falls_back_to_its_name() {
        let name = "nova-olmayan-program-xyz";
        assert_eq!(resolve_program(name), PathBuf::from(name));
    }

    #[cfg(unix)]
    #[test]
    fn program_on_path_resolves_to_full_path() {
        let resolved = resolve_program("sh");
        assert!(resolved.is_absolute(), "{}", resolved.display());
    }

    #[test]
    fn not_found_message_is_plain() {
        let err = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert_eq!(
            spawn_error_message("npm", &err),
            "'npm' bu bilgisayarda bulunamadı (PATH içinde yok)"
        );
    }
}
