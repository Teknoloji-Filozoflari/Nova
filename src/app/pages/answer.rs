//! Ayarın sorusu. Yanıt yazılır ya da listeden seçilir; seçilince ayarın
//! sayfasına dönülür ve komutlar onunla dolar.

use super::{Action, App, Block, Mark, Page, PageId, Row, Tone};
use crate::app::setup::COCKPIT;
use crate::content;
use crate::content::settings::{Ask, Question, Task};
use crate::i18n::Msg;
use crate::machine::Family;
use crate::search::words::fold;
use crate::settings::answer::{checked, domain_of, site_parts, Wrong};
use crate::settings::choices::{city_of, Program, Service, ServiceState};
use crate::settings::seen::is_private;
use crate::settings::state::{in_words, size};
use crate::settings::Seen;

/// Yazılınca listelenen en çok şehir ve servis.
const SHOWN: usize = 40;
/// Bir web sitesinin kapıları.
const WEBSITE: &str = "80/tcp, 443/tcp";
/// Sitelerin önündeki sunucunun kapıları; sonuncusu Caddy'nin yönetimidir.
const WEB_DOORS: [u16; 4] = [53, 80, 443, 2019];
/// Dışarıya açılmayan kapılar: saat eşitleme ve yerel ad arama.
const INSIDE: [u16; 3] = [123, 323, 5355];

/// Arayüz dillerinin konuşulduğu yerlerin saat dilimleri.
const ZONES: [(&str, &str); 6] = [
    ("tr", "Europe/Istanbul"),
    ("ru", "Europe/Moscow"),
    ("az", "Asia/Baku"),
    ("uz", "Asia/Tashkent"),
    ("kk", "Asia/Almaty"),
    ("tk", "Asia/Ashgabat"),
];

/// Sayfadaki seçenekler ve onların üstünde yazanlar.
#[derive(Default)]
struct Options {
    rows: Vec<Row>,
    text: Vec<Block>,
}

impl App {
    pub(super) fn answer_page(&self, id: &str) -> Page {
        let mut page = Page::new(self.path_above(), "");
        let task = content::settings().task(id);
        let question = task.and_then(|task| Some((task, content::settings().question(task.ask?)?)));
        let Some((task, question)) = question else {
            page.row(self.to_list_row());
            return page;
        };
        let language = self.ui_lang().id();
        page.title = question.title.pick(language).into();
        page.subtitle = question.text.pick(language).into();
        page.progress = self.setup_progress().filter(|_| self.on_the_way());
        let options = self.options(task, question);
        page.text = options.text;
        for row in options.rows {
            page.row(row);
        }
        page
    }

    /// Sorunun sayfası açılırken makineden seçeneklerini okur.
    pub(super) fn read_choices(&mut self, task: &str) {
        let ask = content::settings().task(task).and_then(|task| task.ask);
        self.setup.choices = ask.map(self.world.choices).unwrap_or_default();
    }

    /// Yanıtı saklar ve ayarın sayfasını gösterir.
    pub(super) fn give_answer(&mut self, task: String, value: String) {
        let ask = content::settings().task(&task).and_then(|task| task.ask);
        // Yanıt soru sayfasından gelmediyse seçenekler başka bir işindir.
        if *self.nav.current() == PageId::Changes {
            self.read_choices(&task);
        }
        let known = ask.map(|ask| (self.world.known)(&self.setup.choices, ask, &value));
        self.setup
            .known
            .insert(task.clone(), known.unwrap_or_default());
        self.setup.answers.insert(task.clone(), value);
        self.answered(&PageId::Answer(task.clone()));
        let page = PageId::Setting(task);
        if *self.nav.current() == page {
            self.nav.restart(&page, (self.now)());
        } else {
            self.nav.open(page);
        }
    }

    /// Ayar yeniden açılınca eski yanıt unutulur: dünkü kapının komutu bugün
    /// "Uygula" diye beklemez. Süren ya da olmayan işinki kalır; yeniden
    /// denenecektir.
    pub(super) fn forget_answer(&mut self, task: &str) {
        let about = self.work.as_ref().and_then(|work| work.about.as_ref());
        let last = about.is_some_and(|about| about.task.id == task);
        if !last || !(self.work_running() || !self.work_result().1) {
            self.setup.answers.remove(task);
            self.setup.known.remove(task);
        }
    }

