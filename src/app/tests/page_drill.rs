//! Denetimli alıştırmalar.

use crossterm::event::KeyCode;

use super::page_commands::screen;
use super::pages::{page_app, press};
use crate::app::pages::{Action, Block, Deed, Mark, PageId, Reach, Tone};
use crate::app::App;
use crate::content::drills;
use crate::content::drills::Field;
use crate::machine::System;

fn open(app: &mut App, page: PageId) {
    app.run_action(Action::Open(page));
}

fn titles(app: &App) -> Vec<String> {
    app.page()
        .rows()
        .iter()
        .map(|row| row.title.clone())
        .collect()
}

fn texts(app: &App) -> String {
    format!("{:?}", app.page().text)
}

/// Komut satırında yapılmış ve denetlenmiş gibi döner.
fn tried(app: &mut App, results: &[bool]) {
    app.run_action(Action::Drill(Deed::Shell));
    let id = app.pending_drill.take().expect("komut satırı açılmalı");
    app.drill.as_mut().unwrap().ready = true;
    app.drill_left = drills().get(&id).map(|(field, _)| field);
    app.back_from_drill(&id, Some(results.to_vec()));
}

#[test]
fn checked_exercises_are_under_the_lessons() {
    let mut app = page_app();
    open(&mut app, PageId::Lessons);
    let page = app.page();
    let rows = page.rows();
    let last: Vec<&str> = rows
        .iter()
        .rev()
        .take(2)
        .map(|row| row.title.as_str())
        .collect();
    assert_eq!(last, ["Docker ile alıştırma", "Servislerle alıştırma"]);
    assert_eq!(
        rows[rows.len() - 1].note,
        "6 alıştırma, sonucu Nova denetler"
    );

    // Ana ekrandan da aranıp bulunur.
    let mut app = page_app();
    for letter in "docker alıştırma".chars() {
        press(&mut app, KeyCode::Char(letter));
    }
    assert!(titles(&app).contains(&"Docker ile alıştırma".to_string()));
}

#[test]
fn other_systems_have_no_checked_exercises() {
    for system in [System::MacOs, System::Windows, System::Android] {
        let mut app = page_app();
        app.machine.system = system;
        open(&mut app, PageId::Lessons);
        let has = |app: &App| {
            let page = app.page();
            let rows = page.rows();
            rows.iter()
                .any(|row| matches!(row.action, Action::Open(PageId::Drills(_))))
        };
        assert!(!has(&app), "{system:?}");
    }
    // Başka sistemin listelerine bakarken de yapılamaz.
    let mut app = page_app();
    app.run_action(Action::View(System::Fedora));
    open(&mut app, PageId::Drill("docker-run".into()));
    assert!(app.page().rows().is_empty());
}

#[test]
fn what_is_missing_is_said_and_done_work_is_kept() {
    let mut app = page_app();
    open(&mut app, PageId::Drills(Field::Service));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Esc);
    open(&mut app, PageId::Drill("service-enable".into()));
    tried(&mut app, &[false, true]);
    let text = texts(&app);
    assert!(text.contains("Eksik olan") && text.contains("açılışta başlayacaklar arasında değil"));
    assert!(!text.contains("Servis durmuş"), "olan eksik sayılmaz");
    assert!(titles(&app).contains(&"Baştan başla".to_string()));
    assert!(app.state.file.drills.is_empty());

    tried(&mut app, &[true, true]);
    assert!(texts(&app).contains("Doğru yaptın"));
    assert_eq!(app.state.file.drills, ["service-enable"]);
    let next = app.page().rows()[0].clone();
    assert_eq!(
        next.action,
        Action::Open(PageId::Drill("service-start".into()))
    );
    open(&mut app, PageId::Drills(Field::Service));
    assert_eq!(app.page().rows()[1].mark, Some(Mark::Done));
    assert_eq!(app.page().rows()[0].mark, Some(Mark::Number(1)));
}

