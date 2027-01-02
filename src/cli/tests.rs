//! `nova` alt komutları: gerçek süreç, kurulum ve ağ yok; her şey sahte
//! [`CliSystem`] üzerinden kaydedilir.

use super::*;
use crate::config::ToolEntry;
use crate::store::install::InstallOutcome;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "nova-cli-{name}-{}-{nanos}-{n}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

fn parsed(args: &[&str]) -> CliCommand {
    parse(&os(args)).expect("komut").expect("geçerli")
}

fn parse_error(args: &[&str]) -> String {
    parse(&os(args)).expect("komut").expect_err("hata")
}

#[derive(Default)]
struct Fake {
    out: String,
    err: String,
    on_path: Vec<String>,
    runs: Vec<(PathBuf, Vec<OsString>, PathBuf)>,
    exit_code: i32,
    answer: Option<bool>,
    questions: Vec<String>,
    installs: Vec<String>,
    install_fails: bool,
    check: Option<CheckReport>,
    updates: Option<UpdateReport>,
    apps: Option<AppList>,
}

impl CliSystem for Fake {
    fn out(&mut self, text: &str) {
        self.out.push_str(text);
    }
    fn err(&mut self, text: &str) {
        self.err.push_str(text);
    }
    fn locate(&self, executable: &str) -> Option<PathBuf> {
        self.on_path
            .iter()
            .any(|p| p == executable)
            .then(|| PathBuf::from("/sahte/bin").join(executable))
    }
    fn run_foreground(
        &mut self,
        program: &Path,
        args: &[OsString],
        cwd: &Path,
    ) -> Result<i32, String> {
        self.runs
            .push((program.to_path_buf(), args.to_vec(), cwd.to_path_buf()));
        Ok(self.exit_code)
    }
    fn confirm(&mut self, question: &str) -> Option<bool> {
        self.questions.push(question.to_string());
        self.answer
    }
    fn install(&mut self, entry: &StoreEntry) -> Result<InstallOutcome, String> {
        self.installs.push(entry.id.clone());
        if self.install_fails {
            return Err("sahte hata".into());
        }
        Ok(InstallOutcome {
            app_id: entry.id.clone(),
            app_name: entry.name.clone(),
            version: "1.0.0".into(),
            executable_path: PathBuf::from("/sahte/bin").join(&entry.executable),
            install_dir: PathBuf::from("/sahte"),
            summary: format!("'{}' kuruldu", entry.name),
        })
    }
    fn check(&mut self) -> Result<CheckReport, String> {
        self.check.clone().ok_or_else(|| "kontrol yok".into())
    }
    fn updates(&mut self) -> Result<UpdateReport, String> {
        self.updates.clone().ok_or_else(|| "bakılamadı".into())
    }
    fn apps(&mut self) -> Result<AppList, String> {
        self.apps.clone().ok_or_else(|| "bakılamadı".into())
    }
}

fn tool(id: &str, executable: &str) -> ToolEntry {
    ToolEntry {
        id: id.into(),
        name: format!("{id} adı"),
        description: "açıklama".into(),
        category: "Özel Araçlar".into(),
        executable: executable.into(),
        ..ToolEntry::default()
    }
}

const STORE: &str = r#"
[[apps]]
id = "ripgrep"
name = "ripgrep"
description = "Hızlı metin arama"
category = "Günlük"
source = "https://example.org/rg"
license = "MIT"
executable = "rg"
install_method = "download_archive"
version = "1.0.0"
download_url = "https://example.org/rg.tar.gz"
checksum = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"

[[apps]]
id = "elle"
name = "Elle Kurulan"
description = "Resmî betikle kurulur"
category = "Günlük"
source = "https://example.org/elle"
license = "MIT"
executable = "elle-kur"
install_method = "manual"
install_notes = "Resmî sayfadaki adımları izle."

[[apps]]
id = "bat"
name = "bat"
description = "Renkli cat; ripgrep ile iyi gider"
category = "Günlük"
source = "https://example.org/bat"
license = "MIT"
executable = "bat"
install_method = "download_archive"
version = "1.0.0"
download_url = "https://example.org/bat.tar.gz"
checksum = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
"#;

