//! Ana ekran ve yardım.

use super::{Action, App, Block, Item, Page, PageId, Role, Row, Tone};
use crate::i18n::Msg;

impl App {
    pub(super) fn home_page(&self) -> Page {
        let mut page = Page::new("", self.say(Msg::HomeTitle));
        page.items.extend(self.work_row().map(Item::from));
        if let Some((heading, rows)) = self.suggestion_rows() {
            page.heading(heading);
            page.items.extend(rows.into_iter().map(Item::from));
            page.heading(self.say(Msg::HomeChoose));
        }
        page.items.extend(self.setup_row().map(Item::from));
        // Makinenin ayarları yoksa orada yalnızca Nova'nınkiler vardır.
        let (note, detail) = match (self.system().family(), self.role()) {
            (None, _) => (Msg::HomeSettingsNote, Msg::HomeSettingsDetail),
            (_, Role::Server) => (Msg::HomeSettingsServer, Msg::HomeSettingsWhy),
            (_, Role::Desktop) => (Msg::HomeSettingsDesktop, Msg::HomeSettingsWhy),
        };
        page.row(
            Row::new(self.say(Msg::HomeSettings), Action::Open(PageId::Settings))
                .note(self.say(note))
                .detail(self.say(detail)),
        );
        if !self.is_foreign() {
            let installed = self.my_apps().len().to_string();
            page.row(
                Row::new(self.say(Msg::HomeApps), Action::Open(PageId::Apps))
                    .note(self.say_with(Msg::HomeAppsNote, &[("n", &installed)]))
                    .detail(self.say(Msg::HomeAppsDetail)),
            );
        }
        let kinds = self.store_kinds();
        if !kinds.is_empty() {
            let apps: usize = kinds.iter().map(|(_, apps)| apps.len()).sum();
            let (apps, kinds) = (apps.to_string(), kinds.len().to_string());
            page.row(
                Row::new(self.say(Msg::HomeStore), Action::Open(PageId::Store))
                    .note(self.say_with(Msg::HomeStoreNote, &[("n", &apps), ("kinds", &kinds)]))
                    .detail(self.say(Msg::HomeStoreDetail)),
            );
        }
        let commands = self.command_count().to_string();
        page.row(
            Row::new(self.say(Msg::HomeCommands), Action::Open(PageId::Commands))
                .note(self.say_with(Msg::HomeCommandsNote, &[("n", &commands)]))
                .detail(self.say(Msg::HomeCommandsDetail)),
        );
        page.items.extend(self.repairs_row().map(Item::from));
        let machine = self.machine_name();
        let foot = match self.opened_as_root {
            true => [Msg::HomeRoot, Msg::HomeRootShort],
            false => [Msg::HomeMachine, Msg::HomeMachineShort],
        };
        page.foot = foot
            .map(|key| self.say_with(key, &[("machine", &machine)]))
            .into();
        page
    }

    pub(super) fn help_page(&self) -> Page {
        let mut page = Page::new(self.path_of(&PageId::Help), "");
        page.text
            .push(Block::Title(self.say(Msg::HelpTitle).into()));
        for (label, what) in [
            ("↑ ↓", Msg::HelpArrows),
            ("enter", Msg::HelpEnter),
            ("esc", Msg::HelpEsc),
            (self.say(Msg::HelpType), Msg::HelpTypeWhat),
        ] {
            page.text.push(Block::Fact {
                label: label.into(),
                mark: None,
                value: self.say(what).into(),
                tone: Tone::Text,
            });
        }
        page.text.push(Block::Gap);
        page.text
            .push(Block::Para(self.say(Msg::HelpMore).into(), Tone::Dim));
        page.row(Row::new(self.say(Msg::HelpHome), Action::Home).verb(Msg::PageKeyGo));
        page
    }

    /// Makinenin ekranda yazan adı: "Debian 13 sunucu".
    pub(crate) fn machine_name(&self) -> String {
        let machine = &self.machine;
        if !self.has_role() {
            return machine.name.clone();
        }
        let role = match self.own_role() {
            Role::Server => Msg::PageServer,
            Role::Desktop => Msg::PageDesktop,
        };
        format!("{} {}", machine.name, self.say(role))
    }
}
