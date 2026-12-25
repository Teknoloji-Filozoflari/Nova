//! root isteyen iş: bu hesap yapabilir mi, yapamıyorsa ne yapılır?

use super::{Action, App, Block, Row, Tone};
use crate::app::setup::Rights;
use crate::app::work::Step;
use crate::i18n::Msg;

impl App {
    /// Bu adımlar için gereken yetki. root istemeyeni herkes çalıştırır.
    pub(super) fn rights_for<'a>(&self, steps: impl IntoIterator<Item = &'a Step>) -> Rights {
        let needed = steps.into_iter().any(Step::needs_root);
        match needed && !self.is_foreign() {
            true => self.rights(),
            false => Rights::Enough,
        }
    }

    /// Yetki eksikse nedeni: "yetki  Bu makinede sudo yok…"
    pub(super) fn rights_fact(&self, rights: Rights) -> Option<Block> {
        let why = self.rights_text(rights)?;
        Some(self.fact(Msg::FactRights, &why, Tone::Warn))
    }

    /// Nova'yı root ya da yönetici olarak açan satır; yetki yetiyorsa ya da
    /// `su` yoksa yoktur.
    pub(super) fn as_root_row(&self, rights: Rights) -> Option<Row> {
        let command = self
            .as_root_command()
            .filter(|_| rights != Rights::Enough)?;
        let title = match rights {
            Rights::NotElevated => Msg::RootWindowsOpen,
            _ => Msg::RootOpen,
        };
        let row = Row::new(self.say(title), Action::AsRoot);
        Some(row.note(command).tone(Tone::Code))
    }
}
