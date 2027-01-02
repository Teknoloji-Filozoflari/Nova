//! Komut satırı alt komutları: arayüz açılmadan çalışır ve çıkar.
//!
//! `nova` argümansız çalışınca arayüz açılır. Argümanla çalışınca buradaki
//! komutlardan biri yürür; böylece Nova betiklerden çağrılabilir:
//!
//! - `nova list [--all]` araçları sekmeyle ayrılmış satırlarla listeler,
//! - `nova launch <id> [-- argümanlar]` aracı **bu terminalde** çalıştırır ve
//!   onun çıkış kodunu döndürür,
//! - `nova store search <sorgu>` Mağaza'da arar (ağ yok, imzalı yerel katalog),
//! - `nova install <id> [--yes]` Mağaza'dan kurar; onay sorar,
//! - `nova check [--json]` güvenlik kontrolünün sonucunu yazar,
//! - `nova update [--json]` bekleyen güncellemeleri listeler; kurmaz,
//! - `nova pick <dosya>` aramayı açar, seçilen komutu dosyaya yazar,
//! - `nova export` / `nova import` ([`crate::config::transfer`]).
//!
//! Ayrıştırma ([`parse`]) ve yürütme ([`execute`]) yan etkisizdir: süreç
//! başlatma, kurulum, onay sorma ve yazdırma [`CliSystem`] üzerinden yapılır;
//! testler sahte bir sistem verir, gerçek kurulum ya da ağ çağrısı olmaz.
//!
//! Çıkış kodları: `0` başarı, `1` işlem başarısız ya da sonuç yok, `2`
//! kullanım hatası; `launch` aracın kendi kodunu döndürür. `check`, acil bir
//! şey varsa `1`, hiç bakamadıysa `2` döndürür.

use crate::app::script::{self, CheckReport, UpdateReport};
use crate::app::App;
use crate::catalog::{Catalog, CatalogEntry, WorkingDirectory};
use crate::config::state::{Change, Deed, StateFile};
use crate::config::transfer::{self, AppList, TransferCommand};
use crate::config::LaunchKind;
use crate::store::install::InstallOutcome;
use crate::store::{Store, StoreEntry};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Başarı.
pub const EXIT_OK: i32 = 0;
/// İşlem başarısız ya da sonuç yok.
pub const EXIT_FAILURE: i32 = 1;
/// Kullanım hatası (bilinmeyen komut, eksik argüman, onay sorulamıyor).
pub const EXIT_USAGE: i32 = 2;

/// Genel kullanım metni.
pub const USAGE: &str = "Kullanım:
  nova                              Arayüzü açar
  nova list [--all]                 Kurulu araçları listeler (--all: hepsi)
  nova launch <id> [-- argümanlar]  Aracı bu terminalde çalıştırır
  nova store search <sorgu>         Mağaza'da arar
  nova install <id> [--yes]         Mağaza'dan kurar (--yes: onay sormadan)
  nova check [--json]               Güvenlik kontrolünün sonucunu yazar
  nova update [--json]              Bekleyen güncellemeleri listeler, kurmaz
  nova pick <dosya>                 Seçtiğin komutu boş dosyaya yazar
  nova export [--force] [DOSYA]     Uygulama listesini ve ayarları yedekler
  nova import [--dry-run] DOSYA     Yedeği birleştirir
  nova completions <bash|zsh|fish>  Kabuk tamamlama betiğini yazar
  nova man                          Man sayfasını yazar
  nova --version                    Sürümü yazar
  nova help                         Bu metni yazar

Çıkış kodları: 0 başarı, 1 başarısız ya da sonuç yok, 2 kullanım hatası.
`launch` aracın kendi çıkış kodunu döndürür. `check` bakılması gereken
acil bir şey varsa 1 döndürür.";