    fn options(&self, task: &'static Task, question: &'static Question) -> Options {
        let Some(ask) = task.ask else {
            return Options::default();
        };
        let typed = self.answer();
        let warning = |text: &str| Block::Para(text.into(), Tone::Warn);
        let language = self.ui_lang().id();
        let mut options = match ask {
            Ask::User => self.new_names(task, typed),
            Ask::Person => self.people_to_choose(task, typed),
            Ask::Zone => self.cities(task, typed),
            Ask::Name => self.machine_names(task, typed),
            Ask::Port => self.ports(task, typed),
            Ask::Service => self.services(task, typed),
            Ask::Place => self.places(task, typed, question),
            Ask::Key => self.keys(task, typed),
            Ask::Away => Options {
                rows: self.typed_choice(task, ask, typed).into_iter().collect(),
                ..Options::default()
            },
            Ask::Phone => self.own_topics(task, typed),
            Ask::Dns => self.resolvers(task, typed),
            Ask::Site => self.sites(task, typed),
            Ask::Host => self.own_address(task, typed),
            Ask::Device => self.devices(task, typed),
        };
        // Yolun ilk işareti daha yanlış değildir.
        let begun = typed.is_empty() || (ask == Ask::Place && typed == "/");
        if options.rows.is_empty() && options.text.is_empty() && !begun {
            let private = checked(ask, typed) == Err(Wrong::Private);
            let care = question.care.as_ref().filter(|_| private);
            let why = care.unwrap_or(&question.wrong);
            options.text.push(warning(why.pick(language)));
        }
        options
    }

    /// Yanıtı veren satır.
    fn choice(&self, task: &Task, title: impl Into<String>, value: impl Into<String>) -> Row {
        let answer = Action::Answer {
            task: task.id.clone(),
            value: value.into(),
        };
        Row::new(title, answer).verb(Msg::PageKeySelect)
    }

    /// Bu makinenin hâli. Başka bir sisteme bakarken yoktur.
    fn seen_here(&self) -> Option<&Seen> {
        self.seen().filter(|_| !self.is_foreign())
    }

    /// Kuralına uyan yazı.
    fn typed_choice(&self, task: &Task, ask: Ask, typed: &str) -> Option<Row> {
        let value = checked(ask, typed).ok()?;
        Some(self.choice(task, value.clone(), value))
    }

    // ------------------------------------------------------------- Adlar

    fn new_names(&self, task: &Task, typed: &str) -> Options {
        let taken = |name: &String| {
            self.seen_here()
                .is_some_and(|seen| seen.taken.contains(name))
        };
        let name = checked(Ask::User, typed).ok().filter(|name| !taken(name));
        Options {
            rows: name
                .map(|name| self.choice(task, name.clone(), name))
                .into_iter()
                .collect(),
            ..Options::default()
        }
    }

    fn machine_names(&self, task: &Task, typed: &str) -> Options {
        let now = self.seen_here().and_then(|seen| seen.name.as_deref());
        let row = self.typed_choice(task, Ask::Name, typed).map(|row| {
            let same = now == Some(row.title.as_str());
            row.mark(same.then_some(Mark::Done))
        });
        Options {
            rows: row.into_iter().collect(),
            ..Options::default()
        }
    }

    fn keys(&self, task: &Task, typed: &str) -> Options {
        let row = checked(Ask::Key, typed).map(|key| self.choice(task, key_name(&key), key));
        Options {
            rows: row.into_iter().collect(),
            ..Options::default()
        }
    }

    /// Yazılan adres; daha yazılmadıysa kimsenin tahmin edemeyeceği bir konu.
    fn own_topics(&self, task: &Task, typed: &str) -> Options {
        let own = self.setup.choices.topic.as_deref();
        let own = own.filter(|_| typed.is_empty() && !self.is_foreign());
        let row = match own {
            Some(topic) => self
                .typed_choice(task, Ask::Phone, topic)
                .map(|row| row.note(self.say(Msg::AnswerOwnTopic))),
            None => self.typed_choice(task, Ask::Phone, typed),
        };
        Options {
            rows: row.into_iter().collect(),
            ..Options::default()
        }
    }

