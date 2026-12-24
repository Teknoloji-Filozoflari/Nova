//! Arka plan işleri için TUI içi ilerleme olayları.
//!
//! `cargo install`, paket yöneticisi kurulum/güncelleme ve Nova self-update
//! çıktısı terminali doldurmak yerine satır satır yakalanır; ana döngü
//! [`ProgressEvent`] ile modalı günceller.

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// İlerleme modalında görünen iş türü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    /// Nova `cargo install --git` (repo main).
    NovaRepo,
    /// Nova GitHub Releases ikili kurulumu.
    NovaRelease,
    /// Mağaza kurulum.
    StoreInstall,
    /// Mağaza güncelleme.
    StoreUpdate,
    /// Mağaza kaldırma.
    StoreUninstall,
}

impl JobKind {
    /// Modal başlığı için kısa etiket.
    pub fn title_prefix(self) -> &'static str {
        match self {
            Self::NovaRepo => "Nova kaynak güncellemesi",
            Self::NovaRelease => "Nova Releases güncellemesi",
            Self::StoreInstall => "Kurulum",
            Self::StoreUpdate => "Güncelleme",
            Self::StoreUninstall => "Kaldırma",
        }
    }
}

/// İş parçacığından TUI’ye akan olay.
#[derive(Debug, Clone)]
pub enum ProgressEvent {
    /// Üst durum / faz (ör. "Derleniyor").
    Phase(String),
    /// Kısa durum satırı (spinner yanında).
    Status(String),
    /// Kaydırılabilir iş günlüğüne bir satır.
    Log(String),
}

/// Günlükte tutulacak en fazla satır (eski satırlar düşer).
pub const JOB_LOG_CAP: usize = 400;

/// `cargo` / PM çıktısından insan okunur faz etiketi üretir.
pub fn classify_build_line(line: &str) -> Option<&'static str> {
    let lower = line.to_ascii_lowercase();
    let t = lower.trim();
    if t.is_empty() {
        return None;
    }
    if t.contains("updating git repository")
        || t.contains("cloning")
        || t.starts_with("fetching")
        || t.contains("downloaded")
    {
        return Some("Kaynak alınıyor");
    }
    if t.starts_with("compiling") || t.starts_with("building") || t.contains("running rustc") {
        return Some("Derleniyor");
    }
    if t.starts_with("checking") {
        return Some("Denetleniyor");
    }
    if t.starts_with("installing") || t.contains("replacing ") || t.contains("installed package") {
        return Some("Kuruluyor");
    }
    if t.starts_with("finished") || t.contains("finished `release`") {
        return Some("Tamamlanıyor");
    }
    if t.starts_with("error") || t.contains("error:") {
        return Some("Hata");
    }
    None
}

/// Gürültülü / boş satırları günlükten ele.
pub fn should_keep_log_line(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() {
        return false;
    }
    // ANSI / progress bar kırıntıları
    if t.chars()
        .all(|c| c == '#' || c == '=' || c == '-' || c == ' ')
    {
        return false;
    }
    true
}

/// stdout+stderr’i satır satır okuyarak komut çalıştırır (TUI’ye spam yok).
///
/// `on_line` her satır için çağrılır (birleşik akış). Başarısız çıkışta `Err`
/// içinde son birleşik çıktı özeti (kırpılmış) döner.
pub fn run_command_streaming(
    program: &str,
    args: &[String],
    envs: &[(&str, &str)],
    on_line: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let mut cmd = Command::new(crate::process::resolve_program(program));
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TERM_PROGRESS_WHEN", "never");
    for (k, v) in envs {
        cmd.env(k, v);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| crate::process::spawn_error_message(program, &e))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "stdout bağlanamadı".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "stderr bağlanamadı".to_string())?;

    let (tx, rx) = mpsc::channel::<String>();
    let tx_err = tx.clone();
    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line in reader.lines().map_while(Result::ok) {
            let _ = tx_err.send(line);
        }
    });

    let mut tail: Vec<String> = Vec::new();
    while let Ok(line) = rx.recv() {
        if should_keep_log_line(&line) {
            on_line(&line);
            tail.push(line);
            if tail.len() > 40 {
                tail.remove(0);
            }
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("'{program}' beklendi: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        let detail = if tail.is_empty() {
            format!("çıkış kodu {:?}", status.code())
        } else {
            tail.join(" | ")
        };
        Err(format!(
            "'{program} {}' başarısız: {detail}",
            args.join(" ")
        ))
    }
}