/// Komut satırından okunan komut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    /// `nova help`, `--help`, `-h`.
    Help,
    /// `nova --version`, `-V`, `version`.
    Version,
    /// `nova list`.
    List {
        /// Kurulu olmayanları ve gizlenenleri de göster.
        all: bool,
    },
    /// `nova launch <id> [-- argümanlar]`.
    Launch {
        /// Araç kimliği.
        id: String,
        /// Araca eklenecek argümanlar.
        args: Vec<OsString>,
    },
    /// `nova store search <sorgu>`.
    StoreSearch {
        /// Boşlukla birleştirilmiş sorgu.
        query: String,
    },
    /// `nova install <id> [--yes]`.
    Install {
        /// Mağaza kimliği.
        id: String,
        /// Onay sormadan kur.
        yes: bool,
    },
    /// `nova check [--json]`.
    Check { json: bool },
    /// `nova update [--json]`.
    Update { json: bool },
    /// `nova pick <dosya>`: arayüzü açar, `main` yürütür.
    Pick(PathBuf),
    /// `nova export` / `nova import`.
    Transfer(TransferCommand),
    /// `nova completions <kabuk>`.
    Completions(Shell),
    /// `nova man`.
    Man,
}

/// Tamamlama betiği yazılabilen kabuklar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
}

impl Shell {
    /// Hepsi, kullanım metnindeki sırayla.
    pub const ALL: [Shell; 3] = [Shell::Bash, Shell::Zsh, Shell::Fish];

    /// Komut satırındaki adı.
    pub fn name(self) -> &'static str {
        match self {
            Shell::Bash => "bash",
            Shell::Zsh => "zsh",
            Shell::Fish => "fish",
        }
    }

    /// Tamamlama betiği. Yayın paketleri aynı dosyaları kurar
    /// (`assets/shell/`).
    pub fn completion_script(self) -> &'static str {
        match self {
            Shell::Bash => BASH_COMPLETION,
            Shell::Zsh => ZSH_COMPLETION,
            Shell::Fish => FISH_COMPLETION,
        }
    }

    fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// bash tamamlaması (`assets/shell/nova.bash`).
pub const BASH_COMPLETION: &str = include_str!("../assets/shell/nova.bash");
/// zsh tamamlaması (`assets/shell/_nova`).
pub const ZSH_COMPLETION: &str = include_str!("../assets/shell/_nova");
/// fish tamamlaması (`assets/shell/nova.fish`).
pub const FISH_COMPLETION: &str = include_str!("../assets/shell/nova.fish");
/// Man sayfası (`assets/man/nova.1`).
pub const MAN_PAGE: &str = include_str!("../assets/man/nova.1");

fn usage_error(message: &str) -> String {
    format!("{message}\n\n{USAGE}")
}

fn utf8(arg: &OsString) -> Result<&str, String> {
    arg.to_str()
        .ok_or_else(|| usage_error("Argüman geçerli UTF-8 değil."))
}

/// Argümanları (`nova`'dan sonrakiler) ayrıştırır.
///
/// Argüman yoksa `None`: arayüz açılır. Bilinmeyen bir komut kullanım
/// hatasıdır; sessizce arayüzü açmaz (betikte yazım hatası fark edilsin).
pub fn parse(args: &[OsString]) -> Option<Result<CliCommand, String>> {
    if let Some(transfer) = transfer::parse_args(args) {
        return Some(transfer.map(CliCommand::Transfer));
    }
    let (first, rest) = args.split_first()?;
    Some(parse_command(first, rest))
}

