//! Ana ekran ve yardım.

use super::{Action, App, Block, Page, PageId, Role, Row, Tone};
use crate::detection::InstalledStatus;
use crate::i18n::Msg;

impl App {
    pub(super) fn home_page(&self) -> Page {
        let mut page = Page::new("", self.say(Msg::HomeTitle));
        page.row(
            Row::new(self.say(Msg::HomeSettings), Action::Open(PageId::Settings))
                .note(self.say(Msg::HomeSettingsNote))
                .detail(self.say(Msg::HomeSettingsDetail)),
        );
        if !self.is_foreign() {
            let installed = self.my_apps().len().to_string();
            page.row(
                Row::new(self.say(Msg::HomeApps), Action::Open(PageId::Apps))
                    .note(self.say_with(Msg::HomeAppsNote, &[("n", &installed)]))
                    .detail(self.say(Msg::HomeAppsDetail)),
            );
        }
        let apps = self.store.entries().len().to_string();
        let kinds = crate::store::STORE_CATEGORIES.len().to_string();
        page.row(
            Row::new(self.say(Msg::HomeStore), Action::Open(PageId::Store))
                .note(self.say_with(Msg::HomeStoreNote, &[("n", &apps), ("kinds", &kinds)]))
                .detail(self.say(Msg::HomeStoreDetail)),
        );
        let commands = self.commands_bank.commands.len().to_string();
        page.row(
            Row::new(self.say(Msg::HomeCommands), Action::Open(PageId::Commands))
                .note(self.say_with(Msg::HomeCommandsNote, &[("n", &commands)]))
                .detail(self.say(Msg::HomeCommandsDetail)),
        );
        let machine = self.machine_name();
        page.foot = [Msg::HomeMachine, Msg::HomeMachineShort]
            .map(|key| self.say_with(key, &[("machine", &machine)]))
            .into();
        page
    }

    pub(super) fn help_page(&self) -> Page {
        let mut page = Page::new(self.say(Msg::HelpPath), "");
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
        if !machine.system.is_linux() || machine.system == crate::machine::System::Android {
            return machine.name.clone();
        }
        let role = match machine.role {
            Role::Server => Msg::PageServer,
            Role::Desktop => Msg::PageDesktop,
        };
        format!("{} {}", machine.name, self.say(role))
    }

    /// Kurulu olan ve listeden çıkarılmamış uygulamalar.
    pub(crate) fn my_apps(&self) -> Vec<&crate::catalog::CatalogEntry> {
        self.catalog
            .entries()
            .iter()
            .filter(|entry| {
                entry.status == InstalledStatus::Installed
                    && !self.hidden_tools().contains(&entry.id)
            })
            .collect()
    }
}
