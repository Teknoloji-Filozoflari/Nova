//! Ayarların gerçek Windows ve macOS'ta denenmesi.
//!
//! Makinenin ayarlarını değiştirir; bu yüzden kendiliğinden çalışmaz. CI,
//! atılacak bir makinede çağırır:
//! `cargo test --test real_machine_test -- --ignored --nocapture`

#![cfg(any(windows, target_os = "macos"))]

use nova::content::settings::Task;
use nova::content::{desktop as listed, settings};
use nova::desktop::{install, programs, removal, Program};
use nova::machine::{Family, System};
use nova::settings::choices::Known;
use nova::settings::{state, Ground, Here, Seen};
use nova::store::host::HostTools;
use nova::store::step::{run, run_in_view, Step};
use nova::store::way::InstallHost;
#[cfg(windows)]
use nova::store::way::{install_way, InstallWay};
use std::sync::atomic::AtomicBool;

const FAMILY: Family = if cfg!(windows) {
    Family::Windows
} else {
    Family::Mac
};

fn look() -> Seen {
    let mut seen = Seen::glance(&Here, FAMILY);
    seen.finish(&Here, FAMILY);
    seen
}

fn task(id: &str) -> &'static Task {
    settings().task(id).unwrap()
}

fn is_done(id: &str) -> Option<bool> {
    let state = state(id, &look(), None, 0)?;
    println!("  {id}: {:?}", state.text(task(id), "tr"));
    Some(state.is_good())
}

/// Adımları çalıştırır; hepsi olduysa doğrudur.
fn do_steps(id: &str, undo: bool) -> bool {
    let seen = look();
    let ground = Ground {
        family: FAMILY,
        seen: Some(&seen),
        backup: None,
        answer: None,
        known: Known::default(),
        old_lists: false,
        ubuntu: false,
        lang: "tr",
    };
    let plan = ground.plan(task(id)).unwrap();
    let jobs = if undo { plan.undo } else { plan.steps };
    let never = AtomicBool::new(false);
    jobs.iter().all(|job| {
        let empty = Vec::new();
        let keep = match &job.step {
            Step::Order(order) => {
                println!("$ {}", order.argv.join(" "));
                &order.keep
            }
            Step::Section(section) => {
                println!("+ {}", section.path.display());
                &empty
            }
            step => panic!("{id}: {step:?}"),
        };
        let mut silent = true;
        let mut show = |line: &str| {
            silent = false;
            println!("    {line}");
        };
        let result = run(&job.step, &mut show, &never);
        println!("  → {result:?}");
        // Süzgeç yanlışsa komut çalışır ama sayfa boş kalır.
        let nothing = silent && !keep.is_empty();
        result.is_ok() && !nothing
    })
}

/// Yeni açılan kabuk Nova'nın satırlarını hatasız okuyor mu?
fn shells_know_mkcd() -> bool {
    let ask: Vec<Vec<String>> = if cfg!(windows) {
        let line = "mkcd nova-klasor; Get-Location";
        let ask = |program| [program, "-Command", line].map(String::from).into();
        ["powershell", "pwsh"].map(ask).into()
    } else {
        let shell = std::env::var("SHELL").unwrap();
        vec![[&shell, "-lic", "mkcd nova-klasor; pwd"]
            .map(String::from)
            .into()]
    };
    ask.iter().all(|argv| {
        let mut command = nova::process::command(&argv[0]);
        let command = command.args(&argv[1..]).current_dir(std::env::temp_dir());
        let output = command.output().unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        let wrong = String::from_utf8_lossy(&output.stderr);
        println!("  {argv:?}: {said}{wrong}");
        said.contains("nova-klasor") && (!cfg!(windows) || wrong.trim().is_empty())
    })
}

