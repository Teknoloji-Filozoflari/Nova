//! Uygulama listeni taşı: kurulu uygulamalar dosyaya yazılır, yeni makinede
//! eksikler tek onayla kurulur.

use super::nav::PageId;
use super::{Action, Block, Item, ListDeed, Page, Row, Tone};
use crate::app::learn::today_utc;
use crate::app::work::Goal;
use crate::app::App;
use crate::config::transfer::{self, AppList};
use crate::desktop;
use crate::i18n::Msg;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Dosyanın aranacağı yerler, ev dizininde. Adları sistemin diline göre
/// değişir.
const FOLDERS: [&str; 11] = [
    "",
    "Belgeler",
    "Documents",
    "İndirilenler",
    "Downloads",
    "Sənədlər",
    "Endirmələr",
    "Hujjatlar",
    "Yuklanmalar",
    "Документы",
    "Загрузки",
];

/// Bundan büyük dosya Nova'nın listesi değildir.
const LARGEST: u64 = 1024 * 1024;

/// Gösterilen dosya sayısı; en yeniler.
const FILES: usize = 3;

/// Uygulama taşıma sayfasının bildikleri.
#[derive(Default)]
pub(in crate::app) struct Moving {
    /// Bulunan listeler, yenisi başta.
    files: Vec<(PathBuf, AppList)>,
    /// Makineye bakılınca dosya yazılacak.
    saving: bool,
}

/// Listedeki uygulamanın bu makinedeki hâli.
enum Here {
    Installed,
    /// Daha bakılmadı.
    Unknown,
    Missing,
    /// Bu sistemde kurulamıyor.
    Nowhere,
}

impl App {
    /// Uygulamalarım'daki satırı. Bekleyen varsa sayısını da söyler.
    pub(super) fn move_apps_row(&self) -> Row {
        let row = Row::new(self.say(Msg::MoveTitle), Action::Open(PageId::MoveApps));
        match self.waiting().len() {
            0 => row.note(self.say(Msg::MoveNote)),
            count => row
                .note(self.say_with(Msg::MoveWaiting, &[("n", &count.to_string())]))
                .tone(Tone::Warn),
        }
    }

    pub(super) fn move_apps_page(&self) -> Page {
        let path = self.path_of(&PageId::MoveApps);
        let mut page = Page::new(path, self.say(Msg::MoveTitle)).subtitle(self.say(Msg::MoveSub));
        let waiting = &self.state.file.waiting_apps;
        let count = |n: usize| n.to_string();

        let ids: Vec<&str> = waiting.iter().map(String::as_str).collect();
        let (work, running) = self.work_row_for(&ids).unzip();
        page.items.extend(work.map(Item::from));
        let missing = self.waiting();
        if !missing.is_empty() && running != Some(true) {
            page.row(
                Row::new(
                    self.say_with(Msg::StoreSetInstall, &[("n", &count(missing.len()))]),
                    Action::Open(PageId::Confirm {
                        goal: Goal::Install,
                        ids: missing.iter().map(|id| id.to_string()).collect(),
                    }),
                )
                .note(self.say(Msg::StoreSetInstallNote))
                .detail(self.names_of(&missing)),
            );
        }
        let to_hold = self.to_hold();
        if !to_hold.is_empty() && running != Some(true) {
            page.row(
                Row::new(
                    self.say_with(Msg::MoveHold, &[("n", &count(to_hold.len()))]),
                    Action::Open(PageId::Confirm {
                        goal: Goal::Hold,
                        ids: to_hold.iter().map(|id| id.to_string()).collect(),
                    }),
                )
                .note(self.say(Msg::AppHoldNote))
                .detail(self.names_of(&to_hold)),
            );
        }
        if !waiting.is_empty() {
            page.row(
                Row::new(self.say(Msg::MoveDrop), Action::AppList(ListDeed::Drop))
                    .note(self.say(Msg::MoveDropNote)),
            );
        }
        let away = waiting.iter().map(String::as_str);
        let away: Vec<&str> = away
            .filter(|id| matches!(self.state_of(id), Here::Nowhere))
            .collect();
        if !away.is_empty() {
            let names = self.names_of(&away);
            let text = self.say_with(Msg::MoveAway, &[("names", &names)]);
            page.text.push(Block::Para(text, Tone::Dim));
        }

        for (path, list) in &self.moving.files {
            let new = self.new_in(list);
            if new.is_empty() {
                continue;
            }
            let file = self.short_path(path);
            page.row(
                Row::new(
                    self.say_with(Msg::MoveTake, &[("file", &file)]),
                    Action::AppList(ListDeed::Take(path.clone())),
                )
                .note(self.say_with(Msg::MoveTakeNote, &[("n", &count(new.len()))]))
                .detail(self.names_of(&new)),
            );
        }

        let mine = self.app_list();
        if !mine.apps.is_empty() && !self.is_foreign() {
            let path = self.list_path();
            let mut row = Row::new(self.say(Msg::MoveSave), Action::AppList(ListDeed::Save))
                .note(self.say_with(Msg::MoveSaveNote, &[("n", &count(mine.apps.len()))]))
                .detail(self.say(Msg::MoveSaveDetail));
            if let Some(name) = path.file_name() {
                let command = format!("nova import {}", name.to_string_lossy());
                row.detail.push(Block::Command(command));
            }
            page.row(row);
        }
        page
    }