fn store() -> Store {
    let file: crate::store::StoreFile = toml::from_str(STORE).unwrap();
    Store::from_entries(file.apps).unwrap()
}

fn ctx(dir: &Path) -> CliContext {
    let mut catalog = Catalog::default();
    catalog.insert_entry(tool("btop", "btop")).unwrap();
    catalog.insert_entry(tool("yok", "yok-program")).unwrap();
    let mut custom = tool("sunucu", "ssh");
    custom.launch_kind = LaunchKind::CustomCommand;
    custom.args = vec!["kullanici@sunucu".into()];
    custom.working_directory = "home".into();
    catalog.insert_entry(custom).unwrap();
    let mut help = tool("yardim", "yardim-programi");
    help.launch_kind = LaunchKind::CommandHelp;
    help.help_text = Some("kullanım: yardim [seçenek]\n".into());
    catalog.insert_entry(help).unwrap();
    CliContext {
        catalog,
        store: store(),
        state_path: Some(dir.join("state.toml")),
        home: Some(dir.to_path_buf()),
        cwd: dir.join("calisma"),
        hidden: Vec::new(),
    }
}

// --- ayrıştırma -----------------------------------------------------------

#[test]
fn no_arguments_open_the_interface() {
    assert_eq!(parse(&[]), None);
}

#[test]
fn parses_every_command() {
    assert_eq!(parsed(&["help"]), CliCommand::Help);
    assert_eq!(parsed(&["--version"]), CliCommand::Version);
    assert_eq!(parsed(&["list"]), CliCommand::List { all: false });
    assert_eq!(parsed(&["list", "--all"]), CliCommand::List { all: true });
    assert_eq!(
        parsed(&["launch", "btop"]),
        CliCommand::Launch {
            id: "btop".into(),
            args: vec![]
        }
    );
    assert_eq!(
        parsed(&["store", "search", "hızlı", "arama"]),
        CliCommand::StoreSearch {
            query: "hızlı arama".into()
        }
    );
    assert_eq!(
        parsed(&["install", "--yes", "ripgrep"]),
        CliCommand::Install {
            id: "ripgrep".into(),
            yes: true
        }
    );
    assert!(matches!(
        parsed(&["export"]),
        CliCommand::Transfer(TransferCommand::Export { .. })
    ));
}

#[test]
fn everything_after_double_dash_goes_to_the_tool() {
    assert_eq!(
        parsed(&["launch", "btop", "--", "--help", "-d", "1"]),
        CliCommand::Launch {
            id: "btop".into(),
            args: os(&["--help", "-d", "1"])
        }
    );
    // `--` öncesindeki --help Nova'nın yardımıdır.
    assert_eq!(parsed(&["launch", "--help"]), CliCommand::Help);
}

#[test]
fn usage_errors_name_the_problem_and_show_usage() {
    for (args, expected) in [
        (&["frobnicate"][..], "Bilinmeyen komut: frobnicate"),
        (&["launch"][..], "kimliğini ver"),
        (&["launch", "a", "b"][..], "'--' kullan"),
        (&["store"][..], "Mağaza komutu eksik"),
        (&["store", "list"][..], "Bilinmeyen mağaza komutu"),
        (&["store", "search"][..], "Aranacak"),
        (&["install"][..], "kimliğini ver"),
        (&["install", "a", "b"][..], "Tek seferde"),
        (&["install", "--force", "a"][..], "Bilinmeyen seçenek"),
        (&["list", "x"][..], "Bilinmeyen argüman"),
    ] {
        let message = parse_error(args);
        assert!(message.contains(expected), "{args:?}: {message}");
        assert!(message.contains("Kullanım:"), "{args:?}");
    }
}

// --- list ----------------------------------------------------------------