fn parse_command(first: &OsString, rest: &[OsString]) -> Result<CliCommand, String> {
    let wants_help = |rest: &[OsString]| {
        rest.iter()
            .any(|a| matches!(a.to_str(), Some("-h" | "--help")))
    };
    match utf8(first)? {
        "help" | "-h" | "--help" => Ok(CliCommand::Help),
        "version" | "-V" | "--version" => Ok(CliCommand::Version),
        "list" | "ls" => {
            if wants_help(rest) {
                return Ok(CliCommand::Help);
            }
            let mut all = false;
            for arg in rest {
                match utf8(arg)? {
                    "--all" | "-a" => all = true,
                    other => return Err(usage_error(&format!("Bilinmeyen argüman: {other}"))),
                }
            }
            Ok(CliCommand::List { all })
        }
        "launch" | "run" => {
            // `--` sonrası olduğu gibi araca gider (yardım bayrağı dahil).
            let split = rest.iter().position(|a| a == "--");
            let (own, extra) = match split {
                Some(i) => (&rest[..i], rest[i + 1..].to_vec()),
                None => (rest, Vec::new()),
            };
            if wants_help(own) {
                return Ok(CliCommand::Help);
            }
            match own {
                [id] => {
                    let id = utf8(id)?;
                    if id.starts_with('-') {
                        return Err(usage_error(&format!("Bilinmeyen seçenek: {id}")));
                    }
                    Ok(CliCommand::Launch {
                        id: id.to_string(),
                        args: extra,
                    })
                }
                [] => Err(usage_error("Başlatılacak aracın kimliğini ver.")),
                _ => Err(usage_error(
                    "Fazla argüman. Araca argüman vermek için '--' kullan: \
                     nova launch <id> -- <argümanlar>",
                )),
            }
        }
        "store" => {
            let Some((sub, terms)) = rest.split_first() else {
                return Err(usage_error(
                    "Mağaza komutu eksik: nova store search <sorgu>",
                ));
            };
            match utf8(sub)? {
                "search" | "find" => {
                    if wants_help(terms) {
                        return Ok(CliCommand::Help);
                    }
                    let words = terms.iter().map(utf8).collect::<Result<Vec<_>, _>>()?;
                    let query = words.join(" ").trim().to_string();
                    if query.is_empty() {
                        return Err(usage_error("Aranacak bir şey yaz."));
                    }
                    Ok(CliCommand::StoreSearch { query })
                }
                "-h" | "--help" | "help" => Ok(CliCommand::Help),
                other => Err(usage_error(&format!("Bilinmeyen mağaza komutu: {other}"))),
            }
        }
        "install" => {
            if wants_help(rest) {
                return Ok(CliCommand::Help);
            }
            let mut yes = false;
            let mut id: Option<String> = None;
            for arg in rest {
                match utf8(arg)? {
                    "--yes" | "-y" => yes = true,
                    a if a.starts_with('-') => {
                        return Err(usage_error(&format!("Bilinmeyen seçenek: {a}")))
                    }
                    _ if id.is_some() => {
                        return Err(usage_error("Tek seferde bir uygulama kurulur."))
                    }
                    a => id = Some(a.to_string()),
                }
            }
            match id {
                Some(id) => Ok(CliCommand::Install { id, yes }),
                None => Err(usage_error("Kurulacak uygulamanın kimliğini ver.")),
            }
        }
        command @ ("check" | "update" | "updates") => {
            if wants_help(rest) {
                return Ok(CliCommand::Help);
            }
            let mut json = false;
            for arg in rest {
                match utf8(arg)? {
                    "--json" => json = true,
                    other if command == "check" => {
                        return Err(usage_error(&format!("Bilinmeyen argüman: {other}")))
                    }
                    other => {
                        return Err(usage_error(&format!(
                            "Bilinmeyen argüman: {other}. 'nova update' yalnızca listeler; \
                             kurmak için Nova'yı aç."
                        )))
                    }
                }
            }
            Ok(match command {
                "check" => CliCommand::Check { json },
                _ => CliCommand::Update { json },
            })
        }
        "pick" => match rest {
            _ if wants_help(rest) => Ok(CliCommand::Help),
            [file] => Ok(CliCommand::Pick(file.into())),
            _ => Err(usage_error("Komutun yazılacağı boş dosyayı ver.")),
        },
        "completions" => match rest {
            [] => Err(usage_error(
                "Kabuk adı ver: nova completions <bash|zsh|fish>",
            )),
            [shell] => match utf8(shell)? {
                "-h" | "--help" => Ok(CliCommand::Help),
                name => Shell::parse(name)
                    .map(CliCommand::Completions)
                    .ok_or_else(|| {
                        usage_error(&format!("Bilinmeyen kabuk: {name} (bash, zsh ya da fish)"))
                    }),
            },
            _ => Err(usage_error("Tek bir kabuk adı ver.")),
        },
        "man" => {
            if wants_help(rest) {
                return Ok(CliCommand::Help);
            }
            match rest {
                [] => Ok(CliCommand::Man),
                _ => Err(usage_error("'nova man' argüman almaz.")),
            }
        }
        other => Err(usage_error(&format!("Bilinmeyen komut: {other}"))),
    }
}

