//! Mağaza: türler, listeler, hazır setler ve kurulu olmayan uygulamanın
//! sayfası.

use super::apps::sentence;
use super::{Action, App, Block, Item, Mark, Page, PageId, Row, Tone};
use crate::app::work::{Goal, Step};
use crate::detection::InstalledStatus;
use crate::i18n::Msg;
use crate::machine::{Role, System};
use crate::store::way::{install_way, InstallHost, InstallWay};
use crate::store::{host, InstallMethod, StoreEntry, StoreProfile};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

/// Bundan az kurulum sayısı bir şey söylemez.
const COMMON_FROM: u64 = 100;
/// "En çok kurulanlar" listesinin uzunluğu.
const TOP: usize = 20;
/// Adıyla sayılan uygulama sayısı.
const NAMED: usize = 3;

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
        self.look_at_way(entry, InstallWay::clone)
    }

    /// Nova uygulamayı bakılan sistemde kurabilir mi?
    pub(super) fn installable(&self, entry: &StoreEntry) -> bool {
        self.look_at_way(entry, |way| *way != InstallWay::Manual)
    }

    fn look_at_way<T>(&self, entry: &StoreEntry, look: impl FnOnce(&InstallWay) -> T) -> T {
        let host = self.shown_host();
        let mut known = self.ways.0.borrow_mut();
        if known.host.as_ref() != Some(&host) {
            known.host = Some(host.clone());
            known.by_id.clear();
        }
        if let Some(way) = known.by_id.get(&entry.id) {
            return look(way);
        }
        let way = install_way(entry, &host);
        look(known.by_id.entry(entry.id.clone()).or_insert(way))
    }

    /// Mağaza kataloğu yenilendi; komutlar değişmiş olabilir.
    pub(crate) fn forget_ways(&mut self) {
        self.ways = Ways::default();
    }

    pub(super) fn store_page(&self) -> Page {
        let kinds = self.store_kinds();
        let count: usize = kinds.iter().map(|(_, apps)| apps.len()).sum();
        let subtitle = self.say_with(Msg::StoreSub, &[("n", &count.to_string())]);
        let mut page =
            Page::new(self.path_of(&PageId::Store), self.say(Msg::StoreTitle)).subtitle(subtitle);
        page.heading(self.say(Msg::StoreHighlights));
        page.row(self.suggested_row());
        let top = self.top_apps();
        page.row(
            Row::new(self.say(Msg::StoreTop), Action::Open(PageId::StoreTop))
                .count(top.len())
                .note(some_names(&top, NAMED))
                .detail(self.say(Msg::StoreTopSub)),
        );
        let sets = self.sets();
        if !sets.is_empty() {
            page.row(
                Row::new(self.say(Msg::StoreSets), Action::Open(PageId::StoreSets))
                    .count(sets.len())
                    .note(self.say(Msg::StoreSetsNote))
                    .detail(self.say(Msg::StoreSetsSub)),
            );
        }
        for row in self.desktop_rows() {
            page.row(row);
        }
        page.heading(self.say(Msg::StoreByKind));
        for (kind, apps) in &kinds {
            page.row(self.kind_row(kind, apps));
        }
        page
    }

    fn suggested_row(&self) -> Row {
        let left: Vec<&StoreEntry> = self
            .suggested_apps()
            .into_iter()
            .filter(|entry| !self.has(entry))
            .collect();
        let row = Row::new(
            self.say(self.suggested_title()),
            Action::Open(PageId::StoreSuggested),
        )
        .detail(self.say(Msg::StoreSuggestedSub));
        if left.is_empty() {
            row.note(self.say(Msg::StoreAllInstalled))
        } else {
            row.count(left.len()).note(some_names(&left, NAMED))
        }
    }

    fn suggested_title(&self) -> Msg {
        match self.role() {
            Role::Server => Msg::StoreForServer,
            Role::Desktop => Msg::StoreSuggested,
        }
    }

    fn suggested_apps(&self) -> Vec<&StoreEntry> {
        let ids = crate::content::store().suggested(self.role());
        let entries = ids.iter().filter_map(|id| self.store.get_by_id(id));
        entries.filter(|entry| self.is_listed(entry)).collect()
    }

    fn kind_row(&self, kind: &str, apps: &[&StoreEntry]) -> Row {
        let names = some_names(&self.by_use(apps.to_vec()), NAMED + 1);
        Row::new(
            self.ui_lang().store_category(kind),
            Action::Open(PageId::StoreKind(kind.into())),
        )
        .count(apps.len())
        .note(self.kind_text(kind))
        .detail(self.say_with(Msg::StoreKindTop, &[("names", &names)]))
    }

    /// Türün içinde ne var, birkaç sözcükle.
    fn kind_text(&self, kind: &str) -> &str {
        let text = crate::content::store().kind(kind);
        text.map_or("", |text| text.pick(self.ui_lang().id()))
    }

    pub(super) fn store_kind_page(&self, kind: &str) -> Page {
        let apps = self.listed_apps().filter(|entry| entry.category == kind);
        let apps = self.by_use(apps.collect());
        let count = apps.len().to_string();
        let title = self.ui_lang().store_category(kind);
        let mut page = Page::new(self.path_of(&PageId::StoreKind(kind.into())), title)
            .subtitle(self.say_with(Msg::StoreKindSub, &[("n", &count)]));
        let by_hand = apps.iter().position(|entry| !self.installable(entry));
        for (i, entry) in apps.iter().enumerate() {
            if Some(i) == by_hand {
                page.heading(self.say(Msg::StoreManual));
            }
            page.row(self.store_row(entry));
        }
        page
    }

    pub(super) fn store_suggested_page(&self) -> Page {
        let title = self.say(self.suggested_title());
        let mut page = Page::new(self.path_of(&PageId::StoreSuggested), title)
            .subtitle(self.say(Msg::StoreSuggestedSub));
        for entry in self.suggested_apps() {
            page.row(self.store_row(entry));
        }
        page
    }

    pub(super) fn store_top_page(&self) -> Page {
        let title = self.say(Msg::StoreTop);
        let mut page =
            Page::new(self.path_of(&PageId::StoreTop), title).subtitle(self.say(Msg::StoreTopSub));
        page.numbered = true;
        for (i, entry) in self.top_apps().into_iter().enumerate() {
            let mut row = self.store_row(entry);
            row.mark = row.mark.or(Some(Mark::Number(i + 1)));
            page.row(row);
        }
        page
    }

    fn top_apps(&self) -> Vec<&StoreEntry> {
        let mut apps = self.by_use(self.listed_apps().collect());
        apps.truncate(TOP);
        apps
    }

    pub(super) fn store_sets_page(&self) -> Page {
        let title = self.say(Msg::StoreSets);
        let mut page = Page::new(self.path_of(&PageId::StoreSets), title)
            .subtitle(self.say(Msg::StoreSetsSub));
        for (set, apps) in self.sets() {
            page.row(
                Row::new(
                    self.set_name(set),
                    Action::Open(PageId::StoreSet(set.id.clone())),
                )
                .count(apps.len())
                .note(self.set_text(set))
                .detail(some_names(&apps, usize::MAX)),
            );
        }
        page
    }

    pub(super) fn store_set_page(&self, id: &str) -> Page {
        let mut sets = self.sets().into_iter();
        let Some((set, apps)) = sets.find(|(set, _)| set.id == id) else {
            return Page::default();
        };
        let path = self.path_of(&PageId::StoreSet(id.into()));
        let text = capitalized(self.set_text(set), self.ui_lang().id());
        let mut page = Page::new(path, self.set_name(set)).subtitle(sentence(&text));
        let missing: Vec<&StoreEntry> = apps
            .iter()
            .copied()
            .filter(|entry| !self.is_foreign() && !self.has(entry) && self.installable(entry))
            .collect();
        let ids: Vec<&str> = apps.iter().map(|entry| entry.id.as_str()).collect();
        let (work, running) = self.work_row_for(&ids).unzip();
        if let Some(row) = work {
            page.row(row);
        }
        if !missing.is_empty() && running != Some(true) {
            let count = missing.len().to_string();
            let ask = Action::Open(PageId::Confirm {
                goal: Goal::Install,
                ids: missing.iter().map(|entry| entry.id.clone()).collect(),
            });
            page.row(
                Row::new(self.say_with(Msg::StoreSetInstall, &[("n", &count)]), ask)
                    .note(self.say(Msg::StoreSetInstallNote))
                    .detail(some_names(&missing, usize::MAX)),
            );
        }
        page.heading(self.say(Msg::StoreSetItems));
        for entry in apps {
            page.row(self.store_row(entry));
        }
        page
    }

    /// Bakılan sisteme göre sıralı hazır setler ve uygulamaları.
    fn sets(&self) -> Vec<(&StoreProfile, Vec<&StoreEntry>)> {
        let first = crate::content::store().sets_first(self.role());
        let place = |set: &StoreProfile| {
            let at = first.iter().position(|id| *id == set.id);
            at.unwrap_or(first.len())
        };
        let mut sets: Vec<_> = self
            .store
            .profiles()
            .iter()
            .map(|set| {
                let entries = set.apps.iter().filter_map(|id| self.store.get_by_id(id));
                let apps: Vec<_> = entries.filter(|entry| self.is_listed(entry)).collect();
                (set, apps)
            })
            .filter(|(_, apps)| apps.len() >= NAMED)
            .collect();
        sets.sort_by_key(|(set, _)| place(set));
        sets
    }

    fn set_name<'a>(&self, set: &'a StoreProfile) -> &'a str {
        let name = crate::content::store().set_name(&set.id);
        name.map_or(&set.name, |name| name.pick(self.ui_lang().id()))
    }

    fn set_text<'a>(&self, set: &'a StoreProfile) -> &'a str {
        let text = crate::content::store().set(&set.id);
        text.map_or(&set.description, |text| text.pick(self.ui_lang().id()))
    }

    pub(super) fn similar_page(&self, id: &str) -> Page {
        let Some(entry) = self.store.get_by_id(id) else {
            return Page::default();
        };
        let title = self.say_with(Msg::SimilarTitle, &[("name", &entry.name)]);
        let mut page = Page::new(self.path_of(&PageId::Similar(id.into())), title)
            .subtitle(self.say(Msg::SimilarSub));
        for entry in self.similar_apps(entry) {
            page.row(self.store_row(entry));
        }
        page
    }

    /// Aynı türde, açıklaması en çok benzeyen ve kurulabilen uygulamalar.
    fn similar_apps(&self, entry: &StoreEntry) -> Vec<&StoreEntry> {
        let stems = stems_of(&entry.description);
        let mut apps: Vec<(f64, &StoreEntry)> = self
            .listed_apps()
            .filter(|other| other.category == entry.category && other.id != entry.id)
            .filter(|other| self.installable(other))
            .map(|other| {
                let shared = stems_of(&other.description).intersection(&stems).count();
                let installs = other.installs.unwrap_or(0) as f64;
                (shared as f64 * 10.0 + (installs + 1.0).log10(), other)
            })
            .collect();
        apps.sort_by(|(a, _), (b, _)| b.total_cmp(a));
        apps.truncate(NAMED);
        apps.into_iter().map(|(_, other)| other).collect()
    }

    /// Mağaza listesindeki uygulama satırı.
    pub(super) fn store_row(&self, entry: &StoreEntry) -> Row {
        let installed = self.has(entry);
        let mut detail = vec![match self.way_of(entry) {
            _ if installed => self.installed_fact(),
            InstallWay::Archive => Block::Para(self.say(Msg::StoreByNova).into(), Tone::Text),
            InstallWay::Steps(steps) => {
                let last = steps.last().map(host::InstallPlan::rendered);
                let last = last.unwrap_or_default();
                Block::Command(match self.is_foreign() {
                    true => last,
                    false => self.rights().command(last),
                })
            }
            InstallWay::Manual => match self.aur_command(entry) {
                Some(command) => Block::Command(command),
                None => {
                    let site = &[("site", site_of(entry))];
                    Block::Para(self.say_with(Msg::StoreByHand, site), Tone::Warn)
                }
            },
        }];
        let story = self.store_story(entry);
        detail.extend(story.map(|text| Block::Para(text, Tone::Dim)));
        Row::new(
            entry.name.as_str(),
            Action::Open(PageId::App(entry.id.clone())),
        )
        .mark(installed.then_some(Mark::Done))
        .note(self.store_note(entry))
        .blocks(detail)
    }

    /// Uygulama bu makinede kurulu mu? Başka bir sisteme bakarken bilinmez.
    pub(super) fn has(&self, entry: &StoreEntry) -> bool {
        !self.is_foreign() && self.store_status(&entry.id) == InstalledStatus::Installed
    }

    /// Bakılan sistemin listesinde yer alır mı? Katalog Linux içindir; öbür
    /// sistemlerde yalnızca kurulabilenler görünür.
    fn is_listed(&self, entry: &StoreEntry) -> bool {
        let system = self.system();
        (system.is_linux() && system != System::Android) || self.installable(entry)
    }

    pub(super) fn listed_apps(&self) -> impl Iterator<Item = &StoreEntry> {
        let entries = self.store.entries().iter();
        entries.filter(|entry| self.is_listed(entry))
    }

    /// Türler, bakılan sistemin işine göre sıralı. Katalog yenilenince gelen
    /// yeni bir tür sona eklenir.
    pub(crate) fn store_kinds(&self) -> Vec<(&str, Vec<&StoreEntry>)> {
        let order = crate::content::store().kinds(self.role());
        let mut kinds: Vec<(&str, Vec<&StoreEntry>)> =
            order.iter().map(|kind| (kind.as_str(), vec![])).collect();
        for entry in self.listed_apps() {
            match kinds.iter_mut().find(|(kind, _)| *kind == entry.category) {
                Some((_, apps)) => apps.push(entry),
                None => kinds.push((&entry.category, vec![entry])),
            }
        }
        kinds.retain(|(_, apps)| !apps.is_empty());
        kinds
    }

    /// Kurulabilenler önce, sonra en çok kurulan.
    fn by_use<'a>(&self, mut apps: Vec<&'a StoreEntry>) -> Vec<&'a StoreEntry> {
        apps.sort_by_cached_key(|entry| {
            (
                !self.installable(entry),
                Reverse(entry.installs.unwrap_or(0)),
                Reverse(entry.stars.unwrap_or(0)),
                entry.name.chars().count(),
            )
        });
        apps
    }

    /// Arch'ta yalnızca AUR'da olan uygulamanın komutu; Nova çalıştırmaz.
    fn aur_command(&self, entry: &StoreEntry) -> Option<String> {
        if self.system() != System::Arch {
            return None;
        }
        let package = host::aur_package_name(entry.install_notes.as_deref()?)?;
        Some(format!("paru -S {package}"))
    }

    pub(super) fn installed_fact(&self) -> Block {
        Block::Fact {
            label: self.say(Msg::FactNow).into(),
            mark: Some(Mark::Done),
            value: self.say(Msg::FactInstalled).into(),
            tone: Tone::Good,
        }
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
        let aur = self
            .aur_command(entry)
            .filter(|_| way == InstallWay::Manual);
        let (from, tone) = match aur {
            Some(_) => {
                let from = self.say_with(Msg::FromOpen, &[("name", "AUR")]);
                (from, Tone::Warn)
            }
            None => self.source_text(entry, &way),
        };
        page.text.push(self.fact(Msg::FactFrom, &from, tone));
        if let Some(common) = self.common_text(entry) {
            page.text
                .push(self.fact(Msg::FactCommon, &common, Tone::Text));
        }
        let site = site_of(entry);
        page.text.push(self.fact(Msg::FactSite, site, Tone::Dim));

        let steps = self.work_steps(Goal::Install, entry);
        let rights = self.rights_for(&steps);
        page.text.extend(self.rights_fact(rights));
        let commands = steps.iter().filter_map(Step::shown);
        let mut commands: Vec<String> = commands.map(|text| rights.command(text)).collect();
        let note = if aur.is_some() {
            Some(Msg::StoreAur)
        } else if self.needs_brew(steps.iter()) {
            Some(Msg::StoreNeedsBrew)
        } else if steps.iter().any(Step::compiles) {
            Some(Msg::StoreCompiles)
        } else {
            None
        };
        commands.extend(aur);
        if !commands.is_empty() {
            page.text.push(Block::Gap);
            page.text
                .extend(commands.iter().cloned().map(Block::Command));
        }
        page.text
            .extend(note.map(|note| Block::Para(self.say(note).into(), Tone::Dim)));

        page.items.extend(self.as_root_row(rights).map(Item::from));
        if !self.is_foreign() && !steps.is_empty() && rights.may_try() {
            let note = if steps.iter().any(Step::uses_sudo) {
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
        let similar = self.similar_apps(entry);
        if !similar.is_empty() {
            page.row(
                Row::new(
                    self.say(Msg::AppSimilar),
                    Action::Open(PageId::Similar(entry.id.clone())),
                )
                .note(some_names(&similar, NAMED)),
            );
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

    /// Kataloğun daha uzun açıklaması. Yalnızca Türkçedir; sade metni olan
    /// uygulamada başka dile Türkçe cümle karışmaz.
    pub(super) fn store_story(&self, entry: &StoreEntry) -> Option<String> {
        let plain = crate::content::store().app(&entry.id).is_some();
        (!plain || self.ui_lang().id() == "tr").then(|| sentence(&entry.description))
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
            InstallMethod::Winget => return ("winget".into(), Tone::Text),
            InstallMethod::Pkg => return ("Termux".into(), Tone::Text),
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

/// "htop, btop, glances".
fn some_names(apps: &[&StoreEntry], count: usize) -> String {
    let names: Vec<&str> = apps
        .iter()
        .take(count)
        .map(|entry| entry.name.as_str())
        .collect();
    names.join(", ")
}

/// İlk harfi büyük; Türkçede ve Azericede "i" noktalı "İ" olur.
pub(super) fn capitalized(text: &str, language: &str) -> String {
    let mut letters = text.chars();
    let Some(first) = letters.next() else {
        return String::new();
    };
    let first = match first {
        'i' if matches!(language, "tr" | "az") => "İ".into(),
        _ => first.to_uppercase().to_string(),
    };
    first + letters.as_str()
}

/// Açıklamadaki sözcüklerin ilk dört harfi; ekleri farklı aynı sözcük eşleşir.
fn stems_of(text: &str) -> BTreeSet<String> {
    crate::search::normalize(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 2)
        .map(|word| word.chars().take(4).collect())
        .collect()
}

/// Uygulamanın sitesi, başındaki `https://` olmadan.
pub(super) fn site_of(entry: &StoreEntry) -> &str {
    entry
        .source
        .trim_start_matches("https://")
        .trim_end_matches('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_becomes_a_sentence_in_its_language() {
        assert_eq!(capitalized("işlemci", "tr"), "İşlemci");
        assert_eq!(capitalized("ışık", "tr"), "Işık");
        assert_eq!(capitalized("images", "en"), "Images");
        assert_eq!(capitalized("", "tr"), "");
    }

    #[test]
    fn suffixes_do_not_hide_a_shared_word() {
        let (a, b) = (stems_of("Süreçleri izler."), stems_of("Süreç izleyici"));
        assert_eq!(a.intersection(&b).count(), 2);
        // Kısa sözcükler (ve, ile) benzerlik sayılmaz.
        assert!(stems_of("ve bu CI").is_empty());
    }
}