#[test]
#[ignore = "makinenin ayarlarını değiştirir"]
fn settings_are_applied_seen_and_taken_back() {
    let ids: &[&str] = match FAMILY {
        Family::Windows => &[
            "file-extensions",
            "dark-mode",
            "web-search",
            "end-task",
            "ad-id",
            "long-paths",
            "shell",
            "system-firewall",
        ],
        _ => &[
            "file-extensions",
            "hidden-files",
            "path-bar",
            "dock",
            "animations",
            "fixed-spaces",
            "shell",
            "system-firewall",
        ],
    };
    let mut wrong = Vec::new();
    let mut expect = |id: &str, what: &str, good: bool| {
        if !good {
            wrong.push(format!("{id}: {what}"));
        }
    };
    for id in ids {
        println!("== {id}");
        let before = is_done(id);
        expect(id, "durumu okunamadı", before.is_some());
        expect(id, "geri alınamadı", do_steps(id, true));
        expect(id, "geri alınmış görünmüyor", is_done(id) == Some(false));
        expect(id, "uygulanamadı", do_steps(id, false));
        expect(id, "uygulanmış görünmüyor", is_done(id) == Some(true));
        if *id == "shell" {
            expect(id, "kabuk satırları okumuyor", shells_know_mkcd());
        }
        if before == Some(false) {
            do_steps(id, true);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Yalnızca bakan işler çalışır ve bir şey yazar. Ağ, denenen makineye göre
/// değişir; onun sonucu yalnızca yazılır.
#[test]
#[ignore = "gerçek komut çalıştırır"]
fn what_only_looks_works() {
    let seen = look();
    println!("{seen:#?}");
    assert!(seen.disk.is_some(), "disk");
    let known = if cfg!(windows) { 10 } else { 9 };
    assert_eq!(seen.switches.len(), known, "{:?}", seen.switches);
    assert!(!seen.me.is_empty());
    let mut failed = Vec::new();
    for id in [
        "disk",
        "ports",
        "address",
        "services",
        "no-internet",
        "flush-dns",
        "why-off",
        "disk-health",
    ] {
        if task(id).way(FAMILY).is_some() {
            println!("== {id}");
            if !do_steps(id, false) && id != "no-internet" {
                failed.push(id);
            }
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

/// Uzun sürenler ve makineye göre değişenler: yalnızca ne olduğu yazılır.
#[test]
#[ignore = "makinenin ayarlarını değiştirir"]
fn what_depends_on_the_machine_is_shown() {
    let ids: &[&str] = match FAMILY {
        Family::Windows => &["remote-login", "hibernation", "restore-point"],
        _ => &["remote-login", "system-updates"],
    };
    for id in ids {
        println!("== {id}");
        is_done(id);
        println!("uygula: {}", do_steps(id, false));
        is_done(id);
        println!("geri al: {}", do_steps(id, true));
        is_done(id);
    }
}

/// Kurucusu programı PATH'e eklemeyen uygulama Nova'da "kurulu değil" görünürdü.
#[cfg(windows)]
#[test]
#[ignore = "makineye program kurar"]
fn what_winget_installs_is_found() {
    let store = nova::store::loader::load_builtin_store().unwrap();
    let host = InstallHost::elsewhere(nova::machine::System::Windows);
    let wanted = std::env::var("NOVA_TRY_APPS").unwrap_or("hexyl".into());
    let mut lost = Vec::new();
    for id in wanted.split_whitespace() {
        let entry = store.get_by_id(id).unwrap();
        if nova::detection::resolve(&entry.executable).1.is_some() {
            println!("ZATEN {id}");
            continue;
        }
        let InstallWay::Steps(steps) = install_way(entry, &host) else {
            panic!("{id} kurulamıyor");
        };
        let ended: Vec<_> = steps
            .into_iter()
            .map(|plan| run_in_view(&Step::Run(plan)))
            .collect();
        let found = nova::detection::resolve(&entry.executable).1;
        println!("SONUÇ {id}: {ended:?} {found:?}");
        if found.is_none() {
            lost.push(id.to_string());
        }
    }
    assert_eq!(lost, [""; 0]);
}

const SYSTEM: System = if cfg!(windows) {
    System::Windows
} else {
    System::MacOs
};

/// Bilgisayarda bulunan bu uygulama.
fn copy_of(id: &str) -> Option<Program> {
    let found = programs(&Here, SYSTEM, "tr");
    found
        .into_iter()
        .find(|program| program.app.as_deref() == Some(id))
}

fn all_done(steps: &[Step]) -> bool {
    let never = AtomicBool::new(false);
    steps.iter().all(|step| {
        println!("$ {:?}", step.shown());
        let result = match step.needs_view() {
            true => run_in_view(step),
            false => run(step, &mut |line| println!("    {line}"), &never).map(|_| ()),
        };
        println!("  → {result:?}");
        result.is_ok()
    })
}

/// Kaldırma listesine, kaldırıcısı kendi kaydını silen bir program yazılır.
#[cfg(windows)]
fn a_program_winget_never_heard_of_goes(host: &InstallHost) -> bool {
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\NovaDeneme";
    let remover = format!(r"C:\Windows\System32\reg.exe delete {KEY} /f");
    for (name, value) in [
        ("DisplayName", "Nova Deneme"),
        ("DisplayVersion", "1.0"),
        ("Publisher", "Nova"),
        ("UninstallString", &remover),
    ] {
        let mut reg = std::process::Command::new("reg");
        reg.args(["add", KEY, "/v", name, "/d", value, "/f"]);
        assert!(reg.status().unwrap().success());
    }
    let find = || {
        let found = programs(&Here, SYSTEM, "tr");
        found.into_iter().find(|p| p.package == "NovaDeneme")
    };
    let program = find().expect("listede yok");
    println!("  {program:?}");
    all_done(&removal(&program, host).unwrap()) && find().is_none()
}

/// Pencereli uygulama kurulur, listede tanınır ve kaldırılınca gider.
#[test]
#[ignore = "makineye program kurar"]
fn desktop_apps_are_installed_found_and_removed() {
    let host = InstallHost::here(SYSTEM, HostTools::detect());
    println!("{:#?}", programs(&Here, SYSTEM, "tr"));
    let ids: &[&str] = match FAMILY {
        Family::Windows => &["7zip", "notepad-plus-plus"],
        _ => &["rectangle", "izlek"],
    };
    let mut wrong = Vec::new();
    #[cfg(windows)]
    if !a_program_winget_never_heard_of_goes(&host) {
        wrong.push("winget'in tanımadığı program kaldırılamadı".into());
    }
    for id in ids {
        println!("== {id}");
        let before = copy_of(id);
        if before.is_none() {
            let (_, steps) = install(listed().app(id).unwrap(), &host).unwrap();
            if !all_done(&steps) {
                wrong.push(format!("{id}: kurulamadı"));
                continue;
            }
        }
        let Some(program) = copy_of(id) else {
            wrong.push(format!("{id}: kuruldu ama tanınmadı"));
            continue;
        };
        println!("  {program:?}");
        let gone = all_done(&removal(&program, &host).unwrap()) && copy_of(id).is_none();
        // Klasöre konmuş uygulamayı Finder taşır; o da izin sorar, CI'da
        // yanıt verecek kimse yoktur.
        if !gone && *id != "izlek" {
            wrong.push(format!("{id}: kaldırılamadı"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