#[test]
fn list_shows_installed_visible_tools_as_tab_separated_lines() {
    let dir = temp_dir("list");
    let mut c = ctx(&dir);
    c.hidden = vec!["sunucu".into()];
    let mut sys = Fake {
        on_path: vec!["btop".into(), "ssh".into()],
        ..Fake::default()
    };
    assert_eq!(execute(CliCommand::List { all: false }, &c, &mut sys), 0);
    assert_eq!(sys.out, "btop\tbtop adı\tÖzel Araçlar\n");

    let mut sys = Fake {
        on_path: vec!["btop".into(), "ssh".into()],
        ..Fake::default()
    };
    execute(CliCommand::List { all: true }, &c, &mut sys);
    assert!(sys
        .out
        .contains("yok\tyok adı\tÖzel Araçlar\tkurulu değil\n"));
    assert!(sys
        .out
        .contains("sunucu\tsunucu adı\tÖzel Araçlar\tgizli\n"));
    assert!(sys.out.contains("btop\tbtop adı\tÖzel Araçlar\tkurulu\n"));
}

// --- launch --------------------------------------------------------------

#[test]
fn launch_runs_the_tool_here_in_the_shell_directory_and_returns_its_code() {
    let dir = temp_dir("launch");
    let c = ctx(&dir);
    let mut sys = Fake {
        on_path: vec!["btop".into()],
        exit_code: 7,
        ..Fake::default()
    };
    let code = execute(
        CliCommand::Launch {
            id: "btop".into(),
            args: os(&["-d", "1"]),
        },
        &c,
        &mut sys,
    );
    assert_eq!(code, 7, "aracın kodu döner");
    assert_eq!(
        sys.runs,
        vec![(
            PathBuf::from("/sahte/bin/btop"),
            os(&["-d", "1"]),
            dir.join("calisma")
        )]
    );
}

#[test]
fn custom_commands_keep_their_saved_arguments_and_directory() {
    let dir = temp_dir("custom");
    let c = ctx(&dir);
    let mut sys = Fake {
        on_path: vec!["ssh".into()],
        ..Fake::default()
    };
    execute(
        CliCommand::Launch {
            id: "sunucu".into(),
            args: os(&["uptime"]),
        },
        &c,
        &mut sys,
    );
    assert_eq!(sys.runs[0].1, os(&["kullanici@sunucu", "uptime"]));
    // macOS'ta geçici klasörün yolu bir bağlantıdan geçer.
    let dir = crate::process::plain_path(std::fs::canonicalize(&dir).unwrap());
    assert_eq!(sys.runs[0].2, dir, "home dizini");
}

#[test]
fn help_tools_print_their_text_without_running_anything() {
    let dir = temp_dir("help");
    let c = ctx(&dir);
    let mut sys = Fake::default();
    let code = execute(
        CliCommand::Launch {
            id: "yardim".into(),
            args: vec![],
        },
        &c,
        &mut sys,
    );
    assert_eq!(code, 0);
    assert_eq!(sys.out, "kullanım: yardim [seçenek]\n");
    assert!(sys.runs.is_empty());
}

#[test]
fn launch_refuses_unknown_and_missing_tools_with_a_hint() {
    let dir = temp_dir("missing");
    let c = ctx(&dir);
    let mut sys = Fake::default();
    let code = execute(
        CliCommand::Launch {
            id: "ripgrep".into(),
            args: vec![],
        },
        &c,
        &mut sys,
    );
    assert_eq!(code, EXIT_FAILURE);
    assert!(sys.err.contains("nova install ripgrep"), "{}", sys.err);

    let mut sys = Fake::default();
    let code = execute(
        CliCommand::Launch {
            id: "yok".into(),
            args: vec![],
        },
        &c,
        &mut sys,
    );
    assert_eq!(code, EXIT_FAILURE);
    assert!(sys.err.contains("kurulu değil"), "{}", sys.err);
    assert!(sys.runs.is_empty());
}

// --- store search --------------------------------------------------------