/// Komutların dış dünyaya dokunan işleri. Testlerde sahtesi kullanılır.
pub trait CliSystem {
    /// Standart çıktıya yazar.
    fn out(&mut self, text: &str);
    /// Standart hataya yazar.
    fn err(&mut self, text: &str);
    /// Programı PATH'te arar.
    fn locate(&self, executable: &str) -> Option<PathBuf>;
    /// Programı bu terminalde (stdin/stdout/stderr miras) çalıştırıp bekler;
    /// çıkış kodunu döner.
    fn run_foreground(
        &mut self,
        program: &Path,
        args: &[OsString],
        cwd: &Path,
    ) -> Result<i32, String>;
    /// Evet/hayır sorar. Terminal yoksa (betik, boru) `None`.
    fn confirm(&mut self, question: &str) -> Option<bool>;
    /// Mağaza kaydını kurar. Onay çağıran tarafta alınmıştır.
    fn install(&mut self, entry: &StoreEntry) -> Result<InstallOutcome, String>;
    /// Güvenlik kontrolünü çalıştırır; makinede bir şey değiştirmez.
    fn check(&mut self) -> Result<CheckReport, String>;
    /// Bekleyen güncellemeleri arar; kurmaz.
    fn updates(&mut self) -> Result<UpdateReport, String>;
    /// Yedeğe yazılacak kurulu uygulamalar.
    fn apps(&mut self) -> Result<AppList, String>;
}

/// Komutların okuduğu veriler.
pub struct CliContext {
    /// Araç kataloğu (gömülü + `config.toml`); durumdaki özel araçlar
    /// [`CliContext::with_state`] ile eklenir.
    pub catalog: Catalog,
    /// Mağaza kataloğu (yerel, imzalı kopya ya da gömülü).
    pub store: Store,
    /// `state.toml` yolu.
    pub state_path: Option<PathBuf>,
    /// Ev dizini.
    pub home: Option<PathBuf>,
    /// Kabuğun çalışma dizini (`launch` için).
    pub cwd: PathBuf,
    /// Gizlenen araçlar.
    pub hidden: Vec<String>,
}

impl CliContext {
    /// Durum dosyasındaki özel araçları ve gizlenenleri ekler.
    pub fn with_state(mut self, state: &StateFile) -> Self {
        for tool in &state.custom_tools {
            if self.catalog.entries().iter().any(|e| e.id == tool.id) {
                continue;
            }
            let _ = self.catalog.insert_entry(tool.clone());
        }
        self.hidden = state.hidden_tools.iter().cloned().collect();
        self
    }
}

/// Komutu yürütür; çıkış kodunu döner.
pub fn execute(command: CliCommand, ctx: &CliContext, sys: &mut dyn CliSystem) -> i32 {
    match command {
        CliCommand::Help => {
            sys.out(&format!("{USAGE}\n"));
            EXIT_OK
        }
        CliCommand::Version => {
            sys.out(&format!("nova {}\n", env!("CARGO_PKG_VERSION")));
            EXIT_OK
        }
        CliCommand::List { all } => list(ctx, sys, all),
        CliCommand::Launch { id, args } => launch(ctx, sys, &id, &args),
        CliCommand::StoreSearch { query } => store_search(ctx, sys, &query),
        CliCommand::Install { id, yes } => install(ctx, sys, &id, yes),
        CliCommand::Check { json } => check(sys, json),
        CliCommand::Update { json } => update(sys, json),
        // Arayüz ister; `main` buraya göndermez.
        CliCommand::Pick(_) => EXIT_USAGE,
        CliCommand::Completions(shell) => {
            sys.out(shell.completion_script());
            EXIT_OK
        }
        CliCommand::Man => {
            sys.out(MAN_PAGE);
            EXIT_OK
        }
        CliCommand::Transfer(command) => {
            let (state, home) = (ctx.state_path.as_deref(), ctx.home.as_deref());
            let mut trouble = None;
            let mut list = || match sys.apps() {
                Ok(list) => list,
                // Uygulamalara bakılamaması ayarların yedeğini engellemez.
                Err(error) => {
                    trouble = Some(error);
                    AppList::default()
                }
            };
            let result = transfer::run_command(command, state, home, &mut list);
            if let Some(error) = trouble {
                sys.err(&format!("nova: uygulama listesi yazılamadı: {error}\n"));
            }
            match result {
                Ok(text) => {
                    sys.out(&text);
                    EXIT_OK
                }
                Err(message) => {
                    sys.err(&format!("nova: {message}\n"));
                    EXIT_USAGE
                }
            }
        }
    }
}