    /// Yayındaki siteler; alan adı yazılınca önüne konabilecek programlar.
    fn sites(&self, task: &Task, typed: &str) -> Options {
        let row = |host: &str, port: &str, note: &str| {
            let value = format!("{host} {port}");
            self.choice(task, value.clone(), value).note(note)
        };
        let programs = &self.setup.choices.programs;
        let ssh = self.seen_here().map_or(&[][..], |seen| &seen.ssh.ports);
        let note = |program: &Program| match program.name.as_str() {
            "" => self.say(Msg::AnswerListening).to_string(),
            name => name.to_string(),
        };
        let mut rows: Vec<Row> = Vec::new();
        if let Ok(value) = checked(Ask::Site, typed) {
            let (host, port) = site_parts(&value).unwrap_or_default();
            let mut programs = programs.iter();
            let heard = programs.find(|program| program.port.to_string() == port);
            rows.push(row(host, port, &heard.map(note).unwrap_or_default()));
        } else if let Some(host) = domain_of(typed) {
            let other = |program: &&Program| {
                !INSIDE.contains(&program.port)
                    && !WEB_DOORS.contains(&program.port)
                    && !ssh.contains(&program.port)
            };
            let programs = programs.iter().filter(other).take(SHOWN);
            rows.extend(programs.map(|p| row(&host, &p.port.to_string(), &note(p))));
        }
        let start = typed.trim().to_ascii_lowercase();
        let sites = self.seen_here().map_or(&[][..], |seen| &seen.sites);
        for site in sites.iter().filter(|site| site.host.starts_with(&start)) {
            let note = self.say(Msg::AnswerPublished);
            rows.push(row(&site.host, &site.port, note).mark(Some(Mark::Done)));
        }
        Options {
            rows,
            ..Options::default()
        }
    }

    /// Yazılan adres; daha yazılmadıysa sunucunun bilinen adresi.
    fn own_address(&self, task: &Task, typed: &str) -> Options {
        let seen = self.seen_here();
        let net = seen.and_then(|seen| seen.net.as_ref());
        let now = net.map(|net| net.host.as_str());
        let known = now.or_else(|| seen?.address.as_deref());
        let typed = if typed.is_empty() {
            known.unwrap_or_default()
        } else {
            typed
        };
        let row = self.typed_choice(task, Ask::Host, typed).map(|row| {
            let inside = row.title.parse().is_ok_and(|address| is_private(&address));
            let note = if inside {
                self.say(Msg::AnswerInside)
            } else {
                ""
            };
            let same = now == Some(row.title.as_str());
            row.note(note).mark(same.then_some(Mark::Done))
        });
        Options {
            rows: row.into_iter().collect(),
            ..Options::default()
        }
    }

    /// Ağdaki cihazlar; yeni ad yazılırsa o.
    fn devices(&self, task: &Task, typed: &str) -> Options {
        let net = self.seen_here().and_then(|seen| seen.net.as_ref());
        let devices = net.map_or(&[][..], |net| &net.devices);
        let start = fold(typed);
        let mut rows: Vec<Row> = devices
            .iter()
            .filter(|(name, _)| name.starts_with(&start))
            .map(|(name, address)| {
                let row = self.choice(task, name.clone(), name.clone());
                row.note(address.clone()).mark(Some(Mark::Done))
            })
            .collect();
        let new = self.typed_choice(task, Ask::Device, typed);
        let new = new.filter(|row| devices.iter().all(|(name, _)| *name != row.title));
        rows.splice(0..0, new);
        Options {
            rows,
            ..Options::default()
        }
    }

