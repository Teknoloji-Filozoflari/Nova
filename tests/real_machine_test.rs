//! Ayarların gerçek Windows ve macOS'ta denenmesi.
//!
//! Makinenin ayarlarını değiştirir; bu yüzden kendiliğinden çalışmaz. CI,
//! atılacak bir makinede çağırır:
//! `cargo test --test real_machine_test -- --ignored --nocapture`

#![cfg(any(windows, target_os = "macos"))]

use nova::content::settings;
use nova::content::settings::Task;
use nova::machine::Family;
use nova::settings::choices::Known;
use nova::settings::{state, Ground, Here, Seen};
use nova::store::step::{run, Step};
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
        lang: "tr",
    };
    let plan = ground.plan(task(id)).unwrap();
    let jobs = if undo { plan.undo } else { plan.steps };
    let never = AtomicBool::new(false);
    jobs.iter().all(|job| {
        let Step::Order(order) = &job.step else {
            panic!("{id}: {:?}", job.step)
        };
        println!("$ {}", order.argv.join(" "));
        let mut silent = true;
        let mut show = |line: &str| {
            silent = false;
            println!("    {line}");
        };
        let result = run(&job.step, &mut show, &never);
        println!("  → {result:?}");
        // Süzgeç yanlışsa komut çalışır ama sayfa boş kalır.
        let empty = silent && !order.keep.is_empty();
        result.is_ok() && !empty
    })
}

#[test]
#[ignore = "makinenin ayarlarını değiştirir"]
fn settings_are_applied_seen_and_taken_back() {
    let ids: &[&str] = match FAMILY {
        Family::Windows => &["file-extensions", "dark-mode", "system-firewall"],
        _ => &["file-extensions", "hidden-files", "dock", "system-firewall"],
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
    assert_eq!(seen.switches.len(), 5, "{:?}", seen.switches);
    assert!(!seen.me.is_empty());
    let mut failed = Vec::new();
    for id in [
        "disk",
        "ports",
        "address",
        "services",
        "no-internet",
        "flush-dns",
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
