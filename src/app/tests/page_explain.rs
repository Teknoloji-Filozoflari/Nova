//! Bakan işin yazdıklarından anlaşılan: makine neden kapandı, kapıları kim
//! açtı, disk sağlam mı? Komutların yazdıkları burada örnektir.

use super::page_setting::{commands, fact, open, row, setting, titles};
use super::page_setup::{finish, fresh, server_app, start};
use super::*;
use crate::app::pages::{Action, Block, Page, PageId};
use crate::app::work::{Goal, Problem, Step};
use crate::i18n::Msg;
use crate::machine::System;
use crate::settings::seen::Disks;
use crate::settings::Seen;

/// Komutta geçen söz, yazdıkları ve çıkış kodu.
type Said = &'static [(&'static str, &'static str, i32)];

/// Sunucuda bu işe bakılmış sayfa; komutlar verilenleri yazar.
fn looked(mut seen: Seen, id: &str, said: Said) -> (App, Page) {
    seen.present.insert("journalctl".into());
    let (mut app, _) = server_app(seen);
    app.world.unit = |pid| match pid {
        700 => Some("0::/system.slice/nginx.service".into()),
        _ => None,
    };
    answer(&mut app, said);
    app.run_action(start(Goal::Look, id));
    finish(&mut app);
    let page = app.page();
    (app, page)
}

fn answer(app: &mut App, said: Said) {
    app.world.run = Arc::new(move |step, line, _| {
        let name = step.shown().unwrap_or_default();
        let known = said.iter().find(|(part, ..)| name.contains(part));
        let (_, text, code) = known.unwrap_or(&("", "", 0));
        text.lines().for_each(line);
        let fine = match step {
            Step::Order(order) => order.fine.contains(code),
            _ => false,
        };
        match code {
            _ if fine => Ok(None),
            0 => Ok(None),
            code => Err(Problem::Exit(Some(*code))),
        }
    });
}

fn result(page: &Page) -> Option<(String, bool)> {
    page.text.iter().find_map(|block| match block {
        Block::Outcome(text, good) => Some((text.clone(), *good)),
        _ => None,
    })
}

/// Tablonun satırları, "kapı | program | kimin" diye.
fn tables(page: &Page) -> Vec<Vec<String>> {
    let table = |block: &Block| match block {
        Block::Table { rows, .. } => {
            let cell = |parts: &Vec<(String, _)>| parts[0].0.clone();
            let line =
                |row: &Vec<Vec<(String, _)>>| row.iter().map(cell).collect::<Vec<_>>().join(" | ");
            Some(rows.iter().map(line).collect())
        }
        _ => None,
    };
    page.text.iter().filter_map(table).collect()
}

fn says(page: &Page, wanted: &str) -> bool {
    let same = |block: &Block| matches!(block, Block::Para(text, _) if text == wanted);
    page.text.iter().any(same)
}

/// Sonuç, komutların yazdıklarından önce gelir.
fn result_is_first(page: &Page) {
    let at = |wanted: &dyn Fn(&Block) -> bool| page.text.iter().position(wanted);
    let result = at(&|block| matches!(block, Block::Outcome(..) | Block::Table { .. }));
    let output = at(&|block| matches!(block, Block::Output(_)));
    assert!(result.unwrap() < output.unwrap(), "{:?}", page.text);
}

const BOOTS: &str = "\
IDX BOOT ID FIRST ENTRY                 LAST ENTRY
 -1 5e1b2c  Mon 2026-12-28 10:00:01 +03 Wed 2026-12-30 23:11:05 +03
  0 77aa01  Wed 2026-12-30 23:15:40 +03 Thu 2026-12-31 09:00:00 +03";

#[test]
fn a_cut_says_so_and_does_not_guess_why() {
    let (_, page) = looked(
        fresh(),
        "why-off",
        &[
            ("--list-boots", BOOTS, 0),
            ("-k", "-- No entries --", 1),
            (
                "-n 100",
                "2026-12-30T23:11:05+03:00 pc nginx[812]: GET / 200",
                0,
            ),
        ],
    );
    let cut = "Kayıt birden kesilmiş: makine düzgün kapanmamış";
    assert_eq!(result(&page), Some((cut.into(), false)));
    assert!(says(
        &page,
        "Elektrik kesilmesi, çekilen fiş, basılı tutulan kapatma düğmesi ve donma böyle görünür. Hangisi olduğu kayıtta yazmaz."
    ));
    assert_eq!(fact(&page, "son kayıt").unwrap(), "2026-12-30 23:11");
    assert_eq!(fact(&page, "yeniden açılış").unwrap(), "2026-12-30 23:15");
    assert_eq!(fact(&page, "kapatan"), None);
    result_is_first(&page);
}

