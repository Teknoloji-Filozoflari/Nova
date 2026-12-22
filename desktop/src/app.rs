//! Pencere: sekmeler, kısayollar ve terminale giden girdi.

use crate::input::{self, Mouse};
use crate::ipc::{self, OpenTab};
use crate::palette::{self, Theme};
use crate::procs;
use crate::session::{Command, Proxy, Session, Size};
use crate::view::{self, Metrics};
use alacritty_terminal::event::Event;
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use eframe::egui::{
    self, Align, Button, CentralPanel, Context, EventFilter, Frame, Id, Key, Layout, Margin, Modal,
    Modifiers, MouseWheelUnit, Panel, PointerButton, Rect, RichText, Sense, Ui, ViewportCommand,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PADDING: f32 = 6.0;
/// Onay penceresinde adı yazılan en çok iş.
const MAX_LISTED: usize = 8;
/// Bundan kısa süren araç büyük olasılıkla yalnızca bir şey yazdı; çıktısı okunabilsin.
const QUICK_EXIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Nova,
    Tool,
    Shell,
}

/// Program bitince sekme ekranda kalsın mı?
fn stays_open(kind: Kind, code: Option<i32>, ran: Duration) -> bool {
    match kind {
        Kind::Nova => code != Some(0),
        Kind::Tool => code != Some(0) || ran < QUICK_EXIT,
        Kind::Shell => false,
    }
}

/// Çalışan işler varken onay bekleyen kapatma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closing {
    Window,
    Tab(u64),
}

/// Kapatılınca yarıda kalacak işin adı; yoksa `None`.
///
/// Araç bitmediyse hep bir iştir (kaydedilmemiş dosya olabilir). Kabuk ve Nova
/// yalnızca altlarında bir süreç çalışıyorsa sayılır.
fn unfinished(kind: Kind, title: &str, children: &[String]) -> Option<String> {
    match kind {
        Kind::Tool => Some(title.to_string()),
        _ if children.is_empty() => None,
        _ => Some(format!("{title}: {}", children.join(", "))),
    }
}

struct Tab {
    id: u64,
    kind: Kind,
    title: String,
    /// Başlatılamayan programın sekmesinde oturum yerine hata durur.
    session: Result<Session, String>,
    started: Instant,
    /// Biten programın alt satırda gösterilen açıklaması.
    ended: Option<String>,
}

impl Tab {
    fn unfinished(&self) -> Option<String> {
        let session = self.session.as_ref().ok()?;
        if self.ended.is_some() {
            return None;
        }
        let children = match self.kind {
            Kind::Tool => vec![],
            _ => procs::children(session.pid()),
        };
        unfinished(self.kind, &self.title, &children)
    }
}

pub struct App {
    nova: PathBuf,
    theme: Theme,
    server: ipc::Server,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    size: Size,
    wake: Arc<dyn Fn() + Send + Sync>,
    visible: Arc<AtomicU64>,
    events_tx: Sender<(u64, Event)>,
    events: Receiver<(u64, Event)>,
    requests: Receiver<OpenTab>,
    /// Ctrl+Shift+V ile pencereden istenen yapıştırma bekleniyor.
    paste_requested: bool,
    pressed: Option<PointerButton>,
    last_cell: (usize, usize),
    selecting: bool,
    wheel: f32,
    focused: Option<(u64, bool)>,
    closing: Option<Closing>,
    /// Pencerenin kapanması onaylandı; bir daha sorulmaz.
    window_confirmed: bool,
}