    /// Bilinen DNS sunucuları; adres yazılırsa yazılan.
    fn resolvers(&self, task: &Task, typed: &str) -> Options {
        let start = fold(typed);
        let now = self.seen_here().and_then(|seen| seen.dns_set.as_deref());
        let row = |name: &str, note: &str, detail: String| {
            let same = now.is_some_and(|now| crate::settings::dns::is(name, now));
            self.choice(task, name, name)
                .note(note)
                .detail(detail)
                .mark(same.then_some(Mark::Done))
        };
        let known = content::settings().resolvers.iter();
        let known = known.filter(|known| fold(&known.name).starts_with(&start));
        let language = self.ui_lang().id();
        let mut rows: Vec<Row> = known
            .map(|known| {
                let note = known.note.pick(language);
                row(&known.name, note, known.servers.join("  "))
            })
            .collect();
        if rows.is_empty() {
            let own = checked(Ask::Dns, typed);
            rows.extend(own.iter().map(|own| row(own, "", String::new())));
        }
        Options {
            rows,
            ..Options::default()
        }
    }

    /// Yetki verilebilecek hesaplar ve şimdiki yöneticiler.
    fn people_to_choose(&self, task: &'static Task, typed: &str) -> Options {
        let Some(seen) = self.seen_here() else {
            return Options {
                rows: self
                    .typed_choice(task, Ask::Person, typed)
                    .into_iter()
                    .collect(),
                ..Options::default()
            };
        };
        let start = fold(typed);
        let fits = |name: &str| fold(name).starts_with(&start);
        let (admins, others): (Vec<_>, Vec<_>) =
            seen.people.iter().partition(|person| person.admin);
        let names = others.iter().map(|person| person.name.as_str());
        let mut options = Options {
            rows: names
                .filter(|name| fits(name))
                .map(|name| self.choice(task, name, name))
                .collect(),
            ..Options::default()
        };
        let quiet = |text: String| Block::Para(text, Tone::Dim);
        // Yönetici olan bir ad yazılınca "böyle bir hesap yok" denmez.
        if typed.is_empty() || admins.iter().any(|person| fits(&person.name)) {
            let now = self.task_state(&task.id);
            let now = now.and_then(|state| state.text(task, self.ui_lang().id()));
            options.text.extend(now.map(quiet));
        }
        if others.is_empty() {
            let all = self.say(Msg::AnswerAllAdmins).to_string();
            options.text.push(quiet(all));
            let another = content::settings().task("user");
            options
                .rows
                .extend(another.map(|user| self.another_user(user)));
        }
        options
    }

    /// "Başka bir kullanıcı ekle".
    fn another_user(&self, user: &'static Task) -> Row {
        let title = user.again.as_ref().unwrap_or(&user.title);
        let action = Action::Open(PageId::Setting(user.id.clone()));
        Row::new(title.pick(self.ui_lang().id()), action)
    }

    // ------------------------------------------------------------ Şehirler

    fn cities(&self, task: &Task, typed: &str) -> Options {
        let now = self.seen_here().and_then(|seen| seen.zone.as_deref());
        let choices = &self.setup.choices;
        let mut zones = match typed {
            "" => self.likely_zones(now),
            _ => choices.zones_like(typed),
        };
        zones.truncate(SHOWN);
        let row = |zone: &str| {
            let note = match zone {
                "UTC" => self.say(Msg::AnswerUniversal),
                _ => zone,
            };
            self.choice(task, city_of(zone).replace('_', " "), zone)
                .note(note)
                .mark((now == Some(zone)).then_some(Mark::Done))
        };
        let mut rows: Vec<Row> = zones.into_iter().map(row).collect();
        // Listesi okunamayan makinede tam adı yazılan da olur.
        if rows.is_empty() && choices.zones.is_empty() {
            let typed = checked(Ask::Zone, typed);
            rows.extend(typed.iter().map(|zone| row(zone)));
        }
        Options {
            rows,
            ..Options::default()
        }
    }