#[test]
fn a_clean_stop_names_who_asked() {
    let (_, page) = looked(
        fresh(),
        "why-off",
        &[
            ("--list-boots", BOOTS, 0),
            ("-k", "-- No entries --", 1),
            (
                "-n 100",
                "2026-12-30T23:11:01+03:00 pc systemd-logind[500]: Power key pressed short.\n\
                 2026-12-30T23:11:01+03:00 pc systemd-logind[500]: Powering off...\n\
                 2026-12-30T23:11:05+03:00 pc systemd[1]: Reached target poweroff.target - System Power Off.\n\
                 2026-12-30T23:11:05+03:00 pc systemd[1]: Shutting down.\n\
                 2026-12-30T23:11:05+03:00 pc systemd-journald[300]: Journal stopped",
                0,
            ),
        ],
    );
    assert_eq!(
        result(&page),
        Some(("Makine düzgün kapatılmış".into(), true))
    );
    assert_eq!(fact(&page, "kapatan").unwrap(), "kapatma düğmesi");
}

const NO_JOURNAL: &str =
    "Specifying boot ID or boot offset has no effect, no persistent journal was found.";

/// Kayıt tutulmuyorsa ya da kayda bakılamadıysa neden uydurulmaz.
#[test]
fn without_a_record_the_cause_is_not_known() {
    let (_, page) = looked(
        fresh(),
        "why-off",
        &[
            ("--list-boots", "", 1),
            ("-k", NO_JOURNAL, 1),
            ("-n 100", NO_JOURNAL, 1),
        ],
    );
    let unknown = "Önceki kapanışın kaydı yok, nedeni bilinemiyor";
    assert_eq!(result(&page), Some((unknown.into(), false)));

    let (_, page) = looked(
        fresh(),
        "why-off",
        &[("journalctl", "sudo: a password is required", 1)],
    );
    let found = result(&page).map(|(text, _)| text);
    assert_ne!(
        found.as_deref(),
        Some(unknown),
        "izin yoksa kayıt yok denmez"
    );
}

const SS: &str = r#"Netid State  Recv-Q Send-Q Local Address:Port Peer Address:PortProcess
tcp   LISTEN 0      4096   127.0.0.1:5432     0.0.0.0:*    users:(("postgres",pid=900,fd=5))
tcp   LISTEN 0      511    0.0.0.0:80         0.0.0.0:*    users:(("nginx",pid=700,fd=6))
tcp   LISTEN 0      4096   0.0.0.0:8080       0.0.0.0:*    users:(("docker-proxy",pid=950,fd=7))
udp   UNCONN 0      0      0.0.0.0:68         0.0.0.0:*"#;

#[test]
fn doors_are_split_by_who_can_reach_them() {
    let mut seen = fresh();
    seen.present.insert("docker".into());
    let (_, page) = looked(
        seen,
        "ports",
        &[
            ("ss -tulpn", SS, 0),
            (
                "docker ps",
                "3f2a90bc11de site 0.0.0.0:8080->80/tcp, [::]:8080->80/tcp",
                0,
            ),
        ],
    );
    assert_eq!(
        tables(&page),
        [
            vec![
                "68/udp | görünmüyor | ",
                "80 | nginx | nginx servisi",
                "8080 | docker-proxy | site konteyneri",
            ],
            vec!["5432 | postgres | "],
        ]
    );
    assert!(says(&page, "Dışarıya açık kapılar"));
    assert!(says(&page, "Yalnızca bu makineye açık kapılar"));
    let ufw = "Docker’ın açtığı kapılara güvenlik duvarı (ufw) engel olmaz.";
    assert!(says(&page, ufw));
    result_is_first(&page);

    let (_, page) = looked(
        fresh(),
        "ports",
        &[("ss -tulpn", "tcp LISTEN 0 1 127.0.0.1:25 0.0.0.0:*", 0)],
    );
    assert!(says(&page, "Dışarıya açık kapı yok"));
    assert!(!says(&page, ufw));
    assert_eq!(tables(&page).len(), 1);
}

fn with_disks(names: &[&str]) -> Seen {
    let mut seen = fresh();
    seen.present.insert("smartctl".into());
    seen.disks = Some(Disks {
        names: names.iter().map(|name| name.to_string()).collect(),
        virtual_: names.is_empty(),
    });
    seen
}

const GOOD: &str = "SMART overall-health self-assessment test result: PASSED\n\
     Temperature:                        38 Celsius\n\
     Percentage Used:                    4%\n\
     Media and Data Integrity Errors:    0";

const BAD: &str = "SMART overall-health self-assessment test result: FAILED!\n\
     5 Reallocated_Sector_Ct   0x0033   001   001   036    Pre-fail  Always   FAILING_NOW 2040";

/// Bozulan disk 8 koduyla çıkar; komut "olmadı" değil, haber vermiştir.
#[test]
fn the_worst_disk_is_told_first() {
    let (_, page) = looked(
        with_disks(&["/dev/nvme0n1", "/dev/sda"]),
        "disk-health",
        &[("nvme0n1", GOOD, 0), ("sda", BAD, 8)],
    );
    let failing = "Bir disk bozulmak üzere. Dosyalarını hemen yedekle";
    assert_eq!(result(&page), Some((failing.into(), false)));
    assert_eq!(
        fact(&page, "nvme0n1").unwrap(),
        "sağlam, ömrünün %4 kadarı kullanılmış, 38 °C"
    );
    assert_eq!(fact(&page, "sda").unwrap(), "bozuluyor, bozuk alan: 2040");
    assert!(
        titles(&page).contains(&"Yedek al, geri yüklemeyi dene".to_string()),
        "{:?}",
        titles(&page)
    );
}