    /// Kurulmayı bekleyen ve burada kurulabilen uygulamalar.
    fn waiting(&self) -> Vec<&str> {
        let waiting = self.state.file.waiting_apps.iter().map(String::as_str);
        waiting
            .filter(|id| matches!(self.state_of(id), Here::Missing))
            .collect()
    }

    /// Kurulmuş ama sürümü daha sabitlenmemiş olanlar.
    fn to_hold(&self) -> Vec<&str> {
        let held = self.state.file.waiting_holds.iter().map(String::as_str);
        held.filter(|id| {
            let entry = self.store.get_by_id(id);
            entry.is_some_and(|entry| self.is_held(entry) == Some(false))
        })
        .collect()
    }

    /// Dosyadaki, burada olmayan ve daha listeye alınmamış uygulamalar.
    fn new_in<'a>(&self, list: &'a AppList) -> Vec<&'a str> {
        let known = &self.state.file.waiting_apps;
        let apps = list.apps.iter().filter(|id| !known.contains(id));
        apps.map(String::as_str)
            .filter(|id| matches!(self.state_of(id), Here::Missing))
            .collect()
    }

    fn state_of(&self, id: &str) -> Here {
        if let Some(app) = desktop::app_of(id) {
            return match self.copies(app).next() {
                _ if !self.desktop_apps().iter().any(|other| other.id == app.id) => Here::Nowhere,
                Some(_) => Here::Installed,
                None if !self.knows_programs() => Here::Unknown,
                None if desktop::install(app, &self.shown_host()).is_some() => Here::Missing,
                None => Here::Nowhere,
            };
        }
        match self.store.get_by_id(id) {
            Some(entry) if self.has(entry) => Here::Installed,
            Some(entry) if !self.is_foreign() && self.installable(entry) => Here::Missing,
            _ => Here::Nowhere,
        }
    }

    fn names_of(&self, ids: &[&str]) -> String {
        let name = |id: &&str| -> String {
            let store = self.store.get_by_id(id).map(|entry| entry.name.clone());
            let window = || desktop::app_of(id).map(|app| app.name.clone());
            store.or_else(window).unwrap_or_else(|| id.to_string())
        };
        ids.iter().map(name).collect::<Vec<_>>().join(", ")
    }

    /// Bu makinede kurulu olup başka makinede de kurulabilecek uygulamalar.
    pub(in crate::app) fn app_list(&self) -> AppList {
        let mine = self.my_apps();
        let entries = || mine.iter().filter_map(|app| app.store);
        let window = self.own_programs().iter().filter_map(|program| {
            let app = program.listed()?;
            Some(desktop::work_id(app))
        });
        let apps: BTreeSet<String> = entries()
            .map(|entry| entry.id.clone())
            .chain(window)
            .collect();
        let held = entries().filter(|entry| self.is_held(entry) == Some(true));
        let held: BTreeSet<String> = held.map(|entry| entry.id.clone()).collect();
        AppList {
            apps: apps.into_iter().collect(),
            held: held.into_iter().collect(),
        }
    }

    /// Sayfa açıldı: dosyaları ve sabit sürümleri arar.
    pub(super) fn look_for_lists(&mut self) {
        self.look_at_held_once();
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = FOLDERS
            .iter()
            .flat_map(|folder| lists_in(&self.home_dir.join(folder)))
            .collect();
        files.sort();
        files.dedup();
        let files = files.into_iter().rev().filter_map(|(_, path)| {
            let mut text = String::new();
            let file = fs::File::open(&path).ok()?;
            file.take(LARGEST).read_to_string(&mut text).ok()?;
            let list = transfer::parse_export(&text).ok()?.app_list();
            (!list.apps.is_empty()).then_some((path, list))
        });
        self.moving.files = files.take(FILES).collect();
    }

    pub(super) fn do_with_list(&mut self, deed: ListDeed) {
        match deed {
            ListDeed::Take(path) => {
                let found = self.moving.files.iter().find(|(at, _)| *at == path);
                let Some((_, list)) = found.cloned() else {
                    return;
                };
                let taken = |file: &mut _| {
                    transfer::wait_for(file, list);
                };
                if self.change_waiting(taken) {
                    self.notice(self.say(Msg::MoveTaken));
                }
            }
            ListDeed::Drop => {
                self.change_waiting(|file| {
                    file.waiting_apps.clear();
                    file.waiting_holds.clear();
                });
            }
            ListDeed::Save => {
                self.look_for_programs();
                self.look_at_held_once();
                self.moving.saving = true;
                self.save_list_when_known();
            }
        }
    }

    /// Kaydedilemeyen değişiklik geri alınır ve söylenir.
    fn change_waiting(
        &mut self,
        change: impl FnOnce(&mut crate::config::state::StateFile),
    ) -> bool {
        let before = self.state.file.clone();
        change(&mut self.state.file);
        if self.persist_state().is_ok() {
            return true;
        }
        self.state.file = before;
        self.report_unsaved();
        false
    }

    /// Bakılan her şey gelince listeyi yazar; her karede çağrılır.
    pub(in crate::app) fn save_list_when_known(&mut self) {
        if !self.moving.saving || self.looking_for_programs() || self.looks_at_held() {
            return;
        }
        self.moving.saving = false;
        let home = self.home_dir.clone();
        let export = transfer::export_from_state(&self.state.file, self.app_list(), Some(&home));
        let path = self.list_path();
        let result = transfer::export_to_toml(&export)
            .and_then(|text| crate::config::state::write_private(&path, &text));
        self.tell_saved(&path, result);
    }

    fn list_path(&self) -> PathBuf {
        let name = format!("nova-{}.toml", today_utc());
        self.cheat_sheet_dir().join(name)
    }

    /// Uygulama kuruldu, kaldırıldı ya da sabitlendi: artık beklenmez.
    pub(in crate::app) fn no_longer_waits(&mut self, goal: Goal, id: &str) {
        let program = || {
            let mut programs = self.own_programs().iter();
            let app = programs.find(|program| program.id() == id)?.listed()?;
            Some(desktop::work_id(app))
        };
        let id = program().unwrap_or_else(|| id.to_string());
        let file = &mut self.state.file;
        let list = match goal {
            Goal::Install | Goal::Remove => &mut file.waiting_apps,
            Goal::Hold | Goal::Free => &mut file.waiting_holds,
            _ => return,
        };
        let before = list.len();
        list.retain(|other| *other != id);
        if list.len() != before {
            // Yazılamazsa satır zaten kurulu olanı göstermez.
            let _ = self.persist_state();
        }
    }
}

/// Klasördeki `nova*.toml` dosyaları ve yazıldıkları an.
fn lists_in(folder: &Path) -> Vec<(std::time::SystemTime, PathBuf)> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    files
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let fits = name.starts_with("nova")
                && name.ends_with(".toml")
                && !name.chars().any(char::is_control);
            let data = fits.then(|| file.metadata().ok()).flatten()?;
            (data.is_file() && data.len() < LARGEST)
                .then(|| Some((data.modified().ok()?, file.path())))
                .flatten()
        })
        .collect()
}
