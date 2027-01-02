//! Sayfa görünümünde tuş ve fare.

use super::{Action, App, Deed, Folders, Mark, Own, PageId, Row};
use crate::app::work::Goal;
use crate::clipboard::Copied;
use crate::i18n::{Language, Msg};
use crate::ui::pages::{hit, Hit, NARROW_BELOW};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use std::time::Duration;

/// PgUp ve PgDn listede bu kadar satır gezer.
const PAGE_ROWS: isize = 10;
/// PgUp ve PgDn metni bu kadar satır kaydırır.
const PAGE_LINES: isize = 5;
/// İş başlatan satır önceki basıştan en az bu kadar sonra çalışır: basılı
/// tutulan Enter ya da çift tık, yeni açılan sayfada kurulum başlatmaz.
const SETTLE: Duration = Duration::from_millis(350);
/// İletinin ekranda kaldığı süre. Hatalar bir tuşa basılana kadar durur.
const NOTICE_FOR: Duration = Duration::from_secs(6);
/// Yazı bitince geri tuşu bu kadar bekler: basılı tutarak silen kişi
/// sayfadan çıkmaz.
const ERASED: Duration = Duration::from_millis(500);
/// Yazı satırının en uzunu. En uzun SSH anahtarı buna sığar.
const LONGEST: usize = 8192;

impl App {
    /// Sayfa görünümünde bir tuş.
    pub fn handle_page_key(&mut self, key: KeyEvent) {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        // Windows'ta AltGr ile yazılan harf Ctrl+Alt olarak gelir.
        let shortcut = control != key.modifiers.contains(KeyModifiers::ALT);
        self.status_message.clear();
        if key.code != KeyCode::Esc {
            self.esc_quit_armed = false;
        }
        match key.code {
            KeyCode::Char('c') if shortcut && control => self.quit_pages(),
            KeyCode::Char('u') if shortcut && control => self.nav.search(String::new()),
            KeyCode::Char('w') if shortcut && control => {
                let kept = without_last_word(&self.nav.query);
                self.nav.search(kept);
            }
            KeyCode::Char(_) if shortcut => {}
            KeyCode::Up => self.move_row(-1),
            KeyCode::Down => self.move_row(1),
            KeyCode::PageUp => self.move_page(-1),
            KeyCode::PageDown => self.move_page(1),
            KeyCode::Home => self.move_row(isize::MIN),
            KeyCode::End => self.move_row(isize::MAX),
            KeyCode::Enter => self.activate_row(),
            KeyCode::Right => {
                if let Some(action) = self.selected_page_row().and_then(|row| row.onward()) {
                    self.run_action(action);
                }
            }
            KeyCode::Esc => self.page_esc(),
            KeyCode::Left if self.nav.query.is_empty() => {
                self.nav.back();
            }
            KeyCode::Left => self.folder_up(),
            KeyCode::Backspace => self.erase(),
            KeyCode::Char('?') if self.nav.query.is_empty() && !self.nav.current().asks() => {
                if self.nav.current() != &PageId::Help {
                    self.nav.open(PageId::Help);
                }
            }
            KeyCode::Char(c) if !(c.is_whitespace() && self.nav.query.is_empty()) => {
                let query = format!("{}{c}", self.nav.query);
                self.nav.search(query);
            }
            _ => {}
        }
        self.leave_exercise();
    }

    /// Yapıştırılan, yazılanın sonuna eklenir. Satır sonları boşluk olur;
    /// hiçbir satır açılmaz.
    pub(in crate::app) fn paste_on_page(&mut self, text: &str) {
        self.status_message.clear();
        self.esc_quit_armed = false;
        let typed = self.nav.query.clone();
        let plain = text.chars().map(|c| if c.is_control() { ' ' } else { c });
        let new = plain.skip_while(|c| typed.is_empty() && c.is_whitespace());
        let query = typed.chars().chain(new).take(LONGEST).collect();
        self.nav.search(query);
    }

    /// Son harfi siler; yazı yoksa geri döner.
    fn erase(&mut self) {
        let now = (self.now)();
        let mut query = self.nav.query.clone();
        if query.pop().is_some() {
            self.nav.search(query);
        } else if self
            .nav
            .erased
            .is_none_or(|at| now.saturating_duration_since(at) >= ERASED)
        {
            self.nav.erased = None;
            self.nav.back();
            return;
        }
        self.nav.erased = Some(now);
    }

