//! GEÇİCİ: gerçek makinede bir işi uygular ve geri alır. PR'dan önce silinir.
use super::*;
use crate::app::pages::PageId;
use crate::app::work::Goal;
use crate::content::settings;
use std::time::{Duration, Instant};

fn wait_look(app: &mut App) {
    let from = Instant::now();
    while app.looking() && from.elapsed().as_secs() < 120 {
        app.poll_look();
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn force(app: &mut App, suite: Option<&str>) {
    let (Some(suite), Some(seen)) = (suite, app.seen()) else {
        return;
    };
    let mut seen = seen.clone();
    seen.nvidia = Some(crate::settings::seen::Nvidia::Missing);
    seen.suite = Some(suite.to_string()).filter(|suite| suite != "-");
    app.saw(seen);
}

fn tell(app: &App, id: &str) {
    let task = settings().task(id).unwrap();
    let offered = app.has_task(task);
    let state = app.state_to_show(task);
    let text = state.as_ref().and_then(|state| state.text(task, "tr"));
    println!(
        "  [{id}] görünüyor={offered} durum={:?} {:?}",
        state.as_ref().map(|state| state.key),
        text.unwrap_or_default()
    );
}

fn finish(app: &mut App) {
    if app.waits_for_terminal() {
        println!("  (ekranı bırakırdı)");
        app.begin_work();
    }
    let from = Instant::now();
    while app.work_running() && from.elapsed().as_secs() < 1500 {
        app.poll_work();
        app.poll_look();
        std::thread::sleep(Duration::from_millis(20));
    }
    let Some(work) = &app.work else {
        println!("  İŞ BAŞLAMADI: {}", app.status_message);
        return;
    };
    for item in &work.items {
        for (step, state) in &item.steps {
            println!(
                "  {state:?}: {}",
                step.shown().unwrap_or_else(|| format!("{step:?}"))
            );
        }
        let from = item.log.len().saturating_sub(25);
        let _ = std::fs::write("nova-cikti.txt", item.log.join("\n"));
        for line in &item.log[from..] {
            println!("    | {line}");
        }
        if let Some(problem) = &item.problem {
            println!("  SORUN {problem:?}");
        }
    }
    println!("  SONUÇ {:?}", app.work_result());
}

#[test]
#[ignore]
fn gercek_deneme() {
    let Ok(script) = std::env::var("DENE") else {
        return;
    };
    crate::process::find_system_programs();
    let script = std::fs::read_to_string(script).unwrap();
    let catalog = crate::catalog::loader::builtin_catalog().unwrap();
    let mut app = App::new(Catalog::from_entries(catalog).unwrap());
    app.refresh_detection();
    if std::env::var("MASAUSTU").is_ok() {
        app.machine.role = crate::machine::Role::Desktop;
    }
    app.show_pages();
    println!("{:?} {:?}", app.machine.name, app.install_host.tools);
    app.forget_look();
    app.look_around();
    wait_look(&mut app);
    let began = Instant::now();
    let mut card: Option<String> = None;
    for line in script
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        println!("\n=== [{}s] {line}", began.elapsed().as_secs());
        let words: Vec<&str> = line.splitn(3, ' ').collect();
        let (verb, id) = (words[0], words[1]);
        // Kartı olmayan makinede kartı varmış gibi: kart SUITE
        if verb == "kart" {
            card = Some(id.to_string());
            continue;
        }
        force(&mut app, card.as_deref());
        app.nav.home();
        match verb {
            "durum" => {
                tell(&app, id);
                let task = settings().task(id).unwrap();
                let plan = app.ground_of(task).and_then(|ground| ground.plan(task));
                for job in plan.iter().flat_map(|plan| &plan.steps) {
                    println!("  adım: {:?}", job.step.shown());
                }
                for job in plan.iter().flat_map(|plan| &plan.undo) {
                    println!("  geri: {:?}", job.step.shown());
                }
            }
            "yap" | "geri" => {
                if let Some(answer) = words.get(2) {
                    app.setup.answers.insert(id.into(), (*answer).into());
                }
                tell(&app, id);
                let goal = if verb == "yap" {
                    Goal::Apply
                } else {
                    Goal::Undo
                };
                app.start_work(goal, &[id.to_string()]);
                finish(&mut app);
                app.work = None;
                app.forget_look();
                app.look_around();
                wait_look(&mut app);
                tell(&app, id);
            }
            // Bakan işin çıktısını Nova'nın sayfasıyla birlikte yazar.
            "bak" => {
                tell(&app, id);
                app.nav.open(PageId::Setting(id.into()));
                app.start_work(Goal::Look, &[id.to_string()]);
                finish(&mut app);
                let page = app.page();
                println!("SAYFA\n{}", super::page_commands::text_of(&page.text));
                for row in page.rows() {
                    println!("  > {} | {}", row.title, row.note);
                }
                app.work = None;
            }
            "sabitle" | "birak" => {
                app.nav.open(PageId::App(id.into()));
                app.page_tick();
                let from = Instant::now();
                while app.looks_at_held() && from.elapsed().as_secs() < 60 {
                    app.poll_work();
                }
                let entry = app.store.get_by_id(id).unwrap().clone();
                println!("  önce sabit mi: {:?}", app.is_held(&entry));
                let goal = if verb == "sabitle" {
                    Goal::Hold
                } else {
                    Goal::Free
                };
                app.start_work(goal, &[id.to_string()]);
                finish(&mut app);
                app.work = None;
                let from = Instant::now();
                while app.looks_at_held() && from.elapsed().as_secs() < 60 {
                    app.poll_work();
                }
                println!("  sonra sabit mi: {:?}", app.is_held(&entry));
            }
            "calistir" => {
                let command = line.split_once(' ').unwrap().1;
                let shell = if cfg!(windows) {
                    ("cmd", "/c")
                } else {
                    ("sh", "-c")
                };
                let ran = std::process::Command::new(shell.0)
                    .args([shell.1, command])
                    .output();
                let ran = ran.unwrap();
                print!(
                    "{}{}",
                    String::from_utf8_lossy(&ran.stdout),
                    String::from_utf8_lossy(&ran.stderr)
                );
                println!("  => {:?}", ran.status.code());
            }
            _ => panic!("{line}"),
        }
    }
}
