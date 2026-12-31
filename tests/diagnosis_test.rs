//! Makinenin gerçekten yazdığı okunabiliyor mu? Hiçbir şeyi değiştirmez ama
//! Linux'ta `sudo` ister; bu yüzden kendiliğinden çalışmaz:
//! `cargo test --test diagnosis_test -- --ignored --nocapture`

use nova::content::settings;
use nova::diagnosis::doors::Door;
use nova::diagnosis::{disks, doors, stops};
use nova::machine::Family;
use nova::settings::choices::Known;
use nova::settings::{Ground, Here, Seen};
use nova::store::step::run;
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;

const FAMILY: Family = if cfg!(windows) {
    Family::Windows
} else if cfg!(target_os = "macos") {
    Family::Mac
} else {
    Family::Apt
};

/// İşin komutlarının yazdıkları, sırayla.
fn written(id: &str) -> Vec<String> {
    let mut seen = Seen::glance(&Here, FAMILY);
    seen.finish(&Here, FAMILY);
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
    let plan = ground.plan(settings().task(id).unwrap()).unwrap();
    let write = |job: &nova::settings::plan::Job| {
        let mut lines = Vec::new();
        let mut keep = |line: &str| lines.push(line.to_string());
        let result = run(&job.step, &mut keep, &AtomicBool::new(false));
        let text = lines.join("\n");
        println!("$ {:?}\n{text}\n→ {result:?}", job.step.shown());
        // PowerShell hatalı satırı yazıp yine de başarıyla bitebilir.
        assert!(!text.contains("CategoryInfo"), "{text}");
        text
    };
    plan.steps.iter().map(write).collect()
}

/// Açtığımız iki kapı programıyla ve doğru yanda görünür.
#[test]
#[ignore = "gerçek komut çalıştırır"]
fn our_own_doors_are_found() {
    let open = TcpListener::bind("0.0.0.0:0").unwrap();
    let inner = TcpListener::bind("127.0.0.1:0").unwrap();
    let written = written("ports");
    let doors = match FAMILY {
        Family::Windows => doors::from_windows(&written[0]),
        Family::Mac => doors::from_lsof(&written[0]),
        _ => doors::from_ss(&written[0]),
    };
    println!("{doors:#?}");
    for (listener, outside) in [(&open, true), (&inner, false)] {
        let port = listener.local_addr().unwrap().port();
        let same = |door: &&Door| door.port == port && !door.udp;
        let door = doors.iter().find(same).expect("kapı görünmüyor");
        assert_eq!(door.outside, outside, "{door:?}");
        let program = door.program.as_deref().unwrap_or_default();
        assert!(program.starts_with("diagnosis"), "{door:?}");
    }
}

/// Önceki kapanışın kaydı yeni kurulan makinede olmayabilir; yalnızca yazılır.
#[test]
#[ignore = "gerçek komut çalıştırır"]
fn the_last_stop_is_read() {
    let written = written("why-off");
    let stop = match FAMILY {
        Family::Windows => stops::from_windows(&written[0]),
        Family::Mac => stops::from_mac(&written[0]),
        _ => stops::from_journal(&written[0], &written[2], &written[1]),
    };
    println!("{stop:#?}");
    if cfg!(windows) && written[0].contains("1074 ") {
        assert_ne!(stop.how, stops::How::Unknown);
    }
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
#[ignore = "gerçek komut çalıştırır"]
fn every_disk_has_a_name() {
    let written = written("disk-health");
    let disks = match FAMILY {
        Family::Windows => disks::from_windows(&written[0]),
        _ => disks::from_mac(&written[0]),
    };
    println!("{disks:#?}");
    assert!(!disks.is_empty());
    assert!(disks.iter().all(|disk| !disk.name.is_empty()));
}

/// Sanal diskte bozuk alan aranmaz; gerçek diskte çıktı okunur.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "gerçek komut çalıştırır"]
fn a_disk_says_something() {
    let mut seen = Seen::glance(&Here, FAMILY);
    seen.finish(&Here, FAMILY);
    println!("{:?}", seen.disks);
    let found = seen.disks.expect("diskler okunamadı");
    assert!(found.virtual_ || !found.names.is_empty());
    if !found.names.is_empty() && seen.present.contains("smartctl") {
        for text in written("disk-health") {
            println!("{:#?}", disks::from_smartctl("disk", &text));
        }
    }
}