fn check(sys: &mut dyn CliSystem, json: bool) -> i32 {
    let report = match sys.check() {
        Ok(report) => report,
        Err(message) => {
            sys.err(&format!("nova: {message}\n"));
            return EXIT_USAGE;
        }
    };
    if json {
        sys.out(&as_json(&report));
    } else {
        for check in &report.checks {
            let text = cell(check.text.as_deref().unwrap_or_default());
            let (status, title) = (check.status.name(), cell(&check.title));
            sys.out(&format!("{status}\t{}\t{title}\t{text}\n", check.id));
        }
        if let Some(new) = &report.new {
            for (kind, names) in [
                ("door", &new.doors),
                ("account", &new.accounts),
                ("admin", &new.admins),
            ] {
                for name in names {
                    sys.out(&format!("new\t{kind}\t{}\n", cell(name)));
                }
            }
        }
    }
    if report.ok {
        EXIT_OK
    } else {
        EXIT_FAILURE
    }
}

fn update(sys: &mut dyn CliSystem, json: bool) -> i32 {
    let report = match sys.updates() {
        Ok(report) => report,
        Err(message) => {
            sys.err(&format!("nova: {message}\n"));
            return EXIT_FAILURE;
        }
    };
    if json {
        sys.out(&as_json(&report));
        return EXIT_OK;
    }
    if let Some(packages) = report.packages {
        let (waiting, security) = (packages.waiting, packages.security);
        sys.out(&format!("packages\t{waiting}\t{security}\n"));
    }
    if report.reboot {
        sys.out("reboot\n");
    }
    for app in &report.apps {
        let kind = if app.known { "app" } else { "maybe" };
        let command = app.command.as_deref().unwrap_or_default();
        sys.out(&format!(
            "{kind}\t{}\t{}\t{}\t{}\n",
            app.id,
            cell(&app.name),
            cell(&app.note),
            cell(command)
        ));
    }
    EXIT_OK
}

fn as_json(report: &impl serde::Serialize) -> String {
    let text = serde_json::to_string_pretty(report).expect("rapor düz veridir");
    format!("{text}\n")
}

/// Sekme ve satır sonu bir sütunu bölmesin.
fn cell(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn list(ctx: &CliContext, sys: &mut dyn CliSystem, all: bool) -> i32 {
    for entry in ctx.catalog.entries() {
        let hidden = ctx.hidden.contains(&entry.id);
        let installed = sys.locate(&entry.executable).is_some();
        if !all && (hidden || !installed) {
            continue;
        }
        let mut line = format!(
            "{}\t{}\t{}",
            entry.id,
            cell(&entry.name),
            cell(&entry.category)
        );
        if all {
            let status = match (installed, hidden) {
                (_, true) => "gizli",
                (true, false) => "kurulu",
                (false, false) => "kurulu değil",
            };
            line.push('\t');
            line.push_str(status);
        }
        line.push('\n');
        sys.out(&line);
    }
    EXIT_OK
}

fn find_tool<'a>(ctx: &'a CliContext, id: &str) -> Option<&'a CatalogEntry> {
    ctx.catalog.entries().iter().find(|e| e.id == id)
}

