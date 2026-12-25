//! Kendi aracını ekleme.
//!
//! Komut terminale yazıldığı gibi yazılır; adı, açıklaması ve klasörü
//! istenirse değiştirilir. Komut kabuktan geçmez; [`crate::command_line`] onu
//! programına ve argümanlarına ayırır.

use super::{Action, App, Block, Page, PageId, Row, Tone};
use crate::app::form::{ToolForm, ValidTool};
use crate::app::state::without_dots;
use crate::command_line::{join, split};
use crate::config::LaunchKind;
use crate::content;
use crate::content::settings::Ask;
use crate::detection::{resolve, InstalledStatus};
use crate::i18n::Msg;
use std::path::{absolute, is_separator, Path, PathBuf};

/// Yazılana uyan programlardan en çok bu kadarı listelenir.
const SHOWN: usize = 40;

/// Kendi aracını eklemenin bir adımı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Own {
    /// Eklenecek komut bu.
    Command(String),
    Name(String),
    Note(String),
    /// `None` ev klasörü.
    Folder(Option<PathBuf>),
    Add,
}

/// Listeye eklenmekte olan araç.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    program: String,
    args: Vec<String>,
    pub(super) name: String,
    note: String,
    /// `None`: uygulamaların genel klasörü.
    folder: Option<PathBuf>,
}

/// Programın terminalde yazılan adı.
fn name_of(program: &Path) -> &str {
    let name = match cfg!(windows) {
        true => program.file_stem(),
        false => program.file_name(),
    };
    name.and_then(|name| name.to_str()).unwrap_or_default()
}

fn line_of(program: &str, args: &[String]) -> String {
    join(std::iter::once(program).chain(args.iter().map(String::as_str)))
}

impl App {
    /// Sayfanın sorusuna yazılan yanıt.
    pub(super) fn answer(&self) -> &str {
        match self.nav.current().asks() {
            true => self.nav.query.trim(),
            false => "",
        }
    }

    fn programs(&self) -> &[PathBuf] {
        self.programs.get_or_init(self.world.programs)
    }

    pub(super) fn add_tool_page(&self) -> Page {
        let mut page = Page::new(self.path_of(&PageId::AddTool), self.say(Msg::AddAsk))
            .subtitle(self.say(Msg::AddHow));
        let words = match split(self.answer()) {
            Ok(words) => words,
            Err(sign) => {
                let text = self.say_with(Msg::AddSign, &[("sign", &sign.to_string())]);
                page.text = vec![Block::Para(text, Tone::Warn)];
                return page;
            }
        };
        if words.iter().any(String::is_empty) {
            let text = self.say_with(Msg::AddSign, &[("sign", "''")]);
            page.text = vec![Block::Para(text, Tone::Warn)];
            return page;
        }
        let Some((program, args)) = words.split_first() else {
            self.add_own_programs(&mut page);
            return page;
        };
        if program.contains(is_separator) {
            if let (InstalledStatus::Installed, Some(path)) = resolve(program) {
                // Araç başka bir klasörde açılacak; göreli yol orada bulunmaz.
                let full =
                    absolute(&path).map_or_else(|_| path.clone(), |full| without_dots(&full));
                let program = match program.starts_with('~') {
                    true => program.clone(),
                    false => full.display().to_string(),
                };
                page.row(self.program_row(&program, args, &full));
            }
        } else if args.is_empty() {
            let start = program.to_lowercase();
            let fits = |path: &&PathBuf| name_of(path).to_lowercase().starts_with(&start);
            for path in self.programs().iter().filter(fits).take(SHOWN) {
                page.row(self.program_row(name_of(path), &[], path));
            }
        } else if let Some(path) = self.programs().iter().find(|p| name_of(p) == *program) {
            page.row(self.program_row(program, args, path));
        }
        if page.items.is_empty() {
            self.add_help_for(&mut page, program);
        }
        page
    }