#[test]
fn store_search_lists_best_match_first_with_install_status() {
    let dir = temp_dir("search");
    let c = ctx(&dir);
    let mut sys = Fake {
        on_path: vec!["bat".into()],
        ..Fake::default()
    };
    let code = execute(
        CliCommand::StoreSearch {
            query: "ripgrep".into(),
        },
        &c,
        &mut sys,
    );
    assert_eq!(code, 0);
    let lines: Vec<&str> = sys.out.lines().collect();
    assert_eq!(lines[0], "ripgrep\tripgrep\t-\tHızlı metin arama");
    // bat yalnızca açıklamada geçiyor: sonra gelir, kurulu görünür.
    assert_eq!(
        lines[1],
        "bat\tbat\tkurulu\tRenkli cat; ripgrep ile iyi gider"
    );
    assert_eq!(lines.len(), 2);
}

#[test]
fn store_search_without_results_fails_quietly_on_stdout() {
    let dir = temp_dir("nohit");
    let mut sys = Fake::default();
    let code = execute(
        CliCommand::StoreSearch {
            query: "zzzqqq".into(),
        },
        &ctx(&dir),
        &mut sys,
    );
    assert_eq!(code, EXIT_FAILURE);
    assert!(sys.out.is_empty());
    assert!(sys.err.contains("sonuç yok"));
}

// --- install -------------------------------------------------------------

fn install_cmd(id: &str, yes: bool) -> CliCommand {
    CliCommand::Install { id: id.into(), yes }
}

#[test]
fn install_shows_the_plan_asks_and_installs_on_yes() {
    let dir = temp_dir("install-yes");
    let c = ctx(&dir);
    let mut sys = Fake {
        answer: Some(true),
        ..Fake::default()
    };
    assert_eq!(execute(install_cmd("ripgrep", false), &c, &mut sys), 0);
    assert!(sys.out.contains("'ripgrep' kurulsun mu?"), "{}", sys.out);
    assert!(sys.out.contains("SHA-256"), "{}", sys.out);
    assert!(!sys.out.contains("Enter onaylar"), "arayüz ipucu yazılmaz");
    assert_eq!(sys.questions, vec!["Kurulsun mu? [e/H] ".to_string()]);
    assert_eq!(sys.installs, vec!["ripgrep".to_string()]);
    assert!(sys.out.contains("✓ 'ripgrep' kuruldu"));

    // Araçlarım'da olmadığı için özel araç olarak eklenir.
    let (state, _) = transfer::read_state(&dir.join("state.toml")).unwrap();
    assert!(state.custom_tools.iter().any(|t| t.id == "ripgrep"));
}

#[test]
fn install_does_nothing_on_no() {
    let dir = temp_dir("install-no");
    let mut sys = Fake {
        answer: Some(false),
        ..Fake::default()
    };
    assert_eq!(
        execute(install_cmd("ripgrep", false), &ctx(&dir), &mut sys),
        EXIT_FAILURE
    );
    assert!(sys.installs.is_empty());
    assert!(!dir.join("state.toml").exists());
}

#[test]
fn install_without_a_terminal_needs_yes() {
    let dir = temp_dir("install-script");
    let c = ctx(&dir);
    let mut sys = Fake::default(); // answer: None → terminal yok
    assert_eq!(
        execute(install_cmd("ripgrep", false), &c, &mut sys),
        EXIT_USAGE
    );
    assert!(sys.err.contains("--yes"), "{}", sys.err);
    assert!(sys.installs.is_empty());

    let mut sys = Fake::default();
    assert_eq!(execute(install_cmd("ripgrep", true), &c, &mut sys), 0);
    assert!(sys.questions.is_empty(), "--yes soru sormaz");
    assert_eq!(sys.installs, vec!["ripgrep".to_string()]);
}

#[test]
fn install_is_a_no_op_when_already_installed() {
    let dir = temp_dir("install-have");
    let mut sys = Fake {
        on_path: vec!["rg".into()],
        ..Fake::default()
    };
    assert_eq!(
        execute(install_cmd("ripgrep", true), &ctx(&dir), &mut sys),
        0
    );
    assert!(sys.out.contains("zaten kurulu"));
    assert!(sys.installs.is_empty());
}

