//! Bir sekmedeki program: sözde terminal (PTY) + Alacritty'nin terminal motoru.

use crate::pty::Pty;
use crate::view;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::tty;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, Sender, SyncSender};
use std::sync::{Arc, Weak};

/// Son çizilen görüntü; yeni çıktının çizim gerektirip gerektirmediğine buna göre
/// karar verilir.
#[derive(Default)]
struct Painted {
    signature: AtomicU64,
    /// Çizim istendi ama henüz yapılmadı; o çizim yeni çıktıyı da kapsar.
    pending: AtomicBool,
}

/// Terminal olaylarını sekme numarasıyla pencereye taşır.
#[derive(Clone)]
pub struct Proxy {
    pub tab: u64,
    pub events: Sender<(u64, Event)>,
    /// Ekranda görünen sekmenin numarası.
    pub visible: Arc<AtomicU64>,
    /// Pencereyi yeniden çizdirir.
    pub wake: Arc<dyn Fn() + Send + Sync>,
}

/// Terminal motorunun olay alıcısı.
#[derive(Clone)]
pub struct Listener {
    proxy: Proxy,
    painted: Arc<Painted>,
    output: SyncSender<()>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        // `Wakeup` yalnızca "program bir şey yazdı" demektir ve terminal
        // kilitliyken gelir; görüntü değişti mi diye izleyici bakar.
        if matches!(event, Event::Wakeup) {
            let visible = self.proxy.visible.load(Ordering::SeqCst) == self.proxy.tab;
            if visible && !self.painted.pending.load(Ordering::SeqCst) {
                let _ = self.output.try_send(());
            }
            return;
        }
        let _ = self.proxy.events.send((self.proxy.tab, event));
        (self.proxy.wake)();
    }
}

