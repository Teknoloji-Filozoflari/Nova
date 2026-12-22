//! Bir sekmedeki program: sözde terminal (PTY) + Alacritty'nin terminal motoru.

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::tty;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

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

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        // `Wakeup` yalnızca "içerik değişti" demektir. Çizim güncel ızgarayı okur,
        // arkadaki sekmenin değişmesi de pencereyi boş yere çizdirmesin.
        if matches!(event, Event::Wakeup) {
            if self.visible.load(Ordering::Relaxed) == self.tab {
                (self.wake)();
            }
            return;
        }
        let _ = self.events.send((self.tab, event));
        (self.wake)();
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
    pub term: Arc<FairMutex<Term<Proxy>>>,
    pty: EventLoopSender,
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
        let pty = tty::new(&options, size.window(), proxy.tab).map_err(|e| e.to_string())?;
        let term = Term::new(Config::default(), &size, proxy.clone());
        let term = Arc::new(FairMutex::new(term));
        let event_loop = EventLoop::new(term.clone(), proxy, pty, true, false)
            .map_err(|e| format!("terminal döngüsü kurulamadı: {e}"))?;
        let pty = event_loop.channel();
        event_loop.spawn();
        Ok(Self { term, pty, size })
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

    #[test]
    fn only_the_visible_tab_redraws_the_window_on_output() {
        let (events, rx) = channel();
        let wakes = Arc::new(AtomicU64::new(0));
        let counter = wakes.clone();
        let proxy = Proxy {
            tab: 7,
            events,
            visible: Arc::new(AtomicU64::new(8)),
            wake: Arc::new(move || {
                counter.fetch_add(1, Ordering::Relaxed);
            }),
        };
        proxy.send_event(Event::Wakeup);
        assert_eq!(wakes.load(Ordering::Relaxed), 0);
        proxy.send_event(Event::Exit);
        assert_eq!(
            wakes.load(Ordering::Relaxed),
            1,
            "olaylar her zaman işlenir"
        );
        assert_eq!(rx.try_iter().count(), 1);
        proxy.visible.store(7, Ordering::Relaxed);
        proxy.send_event(Event::Wakeup);
        assert_eq!(wakes.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn typed_input_reaches_the_program() {
        let (session, rx) = sh("read x; echo \"<$x>\"");
        session.write("ığüş\r".as_bytes());
        wait_for(&session, "<ığüş>");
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
