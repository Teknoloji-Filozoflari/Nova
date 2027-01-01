//! Ayarı uygulama, geri alma ve makineye bakma.

use super::pages::{page_app, wait};
use super::*;
use crate::app::pages::{Action, Block, PageId, Tone};
use crate::app::work::{Goal, Problem, State, Step};
use crate::config::state::Backup;
use crate::content::settings::Ask;
use crate::i18n::Msg;
use crate::machine::System;
use crate::settings::choices::{Choices, Mount, Service, ServiceState};
use crate::settings::seen::{Daemon, Person, Ssh, Updates, Wall};
use crate::settings::Seen;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::Mutex;

/// Komutları çalıştırmayan, sonuçlarını taklit eden sunucu.
#[derive(Default)]
pub(super) struct Server {
    pub seen: Seen,
    pub log: Vec<String>,
    pub looks: usize,
    /// İçinde bu geçen komut hata verir.
    pub fail: &'static str,
    /// Komutlar hata vermez ama bir şey de değiştirmez.
    pub deaf: bool,
}

pub(super) type Shared = Arc<Mutex<Server>>;

pub(super) fn person(name: &str) -> Person {
    Person {
        name: name.into(),
        home: format!("/home/{name}"),
        admin: true,
        keys: Some(1),
        no_password: false,
    }
}

/// Yeni kurulmuş sunucu: ayse yönetici, SSH parolayı kabul ediyor, duvar yok.
pub(super) fn fresh() -> Seen {
    Seen {
        whole: true,
        systemd: true,
        me: "ayse".into(),
        user: Some("ayse".into()),
        people: vec![person("ayse")],
        can_sudo: true,
        updates: Some(Updates {
            all: 14,
            security: 13,
        }),
        ssh: Ssh {
            installed: true,
            active: true,
            ports: vec![22],
            password: Some(true),
        },
        wall: Some(Wall::Off),
        name: Some("debian".into()),
        present: ["sudo", "sshd", "/run/sshd", "ping"]
            .map(str::to_string)
            .into(),
        ..Seen::default()
    }
}

/// Bu makinede sorulara sunulacaklar.
pub(super) fn choices(ask: Ask) -> Choices {
    let mut choices = Choices::default();
    match ask {
        Ask::Zone => {
            choices.zones = [
                "America/Chicago",
                "America/New_York",
                "Asia/Almaty",
                "Asia/Ashgabat",
                "Asia/Baku",
                "Asia/Tashkent",
                "Asia/Tokyo",
                "Europe/Berlin",
                "Europe/Istanbul",
                "Europe/Moscow",
            ]
            .map(str::to_string)
            .into();
        }
        Ask::Service => {
            let service = |name: &str, about: &str, state, at_boot| Service {
                name: name.into(),
                about: about.into(),
                state,
                at_boot,
            };
            use ServiceState::{Failed, Running, Stopped};
            choices.services = Some(vec![
                service("bozuk", "Bozuk deneme servisi", Failed, Some(false)),
                service("cron", "Zamanlanmış işler", Running, Some(true)),
                service("ssh", "OpenBSD Secure Shell server", Running, Some(true)),
                service("user@1000", "User Manager for UID 1000", Running, None),
                service("nginx", "", Stopped, Some(false)),
            ]);
        }
        Ask::Place => {
            let mount = |at: &str, free, apart| Mount {
                at: at.into(),
                free,
                apart: Some(apart),
            };
            choices.mounts = vec![
                mount("/", Some(20_000_000_000), false),
                mount("/mnt/usb", Some(900_000_000_000), true),
                mount("/mnt/nas", None, true),
            ];
        }
        _ => {}
    }
    choices
}

