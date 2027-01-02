//! `nova check` ve `nova update`: ekranın gördüğünü betiğe söyler.

use super::page_apps::install;
use super::page_setup::{fresh, server_app};
use crate::app::script::{CheckReport, Status};
use crate::config::state::Known;
use crate::settings::seen::Wall;
use crate::store::host::OutdatedPackages;

#[test]
fn the_check_says_what_the_page_says() {
    let (mut app, server) = server_app(fresh());
    let report = app.check_for_script().unwrap();
    assert_eq!(server.lock().unwrap().log, [""; 0], "bir komut çalıştı");
    assert!(!report.ok);
    assert_eq!(report.system.id, "debian");
    let wall = |report: &CheckReport| {
        let mut checks = report.checks.iter();
        checks
            .find(|one| one.id == "check-firewall")
            .unwrap()
            .clone()
    };
    let found = wall(&report);
    assert_eq!(found.status, Status::Urgent);
    assert_eq!(found.text.as_deref(), Some("Kapalı"));
    assert!(found.fix.is_some());
    assert!(report.urgent > 0);
    assert!(report.new.is_none());

    let mut seen = fresh();
    seen.wall = None;
    let (mut app, _) = server_app(seen);
    let report = app.check_for_script().unwrap();
    let found = wall(&report);
    assert_eq!(
        (found.status, found.text, found.fix),
        (Status::Unknown, None, None)
    );
    assert!(report.unknown > 0);

    seen = fresh();
    seen.wall = Some(Wall::Ufw);
    let (mut app, _) = server_app(seen);
    let found = wall(&app.check_for_script().unwrap());
    assert_eq!((found.status, found.fix), (Status::Good, None));
}

#[test]
fn a_new_account_is_not_fine() {
    let (mut app, _) = server_app(fresh());
    app.state.file.known = Some(Known {
        at: 1,
        ..Known::default()
    });
    let new = app.check_for_script().unwrap().new.unwrap();
    assert_eq!(new.accounts, ["ayse"]);
    // Betik bakınca sayfanın bildiği değişmez.
    assert_eq!(app.state.file.known.unwrap().at, 1);
}

#[test]
fn a_system_without_checks_says_so() {
    let (mut app, _) = server_app(fresh());
    app.machine.system = crate::machine::System::Android;
    assert!(app.check_for_script().is_none());
}

#[test]
fn the_waiting_updates_are_listed_and_not_installed() {
    let (mut app, server) = server_app(fresh());
    install(&mut app, &["rg"]);
    app.store_outdated_override = Some(OutdatedPackages::default());
    let report = app.updates_for_script().unwrap();
    assert_eq!(server.lock().unwrap().log, [""; 0], "bir komut çalıştı");
    let packages = report.packages.unwrap();
    assert_eq!((packages.waiting, packages.security), (14, 13));
    assert!(!report.reboot);
}