    /// Sayfa görünümünde fare: tıklanan satır açılır, tekerlek gezdirir.
    pub(in crate::app) fn handle_page_mouse(&mut self, mouse: MouseEvent) {
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => self.click_page(mouse.column, mouse.row),
            MouseEventKind::ScrollUp => self.wheel(-1),
            MouseEventKind::ScrollDown => self.wheel(1),
            _ => {}
        }
        self.leave_exercise();
    }

    fn click_page(&mut self, x: u16, y: u16) {
        let Some((width, height)) = self.terminal_size else {
            return;
        };
        let target = hit(self, Rect::new(0, 0, width, height), x, y);
        if target.is_none() {
            return;
        }
        self.status_message.clear();
        self.esc_quit_armed = false;
        match target {
            Some(Hit::System) if self.nav.current() != &PageId::System => {
                self.nav.open(PageId::System);
            }
            // Soldaki listenin satırı: oraya dönülür ve satır açılır.
            Some(Hit::Parent(row)) => {
                let Some(parent) = self.nav.parent_list().cloned() else {
                    return;
                };
                self.nav.back_to(&parent);
                let page = self.page();
                self.nav.select(row, &page.rows());
                self.go_onward();
            }
            // Önizlenen liste açılır, satırı yalnızca seçilir.
            Some(Hit::Next(row)) => {
                self.go_onward();
                let page = self.page();
                self.nav.select(row, &page.rows());
            }
            Some(Hit::Row(row)) => {
                let page = self.page();
                let rows = page.rows();
                // Dar pencerede not satırda görünmez; ilk dokunuş açıklamayı
                // gösterir, ikincisi açar.
                let opens = width >= NARROW_BELOW || self.nav.cursor(&rows) == row;
                self.nav.select(row, &rows);
                if opens {
                    self.activate_row();
                }
            }
            _ => {}
        }
    }

    /// Tekerlek uçlarda durur; ok tuşu gibi başa sarmaz.
    fn wheel(&mut self, delta: isize) {
        if self.scroll_text(delta) {
            return;
        }
        let page = self.page();
        let rows = page.rows();
        let to = self.nav.cursor(&rows).saturating_add_signed(delta);
        self.nav.select(to.min(rows.len().saturating_sub(1)), &rows);
    }

    fn move_row(&mut self, delta: isize) {
        let page = self.page();
        self.nav.move_by(delta, &page.rows());
    }

    fn move_page(&mut self, direction: isize) {
        if !self.scroll_text(direction * PAGE_LINES) {
            self.move_row(direction * PAGE_ROWS);
        }
    }

    /// Ekrana sığmayan metin varsa kaydırır.
    fn scroll_text(&mut self, delta: isize) -> bool {
        let max = self.nav.scroll_max.get();
        self.nav.scroll = self
            .nav
            .scroll
            .min(max)
            .saturating_add_signed(delta)
            .min(max);
        max > 0
    }

    fn selected_page_row(&self) -> Option<Row> {
        let page = self.page();
        let rows = page.rows();
        rows.get(self.nav.cursor(&rows)).map(|row| (*row).clone())
    }

    /// Seçili satır bir sayfa açıyorsa açar.
    fn go_onward(&mut self) {
        let row = self.selected_page_row();
        if let Some(Action::Open(page)) = row.map(|row| row.action) {
            self.open_page(page);
        }
    }

    /// Seçili satırın eylemini yapar.
    fn activate_row(&mut self) {
        let calm = self.settled();
        let Some(row) = self.selected_page_row() else {
            return;
        };
        if calm || !row.action.starts_work() {
            self.run_action(row.action);
        }
    }

    /// `change` sayfanın satırlarını değiştirirse, tam o sırada basılan Enter
    /// daha görülmemiş bir işi başlatmaz.
    pub(in crate::app) fn change_rows(&mut self, change: impl FnOnce(&mut Self)) {
        let actions = |app: &Self| -> Vec<Action> {
            let page = app.page();
            page.rows().iter().map(|row| row.action.clone()).collect()
        };
        let before = actions(self);
        change(self);
        if actions(self) != before {
            self.nav.pressed = Some((self.now)());
        }
    }

    /// Önceki basıştan bu yana yeterince zaman geçti mi?
    pub(in crate::app) fn settled(&mut self) -> bool {
        let now = (self.now)();
        let calm = self
            .nav
            .pressed
            .is_none_or(|at| now.saturating_duration_since(at) >= SETTLE);
        self.nav.pressed = Some(now);
        calm
    }

    /// Esc her seferinde tek şeyi geri alır: tek türe daraltma, arama, sayfa,
    /// başka sistem. Hiçbiri yoksa çıkışı sorar. Soru soran sayfada yazılanla
    /// birlikte sayfadan çıkar.
    fn page_esc(&mut self) {
        if self.nav.group.is_some() {
            self.nav.show_group(None);
        } else if !self.nav.query.is_empty() && !self.nav.current().asks() {
            self.nav.search(String::new());
        } else if self.picked.is_some() && self.nav.current() == &PageId::Commands {
            self.quit_pages();
        } else if self.nav.back() {
        } else if self.is_foreign() {
            self.nav.viewing = None;
            self.notice(self.say(Msg::PageBackHere));
        } else if self.esc_quit_armed {
            self.quit_pages();
        } else {
            self.esc_quit_armed = true;
            self.notice(self.say(Msg::PageQuitHint));
        }
    }

    /// Satırın eylemini yapar.
    pub fn run_action(&mut self, action: Action) {
        match action {
            Action::Open(page) => self.open_page(page),
            Action::Home => self.nav.home(),
            Action::Back => {
                self.nav.back();
            }
            Action::List => self.nav.back_to_list(),
            Action::Copy(lines) => self.copy_lines(&lines),
            Action::Launch { id, way } => self.open_app(&id, way),
            Action::Pin(id) => self.toggle_pin(&id),
            Action::LookForUpdates => self.look_for_updates(),
            Action::Start { goal, ids } => self.start_work(goal, &ids),
            Action::Switch(id) => self.switch_starter(&id),
            Action::StartupSettings => self.open_startup_settings(),
            Action::Visit(site) => self.visit(&site),
            Action::Stop => self.stop_work(),
            Action::Skip(id) => self.skip_step(&id),
            Action::Unskip(id) => self.unskip_step(&id),
            Action::Step(id) => self.go_to_step(id),
            Action::AsRoot => self.open_as_root(),
            Action::Practice(id) => self.start_exercise(&id),
            Action::Exercise(deed) => self.do_exercise(deed),
            Action::Drill(deed) => self.do_drill(deed),
            Action::ToggleSheet(id) => self.toggle_sheet_row(&id),
            Action::SaveSheet { pdf } => self.save_sheet(pdf),
            Action::SaveReport => self.save_report(),
            Action::AppList(deed) => self.do_with_list(deed),
            Action::KnowNews => self.know_news(),
            Action::Set(setting) => self.apply_setting(setting),
            Action::View(system) => self.view_system(system),
            Action::RenewLists => self.renew_lists(),
            Action::LookForNova => self.look_for_nova(),
            Action::UpdateNova => self.update_nova(),
            Action::OldView => self.show_old_view(),
            Action::Own(own) => self.change_draft(own),
            Action::Answer { task, value } => self.give_answer(task, value),
            Action::Type(text) => self.nav.search(text),
            Action::MakeFolder { id, way, folder } => self.make_folder(&id, way, &folder),
            Action::Forget(id) => self.forget_tool(&id),
            Action::ShowGroup(kind) => self.nav.show_group(Some(kind)),
        }
    }

    /// Sayfayı açar; açılırken bir kez bakılacak şeylere bakar.
    fn open_page(&mut self, page: PageId) {
        if let PageId::Confirm { goal, ids } = &page {
            self.also_removed.clear();
            if *goal == Goal::Remove {
                self.look_for_dependents(ids);
            }
        }
        if page == PageId::Updates && self.updates.is_none() {
            self.look_for_updates();
        }
        if page == PageId::MoveApps {
            self.look_for_lists();
        }
        if page == PageId::NovaUpdate && self.fetch.nova.is_none() {
            self.look_for_nova();
        }
        if page.asks() {
            // Bu arada yeni bir program kurulmuş, klasör açılmış olabilir.
            self.programs.take();
            self.folders = Folders::default();
        }
        match &page {
            PageId::Drill(id) => self.open_drill(id),
            PageId::Setting(id) => self.forget_answer(id),
            PageId::Answer(id) => self.read_choices(id),
            _ => {}
        }
        let answer = self.known_answer(&page);
        self.nav.open(page);
        self.nav.search(answer);
        // Seçenek sayfası geçerli olan seçenekte açılır.
        if matches!(
            self.nav.current(),
            PageId::NovaTheme
                | PageId::NovaLanguage
                | PageId::NovaTerminal
                | PageId::NovaFolder
                | PageId::OwnFolder
        ) {
            self.select_row(|row| row.mark == Some(Mark::Done));
        }
        self.look_at_work();
    }

    /// Koşula uyan ilk satırı seçer.
    pub(in crate::app) fn select_row(&mut self, wanted: impl Fn(&Row) -> bool) {
        let page = self.page();
        let rows = page.rows();
        if let Some(at) = rows.iter().position(|row| wanted(row)) {
            self.nav.select(at, &rows);
        }
    }

    /// Komutlar'da açılır; kopyalanacak olan, Nova'yı açan kabuğun satırına
    /// yazılmak üzere alınır.
    pub fn pick_a_command(&mut self) {
        self.picked = Some(None);
        self.nav.open(PageId::Commands);
    }

    /// Satırda Enter'ın ne yaptığı.
    pub(crate) fn verb_of(&self, row: &Row) -> &'static str {
        self.copied_or_put(row.verb)
    }

    /// "Kopyalar" diyen yazı; kabuktan açıldıysa "satıra yazar" olanı.
    pub(super) fn copied_or_put(&self, words: Msg) -> &'static str {
        self.say(match words {
            Msg::PageKeyCopy if self.picked.is_some() => Msg::PageKeyPut,
            Msg::CmdExamples if self.picked.is_some() => Msg::CmdExamplesPut,
            Msg::CmdJobCommands if self.picked.is_some() => Msg::CmdJobCommandsPut,
            words => words,
        })
    }

    fn copy_lines(&mut self, lines: &[String]) {
        let Some((first, more)) = lines.split_first() else {
            return;
        };
        if self.picked.is_some() {
            self.picked = Some(Some(lines.join("\n")));
            return self.quit_pages();
        }
        let key = match (self.copier)(&lines.join("\n")) {
            Copied::Sent => Msg::PageCopySent,
            Copied::Sure if more.is_empty() => Msg::PageCopied,
            Copied::Sure => Msg::PageCopiedMore,
        };
        let more = more.len().to_string();
        self.notice(self.say_with(key, &[("text", first), ("n", &more)]));
    }

    /// Alt satırda kısa bir ileti gösterir.
    pub fn notice(&mut self, text: impl Into<String>) {
        self.status_message = text.into();
    }

    /// Her karede: ölçümleri tazeler, süresi dolan iletiyi siler, durumların
    /// yazdığı sayfaya gelindiyse makineye bakar.
    pub(in crate::app) fn page_tick(&mut self) {
        let now = (self.now)();
        self.meter.tick(now);
        if self.setup.page.as_ref() != Some(self.nav.current()) {
            let page = self.nav.current().clone();
            if page.shows_the_machine() {
                self.look_around();
            }
            self.note_first_look();
            if page.shows_programs() {
                self.look_for_programs();
            }
            if page == PageId::Startup {
                self.look_at_startup();
            }
            if let PageId::App(id) = &page {
                self.look_at_held(id);
            }
            self.setup.page = Some(page);
        }
        if self.nav.searching() {
            self.look_for_programs();
        }
        let message = &self.status_message;
        if message.is_empty() || Language::is_error_message(message) {
            self.nav.shown = None;
            return;
        }
        match &self.nav.shown {
            Some((shown, since)) if shown == message => {
                if now.saturating_duration_since(*since) >= NOTICE_FOR {
                    self.status_message.clear();
                    self.nav.shown = None;
                    // Ekrandan kalkan çıkış sorusu da geçersizdir.
                    self.esc_quit_armed = false;
                }
            }
            _ => self.nav.shown = Some((message.clone(), now)),
        }
    }
}