#[test]
fn manual_entries_print_instructions_and_install_nothing() {
    let dir = temp_dir("install-manual");
    let mut sys = Fake::default();
    assert_eq!(
        execute(install_cmd("elle", true), &ctx(&dir), &mut sys),
        EXIT_FAILURE
    );
    assert!(sys.err.contains("https://example.org/elle"), "{}", sys.err);
    assert!(sys.err.contains("Resmî sayfadaki adımları izle."));
    assert!(sys.installs.is_empty());
}

#[test]
fn install_reports_unknown_ids_and_failures() {
    let dir = temp_dir("install-fail");
    let c = ctx(&dir);
    let mut sys = Fake::default();
    assert_eq!(execute(install_cmd("yok-boyle", true), &c, &mut sys), 1);
    assert!(sys.err.contains("nova store search"));

    let mut sys = Fake {
        install_fails: true,
        ..Fake::default()
    };
    assert_eq!(execute(install_cmd("ripgrep", true), &c, &mut sys), 1);
    assert!(sys.err.contains("kurulamadı: sahte hata"), "{}", sys.err);
    assert!(!dir.join("state.toml").exists(), "başarısız kurulum yazmaz");
}

#[test]
fn installed_app_already_in_my_tools_is_not_added_twice() {
    let dir = temp_dir("install-known");
    let mut c = ctx(&dir);
    c.catalog.insert_entry(tool("ripgrep", "rg")).unwrap();
    let mut sys = Fake::default();
    assert_eq!(execute(install_cmd("ripgrep", true), &c, &mut sys), 0);
    assert!(!dir.join("state.toml").exists());
}

// --- diğer ---------------------------------------------------------------

#[test]
fn state_adds_custom_tools_and_hidden_ids() {
    let dir = temp_dir("state");
    let mut state = StateFile::default();
    state.custom_tools.push(tool("yeni", "yeni-program"));
    state.hidden_tools.insert("btop".into());
    let c = ctx(&dir).with_state(&state);
    assert!(c.catalog.entries().iter().any(|e| e.id == "yeni"));
    assert_eq!(c.hidden, vec!["btop".to_string()]);
}

#[test]
fn yes_answers() {
    for yes in ["e", "E", "evet", "y", "Yes\n", " e "] {
        assert!(is_yes(yes), "{yes:?}");
    }
    for no in ["", "h", "hayır", "n", "no", "ee"] {
        assert!(!is_yes(no), "{no:?}");
    }
}

// --- man sayfası ve tamamlamalar ----------------------------------------

#[test]
fn parses_completions_and_man() {
    for shell in Shell::ALL {
        assert_eq!(
            parsed(&["completions", shell.name()]),
            CliCommand::Completions(shell)
        );
    }
    assert_eq!(parsed(&["man"]), CliCommand::Man);
    assert_eq!(parsed(&["completions", "--help"]), CliCommand::Help);
    assert!(parse_error(&["completions"]).contains("Kabuk adı ver"));
    assert!(parse_error(&["completions", "tcsh"]).contains("Bilinmeyen kabuk: tcsh"));
    assert!(parse_error(&["completions", "bash", "zsh"]).contains("Tek bir kabuk"));
    assert!(parse_error(&["man", "x"]).contains("argüman almaz"));
}

#[test]
fn completions_and_man_print_the_shipped_files() {
    let dir = temp_dir("shell-files");
    let c = ctx(&dir);
    for shell in Shell::ALL {
        let mut sys = Fake::default();
        assert_eq!(execute(CliCommand::Completions(shell), &c, &mut sys), 0);
        assert_eq!(sys.out, shell.completion_script());
        assert!(sys.err.is_empty());
    }
    let mut sys = Fake::default();
    assert_eq!(execute(CliCommand::Man, &c, &mut sys), 0);
    assert_eq!(sys.out, MAN_PAGE);
    assert!(MAN_PAGE.starts_with(".\\\""), "roff yorumuyla başlamalı");
    assert!(MAN_PAGE.contains("\n.TH NOVA 1 "));
    assert!(ZSH_COMPLETION.starts_with("#compdef nova\n"));
}

/// Kullanım metninden komutlar, alt komutlar ve uzun seçenekler.
struct UsageSpec {
    commands: BTreeSet<String>,
    subcommands: BTreeSet<String>,
    flags: BTreeSet<String>,
    shells: BTreeSet<String>,
}