#[test]
fn a_healthy_disk_needs_nothing() {
    let (_, page) = looked(
        with_disks(&["/dev/nvme0n1"]),
        "disk-health",
        &[("nvme0n1", GOOD, 0)],
    );
    let good = "Disklerde sorun görünmüyor";
    assert_eq!(result(&page), Some((good.into(), true)));
}

/// Sanal diskin sağlığı içeriden görünmez; smartctl kurdurulmaz.
#[test]
fn a_virtual_disk_has_nothing_to_run() {
    let mut seen = with_disks(&[]);
    seen.present.remove("smartctl");
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "disk-health");
    assert_eq!(
        fact(&page, app.say(Msg::FactNow)).unwrap(),
        "Disk sanal, sağlayıcın bakar"
    );
    assert_eq!(commands(&page), Vec::<String>::new());
    assert!(!titles(&page).iter().any(|title| title.starts_with("Önce")));
}

/// smartctl yoksa önce o kurulur.
#[test]
fn the_reader_comes_before_the_disk() {
    let mut seen = with_disks(&["/dev/sda"]);
    seen.present.remove("smartctl");
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "disk-health");
    let first = row(&page, "Önce: Disk ölçümlerini okut");
    assert_eq!(first.action, Action::Open(setting("disk-reader")));
}

/// Windows ve macOS'un kendi yazdıkları da okunur.
#[test]
fn other_systems_are_read_too() {
    let look = |system, id: &str, said| {
        let (mut app, _) = server_app(fresh());
        app.machine.system = system;
        answer(&mut app, said);
        app.run_action(Action::View(system));
        app.run_action(start(Goal::Look, id));
        finish(&mut app);
        assert_eq!(app.nav.current(), &PageId::Work);
        app.page()
    };
    let page = look(
        System::Windows,
        "why-off",
        &[("powershell", "41 2026-12-30T23:15:40 0|0|0|0|0|0|0|1", 0)],
    );
    assert!(!result(&page).unwrap().1);
    let page = look(
        System::Windows,
        "ports",
        &[(
            "powershell",
            "0.0.0.0|135|svchost|RpcSs\n127.0.0.1|5939||",
            0,
        )],
    );
    assert_eq!(
        tables(&page),
        [
            vec!["135 | svchost | RpcSs servisi"],
            vec!["5939 | görünmüyor | "]
        ]
    );
    let page = look(
        System::Windows,
        "disk-health",
        &[("powershell", "Healthy|Samsung SSD 980", 0)],
    );
    assert_eq!(fact(&page, "Samsung SSD 980").unwrap(), "sağlam");
    let page = look(
        System::MacOs,
        "why-off",
        &[(
            "log show",
            "2026-12-30 23:15:40.123456+0300 0x0 Default 0x0 0 0 kernel: Previous shutdown cause: 5",
            0,
        )],
    );
    assert_eq!(
        result(&page),
        Some(("Makine düzgün kapatılmış".into(), true))
    );
    assert_eq!(fact(&page, "kapatan"), None, "macOS bunu yazmaz");
}

const CONTAINERS: &str = "web|nginx|\n\
     db|postgres:16.3|/srv/app\n\
     api|ghcr.io/a/api:latest|/srv/app";

/// Hangi uygulamanın yenisi var, nasıl yenilenir?
#[test]
fn newer_images_come_with_how_to_get_them() {
    let mut seen = fresh();
    seen.present.insert("docker".into());
    let (_, page) = looked(
        seen.clone(),
        "docker-updates",
        &[
            ("docker ps", CONTAINERS, 0),
            (
                "image ls",
                "nginx:latest  up to date\n\
                 postgres:16.3  newer version available: 16.9\n\
                 ghcr.io/a/api:latest  newer image available",
                0,
            ),
        ],
    );
    assert_eq!(
        result(&page),
        Some(("Yenisi çıkan uygulama: 2".into(), false))
    );
    assert_eq!(fact(&page, "web").unwrap(), "güncel");
    assert_eq!(fact(&page, "db").unwrap(), "16.9 çıktı, sende 16.3");
    assert_eq!(fact(&page, "api").unwrap(), "yenisi çıktı");
    assert!(says(&page, "Yenilemek için /srv/app klasöründe çalıştır:"));
    let pull = Block::Command("docker compose pull".into());
    assert_eq!(page.text.iter().filter(|block| **block == pull).count(), 1);
    result_is_first(&page);

    const UNKNOWN: &str = "nginx:latest  could not check";
    let (_, page) = looked(
        seen.clone(),
        "docker-updates",
        &[("docker ps", "web|nginx|", 0), ("image ls", UNKNOWN, 0)],
    );
    let text = "Yayın yerlerine bakılamadı. İnternetine bak";
    assert_eq!(result(&page), Some((text.into(), false)));

    let (_, page) = looked(seen, "docker-updates", &[]);
    assert!(
        result(&page).is_none_or(|(text, _)| text != "Çalışan Docker uygulamalarının hepsi güncel")
    );
}
