//! Klasör seçme ve olmayan klasörü oluşturma.
//!
//! Enter klasörü seçer, sağ ok içine girer, sol ok bir üste çıkar. Yol
//! yazılarak da bulunur: "/srv/w" yazınca "/srv" içindekiler süzülür.

use super::{Action, App, Block, Mark, Own, Page, PageId, Row, Setting, Tone};
use crate::app::state::without_dots;
use crate::catalog::{CatalogEntry, WorkingDirectory};
use crate::detection::InstalledStatus;
use crate::i18n::Msg;
use crate::machine::System;
use crate::search::normalize;
use std::cell::RefCell;
use std::path::{is_separator, Path, PathBuf, MAIN_SEPARATOR};

/// Listelenen klasör sayısı; daha çoğu yazılarak süzülür.
const SHOWN: usize = 200;

/// Son bakılan klasörün içindekiler. Sayfa her çizimde yeniden kurulur; diske
/// her seferinde bakılmaz.
#[derive(Debug, Default)]
pub struct Folders(RefCell<Option<(PathBuf, Vec<String>)>>);

impl Folders {
    fn inside(&self, folder: &Path) -> Vec<String> {
        let mut seen = self.0.borrow_mut();
        match &*seen {
            Some((last, names)) if last == folder => names.clone(),
            _ => {
                let names = folders_in(folder);
                *seen = Some((folder.into(), names.clone()));
                names
            }
        }
    }
}

