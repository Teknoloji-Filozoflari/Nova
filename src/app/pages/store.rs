//! Mağaza: türler, listeler, hazır setler ve kurulu olmayan uygulamanın
//! sayfası.

use super::apps::sentence;
use super::{Action, App, Block, Page, PageId, Row, Tone};
use crate::app::work::{Goal, Step};
use crate::i18n::Msg;
use crate::store::way::{install_way, InstallHost, InstallWay};
use crate::store::{InstallMethod, StoreEntry};
use std::cell::RefCell;
use std::collections::HashMap;

/// Bundan az kurulum sayısı bir şey söylemez.
const COMMON_FROM: u64 = 100;

/// Hesaplanmış kurulum yolları; makine ya da bakılan sistem değişince boşalır.
#[derive(Default)]
pub struct Ways(RefCell<Known>);

#[derive(Default)]
struct Known {
    host: Option<InstallHost>,
    by_id: HashMap<String, InstallWay>,
}

impl App {
    /// Uygulama bakılan sistemde nasıl kurulur?
    pub(crate) fn way_of(&self, entry: &StoreEntry) -> InstallWay {
        let host = self.shown_host();
        let mut known = self.ways.0.borrow_mut();
        if known.host.as_ref() != Some(&host) {
            known.host = Some(host.clone());
            known.by_id.clear();
        }
        let way = known
            .by_id
            .entry(entry.id.clone())
            .or_insert_with(|| install_way(entry, &host));
        way.clone()
    }

    /// Mağaza kataloğu yenilendi; komutlar değişmiş olabilir.
    pub(crate) fn forget_ways(&mut self) {
        self.ways = Ways::default();
    }

    /// Kurulu olmayan ya da başka sistem için bakılan uygulama.
    pub(super) fn store_app_page(&self, entry: &StoreEntry) -> Page {
        let mut page = Page::new(self.path_above(), "");
        page.reading = true;
        page.text = vec![
            Block::Title(entry.name.clone()),
            Block::Para(sentence(&self.store_note(entry)), Tone::Text),
            Block::Gap,
        ];
        if !self.is_foreign() {
            let now = self.say(Msg::FactNotInstalled);
            page.text.push(self.fact(Msg::FactNow, now, Tone::Text));
        }
        let way = self.way_of(entry);
        let (from, tone) = self.source_text(entry, &way);
        page.text.push(self.fact(Msg::FactFrom, &from, tone));
        if let Some(common) = self.common_text(entry) {
            page.text
                .push(self.fact(Msg::FactCommon, &common, Tone::Text));
        }
        let site = site_of(entry);
        page.text.push(self.fact(Msg::FactSite, site, Tone::Dim));

        let steps = self.work_steps(Goal::Install, entry);
        let commands: Vec<String> = steps.iter().filter_map(Step::shown).collect();
        if !commands.is_empty() {
            page.text.push(Block::Gap);
            page.text
                .extend(commands.iter().cloned().map(Block::Command));
        }

        if !self.is_foreign() && !steps.is_empty() {
            let note = if !self.can_run(&steps) {
                Msg::StoreNeedsRoot
            } else if steps.iter().any(Step::uses_sudo) {
                Msg::StoreAsksPassword
            } else {
                Msg::StoreNoPassword
            };
            let install = Action::Start {
                goal: Goal::Install,
                ids: vec![entry.id.clone()],
            };
            page.row(
                Row::new(self.say(Msg::AppInstall), install)
                    .note(self.say(note))
                    .verb(Msg::PageKeyInstall),
            );
        }
        match self.copy_row(commands) {
            Some(row) => page.row(row),
            None if way == InstallWay::Manual => page.row(
                Row::new(
                    self.say(Msg::AppCopySite),
                    Action::Copy(vec![format!("https://{site}")]),
                )
                .note(site)
                .verb(Msg::PageKeyCopy),
            ),
            None => {}
        }
        if let Some(row) = self.guide_row(&entry.executable) {
            page.row(row);
        }
        page
    }

