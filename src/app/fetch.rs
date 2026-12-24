//! Arka planda internetten alınanlar: Mağaza ve komut listelerinin yenisi,
//! Nova'nın son sürümü.

use super::App;
use crate::commands::FetchedCommandsBank;
use crate::i18n::Msg;
use crate::store::channel::SignedRefreshError;
use crate::store::Store;
use crate::update::{validate_restart_binary, GitHubRelease, UpdateOutcome};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

/// İnen listeler; inmeyenin yerinde nedeni durur.
#[derive(Debug)]
pub struct Lists {
    pub store: Result<Store, SignedRefreshError>,
    /// `None`: eldeki zaten en yenisi.
    pub commands: Result<Option<FetchedCommandsBank>, SignedRefreshError>,
}

impl Lists {
    /// Listeleri indirir ve doğrular.
    pub fn download(store: &Store, commands_sha: Option<&str>) -> Self {
        Self {
            store: crate::store::repo_sync::renewed(store),
            commands: crate::commands::repo_sync::renewed(commands_sha),
        }
    }
}

/// Nova'nın yenisi var mı?
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NovaCheck {
    Newest,
    New(Box<GitHubRelease>),
    Failed(String),
    /// Yenisi var ama kurulamadı; nedeni.
    NotInstalled(Box<GitHubRelease>, String),
    /// Bu sürüm kuruldu; Nova yeniden açılınca çalışır.
    Installed(String),
}

type Latest = Result<Option<GitHubRelease>, String>;
type Installed = Result<UpdateOutcome, String>;

/// Süren indirmeler ve Nova denetiminin son sonucu.
#[derive(Default)]
pub struct Fetch {
    lists: Option<Receiver<Lists>>,
    latest: Option<Receiver<Latest>>,
    installed: Option<Receiver<Installed>>,
    pub nova: Option<NovaCheck>,
}

/// İş parçacığının yanıtı; yanıt vermeden bittiyse `None`.
fn arrived<T>(slot: &mut Option<Receiver<T>>) -> Option<Option<T>> {
    let answer = match slot.as_ref()?.try_recv() {
        Ok(value) => Some(value),
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => None,
    };
    *slot = None;
    Some(answer)
}

fn in_background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
}

impl App {
    /// Listeler iniyor mu?
    pub(crate) fn renewing_lists(&self) -> bool {
        self.fetch.lists.is_some()
    }

    /// Nova'nın yenisine bakılıyor mu?
    pub(crate) fn looking_for_nova(&self) -> bool {
        self.fetch.latest.is_some()
    }

    /// Nova'nın yeni sürümü kuruluyor mu?
    pub(crate) fn installing_nova(&self) -> bool {
        self.fetch.installed.is_some()
    }

    pub(crate) fn renew_lists(&mut self) {
        if self.renewing_lists() {
            return;
        }
        let renew = self.world.renew;
        let store = self.store.clone();
        let sha = self
            .commands_bank
            .content_sha256
            .clone()
            .or_else(crate::commands::loader::embedded_content_sha256);
        self.fetch.lists = Some(in_background(move || renew(&store, sha.as_deref())));
    }

    pub(crate) fn look_for_nova(&mut self) {
        if !self.looking_for_nova() {
            let provider = Arc::clone(&self.update_provider);
            self.fetch.latest = Some(in_background(move || provider.fetch_latest_release()));
        }
    }

    /// Bulunan yeni Nova'yı arka planda kurar.
    pub(crate) fn install_nova(&mut self) {
        let release = match self.fetch.nova.take() {
            Some(NovaCheck::New(release) | NovaCheck::NotInstalled(release, _)) => release,
            other => {
                self.fetch.nova = other;
                return;
            }
        };
        let install = self.world.install_nova;
        let wanted = release.clone();
        self.fetch.nova = Some(NovaCheck::New(release));
        self.fetch.installed = Some(in_background(move || install(&wanted)));
    }

    /// Kurulan Nova'ya geçer: ana döngü biter, `main` yenisini çalıştırır.
    fn take_nova(&mut self, installed: Option<Installed>) {
        let silent = || Err(self.say(Msg::ListsUnreachable).into());
        match installed.unwrap_or_else(silent) {
            Ok(outcome) => {
                crate::store::path::ensure_local_bin_on_process_path();
                match validate_restart_binary(&outcome.binary_path) {
                    Ok(binary) => {
                        self.pending_self_restart = Some(binary);
                        self.running = false;
                    }
                    Err(_) => {
                        let version = outcome.version.to_string();
                        self.fetch.nova = Some(NovaCheck::Installed(version));
                    }
                }
            }
            Err(why) => {
                if let Some(NovaCheck::New(release)) = self.fetch.nova.take() {
                    self.fetch.nova = Some(NovaCheck::NotInstalled(release, why));
                }
            }
        }
    }

    /// Arka planda inenleri yerine koyar.
    pub fn poll_fetch(&mut self) {
        if let Some(lists) = arrived(&mut self.fetch.lists) {
            self.take_lists(lists);
        }
        if let Some(installed) = arrived(&mut self.fetch.installed) {
            self.take_nova(installed);
        }
        if let Some(latest) = arrived(&mut self.fetch.latest) {
            let current = self.update_provider.current_version();
            self.fetch.nova = Some(match latest {
                Some(Ok(Some(release))) if release.version > current => {
                    NovaCheck::New(Box::new(release))
                }
                Some(Ok(_)) => NovaCheck::Newest,
                Some(Err(why)) => NovaCheck::Failed(why),
                None => NovaCheck::Failed(self.say(Msg::ListsUnreachable).into()),
            });
        }
    }

    fn take_lists(&mut self, lists: Option<Lists>) {
        let silent = || SignedRefreshError::Unreachable(String::new());
        let (store, commands) = match lists {
            Some(lists) => (lists.store, lists.commands),
            None => (Err(silent()), Err(silent())),
        };
        let store = store.map(|store| self.use_store(store));
        let commands = commands.map(|bank| {
            if let Some(bank) = bank {
                self.use_commands(bank);
            }
        });
        let (key, why) = match (store, commands) {
            (Ok(()), Ok(())) => {
                let apps = self.store.entries().len().to_string();
                let commands = self.commands_bank.commands.len().to_string();
                let values = [("apps", apps.as_str()), ("commands", &commands)];
                self.notice(self.say_with(Msg::ListsDone, &values));
                return;
            }
            (Err(why), Err(_)) => (Msg::ListsFailed, why),
            (Err(why), Ok(())) => (Msg::ListsNoStore, why),
            (Ok(()), Err(why)) => (Msg::ListsNoCommands, why),
        };
        let why = match &why {
            SignedRefreshError::Unreachable(_) => self.say(Msg::ListsUnreachable),
            SignedRefreshError::Rejected(_) => self.say(Msg::ListsRejected),
        };
        let text = self.say_with(key, &[("why", why)]);
        self.notice(format!("{} {text}", self.say(Msg::ErrorPrefix)));
    }

    /// Yenilenen Mağaza kataloğunu kullanmaya başlar.
    pub(crate) fn use_store(&mut self, store: Store) {
        self.store = store;
        self.forget_ways();
        self.forget_found();
        self.refresh_store_status();
    }

    /// Yenilenen komut bankasını kullanmaya başlar.
    pub(crate) fn use_commands(&mut self, fetched: FetchedCommandsBank) {
        self.commands_bank = fetched.bank;
        self.commands_search_index = fetched.search_index;
        self.commands_category_index = 0;
        self.commands_entry_index = 0;
        self.forget_found();
        self.refresh_local_commands_stub();
    }
}