    /// Dilin konuşulduğu yer, şimdiki ve dünya saati.
    fn likely_zones<'a>(&self, now: Option<&'a str>) -> Vec<&'a str> {
        let language = self.ui_lang().id();
        let own = ZONES.iter().find(|(id, _)| *id == language);
        let mut zones: Vec<&str> = Vec::new();
        for zone in own
            .map(|(_, zone)| *zone)
            .into_iter()
            .chain(now)
            .chain(["UTC"])
        {
            if !zones.contains(&zone) {
                zones.push(zone);
            }
        }
        zones
    }

    // ------------------------------------------------------------- Kapılar

    fn ports(&self, task: &Task, typed: &str) -> Options {
        let doors = self.seen_here().map_or(&[][..], |seen| &seen.doors);
        // Kapıların hepsinde şu anda bir program dinliyor mu?
        let heard = |ports: &str| {
            let names = doors.iter().map(|door| door_name(door.port, door.udp));
            let names: Vec<String> = names.collect();
            ports
                .split(", ")
                .all(|port| names.iter().any(|name| name == port))
        };
        let row = |ports: String, otherwise: &str| {
            let web = |port: &str| WEBSITE.split(", ").any(|known| known == port);
            let note = match () {
                () if heard(&ports) => self.say(Msg::AnswerListening),
                () if ports.split(", ").all(web) => self.say(Msg::AnswerWebsite),
                () => otherwise,
            };
            self.choice(task, ports.clone(), ports).note(note)
        };
        let mut options = Options::default();
        if typed.is_empty() {
            let website = self.choice(task, WEBSITE, WEBSITE);
            options
                .rows
                .push(website.note(self.say(Msg::AnswerWebsite)));
            let names = self.doors_to_offer();
            let names = names.filter(|name| !WEBSITE.contains(name.as_str()));
            options.rows.extend(names.map(|name| row(name, "")));
            return options;
        }
        let Ok(ports) = checked(Ask::Port, typed) else {
            return options;
        };
        // Türü de yazılan kapının öbür türü sorulmaz.
        if typed.contains('/') {
            options.rows.push(row(ports, ""));
            return options;
        }
        let udp = ports.replace("/tcp", "/udp");
        let udp_first = heard(&udp) && !heard(&ports);
        options.rows = vec![
            row(ports, self.say(Msg::AnswerTcp)),
            row(udp, self.say(Msg::AnswerUdp)),
        ];
        if udp_first {
            options.rows.reverse();
        }
        options
    }

    /// Şu anda dinlenen, dışarıya açmanın anlamlı olduğu kapılar. SSH'ınki
    /// ve firewalld'nin kendiliğinden açtığı Cockpit zaten açıktır.
    fn doors_to_offer(&self) -> impl Iterator<Item = String> + '_ {
        let seen = self.seen_here();
        let open = self.system().family() == Family::Dnf;
        let doors = seen.into_iter().flat_map(move |seen| {
            let ssh = &seen.ssh.ports;
            seen.doors.iter().filter(move |door| {
                let known = ssh.contains(&door.port) || (open && door.port == COCKPIT);
                !INSIDE.contains(&door.port) && (door.udp || !known)
            })
        });
        doors.map(|door| door_name(door.port, door.udp))
    }

    // ----------------------------------------------------------- Servisler

    fn services(&self, task: &Task, typed: &str) -> Options {
        let list = self.setup.choices.services.as_deref();
        let Some(services) = list.filter(|_| !self.is_foreign()) else {
            return Options {
                rows: self
                    .typed_choice(task, Ask::Service, typed)
                    .into_iter()
                    .collect(),
                ..Options::default()
            };
        };
        // Açılışta başlatılabilecek olanlar, başlamayanlar önce.
        let boot = task.id == "start-service";
        let start = fold(typed);
        let distance = |service: &&Service| {
            let name = fold(&service.name);
            let about = fold(&service.about);
            let settable = service.at_boot.is_some();
            let far = match () {
                () if start.is_empty() => settable.then_some(0),
                () if name.starts_with(&start) => Some(0),
                () if name.contains(&start) => Some(1),
                () if about
                    .split_whitespace()
                    .any(|word| word.starts_with(&start)) =>
                {
                    Some(2)
                }
                () => None,
            };
            let far = far.filter(|_| !boot || settable)?;
            Some((far, boot && service.at_boot == Some(true)))
        };
        let mut found: Vec<_> = services
            .iter()
            .filter_map(|service| Some((distance(&service)?, service)))
            .collect();
        found.sort_by_key(|(far, _)| *far);
        let row = |(_, service): (_, &Service)| {
            let (note, mark, tone) = match service.state {
                _ if boot && service.at_boot == Some(true) => {
                    (Msg::AnswerAtBoot, Some(Mark::Done), Tone::Dim)
                }
                ServiceState::Failed => (Msg::AnswerFailed, Some(Mark::Warn), Tone::Warn),
                ServiceState::Running => (Msg::AnswerRunning, None, Tone::Dim),
                ServiceState::Stopped => (Msg::AnswerStopped, None, Tone::Dim),
            };
            self.choice(task, &service.name, &service.name)
                .note(self.say(note))
                .tone(tone)
                .mark(mark)
                .detail(service.about.as_str())
        };
        let shown = if start.is_empty() { found.len() } else { SHOWN };
        Options {
            rows: found.into_iter().take(shown).map(row).collect(),
            ..Options::default()
        }
    }

    // ---------------------------------------------------------- Yedek yeri

    fn places(&self, task: &Task, typed: &str, question: &Question) -> Options {
        let choices = &self.setup.choices;
        let here = !self.is_foreign();
        let row = |place: String| {
            let free = choices.free(&place).filter(|_| here);
            let free = free.map(|free| {
                let size = in_words(&size(free), self.ui_lang().id());
                self.say_with(Msg::AnswerFree, &[("size", &size)])
            });
            self.choice(task, place.clone(), place)
                .note(free.unwrap_or_default())
        };
        let mut options = Options::default();
        if !typed.is_empty() {
            let Ok(place) = checked(Ask::Place, typed) else {
                return options;
            };
            if here && choices.is_apart(&place) == Some(false) {
                let care = question.care.as_ref();
                let care = care.map(|care| care.pick(self.ui_lang().id()).to_string());
                options
                    .text
                    .extend(care.map(|care| Block::Para(care, Tone::Warn)));
            }
            options.rows.push(row(place));
            return options;
        }
        if !here {
            return options;
        }
        let now = self.backup_place();
        let ticked = now.map(|place| row(place.into()).mark(Some(Mark::Done)));
        options.rows.extend(ticked);
        // Örnekteki klasörün adı: "/mnt/yedek" → "yedek".
        let example = content::settings().example("place");
        let example = example.map_or("", |place| place.pick(self.ui_lang().id()));
        let folder = city_of(example);
        let apart = choices
            .mounts
            .iter()
            .filter(|mount| mount.apart == Some(true));
        let others = apart.map(|mount| format!("{}/{folder}", mount.at));
        let others = others.filter(|place| now != Some(place));
        options.rows.extend(others.map(row));
        if options.rows.is_empty() {
            let none = self.say(Msg::AnswerNoDisk).into();
            options.text.push(Block::Para(none, Tone::Dim));
        }
        options
    }

    /// Yedeğin yeri: verilen yanıt ya da son yedeğinki.
    pub(super) fn backup_place(&self) -> Option<&str> {
        let answered = self.setup.answers.get("backup").map(String::as_str);
        let last = self.state.file.backup.as_ref();
        answered.or(last.map(|backup| backup.place.as_str()))
    }

    /// Yanıtın ayarın sayfasındaki kısa adı: anahtarın kendisi satıra sığmaz.
    pub(super) fn answer_name(&self, ask: Ask, answer: &str) -> String {
        match ask {
            Ask::Key if answer.contains('\n') => {
                let count = answer.lines().count().to_string();
                self.say_with(Msg::AnswerKeys, &[("n", &count)])
            }
            Ask::Key => key_name(answer),
            _ => answer.into(),
        }
    }
}

fn door_name(port: u16, udp: bool) -> String {
    format!("{port}/{}", if udp { "udp" } else { "tcp" })
}

/// Anahtarın türü ve sonundaki ad: "ssh-ed25519 ayse@laptop".
fn key_name(key: &str) -> String {
    let mut parts = key.splitn(3, ' ');
    let kind = parts.next().unwrap_or_default();
    let name = parts.nth(1).unwrap_or_default();
    format!("{kind} {name}").trim_end().into()
}