    /// Komutları panoya kopyalayan satır.
    pub(super) fn copy_row(&self, commands: Vec<String>) -> Option<Row> {
        let title = match commands.len() {
            0 => return None,
            1 => Msg::AppCopyCommand,
            _ => Msg::AppCopyCommands,
        };
        let row = Row::new(self.say(title), Action::Copy(commands));
        Some(row.note(self.say(Msg::AppCopyNote)).verb(Msg::PageKeyCopy))
    }

    /// Programın rehberdeki sayfası.
    pub(super) fn guide_row(&self, executable: &str) -> Option<Row> {
        let guide = Action::Open(PageId::Command(self.guide_for(executable)?.into()));
        Some(Row::new(self.say(Msg::AppGuide), guide).note(self.say(Msg::AppGuideNote)))
    }

    /// Uygulama ne işe yarar, birkaç sözcükle.
    pub(super) fn store_note(&self, entry: &StoreEntry) -> String {
        let text = match crate::content::store().app(&entry.id) {
            Some(text) => text.pick(self.ui_lang().id()),
            None => &entry.description,
        };
        // Listede cümle değil, kısa not olarak durur.
        text.trim_end_matches('.').into()
    }

    /// Uygulama nereden gelir? Herkesin paket koyabildiği depolar ve Nova'nın
    /// kurmadıkları uyarı rengindedir.
    fn source_text(&self, entry: &StoreEntry, way: &InstallWay) -> (String, Tone) {
        let method = match way {
            InstallWay::Archive => return (self.say(Msg::FromNova).into(), Tone::Text),
            InstallWay::Manual => return (self.say(Msg::FromSite).into(), Tone::Warn),
            InstallWay::Steps(steps) => steps
                .last()
                .map_or(entry.install_method, |step| step.method),
        };
        let open = match method {
            InstallMethod::Cargo => "crates.io",
            InstallMethod::Npm => "npm",
            InstallMethod::Pipx | InstallMethod::Uv => "PyPI",
            InstallMethod::Go => "Go",
            InstallMethod::Brew => return ("Homebrew".into(), Tone::Text),
            InstallMethod::Nix => return ("nixpkgs".into(), Tone::Text),
            _ => {
                let system = self.system().name();
                let text = self.say_with(Msg::FromSystem, &[("system", system)]);
                return (text, Tone::Text);
            }
        };
        (self.say_with(Msg::FromOpen, &[("name", open)]), Tone::Warn)
    }

    /// "yılda 1,2 milyon kurulum"; bilinmiyorsa GitHub yıldızı.
    fn common_text(&self, entry: &StoreEntry) -> Option<String> {
        let (key, count) = match (entry.installs, entry.stars) {
            (Some(installs), _) if installs >= COMMON_FROM => (Msg::CommonInstalls, installs),
            (_, Some(stars)) if stars >= COMMON_FROM => (Msg::CommonStars, stars),
            _ => return None,
        };
        Some(self.say_with(key, &[("n", &self.count_text(count))]))
    }

    /// Büyük sayı, arayüzün dilinde kısaltılmış: "12,3 bin", "1,2 milyon".
    pub(crate) fn count_text(&self, count: u64) -> String {
        let (unit, value) = match count {
            0..=999 => return count.to_string(),
            1_000..=999_949 => (Msg::CountThousand, count as f64 / 1_000.0),
            _ => (Msg::CountMillion, count as f64 / 1_000_000.0),
        };
        let text = format!("{value:.1}");
        let text = text.trim_end_matches(".0");
        let text = match self.ui_lang().id() {
            "en" => text.into(),
            _ => text.replace('.', ","),
        };
        self.say_with(unit, &[("n", &text)])
    }
}

/// Uygulamanın sitesi, başındaki `https://` olmadan.
pub(super) fn site_of(entry: &StoreEntry) -> &str {
    entry
        .source
        .trim_start_matches("https://")
        .trim_end_matches('/')
}