fn launch(ctx: &CliContext, sys: &mut dyn CliSystem, id: &str, extra: &[OsString]) -> i32 {
    let Some(entry) = find_tool(ctx, id) else {
        let hint = if ctx.store.get_by_id(id).is_some() {
            format!(" Mağaza'da var: nova install {id}")
        } else {
            " Kimlikleri görmek için: nova list --all".to_string()
        };
        sys.err(&format!("nova: '{id}' araçlarında yok.{hint}\n"));
        return EXIT_FAILURE;
    };
    match entry.launch_kind {
        LaunchKind::CommandHelp => {
            return match &entry.help_text {
                Some(text) => {
                    sys.out(&format!("{}\n", text.trim_end()));
                    EXIT_OK
                }
                None => {
                    sys.err(&format!(
                        "nova: '{}' için kullanım metni tanımlı değil.\n",
                        entry.name
                    ));
                    EXIT_FAILURE
                }
            };
        }
        LaunchKind::ShellIntegrationInfo => {
            let text = entry.info_text.clone().unwrap_or_else(|| {
                format!(
                    "'{}' Nova'dan başlatılmaz; kabuk entegrasyonu gerektirir.",
                    entry.name
                )
            });
            sys.out(&format!("{}\n", text.trim_end()));
            return EXIT_OK;
        }
        LaunchKind::Interactive | LaunchKind::CustomCommand => {}
    }
    let Some(program) = sys.locate(&entry.executable) else {
        let hint = if ctx.store.get_by_id(&entry.id).is_some() {
            format!(" Kurmak için: nova install {}", entry.id)
        } else {
            String::new()
        };
        sys.err(&format!(
            "nova: '{}' kurulu değil; '{}' PATH'te yok.{hint}\n",
            entry.name, entry.executable
        ));
        return EXIT_FAILURE;
    };
    // Arayüz aracı yeni sekmede açtığı için "geçerli dizin" orada ev
    // dizinidir. Komut satırında ise kabuğun dizini anlamlıdır.
    let cwd = match &entry.working_directory {
        WorkingDirectory::Current => Ok(ctx.cwd.clone()),
        other => other.resolve(ctx.home.as_deref().unwrap_or(Path::new("")), &entry.name),
    };
    let cwd = match cwd {
        Ok(dir) => dir,
        Err(e) => {
            sys.err(&format!("nova: {e}\n"));
            return EXIT_FAILURE;
        }
    };
    // Arayüzle aynı kural: kayıtlı argümanlar yalnızca özel komutlarda.
    let mut args: Vec<OsString> = if entry.launch_kind == LaunchKind::CustomCommand {
        entry.args.iter().map(OsString::from).collect()
    } else {
        Vec::new()
    };
    args.extend(extra.iter().cloned());
    match sys.run_foreground(&program, &args, &cwd) {
        Ok(code) => code,
        Err(e) => {
            sys.err(&format!("nova: '{}' başlatılamadı: {e}\n", entry.name));
            EXIT_FAILURE
        }
    }
}

fn store_search(ctx: &CliContext, sys: &mut dyn CliSystem, raw: &str) -> i32 {
    let Some(query) = crate::search::Query::new(raw) else {
        sys.err(&format!("nova: {}\n", usage_error("Aranacak bir şey yaz.")));
        return EXIT_USAGE;
    };
    let host = crate::store::CpuArch::host();
    let mut hits: Vec<_> = ctx
        .store
        .entries()
        .iter()
        .filter(|e| host.is_none_or(|arch| e.supports_arch(arch)))
        .filter_map(|e| e.search_rank(&query).map(|r| (r, e)))
        .collect();
    // Kararlı: aynı düzeydekiler katalog sırasını korur.
    hits.sort_by_key(|(r, _)| *r);
    if hits.is_empty() {
        sys.err(&format!("nova: Mağaza'da '{raw}' için sonuç yok.\n"));
        return EXIT_FAILURE;
    }
    for (_, entry) in hits {
        let status = if sys.locate(&entry.executable).is_some() {
            "kurulu"
        } else {
            "-"
        };
        sys.out(&format!(
            "{}\t{}\t{}\t{}\n",
            entry.id,
            cell(&entry.name),
            status,
            cell(&entry.description)
        ));
    }
    EXIT_OK
}