/// Klasörün içindeki klasörlerin adları. Okunamayan klasör boş sayılır.
fn folders_in(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .filter(|entry| {
            let kind = entry.file_type();
            kind.is_ok_and(|kind| kind.is_dir() || (kind.is_symlink() && entry.path().is_dir()))
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_by_cached_key(|name| normalize(name));
    names
}

impl App {
    /// Uygulamaların genel klasörünün seçildiği sayfa.
    pub(super) fn nova_folder_page(&self) -> Page {
        let title = self.say(Msg::FolderAsk);
        let now = self.start_folder();
        self.folder_page(&PageId::NovaFolder, title, &now, |folder| {
            Action::Set(Setting::Folder(folder))
        })
    }

    /// Eklenen aracın klasörünün seçildiği sayfa.
    pub(super) fn own_folder_page(&self) -> Page {
        let Some(draft) = &self.draft else {
            return Page::default();
        };
        let title = self.say_with(Msg::OwnFolderAsk, &[("name", &draft.name)]);
        let now = self.draft_folder();
        self.folder_page(&PageId::OwnFolder, title, &now, |folder| {
            Action::Own(Own::Folder(folder))
        })
    }

    /// Klasör listesi; `now` seçili olan. `choose` ev klasörünü `None` alır.
    fn folder_page(
        &self,
        id: &PageId,
        title: impl Into<String>,
        now: &Path,
        choose: impl Fn(Option<PathBuf>) -> Action,
    ) -> Page {
        let example = match self.machine.system {
            System::Windows => "D:\\",
            System::MacOs => "/Users/Shared",
            System::Android => "/sdcard",
            _ => "/srv",
        };
        let mut page = Page::new(self.path_of(id), title)
            .subtitle(self.say_with(Msg::FolderHow, &[("path", example)]));
        let row = |folder: PathBuf| {
            let chosen = folder == now;
            let name = self.short_path(&folder);
            let folder = (folder != self.home_dir).then_some(folder);
            Row::new(name, choose(folder))
                .mark(chosen.then_some(Mark::Done))
                .verb(Msg::PageKeySelect)
        };
        let (folder, start) = self.typed_folder();
        if start.is_empty() && folder.is_dir() {
            page.row(row(folder.clone()));
        }
        let hidden = start.starts_with('.');
        let start = normalize(&start);
        let names = self.folders.inside(&folder);
        let fits =
            |name: &&String| name.starts_with('.') == hidden && normalize(name).starts_with(&start);
        for name in names.iter().filter(fits).take(SHOWN) {
            let inside = folder.join(name);
            let typed = self.typed_as(&inside);
            page.row(row(inside).info(Action::Type(typed)));
        }
        if page.items.is_empty() {
            let none = self.say(Msg::FolderNone);
            page.text = vec![Block::Para(none.into(), Tone::Warn)];
        }
        page
    }

    /// Klasörü ayrıca seçilmemiş uygulamaların açıldığı yer.
    pub(super) fn start_folder(&self) -> PathBuf {
        let chosen = self.state.file.prefs.default_working_dir.as_ref();
        chosen.map_or_else(|| self.home_dir.clone(), PathBuf::from)
    }

    /// Seçilen klasör artık yoksa ev klasörüne döner; kullanıcıya söylenecek.
    pub(in crate::app) fn forget_missing_folder(&mut self) -> Option<String> {
        let folder = self.start_folder();
        if folder == self.home_dir || folder.is_dir() {
            return None;
        }
        self.state.file.prefs.default_working_dir = None;
        Some(self.say_with(Msg::FolderGone, &[("path", &self.short_path(&folder))]))
    }

    /// Yazılandan, içine bakılacak klasör ve aranan adın başı.
    fn typed_folder(&self) -> (PathBuf, String) {
        let typed = match self.answer() {
            "~" => "",
            typed => typed,
        };
        let name = typed.rfind(is_separator).map_or(0, |at| at + 1);
        let (folder, start) = typed.split_at(name);
        let folder = self.home_dir.join(self.full_path(folder));
        (without_dots(&folder), start.into())
    }

    /// Baştaki `~` yerine ev klasörü; kabuğun yaptığı gibi.
    pub(super) fn full_path(&self, typed: &str) -> String {
        match typed.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with(is_separator) => {
                let inside = rest.trim_start_matches(is_separator);
                let path = match inside.is_empty() {
                    true => self.home_dir.clone(),
                    false => self.home_dir.join(inside),
                };
                path.display().to_string()
            }
            _ => typed.into(),
        }
    }

    /// Klasörü komşularıyla gösteren liste için yazılacak yol. Ev klasörü ve
    /// içindekiler boş yazıda da görünür.
    pub(super) fn list_with(&self, folder: &Path) -> String {
        match folder.parent() {
            Some(above) if folder != self.home_dir && above.is_dir() => self.list_of(above),
            _ => String::new(),
        }
    }

    /// Klasörün kendisini ve içindekileri gösteren liste için yazılacak yol.
    fn list_of(&self, folder: &Path) -> String {
        match folder == self.home_dir {
            true => String::new(),
            false => self.typed_as(folder),
        }
    }

    /// Klasörün içine bakmak için yazılacak yol.
    fn typed_as(&self, folder: &Path) -> String {
        let mut path = self.short_path(folder);
        if !path.ends_with(is_separator) {
            path.push(MAIN_SEPARATOR);
        }
        path
    }

    /// Bir üst klasöre çıkar ve çıkılanı seçili bırakır. Klasör seçilen bir
    /// sayfada değilsek ya da üstü yoksa bir şey yapmaz.
    pub(super) fn folder_up(&mut self) {
        if !matches!(self.nav.current(), PageId::NovaFolder | PageId::OwnFolder) {
            return;
        }
        let (folder, _) = self.typed_folder();
        let Some(above) = folder.parent() else {
            return;
        };
        self.nav.search(self.list_of(above));
        let left = Action::Type(self.typed_as(&folder));
        self.select_row(|row| row.info.as_ref() == Some(&left));
    }

    /// Ev klasörü `~` olarak yazılan yol.
    pub(super) fn short_path(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home_dir) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
            Ok(rest) => format!("~{MAIN_SEPARATOR}{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }

    /// Uygulamanın açılacağı ama artık olmayan klasör.
    pub(in crate::app) fn missing_folder(&self, tool: &CatalogEntry) -> Option<PathBuf> {
        let folder = match &tool.working_directory {
            WorkingDirectory::Custom(own) => own.clone(),
            WorkingDirectory::Project(own) => {
                let active = self.state.active_project.as_ref();
                active.unwrap_or(own).clone()
            }
            WorkingDirectory::Current | WorkingDirectory::Home => self.start_folder(),
        };
        (tool.status == InstalledStatus::Installed && !folder.exists()).then_some(folder)
    }

    pub(super) fn no_folder_page(&self, id: &str, way: Option<usize>, folder: &Path) -> Page {
        let Some(tool) = self.openable(id) else {
            return Page::default();
        };
        let path = self.short_path(folder);
        let title = self.say_with(Msg::NoFolderTitle, &[("path", &path)]);
        let mut page = Page::new(self.path_above(), title)
            .subtitle(self.say_with(Msg::NoFolderText, &[("name", &tool.name)]));
        let make = Action::MakeFolder {
            id: id.into(),
            way,
            folder: folder.into(),
        };
        page.row(Row::new(self.say(Msg::NoFolderMake), make));
        page.row(Row::new(self.say(Msg::WorkCancel), Action::Back).verb(Msg::PageKeyGo));
        page
    }

    /// Klasörü oluşturur ve uygulamayı orada açar.
    pub(super) fn make_folder(&mut self, id: &str, way: Option<usize>, folder: &Path) {
        if let Err(error) = std::fs::create_dir_all(folder) {
            let (path, why) = (self.short_path(folder), error.to_string());
            let values = [("path", path.as_str()), ("why", &why)];
            return self.report(&self.say_with(Msg::NoFolderFailed, &values));
        }
        self.nav.back();
        self.open_app(id, way);
    }
}