/// Komutun makinede değiştireceği.
fn effect(seen: &mut Seen, command: &str) {
    if let Some(zone) = command.strip_prefix("sudo timedatectl set-timezone ") {
        seen.zone = Some(zone.into());
    }
    if let Some(name) = command.strip_prefix("sudo usermod -aG sudo ") {
        let person = seen.people.iter_mut().find(|person| person.name == name);
        person.into_iter().for_each(|person| person.admin = true);
    }
    for (part, task) in [
        ("apt clean", "package-cache"),
        ("flatpak uninstall", "flatpak-unused"),
        ("autoremove", "unused-packages"),
        ("thumbnails", "thumbnails"),
        ("Trash", "trash"),
        (r"C:\T\", "temp-files"),
    ] {
        if command.contains(part) {
            seen.sizes.insert(task, 0);
            seen.unused = seen.unused.take().map(|mut names| {
                names.retain(|_| task != "unused-packages");
                names
            });
        }
    }
    match command {
        "sudo systemctl disable --now cups.socket cups.path cups.service" => {
            seen.printing = Some(Daemon::Stopped);
        }
        "sudo ufw --force enable" => seen.wall = Some(Wall::Ufw),
        "sudo ufw disable" => seen.wall = Some(Wall::Off),
        "+ /etc/ssh/sshd_config.d/00-nova.conf" => {
            seen.present.insert("nova.conf".into());
        }
        "sudo rm -f /etc/ssh/sshd_config.d/00-nova.conf" => {
            seen.present.remove("nova.conf");
        }
        "sudo systemctl try-reload-or-restart ssh" => {
            seen.ssh.password = Some(!seen.has("nova.conf"));
        }
        "sudo useradd -m -s /bin/bash -G sudo mehmet" => seen.people.push(person("mehmet")),
        "sudo userdel mehmet" => seen.people.retain(|person| person.name != "mehmet"),
        "+ /home/ayse/.ssh/authorized_keys" => seen.people[0].keys = Some(1),
        _ => {}
    }
}

/// Adımın kayıtta yazan adı.
fn name_of(step: &Step) -> String {
    match (step.writes(), step.empties()) {
        (Some(path), _) => format!("+ {path}"),
        (_, Some(path)) => format!("- {path}"),
        _ => step.shown().unwrap_or_else(|| format!("{step:?}")),
    }
}

/// Bakışın ilk ve son hâli.
fn quick(seen: &Seen) -> Seen {
    let mut quick = seen.clone();
    quick.whole = false;
    quick.updates = None;
    quick.unused = None;
    let fast = ["package-cache", "old-logs"];
    quick.sizes.retain(|task, _| fast.contains(task));
    quick.ssh.password = None;
    quick
}

/// Bu makineye bakılmış sayfa görünümü.
pub(super) fn server_app(seen: Seen) -> (App, Shared) {
    let mut app = page_app();
    let server = Arc::new(Mutex::new(Server {
        seen,
        ..Server::default()
    }));
    let running = Arc::clone(&server);
    app.world.run = Arc::new(move |step, line, _| {
        let mut server = running.lock().unwrap();
        let name = name_of(step);
        server.log.push(name.clone());
        line(&format!("çıktı: {name}"));
        if !server.fail.is_empty() && name.contains(server.fail) {
            return Err(Problem::Exit(Some(1)));
        }
        if !server.deaf {
            effect(&mut server.seen, &name);
        }
        Ok(None)
    });
    let looked = Arc::clone(&server);
    app.world.look = Arc::new(move |_, tell| {
        let seen = {
            let mut server = looked.lock().unwrap();
            server.looks += 1;
            server.seen.clone()
        };
        tell(quick(&seen));
        tell(seen);
    });
    app.world.choices = choices;
    app.look_around();
    settle(&mut app);
    (app, server)
}

/// Süren bakışın bitmesini bekler.
pub(super) fn settle(app: &mut App) {
    let started = std::time::Instant::now();
    while app.looking() {
        assert!(started.elapsed().as_secs() < 20, "bakış bitmedi");
        app.poll_look();
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub(super) fn finish(app: &mut App) {
    super::page_work::finish(app);
    settle(app);
}

pub(super) fn start(goal: Goal, id: &str) -> Action {
    Action::Start {
        goal,
        ids: vec![id.into()],
    }
}

pub(super) fn log(server: &Shared) -> Vec<String> {
    std::mem::take(&mut server.lock().unwrap().log)
}

fn text_on(app: &App) -> String {
    format!("{:?}", app.page().text)
}

#[test]
fn a_setting_is_applied_and_its_new_state_is_read() {
    let (mut app, server) = server_app(fresh());
    app.run_action(start(Goal::Apply, "firewall"));
    assert_eq!(app.nav.current(), &PageId::Work);
    finish(&mut app);
    assert_eq!(
        log(&server),
        [
            "sudo apt install -y ufw",
            "sudo ufw allow 22/tcp",
            "sudo ufw --force enable",
        ]
    );
    assert_eq!(
        app.work_result(),
        ("Güvenlik duvarını aç: Açık".into(), true)
    );
    assert!(app.task_state("firewall").unwrap().is_good());
}

#[test]
fn the_result_is_written_under_the_commands() {
    let (mut app, _) = server_app(fresh());
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    let text = app.page().text;
    assert_eq!(text[0], Block::Title("Güvenlik duvarını aç".into()));
    let place = |block: &Block| text.iter().position(|other| other == block);
    let command = place(&Block::Done("sudo ufw --force enable".into()));
    let result = place(&Block::Outcome("Açık.".into(), true));
    assert!(command.unwrap() < result.unwrap(), "{text:?}");
    // Dışarıda kalabileceği ayarda, bu pencere açıkken yeniden girmesi istenir.
    let warning = Block::Para(app.say(Msg::SetTryLogin).into(), Tone::Warn);
    assert_eq!(place(&warning), Some(result.unwrap() + 1));

    app.run_action(start(Goal::Undo, "firewall"));
    finish(&mut app);
    let text = app.page().text;
    assert_eq!(
        text[0],
        Block::Title("Geri al: Güvenlik duvarını aç".into())
    );
    assert!(text.contains(&Block::Outcome("Eski hâline döndü.".into(), true)));
}

#[test]
fn nobody_is_asked_to_log_in_where_ssh_is_missing() {
    let mut seen = fresh();
    seen.ssh = Ssh::default();
    seen.present.remove("sshd");
    let (mut app, _) = server_app(seen);
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    let text = text_on(&app);
    assert!(!text.contains(app.say(Msg::SetTryLogin)), "{text}");
    assert!(text.contains(app.say(Msg::SetChecked)), "{text}");
}

#[test]
fn a_written_file_is_shown_by_its_path() {
    let (mut app, server) = server_app(fresh());
    let path = "/etc/ssh/sshd_config.d/00-nova.conf";
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    assert!(app.page().text.contains(&Block::Done(path.into())));
    server.lock().unwrap().fail = path;
    server.lock().unwrap().seen = fresh();
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    assert!(app.page().text.contains(&Block::Failed(path.into())));
}

/// Hangi komutun ne yazdığı ve bunun ne anlama geldiği birlikte okunur.
#[test]
fn a_look_shows_what_each_command_wrote() {
    let (mut app, server) = server_app(fresh());
    app.run_action(start(Goal::Look, "address"));
    finish(&mut app);
    let text = app.page().text;
    let task = crate::content::settings().task("address").unwrap();
    assert_eq!(text[0], Block::Title(task.title.pick("tr").into()));
    let read = task.read.as_ref().unwrap().pick("tr");
    assert!(text_on(&app).contains(read), "nasıl okunacağı yazar");
    let at = |wanted: &dyn Fn(&Block) -> bool| text.iter().position(wanted);
    let command = at(&|block| matches!(block, Block::Done(_))).unwrap();
    let output = at(&|block| matches!(block, Block::Output(_))).unwrap();
    assert_eq!(command + 1, output);

    // İlk olmayan komut sorunun yerini gösterir; anlamı en üstte yazar.
    server.lock().unwrap().fail = "ping";
    app.run_action(start(Goal::Look, "no-internet"));
    finish(&mut app);
    let text = app.page().text;
    let Block::Outcome(verdict, false) = &text[2] else {
        panic!("{text:?}");
    };
    assert!(verdict.starts_with("Ağa bağlısın ama"), "{verdict}");
    server.lock().unwrap().fail = "";
    app.run_action(start(Goal::Look, "no-internet"));
    finish(&mut app);
    let text = app.page().text;
    assert!(
        matches!(&text[2], Block::Outcome(fine, true) if fine.starts_with("İnternet çalışıyor")),
        "{text:?}"
    );
}

/// Mağazada da fail2ban adlı bir uygulama var.
#[test]
fn a_setting_is_not_taken_for_the_app_of_the_same_name() {
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().fail = "apt";
    app.run_action(start(Goal::Apply, "fail2ban"));
    // Uygulamanın sayfasındayken biter; sonucu daha görülmemiştir.
    app.nav.open(PageId::App("fail2ban".into()));
    finish(&mut app);
    let page = app.page();
    let work = Action::Open(PageId::Work);
    assert!(page.rows().iter().all(|row| row.action != work));
}

#[test]
fn a_silent_command_says_what_silence_means() {
    let (mut app, _) = server_app(fresh());
    app.world.run = Arc::new(|_, _, _| Ok(None));
    app.run_action(start(Goal::Look, "logged-in"));
    finish(&mut app);
    let text = text_on(&app);
    assert!(
        text.contains("Şu anda açık bir oturum görünmüyor."),
        "{text}"
    );
}

#[test]
fn a_failed_step_ends_the_setting() {
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().fail = "ufw allow";
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    assert_eq!(
        log(&server),
        ["sudo apt install -y ufw", "sudo ufw allow 22/tcp"]
    );
    assert!(!app.work_result().1);
}

/// `Include` satırı silinmiş ya da ayarı başka bir dosya eziyor.
#[test]
fn commands_that_changed_nothing_are_not_called_done() {
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().deaf = true;
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    let work = app.work.as_ref().unwrap();
    assert_eq!(work.items[0].state, State::Done, "komutlar hatasız bitti");
    let (text, good) = app.work_result();
    assert!(!good);
    assert!(text.contains("Parolayla girilebiliyor"), "{text}");
}

/// sshd'ye okutulamayan ayar yerinde bırakılırsa sonraki açılışta SSH kalkmaz.
#[test]
fn a_change_that_can_lock_you_out_is_taken_back_when_a_step_fails() {
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().fail = "sshd -t";
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    assert_eq!(
        log(&server),
        [
            "+ /etc/ssh/sshd_config.d/00-nova.conf",
            "sudo sshd -t",
            "sudo rm -f /etc/ssh/sshd_config.d/00-nova.conf",
            "sudo systemctl try-reload-or-restart ssh",
        ]
    );
    assert!(!app.work_result().1);
    let text = text_on(&app);
    assert!(text.contains(app.say(Msg::SetRescued)), "{text}");
    assert!(
        text.contains("sudo rm -f /etc/ssh/sshd_config.d/00-nova.conf"),
        "Nova'nın çalıştırdığı görünür: {text}"
    );
}

#[test]
fn a_failed_rescue_is_handed_to_the_user() {
    let (mut app, _) = server_app(fresh());
    app.world.run = Arc::new(|step, _, _| match name_of(step) {
        name if name.starts_with('+') => Ok(None),
        _ => Err(Problem::Exit(Some(1))),
    });
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    let text = text_on(&app);
    assert!(text.contains(app.say(Msg::SetNotRescued)), "{text}");
    let failed = Block::Failed("sudo rm -f /etc/ssh/sshd_config.d/00-nova.conf".into());
    assert!(app.page().text.contains(&failed), "{text}");
}

#[test]
fn nothing_is_taken_back_before_anything_changed() {
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().fail = "apt install";
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    assert_eq!(log(&server), ["sudo apt install -y ufw"]);
    server.lock().unwrap().fail = "+ /etc/ssh";
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    assert_eq!(log(&server), ["+ /etc/ssh/sshd_config.d/00-nova.conf"]);
}

#[test]
fn stopping_halfway_takes_the_change_back() {
    let (mut app, server) = server_app(fresh());
    let running = Arc::clone(&server);
    app.world.run = Arc::new(move |step, _, stop| {
        running.lock().unwrap().log.push(name_of(step));
        if matches!(step, Step::Place(_)) {
            stop.store(true, Ordering::Relaxed);
        }
        Ok(None)
    });
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    assert_eq!(
        log(&server),
        [
            "+ /etc/ssh/sshd_config.d/00-nova.conf",
            "sudo rm -f /etc/ssh/sshd_config.d/00-nova.conf",
            "sudo systemctl try-reload-or-restart ssh",
        ]
    );
}

#[test]
fn a_change_is_undone_and_checked_again() {
    let (mut app, server) = server_app(fresh());
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    log(&server);
    wait(1000);
    app.run_action(start(Goal::Undo, "firewall"));
    finish(&mut app);
    assert_eq!(log(&server), ["sudo ufw disable"]);
    let (text, good) = app.work_result();
    assert!(good, "{text}");
    assert!(text.contains(app.say(Msg::SetUndone)), "{text}");
    assert_eq!(app.task_state("firewall").unwrap().key, "off");

    // Geri alma bir şeyi değiştirmediyse "döndü" denmez.
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    server.lock().unwrap().deaf = true;
    app.run_action(start(Goal::Undo, "firewall"));
    finish(&mut app);
    let (text, good) = app.work_result();
    assert!(!good && text.contains("Açık"), "{text}");
}

/// Terminale yazılan açıklama sözcük ortasından bölünmez.
#[test]
fn the_terminal_is_told_what_will_happen_in_whole_words() {
    let (mut app, _) = server_app(fresh());
    app.terminal_size = Some((40, 20));
    app.run_action(start(Goal::Apply, "password"));
    let told = app.introduction(false);
    assert_eq!(
        told,
        "\n\
         \x20 Parolanı değiştir\n\
         \n\
         \x20 Önce eski parolanı, sonra iki kez\n\
         \x20 yenisini sorar. Yazarken ekranda bir\n\
         \x20 şey görünmez, bu normaldir.\n"
    );
    // Parola sorulacaksa çalışacak her şey önceden yazar.
    let (mut app, _) = server_app(fresh());
    app.terminal_size = Some((200, 50));
    app.run_action(start(Goal::Apply, "ssh-password"));
    let told = app.introduction(true);
    for line in [
        "  + /etc/ssh/sshd_config.d/00-nova.conf\n",
        "  $ sudo systemctl try-reload-or-restart ssh\n",
        "\n  Parolayı sudo sorar, Nova görmez. Vazgeçmek için Ctrl+C.\n\n",
    ] {
        assert!(told.contains(line), "{told}");
    }
    // Geniş pencerede de satırlar okunur uzunluktadır.
    assert!(
        told.lines().all(|line| line.chars().count() <= 78),
        "{told}"
    );
    finish(&mut app);
}

#[test]
fn a_new_account_can_be_taken_back() {
    let (mut app, server) = server_app(fresh());
    app.setup.answers.insert("user".into(), "mehmet".into());
    app.run_action(start(Goal::Apply, "user"));
    assert!(app.waits_for_terminal(), "parolayı passwd sorar");
    app.begin_work();
    // İş sürerken verilen başka bir yanıt sonucu değiştirmez.
    app.setup.answers.clear();
    finish(&mut app);
    assert_eq!(
        log(&server),
        [
            "sudo useradd -m -s /bin/bash -G sudo mehmet",
            "sudo passwd mehmet"
        ]
    );
    let (text, good) = app.work_result();
    assert!(good && text.contains("mehmet"), "{text}");

    // Olmazsa aynı komut bir daha denenir: hesap artık "var olan hesap"tır.
    server.lock().unwrap().fail = "userdel";
    for _ in 0..2 {
        app.run_action(start(Goal::Undo, "user"));
        finish(&mut app);
        assert_eq!(log(&server), ["sudo userdel mehmet"]);
        assert!(!app.work_result().1);
    }
    server.lock().unwrap().fail = "";
    app.run_action(start(Goal::Undo, "user"));
    finish(&mut app);
    assert_eq!(log(&server), ["sudo userdel mehmet"]);
    assert!(app.work_result().1);
}

#[test]
fn a_finished_backup_is_remembered() {
    let (mut app, server) = server_app(fresh());
    app.setup
        .answers
        .insert("backup".into(), "/mnt/yedek".into());
    server.lock().unwrap().fail = " backup ";
    app.run_action(start(Goal::Apply, "backup"));
    app.begin_work();
    finish(&mut app);
    let (text, good) = app.work_result();
    assert!(!good, "{text}");
    let state = app.task_state("backup").unwrap();
    assert_eq!(state.key, "none", "olmayan yedek alınmış sayılmaz");
    log(&server);
    server.lock().unwrap().fail = "";
    app.run_action(start(Goal::Apply, "backup"));
    app.begin_work();
    finish(&mut app);
    // Yedeğin parolası ilk denemede belirlendi; ikinci kez sorulmaz.
    let again = log(&server).join("\n");
    assert!(
        again.contains(" backup ") && !again.contains(" init"),
        "{again}"
    );
    let backup = app.state.file.backup.clone().unwrap();
    assert_eq!(backup.place, "/mnt/yedek");
    let (text, good) = app.work_result();
    assert!(good && text.contains("bugün"), "{text}");
}

/// Yeni klasörde açılıp alınamayan yedek, eskisini unutturmaz.
#[test]
fn a_started_backup_does_not_replace_the_last_one() {
    let last = Backup {
        place: "/mnt/eski".into(),
        at: now_secs(),
    };
    for (fails, opened) in [(" backup ", true), (" init", false)] {
        for known in [None, Some(last.clone())] {
            let (mut app, server) = server_app(fresh());
            app.state.file.backup = known.clone();
            let place = "/mnt/yeni".to_string();
            app.setup.answers.insert("backup".into(), place.clone());
            server.lock().unwrap().fail = fails;
            app.run_action(start(Goal::Apply, "backup"));
            app.begin_work();
            finish(&mut app);
            let kept = app.state.file.backup.clone();
            match (&known, opened) {
                (Some(_), _) => assert_eq!(kept, known),
                (None, true) => assert_eq!(kept, Some(Backup { place, at: 0 })),
                (None, false) => assert_eq!(kept, None),
            }
            // Aynı yanıtla yeniden denenince parola yeniden belirlenmez.
            log(&server);
            server.lock().unwrap().fail = "";
            app.run_action(start(Goal::Apply, "backup"));
            app.begin_work();
            finish(&mut app);
            let again = log(&server).join("\n");
            assert_eq!(again.contains(" init"), !opened, "{again}");
        }
    }
}

#[test]
fn looking_goes_on_after_a_command_fails() {
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().fail = "ping";
    app.run_action(start(Goal::Look, "no-internet"));
    finish(&mut app);
    assert_eq!(log(&server).len(), 4);
    let work = app.work.as_ref().unwrap();
    let states: Vec<State> = work.items.iter().map(|item| item.state).collect();
    let (done, failed) = (State::Done, State::Failed);
    assert_eq!(states, [done, done, failed, done]);
    for item in &work.items {
        assert_eq!(item.log, [format!("çıktı: {}", item.name)], "kendi çıktısı");
    }
}

#[test]
fn a_command_that_asks_in_the_terminal_waits_for_it() {
    let (mut app, server) = server_app(fresh());
    app.run_action(start(Goal::Apply, "password"));
    assert!(app.waits_for_terminal() && !app.work_running());
    assert!(log(&server).is_empty());
}

#[test]
fn nothing_is_applied_to_another_system() {
    let (mut app, server) = server_app(fresh());
    app.nav.viewing = Some(System::Fedora);
    app.run_action(start(Goal::Apply, "firewall"));
    assert!(app.work.is_none());
    assert!(!app.status_message.is_empty());
    assert!(log(&server).is_empty());
}

#[test]
fn a_second_setting_waits_for_the_first() {
    let (mut app, _) = server_app(fresh());
    let (sender, receiver) = mpsc::channel::<()>();
    let gate = Mutex::new(receiver);
    app.world.run = Arc::new(move |_, _, _| {
        let _ = gate.lock().unwrap().recv();
        Ok(None)
    });
    app.run_action(start(Goal::Apply, "firewall"));
    app.run_action(start(Goal::Apply, "update"));
    assert_eq!(app.work.as_ref().unwrap().items[0].id, "firewall");
    assert!(app.status_message.contains("Güvenlik duvarını aç"));
    drop(sender);
    finish(&mut app);
}

/// Durumların yazdığı sayfaya gelince bakılır; öbür sayfalarda bakılmaz.
#[test]
fn the_machine_is_looked_at_when_its_state_is_shown() {
    let (mut app, server) = server_app(fresh());
    let mut visit = |page: Option<PageId>| {
        wait(30_000);
        match page {
            Some(page) => app.nav.open(page),
            None => app.nav.home(),
        }
        for _ in 0..3 {
            app.page_tick();
        }
        settle(&mut app);
        server.lock().unwrap().looks
    };
    assert_eq!(visit(Some(PageId::Store)), 1);
    assert_eq!(visit(None), 2);
    assert_eq!(visit(Some(PageId::Settings)), 3);
    assert_eq!(visit(Some(PageId::Help)), 3);
}

/// Komutlar bitmiştir; sonucun okunması beklenirken çıkmak bir şeyi yarım
/// bırakmaz.
#[test]
fn quitting_does_not_wait_for_the_result() {
    let (mut app, _) = server_app(fresh());
    let (sender, receiver) = mpsc::channel::<()>();
    let gate = Mutex::new(receiver);
    app.world.look = Arc::new(move |_, _| {
        let _ = gate.lock().unwrap().recv();
    });
    app.run_action(start(Goal::Apply, "firewall"));
    let started = std::time::Instant::now();
    while !text_on(&app).contains(app.say(Msg::SetChecking)) {
        assert!(started.elapsed().as_secs() < 20, "komutlar bitmedi");
        app.poll_work();
        std::thread::sleep(Duration::from_millis(1));
    }
    let rows = app.page().rows().len();
    assert_eq!(rows, 1, "durdurulacak komut kalmadı");
    app.quit_pages();
    assert!(!app.running);
    drop(sender);
}

/// Makine kapanırken durumuna bakılamaz.
#[test]
fn a_restart_is_not_called_unfinished() {
    let mut seen = fresh();
    seen.reboot = true;
    let (mut app, _) = server_app(seen);
    app.run_action(start(Goal::Apply, "reboot"));
    finish(&mut app);
    let (text, good) = app.work_result();
    assert!(good && text.contains("yeniden başlıyor"), "{text}");
}

/// Her bakış sshd'ye bir bağlantı açar; sık yineleneni sshd bir süre keser.
#[test]
fn the_machine_is_not_looked_at_over_and_over() {
    let (mut app, server) = server_app(fresh());
    let looks = |server: &Shared| server.lock().unwrap().looks;
    app.look_around();
    settle(&mut app);
    assert_eq!(looks(&server), 1);
    wait(30_000);
    app.look_around();
    app.look_around();
    settle(&mut app);
    assert_eq!(looks(&server), 2);
}

#[test]
fn an_unreadable_answer_keeps_the_last_one() {
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().seen.ssh.password = None;
    wait(30_000);
    app.look_around();
    settle(&mut app);
    assert_eq!(app.seen().unwrap().ssh.password, Some(true));

    // Ama yeni uygulanan ayarın sonucu eski yanıttan okunmaz.
    server.lock().unwrap().deaf = true;
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    let (text, good) = app.work_result();
    assert!(!good);
    assert!(text.contains(app.say(Msg::SetUnseen)), "{text}");
}

#[test]
fn quick_facts_come_first_and_slow_ones_do_not_vanish() {
    let mut app = page_app();
    let (sender, receiver) = mpsc::channel::<()>();
    let gate = Mutex::new(receiver);
    app.world.look = Arc::new(move |_, tell| {
        let mut seen = fresh();
        tell(quick(&seen));
        gate.lock().unwrap().recv().unwrap();
        seen.updates = Some(Updates::default());
        tell(seen);
    });
    let until = |app: &mut App, ready: &dyn Fn(&App) -> bool| {
        let started = std::time::Instant::now();
        while !ready(app) {
            assert!(started.elapsed().as_secs() < 20, "bakış gelmedi");
            app.poll_look();
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    app.look_around();
    until(&mut app, &|app| app.seen().is_some());
    assert!(
        app.task_state("firewall").is_some(),
        "hızlı okunan hemen var"
    );
    assert!(app.task_state("update").is_none(), "yavaş okunan henüz yok");
    sender.send(()).unwrap();
    settle(&mut app);
    assert!(app.task_state("update").unwrap().is_good());

    // İkinci bakışın yarısı gelince bilinenler silinmez.
    wait(30_000);
    app.look_around();
    std::thread::sleep(Duration::from_millis(20));
    app.poll_look();
    assert!(app.looking());
    assert!(app.task_state("update").is_some());
    sender.send(()).unwrap();
    settle(&mut app);
}

/// Hızlı okunan bir ayarın sonucu, paket listesi beklenmeden söylenir.
#[test]
fn the_result_does_not_wait_for_the_slow_facts() {
    let (mut app, server) = server_app(fresh());
    let looked = Arc::clone(&server);
    let (sender, receiver) = mpsc::channel::<()>();
    let gate = Mutex::new(receiver);
    app.world.look = Arc::new(move |_, tell| {
        let seen = looked.lock().unwrap().seen.clone();
        tell(quick(&seen));
        let _ = gate.lock().unwrap().recv();
        tell(seen);
    });
    app.run_action(start(Goal::Apply, "firewall"));
    super::page_work::finish(&mut app);
    assert!(app.work_result().1);
    assert!(app.looking());
    // Parolayla giriş ise SSH'a sorulunca belli olur.
    app.run_action(start(Goal::Apply, "ssh-password"));
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_millis(100) {
        app.poll_work();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(app.work_running());
    assert!(text_on(&app).contains(app.say(Msg::SetChecking)));
    drop(sender);
    finish(&mut app);
    assert!(app.work_result().1);
}