impl App {
    pub fn new(ctx: &Context, nova: PathBuf) -> Result<Self, String> {
        let repaint = ctx.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || repaint.request_repaint());
        let (events_tx, events) = channel();
        let (requests_tx, requests) = channel();
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let notify = wake.clone();
        let server = ipc::Server::start(&base, move |request| {
            if !request.cwd.is_dir() {
                return Err(format!("dizin yok: '{}'", request.cwd.display()));
            }
            if !request.program.is_file() {
                return Err(format!("program yok: '{}'", request.program.display()));
            }
            requests_tx
                .send(request)
                .map_err(|_| "pencere kapanıyor".to_string())?;
            notify();
            Ok(())
        })
        .map_err(|e| format!("sekme soketi açılamadı: {e}"))?;
        let mut app = Self {
            nova,
            theme: Theme::default(),
            server,
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            size: Size {
                cols: 100,
                rows: 30,
                cell: (8, 17),
            },
            wake,
            visible: Arc::default(),
            events_tx,
            events,
            requests,
            paste_requested: false,
            pressed: None,
            last_cell: (0, 0),
            selecting: false,
            wheel: 0.0,
            focused: None,
            closing: None,
            window_confirmed: false,
        };
        app.theme.apply(ctx);
        app.open_nova();
        Ok(app)
    }

    /// Nova sekmesinin bildirdiği temayı pencerenin tamamına uygular. Nova
    /// kapanınca son tema kalır.
    fn follow_nova_theme(&mut self, ctx: &Context) {
        let theme = self
            .tabs
            .iter()
            .filter(|t| t.kind == Kind::Nova)
            .find_map(|t| Theme::announced(t.session.as_ref().ok()?.term.lock().colors()));
        if let Some(theme) = theme.filter(|t| *t != self.theme) {
            self.theme = theme;
            theme.apply(ctx);
        }
    }

    fn open_nova(&mut self) {
        if let Some(i) = self.tabs.iter().position(|t| t.kind == Kind::Nova) {
            self.active = i;
            return;
        }
        let program = self.nova.to_string_lossy().into_owned();
        self.open(Kind::Nova, "Nova".into(), Some((program, vec![])), None);
    }

    fn open_request(&mut self, request: OpenTab) {
        let title = request
            .program
            .file_name()
            .map_or_else(|| "araç".into(), |n| n.to_string_lossy().into_owned());
        let utf8 = |s: std::ffi::OsString| {
            s.into_string()
                .map_err(|s| format!("UTF-8 olmayan argüman: '{}'", s.to_string_lossy()))
        };
        let command = std::iter::once(request.program.into_os_string())
            .chain(request.args)
            .map(utf8)
            .collect::<Result<Vec<_>, _>>();
        match command {
            Ok(mut argv) => {
                let program = argv.remove(0);
                self.open(Kind::Tool, title, Some((program, argv)), Some(request.cwd));
            }
            Err(error) => self.push(Kind::Tool, title, Err(error)),
        }
    }

    fn open(
        &mut self,
        kind: Kind,
        title: String,
        program: Option<(String, Vec<String>)>,
        cwd: Option<PathBuf>,
    ) {
        let mut env = HashMap::from([
            ("TERM".to_string(), "xterm-256color".to_string()),
            ("COLORTERM".to_string(), "truecolor".to_string()),
            (
                ipc::SOCKET_ENV.to_string(),
                self.server.socket().to_string_lossy().into_owned(),
            ),
        ]);
        if let Ok(exe) = std::env::current_exe() {
            env.insert(ipc::BIN_ENV.into(), exe.to_string_lossy().into_owned());
        }
        let proxy = Proxy {
            tab: self.next_id,
            events: self.events_tx.clone(),
            visible: self.visible.clone(),
            wake: self.wake.clone(),
        };
        let session = Session::spawn(Command { program, cwd, env }, self.size, proxy)
            .map_err(|e| format!("'{title}' başlatılamadı: {e}"));
        self.push(kind, title, session);
    }

    fn push(&mut self, kind: Kind, title: String, session: Result<Session, String>) {
        let at = (self.active + 1).min(self.tabs.len());
        let ended = session
            .is_err()
            .then(|| "Enter ya da Ctrl+Shift+W ile kapat".to_string());
        self.tabs.insert(
            at,
            Tab {
                id: self.next_id,
                kind,
                title,
                session,
                started: Instant::now(),
                ended,
            },
        );
        self.next_id += 1;
        self.active = at;
    }

    fn close(&mut self, index: usize) {
        self.tabs.remove(index);
        self.active = active_after_close(self.active, index, self.tabs.len());
        self.selecting = false;
        self.pressed = None;
    }

    /// Kapatınca yarıda kalacak işler.
    fn unfinished(&self, closing: Closing) -> Vec<String> {
        self.tabs
            .iter()
            .filter(|t| closing == Closing::Window || closing == Closing::Tab(t.id))
            .filter_map(Tab::unfinished)
            .collect()
    }

    /// Sekmeyi kapatır; yarıda kalacak iş varsa önce sorar.
    fn request_close(&mut self, index: usize) {
        let closing = Closing::Tab(self.tabs[index].id);
        if self.unfinished(closing).is_empty() {
            self.close(index);
        } else {
            self.closing = Some(closing);
        }
    }

    fn confirm_close(&mut self, ctx: &Context, closing: Closing) {
        self.closing = None;
        match closing {
            Closing::Window => {
                self.window_confirmed = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Closing::Tab(id) => {
                if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
                    self.close(index);
                }
            }
        }
    }

    /// Kapatma onayı penceresi. Açıkken tuşlar terminale gitmez.
    fn close_dialog(&mut self, ctx: &Context, closing: Closing) {
        let jobs = self.unfinished(closing);
        // Beklerken biten iş için sormaya devam etme.
        if jobs.is_empty() {
            self.confirm_close(ctx, closing);
            return;
        }
        let what = match closing {
            Closing::Window => "Pencereyi",
            Closing::Tab(_) => "Sekmeyi",
        };
        let (mut confirm, mut cancel) =
            ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        let frame = Frame::popup(&ctx.global_style())
            .fill(self.theme.header())
            .inner_margin(Margin::same(14));
        Modal::new(Id::unique("close"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.heading(format!("{what} kapatmak istiyor musun?"));
                ui.add_space(6.0);
                ui.label("Şunlar hâlâ çalışıyor ve sonlandırılacak:");
                for job in jobs.iter().take(MAX_LISTED) {
                    ui.label(RichText::new(format!("• {job}")).monospace());
                }
                if jobs.len() > MAX_LISTED {
                    ui.label(format!("… ve {} tane daha", jobs.len() - MAX_LISTED));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    confirm |= ui.button("Kapat (Enter)").clicked();
                    cancel |= ui.button("Vazgeç (Esc)").clicked();
                });
            });
        if cancel {
            self.closing = None;
        } else if confirm {
            self.confirm_close(ctx, closing);
        }
    }

    fn handle_events(&mut self, ctx: &Context) {
        while let Ok((id, event)) = self.events.try_recv() {
            let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
                continue;
            };
            if let Event::ChildExit(status) = event {
                self.child_exited(index, status);
                continue;
            }
            let tab = &mut self.tabs[index];
            let Ok(session) = &tab.session else { continue };
            match event {
                Event::PtyWrite(text) => session.write(text),
                Event::ColorRequest(i, format) => {
                    let term = session.term.lock();
                    let color = self.theme.in_tab(term.colors()).indexed(i, term.colors());
                    drop(term);
                    session.write(format(palette::to_rgb(color)));
                }
                Event::TextAreaSizeRequest(format) => {
                    session.write(format(session.size().window()));
                }
                // Pano yalnızca yazılır; motor okuma isteklerini varsayılan olarak yanıtlamaz.
                Event::ClipboardStore(_, text) => ctx.copy_text(text),
                Event::Title(title) if tab.kind == Kind::Shell && !title.trim().is_empty() => {
                    tab.title = title;
                }
                _ => {}
            }
        }
    }

    fn child_exited(&mut self, index: usize, status: ExitStatus) {
        let tab = &mut self.tabs[index];
        if stays_open(tab.kind, status.code(), tab.started.elapsed()) {
            let result = match status.code() {
                Some(0) => "bitti".to_string(),
                Some(code) => format!("hata koduyla bitti ({code})"),
                None => "bir sinyalle sonlandırıldı".to_string(),
            };
            tab.ended = Some(format!(
                "{} {result} — Enter ya da Ctrl+Shift+W ile kapat",
                tab.title
            ));
        } else {
            self.close(index);
        }
    }

    fn tab_bar(&mut self, ui: &mut Ui) {
        let mut close = None;
        let theme = self.theme;
        let muted = theme.muted();
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            for (i, tab) in self.tabs.iter().enumerate() {
                let active = i == self.active;
                let color = if active { theme.foreground } else { muted };
                let fill = if active {
                    theme.background
                } else {
                    theme.header()
                };
                let mut title: String = tab.title.chars().take(24).collect();
                if tab.kind == Kind::Nova {
                    title.insert_str(0, "◆ ");
                }
                Frame::new()
                    .fill(fill)
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        let label =
                            Button::new(RichText::new(title).monospace().color(color)).frame(false);
                        if ui.add(label).clicked() {
                            self.active = i;
                        }
                        let x = Button::new(RichText::new("×").color(muted)).frame(false);
                        if ui.add(x).on_hover_text("Kapat (Ctrl+Shift+W)").clicked() {
                            close = Some(i);
                        }
                    });
            }
            let plus = Button::new(RichText::new("+").color(muted)).frame(false);
            if ui
                .add(plus)
                .on_hover_text("Yeni kabuk sekmesi (Ctrl+Shift+T)")
                .clicked()
            {
                self.open(Kind::Shell, "kabuk".into(), None, home());
            }
            if !self.tabs.iter().any(|t| t.kind == Kind::Nova)
                && ui
                    .add(Button::new(RichText::new("◆ Nova").monospace().color(muted)).frame(false))
                    .on_hover_text("Nova'yı aç (Ctrl+Shift+N)")
                    .clicked()
            {
                self.open_nova();
            }
        });
        if let Some(i) = close {
            self.request_close(i);
        }
    }

    /// Pencere kısayolu ise uygular ve `true` döner.
    fn shortcut(&mut self, ctx: &Context, key: Key, m: Modifiers) -> bool {
        let count = self.tabs.len();
        if m.ctrl && key == Key::Tab {
            let step = if m.shift { count - 1 } else { 1 };
            self.active = (self.active + step) % count;
            return true;
        }
        // Yakınlaştırmayı egui yapar; aynı tuş programa da gitmesin.
        if m.ctrl && matches!(key, Key::Plus | Key::Equals | Key::Minus | Key::Num0) {
            return true;
        }
        if m.shift && !m.ctrl && matches!(key, Key::PageUp | Key::PageDown) {
            if let Some(session) = self.session() {
                let mut term = session.term.lock();
                if !term.mode().contains(TermMode::ALT_SCREEN) {
                    term.scroll_display(if key == Key::PageUp {
                        Scroll::PageUp
                    } else {
                        Scroll::PageDown
                    });
                    return true;
                }
            }
            return false;
        }
        if m.shift && !m.ctrl && key == Key::Insert {
            self.request_paste(ctx);
            return true;
        }
        if !(m.ctrl && m.shift) {
            return false;
        }
        match key {
            Key::T => self.open(Kind::Shell, "kabuk".into(), None, home()),
            Key::N => self.open_nova(),
            Key::W => self.request_close(self.active),
            Key::C => self.copy_selection(ctx),
            Key::V => self.request_paste(ctx),
            _ => return false,
        }
        true
    }

    fn request_paste(&mut self, ctx: &Context) {
        self.paste_requested = true;
        ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
    }

    fn copy_selection(&self, ctx: &Context) {
        if let Some(text) = self
            .session()
            .and_then(|s| s.term.lock().selection_to_string())
        {
            ctx.copy_text(text);
        }
    }

    fn session(&self) -> Option<&Session> {
        self.tabs.get(self.active)?.session.as_ref().ok()
    }

    /// Yazılan veriyi gönderir; görünüm en alta iner ve seçim kalkar.
    fn type_bytes(&self, bytes: Vec<u8>) {
        if let Some(session) = self.session() {
            let mut term = session.term.lock();
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
            drop(term);
            session.write(bytes);
        }
    }

    fn mode(&self) -> TermMode {
        self.session()
            .map_or(TermMode::NONE, |s| *s.term.lock().mode())
    }

    fn handle_input(&mut self, ctx: &Context, area: Rect, metrics: Metrics, hovered: bool) {
        let (events, modifiers) = ctx.input(|i| (i.events.clone(), i.modifiers));
        for event in events {
            // Onay penceresi tuş ve fareyi alır; onu açan olaydan sonrakiler de öyle.
            if self.tabs.is_empty() || self.closing.is_some() {
                return;
            }
            let ended = self.tabs[self.active].ended.is_some();
            match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    self.paste_requested = false;
                    if self.shortcut(ctx, key, modifiers) {
                    } else if ended {
                        if key == Key::Enter {
                            self.close(self.active);
                        }
                    } else if let Some(bytes) = input::key(key, modifiers, self.mode()) {
                        self.type_bytes(bytes);
                    }
                }
                _ if ended => {}
                egui::Event::Text(text) => self.type_bytes(input::text(&text, modifiers.alt)),
                // egui Ctrl+C/X/V'yi pano olayına çevirir; terminalde bunlar denetim baytıdır.
                egui::Event::Copy => self.type_bytes(vec![0x03]),
                egui::Event::Cut => self.type_bytes(vec![0x18]),
                egui::Event::Paste(text) => {
                    if std::mem::take(&mut self.paste_requested) {
                        self.type_bytes(input::paste(&text, self.mode()));
                    } else {
                        self.type_bytes(vec![0x16]);
                    }
                }
                // Panoda resim varken Ctrl+V: resmi programın kendisi okuyabilir.
                egui::Event::PasteImage(_) if !self.paste_requested => {
                    self.type_bytes(vec![0x16]);
                }
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                } if !pressed || (hovered && area.contains(pos)) => {
                    let at = metrics.cell_at(area, pos, self.size);
                    self.mouse_button(button, pressed, at, modifiers);
                }
                egui::Event::PointerMoved(pos) if hovered || self.pressed.is_some() => {
                    self.mouse_moved(metrics.cell_at(area, pos, self.size), modifiers);
                }
                egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } if hovered && !modifiers.ctrl => {
                    let lines = match unit {
                        MouseWheelUnit::Point => delta.y / (metrics.cell.y * 3.0),
                        MouseWheelUnit::Line => delta.y,
                        MouseWheelUnit::Page => delta.y * 10.0,
                    };
                    self.scroll(lines, modifiers);
                }
                _ => {}
            }
        }
    }

    fn mouse_button(
        &mut self,
        button: PointerButton,
        pressed: bool,
        (col, row, side): (usize, usize, alacritty_terminal::index::Side),
        m: Modifiers,
    ) {
        // Bırakma, basma bu terminalde başlamadıysa bizim değildir.
        if !pressed && self.pressed != Some(button) {
            return;
        }
        self.pressed = pressed.then_some(button);
        self.last_cell = (col, row);
        let was_selecting = self.selecting;
        self.selecting = false;
        let Some(session) = self.session() else {
            return;
        };
        let mode = *session.term.lock().mode();
        // Shift, fareyi kullanan uygulamada bile metin seçmeye yarar.
        if mode.intersects(TermMode::MOUSE_MODE) && !m.shift && !was_selecting {
            let code = button_code(button);
            let event = code.map(|b| {
                if pressed {
                    Mouse::Press(b)
                } else {
                    Mouse::Release(b)
                }
            });
            if let Some(bytes) = event.and_then(|e| input::mouse(e, col, row, m, mode)) {
                session.write(bytes);
            }
            return;
        }
        if button == PointerButton::Primary && pressed {
            let mut term = session.term.lock();
            let point = view::grid_point(col, row, term.grid().display_offset());
            term.selection = Some(Selection::new(SelectionType::Simple, point, side));
            drop(term);
            self.selecting = true;
        }
    }

    fn mouse_moved(
        &mut self,
        (col, row, side): (usize, usize, alacritty_terminal::index::Side),
        m: Modifiers,
    ) {
        let same_cell = self.last_cell == (col, row);
        self.last_cell = (col, row);
        let Some(session) = self.session() else {
            return;
        };
        let mut term = session.term.lock();
        if self.selecting {
            let point = view::grid_point(col, row, term.grid().display_offset());
            if let Some(selection) = &mut term.selection {
                selection.update(point, side);
            }
        } else if !same_cell {
            let button = self.pressed.and_then(button_code);
            let bytes = input::mouse(Mouse::Move(button), col, row, m, *term.mode());
            drop(term);
            session.write(bytes.unwrap_or_default());
        }
    }

    fn scroll(&mut self, lines: f32, m: Modifiers) {
        self.wheel += lines;
        let steps = self.wheel.trunc();
        self.wheel -= steps;
        let count = steps.abs() as usize;
        let up = steps > 0.0;
        let (col, row) = self.last_cell;
        let Some(session) = self.session() else {
            return;
        };
        let mut term = session.term.lock();
        let mode = *term.mode();
        let bytes = if mode.intersects(TermMode::MOUSE_MODE) && !m.shift {
            let event = if up { Mouse::WheelUp } else { Mouse::WheelDown };
            input::mouse(event, col, row, m, mode).map(|b| b.repeat(count))
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            let key = if up { Key::ArrowUp } else { Key::ArrowDown };
            input::key(key, Modifiers::NONE, mode).map(|b| b.repeat(count * 3))
        } else {
            term.scroll_display(Scroll::Delta(steps as i32 * 3));
            None
        };
        drop(term);
        session.write(bytes.unwrap_or_default());
    }

    /// İsteyen programa odak değişimini bildirir.
    fn report_focus(&mut self, window_focused: bool) {
        let now = self.tabs.get(self.active).map(|t| (t.id, window_focused));
        if now == self.focused {
            return;
        }
        for (state, seq) in [
            (self.focused.map(|(id, _)| (id, false)), "\x1b[O"),
            (now.filter(|(_, f)| *f), "\x1b[I"),
        ] {
            let Some((id, _)) = state else { continue };
            let session = self.tabs.iter().find(|t| t.id == id);
            if let Some(Ok(session)) = session.map(|t| &t.session) {
                if session.term.lock().mode().contains(TermMode::FOCUS_IN_OUT) {
                    session.write(seq);
                }
            }
        }
        self.focused = now;
    }

    fn terminal(&mut self, ui: &mut Ui) {
        if let Some(ended) = self.tabs.get(self.active).and_then(|t| t.ended.clone()) {
            Panel::bottom("ended")
                .frame(Frame::new().fill(self.theme.header()).inner_margin(6))
                .show(ui, |ui| {
                    ui.label(RichText::new(ended).color(self.theme.accent));
                });
        }
        let ctx = ui.ctx().clone();
        let metrics = Metrics::new(&ctx);
        let outer = ui.available_rect_before_wrap();
        let area = outer.shrink(PADDING);
        self.size = metrics.size(area);

        // Odak hep terminalde kalır; yoksa Tab ve oklar düğmeler arasında gezinirdi.
        let id = Id::unique("terminal");
        let response = ui.interact(outer, id, Sense::click_and_drag());
        response.request_focus();
        ctx.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                id,
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            );
        });
        self.handle_input(&ctx, area, metrics, response.contains_pointer());

        let focused = ctx.input(|i| i.focused);
        self.report_focus(focused);
        // Izgara okunmadan önce yazılır: arada gelen çıktı yeni bir çizim ister.
        if let Some(tab) = self.tabs.get(self.active) {
            self.visible.store(tab.id, Ordering::SeqCst);
        }
        let size = self.size;
        let painter = ui.painter_at(outer);
        painter.rect_filled(outer, 0.0, self.theme.background);
        match self.tabs.get_mut(self.active).map(|t| &mut t.session) {
            Some(Ok(session)) => {
                session.resize(size);
                view::paint(&painter, area, metrics, &self.theme, session, focused);
            }
            Some(Err(error)) => {
                painter.text(
                    area.min,
                    egui::Align2::LEFT_TOP,
                    error,
                    egui::FontId::monospace(14.0),
                    self.theme.foreground,
                );
            }
            None => {}
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        while let Ok(request) = self.requests.try_recv() {
            self.open_request(request);
        }
        self.follow_nova_theme(ctx);
        self.handle_events(ctx);
        if self.tabs.is_empty() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if ctx.input(|i| i.viewport().close_requested())
            && !self.window_confirmed
            && !self.unfinished(Closing::Window).is_empty()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.closing = Some(Closing::Window);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        Panel::top("tabs")
            .frame(Frame::new().fill(self.theme.header()))
            .show(ui, |ui| self.tab_bar(ui));
        // Onayı açan tuş (ör. Enter) aynı karede onaylamasın diye durum önceden okunur.
        let closing = self.closing;
        CentralPanel::no_frame().show(ui, |ui| self.terminal(ui));
        if let Some(closing) = closing {
            self.close_dialog(ui.ctx(), closing);
        }
        // Yeni açılan onay ve biten son sekme bir sonraki karede işlenir.
        if self.tabs.is_empty() || self.closing != closing {
            ui.ctx().request_repaint();
        }
    }
}