#[test]
fn a_solved_exercise_starts_anew() {
    let mut app = page_app();
    open(&mut app, PageId::Drill("docker-start".into()));
    tried(&mut app, &[false]);
    app.run_action(Action::Drill(Deed::Shell));
    assert!(app.drill.as_ref().unwrap().ready, "yarım iş silinmez");
    app.pending_drill = None;
    tried(&mut app, &[true]);
    app.run_action(Action::Drill(Deed::Shell));
    assert!(!app.drill.as_ref().unwrap().ready, "görev yeniden kurulur");
}

#[test]
fn the_practice_container_goes_when_the_page_closes() {
    let mut app = page_app();
    open(&mut app, PageId::Drills(Field::Docker));
    open(&mut app, PageId::Drill("docker-start".into()));
    tried(&mut app, &[false]);
    assert_eq!(app.drill_to_clean(), None);
    // Ararken sayfa kapanmış sayılmaz.
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.drill_to_clean(), None);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::Drills(Field::Docker));
    assert_eq!(app.drill_to_clean(), Some(Field::Docker));
    // Aynı türden yeni görev kurulurken eskisi zaten silinir.
    open(&mut app, PageId::Drill("docker-run".into()));
    app.run_action(Action::Drill(Deed::Shell));
    assert_eq!(app.drill_to_clean(), None);
    open(&mut app, PageId::Drill("service-start".into()));
    app.run_action(Action::Drill(Deed::Shell));
    assert_eq!(app.drill_to_clean(), Some(Field::Docker));
    // Eskisi silinirken yeni görevin sonucu yazılacak yerini kaybetmez.
    app.leave_drill();
    app.back_from_drill("service-start", Some(vec![true]));
    assert_eq!(app.state.file.drills, ["service-start"]);
}

#[test]
fn hints_and_answers_say_sudo_when_docker_needs_it() {
    let mut app = page_app();
    app.world.reach = |_| Reach::AsRoot;
    open(&mut app, PageId::Drill("docker-start".into()));
    app.run_action(Action::Drill(Deed::Hint));
    app.run_action(Action::Drill(Deed::Answer));
    let text = app.page().text;
    assert!(text.contains(&Block::Command("sudo docker start nova-alistirma".into())));
    assert!(texts(&app).contains("sudo docker ps -a"));
    open(&mut app, PageId::Drills(Field::Docker));
    assert!(texts(&app).contains("sudo yaz"));
}

#[test]
fn what_the_machine_lacks_is_offered() {
    let mut app = page_app();
    app.world.reach = |_| Reach::Missing;
    open(&mut app, PageId::Drills(Field::Docker));
    let rows = app.page().rows().into_iter().cloned().collect::<Vec<_>>();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].action,
        Action::Open(PageId::Setting("docker".into()))
    );
    for reach in [|_| Reach::Missing, |_| Reach::OtherLogin] {
        app.world.reach = reach;
        open(&mut app, PageId::Drills(Field::Service));
        assert!(app.page().rows().is_empty());
        assert!(matches!(
            app.page().text.last(),
            Some(Block::Para(_, Tone::Warn))
        ));
    }
    assert!(texts(&app).contains("sudo ya da su"));
}

#[test]
fn every_exercise_draws_at_every_size() {
    let mut app = page_app();
    let drills = Field::ALL
        .into_iter()
        .flat_map(|field| &drills().shelf(field).drills);
    let pages = drills.map(|drill| PageId::Drill(drill.id.clone()));
    let lists = Field::ALL.map(PageId::Drills);
    for page in lists
        .into_iter()
        .chain(pages)
        .chain([PageId::Drill("yok".into())])
    {
        open(&mut app, page);
        app.run_action(Action::Drill(Deed::Answer));
        for (width, height) in [(1, 1), (20, 6), (44, 20), (80, 24), (120, 32), (200, 60)] {
            app.terminal_size = Some((width, height));
            screen(&app, width, height);
        }
    }
}