impl Action {
    /// Program çalıştıran ya da bir şeyi değiştiren eylem mi?
    fn starts_work(&self) -> bool {
        match self {
            Self::Launch { .. }
            | Self::Start { .. }
            | Self::Switch(_)
            | Self::StartupSettings
            | Self::Visit(_)
            | Self::Stop
            | Self::Skip(_)
            | Self::Unskip(_)
            | Self::AsRoot
            | Self::UpdateNova
            | Self::OldView
            | Self::Exercise(Deed::Shell)
            | Self::Drill(Deed::Shell | Deed::Reset)
            | Self::Own(Own::Add)
            | Self::Answer { .. }
            | Self::MakeFolder { .. }
            | Self::Forget(_) => true,
            Self::Open(_)
            | Self::Step(_)
            | Self::Home
            | Self::Back
            | Self::List
            | Self::Copy(_)
            | Self::Pin(_)
            | Self::LookForUpdates
            | Self::Practice(_)
            | Self::ToggleSheet(_)
            | Self::SaveSheet { .. }
            | Self::AppList(_)
            | Self::SaveReport
            | Self::KnowNews
            | Self::Set(_)
            | Self::View(_)
            | Self::RenewLists
            | Self::LookForNova
            | Self::Exercise(_)
            | Self::Drill(_)
            | Self::Own(_)
            | Self::Type(_)
            | Self::ShowGroup(_) => false,
        }
    }
}

fn without_last_word(text: &str) -> String {
    let trimmed = text.trim_end();
    let end = trimmed
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(at, c)| at + c.len_utf8());
    trimmed[..end].to_string()
}