fn button_code(button: PointerButton) -> Option<u8> {
    match button {
        PointerButton::Primary => Some(0),
        PointerButton::Middle => Some(1),
        PointerButton::Secondary => Some(2),
        _ => None,
    }
}

/// `closed` kapandıktan sonra etkin sekme; `left` kalan sekme sayısıdır.
fn active_after_close(active: usize, closed: usize, left: usize) -> usize {
    let active = if closed <= active {
        // Etkin sekme kapanınca soldakine, yani aracı açan sekmeye dönülür.
        active.saturating_sub(1)
    } else {
        active
    };
    active.min(left.saturating_sub(1))
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_tool_stays_only_when_there_is_something_to_read() {
        let (quick, long) = (Duration::from_millis(50), Duration::from_secs(60));
        assert!(!stays_open(Kind::Tool, Some(0), long));
        assert!(stays_open(Kind::Tool, Some(0), quick));
        assert!(stays_open(Kind::Tool, Some(1), long));
        assert!(stays_open(Kind::Tool, None, long));
        assert!(!stays_open(Kind::Nova, Some(0), quick));
        assert!(stays_open(Kind::Nova, Some(101), quick));
        assert!(!stays_open(Kind::Shell, Some(130), quick));
    }

    #[test]
    fn only_work_that_would_be_lost_is_asked_about() {
        let children = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(unfinished(Kind::Tool, "vim", &[]), Some("vim".into()));
        assert_eq!(unfinished(Kind::Shell, "kabuk", &[]), None);
        assert_eq!(unfinished(Kind::Nova, "Nova", &[]), None);
        assert_eq!(
            unfinished(Kind::Nova, "Nova", &children(&["pacman"])),
            Some("Nova: pacman".into())
        );
        assert_eq!(
            unfinished(Kind::Shell, "kabuk", &children(&["make", "sleep"])),
            Some("kabuk: make, sleep".into())
        );
    }

    #[test]
    fn closing_a_tab_keeps_or_returns_to_the_right_one() {
        assert_eq!(active_after_close(1, 1, 2), 0, "aracı açan sekmeye dön");
        assert_eq!(active_after_close(2, 0, 2), 1, "aynı sekmede kal");
        assert_eq!(active_after_close(0, 2, 2), 0, "aynı sekmede kal");
        assert_eq!(active_after_close(0, 0, 2), 0);
        assert_eq!(active_after_close(0, 0, 0), 0);
    }
}
