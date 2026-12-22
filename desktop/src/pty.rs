//! Alacritty'nin PTY'si; kapanan programın son çıktısını kaybetmeyen okumayla.
//!
//! Linux'ta program bitince PTY'den okumak `EIO` verir. Terminal motoru o sırada
//! ekran kilitliyse (çiziliyorsa) okuyup henüz işlemediği baytları bu hatada atar.
//! `WouldBlock` alınca ise önce elindekini işler. Bitiş zaten ayrı bir olayla
//! (`ChildExit`) geldiği için hatayı gizlemek bir şey kaybettirmez.

use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{self, ChildEvent, EventedPty, EventedReadWrite};
use polling::{Event, PollMode, Poller};
use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::sync::Arc;

/// `errno.h`'deki `EIO`; Unix'lerin hepsinde aynıdır.
const EIO: i32 = 5;

pub struct Reader(File);

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf).map_err(|e| match e.raw_os_error() {
            Some(EIO) => ErrorKind::WouldBlock.into(),
            _ => e,
        })
    }
}

pub struct Pty {
    inner: tty::Pty,
    reader: Reader,
}

impl Pty {
    pub fn new(options: &tty::Options, size: WindowSize, tab: u64) -> io::Result<Self> {
        let inner = tty::new(options, size, tab)?;
        let reader = Reader(inner.file().try_clone()?);
        Ok(Self { inner, reader })
    }

    pub fn pid(&self) -> u32 {
        self.inner.child().id()
    }
}

impl EventedReadWrite for Pty {
    type Reader = Reader;
    type Writer = File;

    unsafe fn register(
        &mut self,
        poll: &Arc<Poller>,
        interest: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        // SAFETY: koşul aynen çağırana aittir; kaynaklar `inner` ile birlikte yaşar.
        unsafe { self.inner.register(poll, interest, mode) }
    }

    fn reregister(
        &mut self,
        poll: &Arc<Poller>,
        interest: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        self.inner.reregister(poll, interest, mode)
    }

    fn deregister(&mut self, poll: &Arc<Poller>) -> io::Result<()> {
        self.inner.deregister(poll)
    }

    fn reader(&mut self) -> &mut Reader {
        &mut self.reader
    }

    fn writer(&mut self) -> &mut File {
        self.inner.writer()
    }
}

impl EventedPty for Pty {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.inner.next_child_event()
    }
}

impl OnResize for Pty {
    fn on_resize(&mut self, size: WindowSize) {
        self.inner.on_resize(size);
    }
}