fn usage_spec() -> UsageSpec {
    let mut spec = UsageSpec {
        commands: BTreeSet::new(),
        subcommands: BTreeSet::new(),
        flags: BTreeSet::new(),
        shells: BTreeSet::new(),
    };
    for line in USAGE.lines() {
        let Some(rest) = line.strip_prefix("  nova ") else {
            continue;
        };
        // Sözdizimi ile açıklama arasında en az iki boşluk var.
        let syntax = rest.split("  ").next().unwrap_or("").trim();
        let mut tokens = syntax.split_whitespace();
        let Some(command) = tokens.next() else {
            continue;
        };
        spec.commands.insert(command.to_string());
        for (i, token) in tokens.enumerate() {
            let bare = token.trim_matches(|c| matches!(c, '[' | ']' | '<' | '>'));
            if i == 0 && !token.starts_with(['[', '<', '-']) {
                spec.subcommands.insert(token.to_string());
            }
            if bare.starts_with("--") && bare != "--" {
                spec.flags.insert(bare.to_string());
            }
            if token.starts_with('<') && bare.contains('|') {
                spec.shells.extend(bare.split('|').map(str::to_string));
            }
        }
    }
    spec
}

/// `word` metinde tek başına (harf, rakam, `-`, `_` ile bitişik olmadan) geçer mi?
fn has_word(text: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    text.match_indices(word).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + word.len()..].chars().next();
        !before.is_some_and(part) && !after.is_some_and(part)
    })
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn usage_spec_reads_the_usage_text() {
    let spec = usage_spec();
    assert_eq!(
        spec.commands,
        set(&[
            "--version",
            "check",
            "completions",
            "export",
            "help",
            "import",
            "install",
            "launch",
            "list",
            "man",
            "pick",
            "store",
            "update",
        ])
    );
    assert_eq!(spec.subcommands, set(&["search"]));
    assert_eq!(
        spec.flags,
        set(&["--all", "--dry-run", "--force", "--json", "--yes"])
    );
    assert_eq!(spec.shells, set(&["bash", "fish", "zsh"]));
    let names: BTreeSet<String> = Shell::ALL.iter().map(|s| s.name().to_string()).collect();
    assert_eq!(
        spec.shells, names,
        "kullanım metni ile Shell::ALL aynı olmalı"
    );
}

#[test]
fn every_usage_command_and_option_is_in_man_and_completions() {
    let spec = usage_spec();
    let man = MAN_PAGE.replace("\\-", "-");
    let files = [
        ("man", man.as_str()),
        ("bash", BASH_COMPLETION),
        ("zsh", ZSH_COMPLETION),
        ("fish", FISH_COMPLETION),
    ];
    for (name, text) in files {
        for word in spec
            .commands
            .iter()
            .chain(&spec.subcommands)
            .chain(&spec.shells)
            .chain(&spec.flags)
        {
            // fish uzun seçeneği `-l all` diye yazar.
            let fish_form = word
                .strip_prefix("--")
                .map(|long| format!("-l {long}"))
                .filter(|_| name == "fish");
            assert!(
                has_word(text, word) || fish_form.is_some_and(|f| has_word(text, &f)),
                "{name}: '{word}' yok"
            );
        }
    }
}