/// Çalışan programın çıktısına bu sıklıkta bakılır.
const LOOK_EVERY: Duration = Duration::from_millis(40);
/// Durması istenen program bu kadar sonra zorla durdurulur.
const STOP_PATIENCE: Duration = Duration::from_secs(3);

/// Programı çalıştırır ve çıktısını satır satır verir. `stop` işaretlenirse
/// programı, başlattıklarıyla birlikte durdurur.
///
/// Çıktı boruya değil dosyaya yazılır. SSH bağlantısı kopup Nova kapanırsa
/// boruya yazan paket yöneticisi yarıda kesilirdi; paketin başlattığı bir
/// servis boruyu açık tutunca da iş hiç bitmezdi.
pub fn run_until(
    program: &str,
    args: &[String],
    envs: &[(&str, &str)],
    stop: &AtomicBool,
    on_line: &mut dyn FnMut(&str),
) -> Result<ExitStatus, String> {
    let failed = |error: std::io::Error| crate::process::spawn_error_message(program, &error);
    let mut output = Output::new().map_err(failed)?;
    let mut command = Command::new(crate::process::resolve_program(program));
    command
        .args(args)
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .stdout(output.writer().map_err(failed)?)
        .stderr(output.writer().map_err(failed)?);
    // Kendi grubunda çalışır: Nova'nın penceresinde açılan bir uygulamaya
    // basılan Ctrl+C arkadaki kurulumu durdurmaz.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().map_err(failed)?;
    let mut asked: Option<Instant> = None;
    loop {
        // Önce bitti mi diye bakılır; son satırlar kaçmaz.
        let ended = child.try_wait().map_err(failed)?;
        output.lines(ended.is_some(), on_line);
        if let Some(status) = ended {
            return Ok(status);
        }
        if stop.load(Ordering::Relaxed) {
            match asked {
                None => {
                    asked = Some(Instant::now());
                    end(&mut child, false);
                }
                Some(at) if at.elapsed() >= STOP_PATIENCE => end(&mut child, true),
                Some(_) => {}
            }
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// Kısa bir komutun çıkış kodu ve yazdıklarının tamamı. Program yoksa ya da
/// `limit` içinde bitmezse yoktur.
pub fn capture(
    program: &str,
    args: &[&str],
    envs: &[(&str, &str)],
    limit: Duration,
) -> Option<(i32, String)> {
    let mut output = Output::new().ok()?;
    let mut command = Command::new(crate::process::resolve_program(program));
    command
        .args(args)
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .stdout(output.writer().ok()?)
        .stderr(output.writer().ok()?);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().ok()?;
    let started = Instant::now();
    // Çoğu birkaç milisaniyede biter; bekleme giderek uzar.
    let mut pause = Duration::from_millis(2);
    let status = loop {
        if let Some(status) = child.try_wait().ok()? {
            break status;
        }
        if started.elapsed() >= limit {
            end(&mut child, true);
            let _ = child.wait();
            return None;
        }
        thread::sleep(pause);
        pause = (pause * 2).min(LOOK_EVERY);
    };
    output.read.read_to_end(&mut output.rest).ok()?;
    let text = String::from_utf8_lossy(&output.rest).into_owned();
    Some((status.code()?, text))
}

#[cfg(unix)]
fn end(child: &mut Child, by_force: bool) {
    use rustix::process::{kill_process_group, Pid, Signal};

    let signal = if by_force { Signal::KILL } else { Signal::TERM };
    if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(group, signal);
    }
}

#[cfg(not(unix))]
fn end(child: &mut Child, _by_force: bool) {
    let _ = child.kill();
}

/// Bir programın iki çıktısının birlikte aktığı geçici dosya.
struct Output {
    path: std::path::PathBuf,
    write: File,
    read: File,
    /// Sonu daha gelmemiş satır.
    rest: Vec<u8>,
}

impl Output {
    fn new() -> std::io::Result<Self> {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("nova-{}-{count}.log", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut options = File::options();
        // Dosya zaten varsa açılmaz: başkasının koyduğu bir bağa yazılmaz.
        options.append(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let write = options.open(&path)?;
        let read = File::open(&path)?;
        Ok(Self {
            path,
            write,
            read,
            rest: Vec::new(),
        })
    }

    fn writer(&self) -> std::io::Result<Stdio> {
        self.write.try_clone().map(Stdio::from)
    }

    /// Yeni gelen satırları verir; program bittiyse yarım kalan sonuncuyu da.
    fn lines(&mut self, ended: bool, on_line: &mut dyn FnMut(&str)) {
        // Okunamayan parça bir sonraki bakışta yeniden denenir.
        let _ = self.read.read_to_end(&mut self.rest);
        let end = match self.rest.iter().rposition(|byte| *byte == b'\n') {
            _ if ended => self.rest.len(),
            Some(last) => last + 1,
            None => return,
        };
        let text: Vec<u8> = self.rest.drain(..end).collect();
        for line in String::from_utf8_lossy(&text).lines() {
            let line = clean_line(line);
            if should_keep_log_line(&line) {
                on_line(&line);
            }
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Renk ve imleç kodları atılmış satır. Kendini baştan yazan ilerleme
/// çubuğunun son hâli kalır.
pub fn clean_line(line: &str) -> String {
    let mut text = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => skip_escape(&mut chars),
            '\t' => text.push(' '),
            '\r' => text.push(c),
            _ if c.is_control() => {}
            _ => text.push(c),
        }
    }
    let shown = text.split('\r').rfind(|part| !part.trim().is_empty());
    shown.unwrap_or_default().trim_end().to_string()
}

/// ESC'ten sonra gelen denetim dizisini atlar.
fn skip_escape(chars: &mut std::str::Chars) {
    match chars.next() {
        // Renk ve imleç: `[` … harf.
        Some('[') => {
            let _ = chars.find(|c| ('@'..='~').contains(c));
        }
        // Pencere başlığı gibi yazılar: BEL ya da ESC \ ile biter.
        Some(']' | 'P' | '_' | '^') => {
            if chars.find(|c| matches!(c, '\u{7}' | '\u{1b}')) == Some('\u{1b}') {
                chars.next();
            }
        }
        // Harf takımı: `(B`.
        Some('(' | ')') => {
            chars.next();
        }
        _ => {}
    }
}

/// İlerleme kanalına faz + satır gönderen yardımcı.
pub fn emit_line(tx: &Sender<ProgressEvent>, line: &str) {
    if let Some(phase) = classify_build_line(line) {
        let _ = tx.send(ProgressEvent::Phase(phase.to_string()));
    }
    // Derleme satırlarından kısa durum: "Compiling foo v1" → foo
    let status = summarize_build_line(line);
    if let Some(s) = status {
        let _ = tx.send(ProgressEvent::Status(s));
    }
    let _ = tx.send(ProgressEvent::Log(line.to_string()));
}

/// Uzun cargo satırını durum şeridi için kısaltır.
pub fn summarize_build_line(line: &str) -> Option<String> {
    let t = line.trim();
    if t.is_empty() {
        return None;
    }
    let mapped = [
        ("Compiling ", "Derleniyor:"),
        ("Checking ", "Denetleniyor:"),
        ("Installing ", "Kuruluyor:"),
        ("Downloading ", "İndiriliyor:"),
        ("Fetched ", "Alındı:"),
        ("Updating git repository", "Git güncelleniyor"),
    ];
    for (prefix, label) in mapped {
        if let Some(rest) = t.strip_prefix(prefix) {
            let short = rest
                .trim()
                .trim_matches('`')
                .split_whitespace()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ");
            if short.is_empty() {
                return Some(label.to_string());
            }
            return Some(format!("{label} {short}"));
        }
        if t.contains(prefix) && prefix.starts_with("Updating") {
            return Some(label.to_string());
        }
    }
    if t.chars().count() > 64 {
        Some(format!("{}…", t.chars().take(61).collect::<String>()))
    } else {
        Some(t.to_string())
    }
}

/// İlerleme olaylarını bir [`Receiver`] üzerinden tüketmek için kanal çifti.
pub fn progress_channel() -> (Sender<ProgressEvent>, Receiver<ProgressEvent>) {
    mpsc::channel()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_cargo_phases() {
        assert_eq!(
            classify_build_line("    Updating git repository `https://github.com/x`"),
            Some("Kaynak alınıyor")
        );
        assert_eq!(
            classify_build_line("   Compiling nova v0.1.0"),
            Some("Derleniyor")
        );
        assert_eq!(
            classify_build_line("    Finished `release` profile [optimized] target(s)"),
            Some("Tamamlanıyor")
        );
        assert_eq!(
            classify_build_line("  Installing /home/x/.cargo/bin/nova"),
            Some("Kuruluyor")
        );
    }

    #[test]
    fn lines_are_readable_without_colors_and_redraws() {
        assert_eq!(
            clean_line("Setting up htop (3.4.1-5) ..."),
            "Setting up htop (3.4.1-5) ..."
        );
        assert_eq!(
            clean_line("\u{1b}[1;32m   Compiling\u{1b}[0m libc"),
            "   Compiling libc"
        );
        // Aynı satırı yeniden yazan ilerleme çubuğunun son hâli kalır.
        assert_eq!(clean_line("%10\r%60\r%100 tamam\r"), "%100 tamam");
        assert_eq!(clean_line("\u{1b}]0;başlık\u{7}yazı\t\u{8}son"), "yazı son");
        assert_eq!(clean_line("\u{1b}[?25l"), "");
    }

    #[cfg(unix)]
    #[test]
    fn a_command_stops_when_asked() {
        let stop = std::sync::atomic::AtomicBool::new(false);
        let started = std::time::Instant::now();
        let args = ["-c".to_string(), "echo bir; sleep 30".to_string()];
        let mut seen = Vec::new();
        let ended = run_until("sh", &args, &[], &stop, &mut |line| {
            seen.push(line.to_string());
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        assert_eq!(seen, ["bir"]);
        assert!(!ended.unwrap().success());
        assert!(started.elapsed().as_secs() < 10);
    }

    #[cfg(unix)]
    #[test]
    fn a_short_command_is_captured_whole() {
        let ask = |script| capture("sh", &["-c", script], &[("AD", "nova")], LIMIT);
        const LIMIT: Duration = Duration::from_secs(20);
        let (code, text) = ask("echo $AD; echo; echo hata >&2; exit 3").unwrap();
        assert_eq!(
            (code, text.as_str()),
            (3, "nova\n\nhata\n"),
            "boş satır kalır"
        );
        assert_eq!(capture("nova-boyle-program-yok", &[], &[], LIMIT), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_hanging_command_is_given_up() {
        let started = std::time::Instant::now();
        let hung = capture("sleep", &["30"], &[], Duration::from_millis(60));
        assert_eq!(hung, None);
        assert!(started.elapsed().as_secs() < 10);
    }

    #[test]
    fn drops_empty_log_noise() {
        assert!(!should_keep_log_line("   "));
        assert!(should_keep_log_line("   Compiling foo"));
    }
}