    /// Daha bir şey yazılmadı: kullanıcının kurduğu, listede olmayan programlar.
    fn add_own_programs(&self, page: &mut Page) {
        let own = self.programs().iter().filter(|path| self.is_own(path));
        let new = own.filter(|path| self.listed(name_of(path), &[]).is_none());
        let mut new = new.take(SHOWN).peekable();
        if new.peek().is_some() {
            page.heading(self.say(Msg::AddYours));
        }
        new.for_each(|path| page.row(self.program_row(name_of(path), &[], path)));
    }

    /// Yazılan program burada yok: nedenini ve nereden kurulacağını söyler.
    fn add_help_for(&self, page: &mut Page, program: &str) {
        let store = self.store.entries().iter();
        for entry in store.filter(|entry| entry.executable == program).take(3) {
            page.row(self.store_row(entry));
        }
        let key = match (program.contains(is_separator), page.items.is_empty()) {
            (true, _) => Msg::AddNoFile,
            (false, false) => Msg::AddMissing,
            (false, true) => Msg::AddUnknown,
        };
        let text = self.say_with(key, &[("name", program)]);
        page.text = vec![Block::Para(text, Tone::Warn)];
        if page.items.is_empty() {
            let guide = self.guide_for(program).and_then(|id| self.command(id));
            guide
                .into_iter()
                .for_each(|command| page.row(self.command_row(command)));
        }
    }

    /// Kullanıcının kendi kurduğu program mı, sistemle gelen mi?
    fn is_own(&self, program: &Path) -> bool {
        let folders = [
            self.home_dir.as_path(),
            "/usr/local".as_ref(),
            "/opt".as_ref(),
        ];
        folders.iter().any(|folder| program.starts_with(folder))
    }

    /// Aynı komut listede varsa kimliği.
    fn listed(&self, program: &str, args: &[String]) -> Option<String> {
        let apps = self.my_apps();
        let app = apps
            .iter()
            .find(|app| app.executable() == program && app.args() == args)?;
        Some(app.id().into())
    }

    fn program_row(&self, program: &str, args: &[String], path: &Path) -> Row {
        let command = line_of(program, args);
        if let Some(id) = self.listed(program, args) {
            return Row::new(command, Action::Open(PageId::App(id))).note(self.say(Msg::AddListed));
        }
        Row::new(command.clone(), Action::Own(Own::Command(command)))
            .note(self.short_path(path))
            .verb(Msg::PageKeySelect)
    }

    pub(super) fn own_tool_page(&self) -> Page {
        let Some(draft) = &self.draft else {
            return Page::default();
        };
        let mut page = Page::new(self.path_of(&PageId::OwnTool), "");
        page.reading = true;
        page.text = vec![
            Block::Title(draft.name.clone()),
            self.fact(
                Msg::FactCommand,
                &line_of(&draft.program, &draft.args),
                Tone::Code,
            ),
            Block::Gap,
            Block::Para(self.say(Msg::OwnHow).into(), Tone::Text),
        ];
        let add = Action::Own(Own::Add);
        page.row(Row::new(self.say(Msg::OwnAdd), add).verb(Msg::PageKeySave));
        let note = match draft.note.as_str() {
            "" => self.say(Msg::OwnNoNote),
            note => note,
        };
        let folder = self.short_path(&self.draft_folder());
        for (title, now, question) in [
            (Msg::OwnName, draft.name.clone(), PageId::OwnName),
            (Msg::OwnNote, note.into(), PageId::OwnNote),
            (Msg::OwnFolder, folder, PageId::OwnFolder),
        ] {
            let row = Row::new(self.say(title), Action::Open(question));
            page.row(row.note(now).verb(Msg::PageKeyChange));
        }
        page
    }

    pub(super) fn own_name_page(&self) -> Page {
        let mut page = Page::new(self.path_of(&PageId::OwnName), self.say(Msg::OwnNameAsk))
            .subtitle(self.say(Msg::AskHow));
        let name = self.answer();
        if !name.is_empty() {
            let save = Action::Own(Own::Name(name.into()));
            page.row(Row::new(name, save).verb(Msg::PageKeySave));
        }
        page
    }