#[test]
fn completions_offer_no_command_missing_from_usage() {
    let spec = usage_spec();
    let without_version: BTreeSet<String> = spec
        .commands
        .iter()
        .filter(|c| *c != "--version")
        .cloned()
        .collect();

    let bash: BTreeSet<String> = BASH_COMPLETION
        .lines()
        .find_map(|l| l.trim().strip_prefix("local commands=\""))
        .expect("bash: commands satırı")
        .trim_end_matches('"')
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut expected = spec.commands.clone();
    expected.insert("--help".into());
    assert_eq!(bash, expected, "bash");

    let zsh_block = ZSH_COMPLETION
        .split("commands=(")
        .nth(1)
        .and_then(|b| b.split("\n  )").next())
        .expect("zsh: commands dizisi");
    let zsh: BTreeSet<String> = zsh_block
        .lines()
        .filter_map(|l| {
            let l = l.trim().trim_start_matches(['\'', '"']);
            l.split_once(':').map(|(name, _)| name.to_string())
        })
        .collect();
    assert_eq!(zsh, without_version, "zsh");

    let fish: BTreeSet<String> = FISH_COMPLETION
        .lines()
        .filter(|l| l.contains("\"not __fish_seen_subcommand_from $__nova_commands\" -a "))
        .filter_map(|l| l.split(" -a ").nth(1)?.split_whitespace().next())
        .map(str::to_string)
        .collect();
    assert_eq!(fish, without_version, "fish");

    let man: BTreeSet<String> = MAN_PAGE
        .lines()
        .filter_map(|l| l.strip_prefix(".B nova "))
        .filter_map(|rest| {
            rest.replace("\\-", "-")
                .split_whitespace()
                .next()
                .map(str::to_string)
        })
        .collect();
    assert_eq!(man, spec.commands, "man ÖZET");
}

// ------------------------------------------------------- check, update

fn machine() -> script::Machine {
    script::Machine {
        id: "debian".into(),
        name: "Debian 13".into(),
    }
}

fn a_check(ok: bool) -> CheckReport {
    CheckReport {
        format: script::FORMAT,
        nova: "1.0.0",
        system: machine(),
        ok,
        urgent: usize::from(!ok),
        unknown: 0,
        checks: vec![script::Check {
            id: "check-firewall".into(),
            title: "Güvenlik\tduvarı".into(),
            status: if ok {
                script::Status::Good
            } else {
                script::Status::Urgent
            },
            text: Some("Kapalı".into()),
            fix: None,
        }],
        new: Some(script::New {
            since: 1,
            doors: vec!["8080".into()],
            accounts: Vec::new(),
            admins: Vec::new(),
        }),
    }
}

#[test]
fn check_says_it_in_lines_and_in_json() {
    assert_eq!(parsed(&["check"]), CliCommand::Check { json: false });
    assert_eq!(
        parsed(&["check", "--json"]),
        CliCommand::Check { json: true }
    );
    assert!(parse_error(&["check", "x"]).contains("Bilinmeyen argüman: x"));
    let ctx = ctx(&temp_dir("rapor"));
    let mut sys = Fake {
        check: Some(a_check(false)),
        ..Fake::default()
    };
    let code = execute(CliCommand::Check { json: false }, &ctx, &mut sys);
    assert_eq!(code, EXIT_FAILURE);
    assert_eq!(
        sys.out,
        "urgent\tcheck-firewall\tGüvenlik duvarı\tKapalı\nnew\tdoor\t8080\n"
    );
    sys.out.clear();
    sys.check = Some(a_check(true));
    let code = execute(CliCommand::Check { json: true }, &ctx, &mut sys);
    assert_eq!(code, EXIT_OK);
    let json: serde_json::Value = serde_json::from_str(&sys.out).unwrap();
    assert_eq!(json["format"], 1);
    assert_eq!(json["ok"], true);
    assert_eq!(json["checks"][0]["status"], "good");
    assert_eq!(json["checks"][0]["fix"], serde_json::Value::Null);
    assert_eq!(json["new"]["doors"][0], "8080");
    // Hiç bakılamaması, kötü bir sonuçtan ayrılır.
    sys.check = None;
    let code = execute(CliCommand::Check { json: true }, &ctx, &mut sys);
    assert_eq!(
        (code, sys.err.as_str()),
        (EXIT_USAGE, "nova: kontrol yok\n")
    );
}