fn install(ctx: &CliContext, sys: &mut dyn CliSystem, id: &str, yes: bool) -> i32 {
    let Some(entry) = ctx.store.get_by_id(id) else {
        sys.err(&format!(
            "nova: Mağaza'da '{id}' yok. Aramak için: nova store search {id}\n"
        ));
        return EXIT_FAILURE;
    };
    if let Some(arch) = crate::store::CpuArch::host() {
        if !entry.supports_arch(arch) {
            sys.err(&format!(
                "nova: '{}' bu mimaride ({}) desteklenmiyor.\n",
                entry.name,
                arch.as_str()
            ));
            return EXIT_FAILURE;
        }
    }
    if sys.locate(&entry.executable).is_some() {
        sys.out(&format!(
            "'{}' zaten kurulu ('{}' PATH'te).\n",
            entry.name, entry.executable
        ));
        return EXIT_OK;
    }
    if !entry.install_method.is_installable() {
        let mut text = format!(
            "nova: '{}' Nova ile kurulmaz; resmî yönergeyi izle: {}\n",
            entry.name, entry.source
        );
        if let Some(notes) = entry.install_notes.as_deref() {
            for line in notes.lines().filter(|l| !l.trim().is_empty()) {
                text.push_str(&format!("  {}\n", line.trim()));
            }
        }
        sys.err(&text);
        return EXIT_FAILURE;
    }
    if entry.install_method.is_package_manager() {
        if let Some(aur) = crate::store::install::entry_aur_only(entry) {
            sys.err(&format!(
                "nova: {}\n",
                crate::store::host::aur_only_message(&entry.name, &aur)
            ));
            return EXIT_FAILURE;
        }
    }

    // Arayüzdeki onay penceresinin aynısı; son satır ("Enter onaylar") hariç.
    let confirmation = crate::store::install::prepare_confirmation(entry);
    let question = confirmation.question_text();
    let mut lines: Vec<&str> = question.lines().collect();
    lines.pop();
    sys.out(&format!("{}\n", lines.join("\n")));

    if !yes {
        match sys.confirm("Kurulsun mu? [e/H] ") {
            Some(true) => {}
            Some(false) => {
                sys.err("Vazgeçildi; hiçbir şey kurulmadı.\n");
                return EXIT_FAILURE;
            }
            None => {
                sys.err(
                    "nova: Onay sorulamıyor (terminal yok). Betikte kurmak için \
                     --yes ver: nova install <id> --yes\n",
                );
                return EXIT_USAGE;
            }
        }
    }

    match sys.install(entry) {
        Ok(outcome) => {
            sys.out(&format!("✓ {}\n", outcome.summary));
            if let Some(warning) = register_in_catalog(ctx, entry) {
                sys.err(&format!("Uyarı: {warning}\n"));
            }
            remember_install(ctx, entry);
            EXIT_OK
        }
        Err(e) => {
            sys.err(&format!("nova: '{}' kurulamadı: {e}\n", entry.name));
            EXIT_FAILURE
        }
    }
}

/// Arayüzdeki gibi: kurulan Mağaza uygulaması Araçlarım'da yoksa özel araç
/// olarak `state.toml`'a eklenir. Hata kurulumu başarısız saymaz.
fn register_in_catalog(ctx: &CliContext, entry: &StoreEntry) -> Option<String> {
    if ctx.hidden.contains(&entry.id) {
        return None;
    }
    let already = ctx
        .catalog
        .entries()
        .iter()
        .any(|e| crate::store::sync::catalog_matches_store(&e.id, &e.executable, entry));
    if already {
        return None;
    }
    let path = ctx.state_path.as_deref()?;
    let tool = crate::store::sync::tool_entry_from_store(entry);
    let (mut state, _) = match transfer::read_state(path) {
        Ok(read) => read,
        Err(e) => return Some(format!("'{}' Araçlarım'a eklenemedi: {e}", entry.name)),
    };
    if state.custom_tools.iter().any(|t| t.id == tool.id) {
        return None;
    }
    state.custom_tools.push(tool);
    crate::config::state::save_state(path, &state)
        .err()
        .map(|e| format!("'{}' Araçlarım'a eklenemedi: {e}", entry.name))
}

/// Kurulumu "Nova ne değiştirdi?" listesine yazar. Yazılamaması kurulumu
/// etkilemez. Dosya daha yoksa oluşturulmaz: arayüz ilk açılışı ondan anlar.
fn remember_install(ctx: &CliContext, entry: &StoreEntry) {
    let Some(path) = ctx.state_path.as_deref() else {
        return;
    };
    let Ok((mut state, true)) = transfer::read_state(path) else {
        return;
    };
    state.remember_change(Change {
        deed: Deed::Installed,
        id: entry.id.clone(),
        name: entry.name.clone(),
        answer: None,
        at: crate::app::now_secs(),
        partly: false,
    });
    let _ = crate::config::state::save_state(path, &state);
}