    pub(super) fn own_note_page(&self) -> Page {
        let mut page = Page::new(self.path_of(&PageId::OwnNote), self.say(Msg::OwnNoteAsk))
            .subtitle(self.say(Msg::OwnNoteHow));
        let note = self.answer();
        let title = match note {
            "" => self.say(Msg::OwnNoteEmpty),
            note => note,
        };
        let save = Action::Own(Own::Note(note.into()));
        page.row(Row::new(title, save).verb(Msg::PageKeySave));
        page
    }

    /// Sorunun şimdiki yanıtı; sayfası onu yazılmış olarak açar.
    pub(super) fn known_answer(&self, question: &PageId) -> String {
        let draft = self.draft.as_ref();
        match question {
            PageId::OwnName => draft.map(|draft| draft.name.clone()),
            PageId::OwnNote => draft.map(|draft| draft.note.clone()),
            PageId::OwnFolder => Some(self.list_with(&self.draft_folder())),
            PageId::NovaFolder => Some(self.list_with(&self.start_folder())),
            // Yazılan ad düzeltilmek istenir; öbürleri listeden seçilir.
            PageId::Answer(id) => {
                let task = content::settings().task(id);
                let answer = task.and_then(|task| self.task_answer(task));
                let typed = answer.filter(|(ask, _)| matches!(ask, Ask::User | Ask::Name));
                typed.map(|(_, answer)| answer.to_string())
            }
            _ => None,
        }
        .unwrap_or_default()
    }

    /// Eklenen aracın açılacağı klasör.
    pub(super) fn draft_folder(&self) -> PathBuf {
        let own = self.draft.as_ref().and_then(|draft| draft.folder.clone());
        own.unwrap_or_else(|| self.start_folder())
    }

    pub(super) fn change_draft(&mut self, own: Own) {
        match own {
            Own::Command(command) => {
                let mut words = split(&command).unwrap_or_default().into_iter();
                let Some(program) = words.next() else {
                    return;
                };
                let args: Vec<String> = words.collect();
                self.draft = Some(Draft {
                    name: line_of(name_of(program.as_ref()), &args),
                    program,
                    args,
                    note: String::new(),
                    folder: None,
                });
                self.nav.open(PageId::OwnTool);
            }
            Own::Name(name) => self.set_draft(PageId::OwnName, |draft| draft.name = name),
            Own::Note(note) => self.set_draft(PageId::OwnNote, |draft| draft.note = note),
            Own::Folder(folder) => {
                let folder = folder.unwrap_or_else(|| self.home_dir.clone());
                let folder = (folder != self.start_folder()).then_some(folder);
                self.set_draft(PageId::OwnFolder, |draft| draft.folder = folder);
            }
            Own::Add => self.add_draft(),
        }
    }

    fn set_draft(&mut self, question: PageId, set: impl FnOnce(&mut Draft)) {
        if let Some(draft) = &mut self.draft {
            set(draft);
        }
        self.answered(&question);
    }

    /// Yanıtlanan sorunun sayfasını kapatır.
    pub(super) fn answered(&mut self, question: &PageId) {
        if self.nav.current() == question {
            self.nav.back();
        }
    }

    /// Aracı kaydeder ve listede gösterir.
    fn add_draft(&mut self) {
        let Some(draft) = self.draft.clone() else {
            return;
        };
        let args: Vec<String> = draft.args.iter().map(|arg| self.full_path(arg)).collect();
        let folder = draft.folder.map(|folder| folder.display().to_string());
        let tool = ValidTool {
            name: draft.name,
            description: draft.note,
            category: ToolForm::default().category().into(),
            executable: draft.program,
            launch_kind: match args.is_empty() {
                true => LaunchKind::Interactive,
                false => LaunchKind::CustomCommand,
            },
            args,
            working_dir: folder.unwrap_or_default(),
        };
        match self.store_new_tool(&tool) {
            Ok(id) => {
                self.draft = None;
                self.nav.home();
                self.nav.open(PageId::Apps);
                let page = Action::Open(PageId::App(id));
                self.select_row(|row| row.info.as_ref() == Some(&page));
                self.tell_tool_added();
            }
            Err(_) => self.report_unsaved(),
        }
    }
}