/// Çıktı görüntüyü değiştirdiyse pencereyi uyandırır. Pencerenin çizimi pahalıdır;
/// birçok program (Nova dahil) boştayken bile etkisiz diziler yazar.
fn watch(
    output: Receiver<()>,
    term: Weak<FairMutex<Term<Listener>>>,
    painted: Arc<Painted>,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    while output.recv().is_ok() {
        let Some(term) = term.upgrade() else { return };
        let now = view::signature(&*term.lock());
        if now != painted.signature.load(Ordering::SeqCst)
            && !painted.pending.swap(true, Ordering::SeqCst)
        {
            wake();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
    /// Hücre boyutu (piksel); yalnızca soran programlara bildirilir.
    pub cell: (u16, u16),
}

impl Size {
    pub fn window(self) -> WindowSize {
        WindowSize {
            num_cols: self.cols as u16,
            num_lines: self.rows as u16,
            cell_width: self.cell.0,
            cell_height: self.cell.1,
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

pub struct Command {
    /// `None` → kullanıcının varsayılan kabuğu.
    pub program: Option<(String, Vec<String>)>,
    pub cwd: Option<PathBuf>,
    pub env: HashMap<String, String>,
}

pub struct Session {
    pub term: Arc<FairMutex<Term<Listener>>>,
    painted: Arc<Painted>,
    pty: EventLoopSender,
    pid: u32,
    size: Size,
}

impl Session {
    pub fn spawn(command: Command, size: Size, proxy: Proxy) -> Result<Self, String> {
        let options = tty::Options {
            shell: command
                .program
                .map(|(program, args)| tty::Shell::new(program, args)),
            working_directory: command.cwd,
            drain_on_exit: true,
            env: command.env,
        };
        let pty = Pty::new(&options, size.window(), proxy.tab).map_err(|e| e.to_string())?;
        let pid = pty.pid();
        let painted = Arc::new(Painted::default());
        let wake = proxy.wake.clone();
        let (output, watched) = sync_channel(1);
        let listener = Listener {
            proxy,
            painted: painted.clone(),
            output,
        };
        let term = Term::new(Config::default(), &size, listener.clone());
        let term = Arc::new(FairMutex::new(term));
        let (weak, state) = (Arc::downgrade(&term), painted.clone());
        std::thread::Builder::new()
            .name("nova-desktop-redraw".into())
            .spawn(move || watch(watched, weak, state, wake))
            .map_err(|e| format!("çizim izleyicisi başlatılamadı: {e}"))?;
        let event_loop = EventLoop::new(term.clone(), listener, pty, true, false)
            .map_err(|e| format!("terminal döngüsü kurulamadı: {e}"))?;
        let pty = event_loop.channel();
        event_loop.spawn();
        Ok(Self {
            term,
            painted,
            pty,
            pid,
            size,
        })
    }

    /// Çizim için kilitler ve çizilecek görüntüyü kaydeder.
    pub fn lock_for_paint(&self) -> impl std::ops::Deref<Target = Term<Listener>> + '_ {
        // Önce işaret kalkar: bundan sonra gelen çıktı yeni bir çizim ister, önce
        // geleni ise aşağıdaki kilit zaten kapsar.
        self.painted.pending.store(false, Ordering::SeqCst);
        let term = self.term.lock();
        let signature = view::signature(&*term);
        self.painted.signature.store(signature, Ordering::SeqCst);
        term
    }

    /// Sekmede çalışan programın süreç numarası.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn write(&self, bytes: impl Into<Vec<u8>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
            let _ = self.pty.send(Msg::Input(bytes.into()));
        }
    }

    pub fn resize(&mut self, size: Size) {
        if size != self.size {
            self.size = size;
            let _ = self.pty.send(Msg::Resize(size.window()));
            self.term.lock().resize(size);
        }
    }

    pub fn size(&self) -> Size {
        self.size
    }
}

impl Drop for Session {
    /// Döngü bitince PTY kapanır ve program SIGHUP alır.
    fn drop(&mut self) {
        let _ = self.pty.send(Msg::Shutdown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver};
    use std::time::{Duration, Instant};

    const SIZE: Size = Size {
        cols: 40,
        rows: 10,
        cell: (8, 16),
    };

    fn sh(script: &str) -> (Session, Receiver<(u64, Event)>) {
        let (events, rx) = channel();
        let proxy = Proxy {
            tab: 7,
            events,
            visible: Arc::new(AtomicU64::new(7)),
            wake: Arc::new(|| {}),
        };
        let command = Command {
            program: Some(("/bin/sh".into(), vec!["-c".into(), script.into()])),
            cwd: Some("/".into()),
            env: HashMap::from([("NOVA_TEST".into(), "değer".into())]),
        };
        (Session::spawn(command, SIZE, proxy).unwrap(), rx)
    }

    fn screen(session: &Session) -> String {
        let term = session.term.lock();
        term.grid().display_iter().map(|c| c.cell.c).collect()
    }

    fn wait_for(session: &Session, text: &str) {
        let start = Instant::now();
        while !screen(session).contains(text) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "'{text}' görünmedi: {}",
                screen(session)
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn exit_code(rx: &Receiver<(u64, Event)>) -> Option<i32> {
        loop {
            match rx
                .recv_timeout(Duration::from_secs(10))
                .expect("çıkış olayı")
            {
                (7, Event::ChildExit(status)) => return status.code(),
                _ => continue,
            }
        }
    }

    #[test]
    fn output_environment_directory_and_exit_code_arrive() {
        let (session, rx) = sh("echo \"$NOVA_TEST $(pwd)|\"; exit 3");
        assert_eq!(exit_code(&rx), Some(3));
        wait_for(&session, "değer /|");
    }

    /// Betiği çalıştırır; pencerenin kaç kez uyandırıldığını da sayar.
    fn counted(script: &str) -> (Session, Arc<AtomicU64>, Arc<AtomicU64>) {
        let wakes = Arc::new(AtomicU64::new(0));
        let visible = Arc::new(AtomicU64::new(7));
        let counter = wakes.clone();
        let proxy = Proxy {
            tab: 7,
            events: channel().0,
            visible: visible.clone(),
            wake: Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
        };
        let command = Command {
            program: Some(("/bin/sh".into(), vec!["-c".into(), script.into()])),
            cwd: None,
            env: HashMap::new(),
        };
        let session = Session::spawn(command, SIZE, proxy).unwrap();
        (session, wakes, visible)
    }

    /// Betiğin yazdığı işaret dosyasını bekler ve izleyiciye pay bırakır.
    fn wait_for_file(path: &std::path::Path) {
        let start = Instant::now();
        while !path.exists() {
            assert!(start.elapsed() < Duration::from_secs(10), "{path:?} yok");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::remove_file(path).unwrap();
        std::thread::sleep(Duration::from_millis(150));
    }

    #[test]
    fn only_a_visible_change_redraws_the_window() {
        let mark = std::env::temp_dir().join(format!("nova-desktop-draw-{}", std::process::id()));
        let step = format!("touch '{}'; read x", mark.display());
        let (session, wakes, visible) = counted(&format!(
            "stty -echo; printf '\\033[?25lbir'; {step}; \
             for i in 1 2 3 4 5; do printf '\\033[0m\\033[?25l'; sleep 0.02; done; {step}; \
             printf iki; {step}; \
             printf uc; {step}"
        ));
        wait_for_file(&mark);
        drop(session.lock_for_paint());
        wakes.store(0, Ordering::SeqCst);

        session.write(*b"\r");
        wait_for_file(&mark);
        assert_eq!(
            wakes.load(Ordering::SeqCst),
            0,
            "etkisiz yazım çizdirmemeli"
        );

        session.write(*b"\r");
        wait_for_file(&mark);
        assert_eq!(wakes.load(Ordering::SeqCst), 1, "yeni metin çizilmeli");

        drop(session.lock_for_paint());
        visible.store(8, Ordering::SeqCst);
        session.write(*b"\r");
        wait_for_file(&mark);
        assert_eq!(
            wakes.load(Ordering::SeqCst),
            1,
            "arkadaki sekme çizdirmemeli"
        );
        wait_for(&session, "birikiuc");
    }

    #[test]
    fn typed_input_reaches_the_program() {
        let (session, rx) = sh("read x; echo \"<$x>\"");
        session.write("ığüş\r".as_bytes());
        wait_for(&session, "<ığüş>");
        assert_eq!(exit_code(&rx), Some(0));
    }

    #[test]
    fn the_last_output_survives_when_the_screen_is_busy_at_exit() {
        let (session, rx) = sh("read x; echo son satır");
        {
            // Çizim ekranı tutarken program yazıp biter.
            let _busy = session.term.lock();
            session.write(*b"\r");
            std::thread::sleep(Duration::from_millis(300));
        }
        wait_for(&session, "son satır");
        assert_eq!(exit_code(&rx), Some(0));
    }

    #[test]
    fn the_program_sees_a_resize() {
        let (mut session, _rx) = sh("read x; stty size");
        session.resize(Size {
            cols: 61,
            rows: 17,
            ..SIZE
        });
        session.write(*b"\r");
        wait_for(&session, "17 61");
    }

    #[test]
    fn closing_the_tab_ends_the_program() {
        let marker = std::env::temp_dir().join(format!("nova-desktop-hup-{}", std::process::id()));
        let (session, _rx) = sh(&format!(
            "trap 'touch {}; exit' HUP; echo hazır; while :; do sleep 0.05; done",
            marker.display()
        ));
        wait_for(&session, "hazır");
        drop(session);
        let start = Instant::now();
        while !marker.exists() {
            assert!(start.elapsed() < Duration::from_secs(10), "SIGHUP gelmedi");
            std::thread::sleep(Duration::from_millis(10));
        }
        std::fs::remove_file(marker).unwrap();
    }
}