#[test]
fn update_lists_and_says_that_it_does_not_install() {
    assert_eq!(
        parsed(&["update", "--json"]),
        CliCommand::Update { json: true }
    );
    assert!(parse_error(&["update", "--yes"]).contains("yalnızca listeler"));
    let ctx = ctx(&temp_dir("rapor"));
    let app = |id: &str, known| script::PendingApp {
        id: id.into(),
        name: id.to_uppercase(),
        note: "1 → 2".into(),
        command: None,
        known,
    };
    let mut sys = Fake {
        updates: Some(UpdateReport {
            format: script::FORMAT,
            nova: "1.0.0",
            system: machine(),
            packages: Some(script::Packages {
                waiting: 14,
                security: 13,
                old_list: false,
            }),
            reboot: true,
            apps: vec![app("bat", true), app("jq", false)],
        }),
        ..Fake::default()
    };
    let code = execute(CliCommand::Update { json: false }, &ctx, &mut sys);
    assert_eq!(code, EXIT_OK);
    assert_eq!(
        sys.out,
        "packages\t14\t13\nreboot\napp\tbat\tBAT\t1 → 2\t\nmaybe\tjq\tJQ\t1 → 2\t\n"
    );
    sys.out.clear();
    execute(CliCommand::Update { json: true }, &ctx, &mut sys);
    let json: serde_json::Value = serde_json::from_str(&sys.out).unwrap();
    assert_eq!(json["packages"]["security"], 13);
    assert_eq!(json["apps"][1]["known"], false);
    sys.updates = None;
    let code = execute(CliCommand::Update { json: true }, &ctx, &mut sys);
    assert_eq!(code, EXIT_FAILURE);
}

#[test]
fn export_writes_the_installed_apps_and_import_makes_them_wait() {
    let dir = temp_dir("liste");
    let file = dir.join("nova.toml");
    let export = CliCommand::Transfer(TransferCommand::Export {
        output: Some(file.clone()),
        force: false,
    });
    let mut sys = Fake {
        apps: Some(AppList {
            apps: vec!["bat".into(), "desktop:vlc".into()],
            held: vec!["bat".into()],
        }),
        ..Fake::default()
    };
    assert_eq!(
        execute(export.clone(), &ctx(&dir), &mut sys),
        0,
        "{}",
        sys.err
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("desktop:vlc") && text.contains("held_apps"),
        "{text}"
    );

    let mut sys = Fake::default();
    let import = CliCommand::Transfer(TransferCommand::Import {
        input: file.clone(),
        dry_run: false,
    });
    assert_eq!(execute(import, &ctx(&dir), &mut sys), 0, "{}", sys.err);
    assert!(
        sys.out.contains("+ 2 uygulama listeye alındı"),
        "{}",
        sys.out
    );
    assert!(sys.out.contains("Uygulama listeni taşı"), "{}", sys.out);
    assert!(sys.installs.is_empty(), "içe aktarma kurmaz");
    let (state, _) = transfer::read_state(&dir.join("state.toml")).unwrap();
    assert_eq!(state.waiting_apps, ["bat", "desktop:vlc"]);
    assert_eq!(state.waiting_holds, ["bat"]);

    // Uygulamalar zaten bekliyorsa bile yeni sabitleme kaydedilir.
    let only_apps = StateFile {
        waiting_apps: state.waiting_apps,
        ..Default::default()
    };
    crate::config::state::save_state(&dir.join("state.toml"), &only_apps).unwrap();
    let mut sys = Fake::default();
    let import = CliCommand::Transfer(TransferCommand::Import {
        input: file.clone(),
        dry_run: false,
    });
    assert_eq!(execute(import, &ctx(&dir), &mut sys), 0, "{}", sys.err);
    assert!(
        sys.out.contains("+ 1 sürümü sabitlenecek uygulama"),
        "{}",
        sys.out
    );
    assert!(sys.out.contains("Uygulama listeni taşı"), "{}", sys.out);
    let (state, _) = transfer::read_state(&dir.join("state.toml")).unwrap();
    assert_eq!(state.waiting_holds, ["bat"]);

    // Uygulamalara bakılamasa da ayarların yedeği yazılır.
    std::fs::remove_file(&file).unwrap();
    let mut sys = Fake::default();
    assert_eq!(execute(export, &ctx(&dir), &mut sys), 0);
    assert!(
        sys.err.contains("uygulama listesi yazılamadı"),
        "{}",
        sys.err
    );
    assert!(!std::fs::read_to_string(&file).unwrap().contains("desktop:"));
}