/// Gerçek sistem: süreçler, terminal, PATH ve kurulum.
#[derive(Debug, Default)]
pub struct RealSystem;

impl CliSystem for RealSystem {
    fn out(&mut self, text: &str) {
        use std::io::Write;
        let mut out = std::io::stdout();
        let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
    }

    fn err(&mut self, text: &str) {
        eprint!("{text}");
    }

    fn locate(&self, executable: &str) -> Option<PathBuf> {
        match crate::detection::resolve(executable) {
            (crate::detection::InstalledStatus::Installed, path) => path,
            _ => None,
        }
    }

    fn run_foreground(
        &mut self,
        program: &Path,
        args: &[OsString],
        cwd: &Path,
    ) -> Result<i32, String> {
        let status = std::process::Command::new(program)
            .args(args)
            .current_dir(cwd)
            .status()
            .map_err(|e| e.to_string())?;
        if let Some(code) = status.code() {
            return Ok(code);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            if let Some(signal) = status.signal() {
                return Ok(128 + signal);
            }
        }
        Ok(EXIT_FAILURE)
    }

    fn confirm(&mut self, question: &str) -> Option<bool> {
        use std::io::{BufRead, IsTerminal, Write};
        if !std::io::stdin().is_terminal() {
            return None;
        }
        let mut out = std::io::stdout();
        let _ = out
            .write_all(question.as_bytes())
            .and_then(|()| out.flush());
        let mut answer = String::new();
        std::io::stdin().lock().read_line(&mut answer).ok()?;
        Some(is_yes(&answer))
    }

    fn install(&mut self, entry: &StoreEntry) -> Result<InstallOutcome, String> {
        use crate::store::install as inst;
        if entry.install_method.is_package_manager() {
            // Arayüzden farklı olarak çıktı gizlenmez: paket yöneticisi bu
            // terminalde konuşur, sudo parolası da burada sorulur.
            if crate::store::native_cli::native_install_kind(entry).is_some() {
                return inst::install_via_package_manager(entry).map_err(|e| e.to_string());
            }
            let plan = inst::resolve_entry_install_plan(entry).ok_or_else(|| {
                format!(
                    "'{}' için bu sisteme uygun kurulum komutu bulunamadı.",
                    entry.name
                )
            })?;
            return inst::run_package_manager_argv(
                entry,
                &plan,
                inst::PmOperation::Install,
                inst::PmIoMode::Inherited,
            )
            .map_err(|e| e.to_string());
        }
        let dest = crate::store::store_app_dir(&entry.id)
            .ok_or("Kurulum dizini belirlenemedi ($HOME bulunamadı).")?;
        self.err("İndiriliyor ve SHA-256 doğrulanıyor…\n");
        let downloader = crate::store::http::HttpDownloader::new();
        inst::install_app(entry, &dest, &downloader).map_err(|e| e.to_string())
    }

    fn check(&mut self) -> Result<CheckReport, String> {
        let report = self.open()?.check_for_script();
        report.ok_or_else(|| "bu sistem için güvenlik kontrolü yok.".into())
    }

    fn updates(&mut self) -> Result<UpdateReport, String> {
        let report = self.open()?.updates_for_script();
        report.ok_or_else(|| "güncellemelere bakılamadı.".into())
    }

    fn apps(&mut self) -> Result<AppList, String> {
        Ok(script::open()?.0.apps_for_script())
    }
}

impl RealSystem {
    fn open(&mut self) -> Result<App, String> {
        let (app, warning) = script::open()?;
        if let Some(warning) = warning {
            self.err(&format!("nova: uyarı: {warning}\n"));
        }
        Ok(app)
    }
}

/// `e`, `evet`, `y`, `yes` (büyük/küçük harf fark etmez) evettir; gerisi hayır.
pub fn is_yes(answer: &str) -> bool {
    matches!(
        answer.trim().to_lowercase().as_str(),
        "e" | "evet" | "y" | "yes"
    )
}

#[cfg(test)]
mod tests;
