//! Bir işin bu makinede çalışacak adımları.
//!
//! İçerikteki satırın koşullarına bakılır ve yerleri doldurulur. Komut önce
//! sözcüklerine ayrılır, yerler sonra dolar: yanıtın içindeki boşluk ya da
//! `;` komutu bölemez.

use super::answer::{away_parts, site_parts};
use super::choices::Known;
use super::dns;
use super::fill::{fill, places};
use super::seen::{Clock, DnsVia, Next, Second, Seen, Swap, Wall};
use crate::command_line::split;
use crate::content::settings;
use crate::content::settings::{Ask, Line, ShellWork, Task};
use crate::machine::Family;
use crate::settings::files::{KeyFile, RootFile};
use crate::settings::section::Section;
use crate::settings::sweep::Folder;
use crate::store::step::{Order, Step};

/// Koşullarda geçen işaretler.
const FLAGS: &[&str] = &[
    // Hesabın parolası yok: yeni açılacak ya da parolası kilitli.
    "@no-password",
    // Verilen klasörde daha önce açılmış bir yedek var.
    "@backed-up",
    // Seçilen servis işini bitirince kapanıyor.
    "@once",
    // Saati ayarlayacak program yok.
    "@no-ntp",
    // Açık olan güvenlik duvarı.
    "@ufw",
    "@firewalld",
    // Adları systemd-resolved çözüyor.
    "@resolved",
    // DNS sunucusu buradan değiştirilebilir; ilki systemd-resolved ile, öbürü
    // NetworkManager ile.
    "@can-dns",
    "@dns-resolved",
    // SSH sunucusu kurulu.
    "@sshd",
    // Sürüm yükseltmesinin yolu biliniyor.
    "@release",
    // Yeni bir sürüm var ve ona böyle geçiliyor.
    "@to-debian",
    "@to-ubuntu",
    "@to-fedora",
    // Kabuğun ayar dosyasının yeri biliniyor.
    "@shell",
    // Windows PowerShell kendi ayar dosyasını çalıştırmıyor.
    "@no-scripts",
    // Docker ile ufw birlikte: kapların kapıları duvarı atlar.
    "@docker-ufw",
    // SSH'nin ikinci adımı açık ama daha onaylanmadı.
    "@second-trying",
    // Nova'nın kurduğu özel ağ var.
    "@private-net",
    // SSH internete kapandı ama daha onaylanmadı.
    "@private-trying",
    // openSUSE'nin sürümü olmayan, sürekli yenilenen türü: Tumbleweed.
    "@rolling",
    // Kök diskte takas dosyası açılabilir ya da zaten bir takas alanı var.
    "@can-swap",
    // Kök disk btrfs.
    "@btrfs",
    // Kap ya da sanal makine değil: kendi donanımı var.
    "@real",
    // Dört ailede ortak adımların içinde paket yöneticisi.
    "@apt",
    "@dnf",
    "@pacman",
    "@zypper",
    // RPM Fusion'ın desteklediği Fedora; Red Hat ailesinin öbürleri değil.
    "@fedora",
    // Sürücüsü buradan kurulabilen NVIDIA kartı var.
    "@nvidia",
    "@ubuntu",
    // Debian'ın özgür olmayan paketleri zaten kaynaklarda.
    "@nonfree",
    // Arch'ın uzun destekli çekirdeği.
    "@lts",
];

/// Başka bir sisteme bakarken orada olduğu varsayılan programlar.
const EXPECTED: &[&str] = &["sudo", "dnf5"];

/// Adımların kurulduğu makine ve verilen yanıt.
#[derive(Debug, Clone, Copy)]
pub struct Ground<'a> {
    pub family: Family,
    /// Başka bir sisteme bakarken yoktur.
    pub seen: Option<&'a Seen>,
    /// Son yedeğin yeri.
    pub backup: Option<&'a str>,
    pub answer: Option<(Ask, &'a str)>,
    /// Yanıtın bu makinedeki hâli.
    pub known: Known,
    /// Paket listesi eski; kurmadan önce yenilenir.
    pub old_lists: bool,
    /// Ailesi Debian'ınkiyle aynı, sürüm yükseltmesi başkadır.
    pub ubuntu: bool,
    pub lang: &'a str,
}

/// Bir adım ve içerikteki satırı. Nova'nın eklediği adımın satırı yoktur.
#[derive(Debug, Clone)]
pub struct Job {
    pub step: Step,
    pub line: Option<&'static Line>,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub steps: Vec<Job>,
    /// Şimdiki duruma dönmek için yapılacaklar.
    pub undo: Vec<Job>,
}

impl Ground<'_> {
    /// Çalışacak adımlar; bilinmeyen bir şey varsa yoktur.
    pub fn plan(&self, task: &'static Task) -> Option<Plan> {
        match task.ask {
            Some(Ask::Key) => return self.key_plan(),
            // Yetkinin kime verileceği her zaman sorulur.
            Some(ask @ Ask::Person) => {
                self.answer.filter(|(asked, _)| *asked == ask)?;
            }
            Some(ask) => self.values(ask.place()).map(|_| ())?,
            None => {}
        }
        let way = task.way(self.family)?;
        Some(Plan {
            steps: self.jobs(task, &way.run, false)?,
            undo: self.jobs(task, &way.undo, false)?,
        })
    }

    /// Yalnızca geri alma; sorunun yanıtına bakmaz.
    pub fn undo(&self, task: &'static Task) -> Option<Vec<Job>> {
        self.jobs(task, &task.way(self.family)?.undo, false)
    }

    /// Aynı adımlar, bilinmeyenlerin yerinde örneklerle. Yalnızca gösterilir.
    pub fn sample(&self, task: &'static Task) -> Plan {
        let asks_a_name = matches!(task.ask, Some(Ask::User | Ask::Person));
        if let Some(seen) = self.seen.filter(|_| asks_a_name && self.answer.is_none()) {
            // Örnek ad, bu makinedeki bir hesap değildir.
            let mut seen = seen.clone();
            seen.user = None;
            seen.people.clear();
            let ground = Ground {
                seen: Some(&seen),
                ..*self
            };
            return ground.sampled(task);
        }
        self.sampled(task)
    }

    fn sampled(&self, task: &'static Task) -> Plan {
        let jobs = |lines| self.jobs(task, lines, true).unwrap_or_default();
        task.way(self.family)
            .map(|way| Plan {
                steps: jobs(&way.run),
                undo: jobs(&way.undo),
            })
            .unwrap_or_default()
    }

    /// Metnin yerleri dolu hâli; bilinmeyen varsa yoktur.
    pub fn text(&self, text: &str) -> Option<String> {
        fill(text, &|name| {
            let values = self.values(name)?;
            (!values.is_empty()).then(|| values.join(", "))
        })
    }

    /// İşin dayandığı şey burada mı?
    pub fn has_the_tool(&self, task: &Task) -> bool {
        let tool = task.way(self.family).and_then(|way| way.tool.as_ref());
        tool.is_none_or(|tool| self.seen.is_none() || self.holds(task, tool))
    }

    /// Kullanıcının kendi bilgisayarında çalıştıracağı komut.
    pub fn own(&self, command: &str) -> String {
        let value = |name: &str| self.values_shown(name).into_iter().next();
        fill(command, &value).unwrap_or_else(|| command.to_string())
    }

    fn key_plan(&self) -> Option<Plan> {
        let (_, keys) = self.answer.filter(|(ask, _)| *ask == Ask::Key)?;
        let keys = keys.lines().map(str::trim).filter(|key| !key.is_empty());
        let file = KeyFile {
            home: self.seen?.person()?.home.clone().into(),
            keys: keys.map(str::to_string).collect(),
        };
        Some(Plan {
            steps: vec![Job {
                step: Step::Keys(file),
                line: None,
            }],
            undo: Vec::new(),
        })
    }

    /// Yerin değerleri; bilinmiyorsa yoktur. Birden çok değer komutu
    /// çoğaltır, hiç değer yoksa komut gerekmez.
    fn values(&self, name: &str) -> Option<Vec<String>> {
        let answered = |asks: &[Ask]| {
            let answer = self.answer.filter(|(ask, _)| asks.contains(ask));
            answer.map(|(_, text)| text.to_string())
        };
        let value = match name {
            "group" => Some(self.family.admins().to_string()),
            "user" => answered(&[Ask::User, Ask::Person])
                .or_else(|| self.seen.and_then(|s| s.user.clone())),
            "me" => self.seen.map(|seen| seen.me.clone()),
            "port" => {
                let ports = answered(&[Ask::Port])?;
                return Some(ports.split(", ").map(str::to_string).collect());
            }
            "disk" => return self.seen?.disks.clone().map(|disks| disks.names),
            "unused" => return self.seen?.unused.clone(),
            "release" | "sources" | "codename" | "next_codename" => {
                let next = self.seen?.release.as_ref()?.next.as_ref();
                return Some(next.map(|next| of_next(next, name)).unwrap_or_default());
            }
            "service" => answered(&[Ask::Service]),
            "zone" => answered(&[Ask::Zone]),
            "name" => answered(&[Ask::Name]),
            "place" => answered(&[Ask::Place]).or_else(|| self.backup.map(str::to_string)),
            // systemd dosyasında ters bölü, tırnak ve yüzde işareti özeldir.
            "place_unit" => {
                let place = self.values("place")?.into_iter().next()?;
                let place = place.replace('\\', r"\\").replace('"', "\\\"");
                Some(place.replace('%', "%%"))
            }
            "away" => answered(&[Ask::Away]),
            "away_user" | "away_host" | "away_port" => {
                let answer = self.answer.filter(|(ask, _)| *ask == Ask::Away)?;
                let (user, host, port) = away_parts(answer.1)?;
                let part = match name {
                    "away_user" => user,
                    "away_host" => host,
                    _ => port,
                };
                Some(part.to_string())
            }
            "phone" => answered(&[Ask::Phone]),
            "dns" => answered(&[Ask::Dns]),
            "dns_servers" | "dns_comma" | "dns_space" => {
                let servers = dns::servers(&answered(&[Ask::Dns])?);
                match name {
                    "dns_servers" => return Some(servers),
                    "dns_comma" => Some(servers.join(",")),
                    _ => Some(servers.join(" ")),
                }
            }
            "site" => answered(&[Ask::Site]),
            "site_host" | "site_port" => {
                let answer = answered(&[Ask::Site])?;
                let (host, port) = site_parts(&answer)?;
                Some(if name == "site_host" { host } else { port }.to_string())
            }
            "host" => answered(&[Ask::Host]),
            "device" => answered(&[Ask::Device]),
            "network" => return Some(self.seen?.networks.clone()),
            "machine" => {
                let name = self.seen?.name.as_deref()?;
                let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.');
                Some(name.chars().filter(|c| plain(*c)).collect())
            }
            "user_home" => {
                let user = self.values("user")?;
                let mut people = self.seen?.people.iter();
                Some(
                    people
                        .find(|person| user == [person.name.as_str()])?
                        .home
                        .clone(),
                )
            }
            "home" => {
                let home = self.seen.and_then(Seen::home);
                home.map(str::to_string)
            }
            "temp" | "local" => self.seen.and_then(|seen| seen.places.get(name).cloned()),
            "address" => self.seen.and_then(|seen| seen.address.clone()),
            "fedora" => self.seen?.fedora.clone(),
            "suite" => self.seen?.suite.clone(),
            "swap_mb" => self.seen?.swap_mb.map(|mb| mb.to_string()),
            "swap_size" => {
                let gigabytes = self.seen?.swap_mb? / 1024;
                Some(format!("{gigabytes} GB"))
            }
            "ssh" => Some(self.other_port()),
            "ssh_port" => {
                let ssh = &self.seen?.ssh;
                let ports = ssh.ports.iter().filter(|_| ssh.installed);
                return Some(ports.map(u16::to_string).collect());
            }
            name => settings()
                .says(name)
                .map(|text| text.pick(self.lang).to_string()),
        };
        value.map(|value| vec![value])
    }

    /// Bilinmeyenin yerine örneği geçer.
    fn values_shown(&self, name: &str) -> Vec<String> {
        self.values(name).unwrap_or_else(|| {
            match (name, self.family) {
                ("home", Family::Mac) => return vec!["/Users/ayse".into()],
                ("home", Family::Termux) => {
                    return vec!["/data/data/com.termux/files/home".into()];
                }
                _ => {}
            }
            let example = settings().example(name);
            let example = example.map(|text| text.pick(self.lang).to_string());
            example.into_iter().collect()
        })
    }

    /// Kabukların ayar dosyaları ve yazılacak satırlar. Başka bir sisteme
    /// bakarken oradaki alışılmış kabuk gösterilir.
    fn shells(&self) -> Vec<(String, &'static [String])> {
        if let Some(seen) = self.seen {
            let shells = seen.shells.iter();
            return shells
                .map(|shell| (shell.file.clone(), shell.lines))
                .collect();
        }
        let (id, file) = match self.family {
            Family::Windows => ("powershell", "$PROFILE"),
            Family::Mac => ("zsh", "~/.zshrc"),
            _ => ("bash", "~/.bashrc"),
        };
        vec![(file.into(), settings().shell(id))]
    }

    /// SSH 22'den başka bir kapıdaysa komuta yazılacak seçenek.
    fn other_port(&self) -> String {
        match self.seen.map(|seen| &seen.ssh) {
            Some(ssh) if ssh.installed && !ssh.ports.contains(&22) => {
                let port = ssh.ports.first();
                port.map(|port| format!("-p {port} ")).unwrap_or_default()
            }
            _ => String::new(),
        }
    }

    /// Komutlarda `sudo` yazmaz mı? root'a gerekmez; kurulu olmadığı makinede
    /// de onları root çalıştıracaktır. Windows'ta yetki komutun değil,
    /// terminalin kendisinindir.
    fn is_bare(&self) -> bool {
        self.family == Family::Windows
            || self.seen.is_some_and(|seen| seen.root || !seen.has("sudo"))
    }

    /// Satırların bu makinedeki karşılığı. `examples` yoksa bilinmeyen bir yer
    /// bütün işi yok sayar.
    fn jobs(&self, task: &Task, lines: &'static [Line], examples: bool) -> Option<Vec<Job>> {
        let values = |name: &str| match examples {
            true => Some(self.values_shown(name)),
            false => self.values(name),
        };
        let filled = |text: &str| fill(text, &|name| values(name)?.into_iter().next());
        let mut jobs = Vec::new();
        for line in lines {
            let holds = |names: &[String], all: bool| {
                let mut met = Vec::new();
                for name in names {
                    met.push(self.holds(task, &filled(name)?));
                }
                Some(if all {
                    met.iter().all(|met| *met)
                } else {
                    met.contains(&true)
                })
            };
            if !holds(&line.when, true)? || holds(&line.unless, false)? {
                continue;
            }
            let mut push = |step| {
                jobs.push(Job {
                    step,
                    line: Some(line),
                });
            };
            if let Some(path) = &line.file {
                push(Step::Place(RootFile {
                    path: path.clone(),
                    lines: match &line.script {
                        Some(name) => settings()
                            .script(name)?
                            .into_iter()
                            .map(Into::into)
                            .collect(),
                        None => written(&line.lines, &values)?,
                    },
                    swap: line.swap.clone(),
                    sudo: !self.is_bare(),
                    private: line.private,
                }));
            }
            if let Some(path) = &line.clear {
                push(Step::Sweep(Folder {
                    path: filled(path)?.into(),
                    older: line.older,
                }));
            }
            if let Some(work) = line.shell {
                for (file, lines) in self.shells() {
                    let lines = if work == ShellWork::Write { lines } else { &[] };
                    push(Step::Section(Section {
                        path: file.into(),
                        lines: lines.to_vec(),
                    }));
                }
            }
            let mut words = split(line.run.as_deref().unwrap_or_default()).ok()?;
            // Bütün adlar tek komuta yazılır; hiç yoksa komut gerekmez.
            let listed = |word: &String| {
                let mut lists = ["unused", "sources", "dns_servers"].into_iter();
                lists.find(|name| *word == format!("{{{name}}}"))
            };
            let found = words.iter().enumerate();
            let mut found = found.filter_map(|(at, word)| Some((at, listed(word)?)));
            if let Some((at, name)) = found.next() {
                let names = values(name)?;
                if names.is_empty() {
                    continue;
                }
                words.splice(at..=at, names);
            }
            for argv in repeated(&words, &values)? {
                push(Step::Order(self.order(task, line, argv)));
            }
        }
        // Arch'ta yalnızca liste yenilenmez: tek yeni program, eski kalan
        // öbürlerini bozabilir.
        let (install, renew) = match self.family {
            Family::Pacman => (["pacman", "-S"], "sudo pacman -Syu --noconfirm"),
            _ => (["apt", "install"], "sudo apt update"),
        };
        let installs = |job: &Job| match &job.step {
            Step::Order(order) => {
                let mut words = order.argv.iter().filter(|word| *word != "sudo");
                words.next().is_some_and(|word| word == install[0])
                    && words.any(|word| word == install[1])
            }
            _ => false,
        };
        if let Some(first) = jobs.iter().position(installs).filter(|_| self.old_lists) {
            let argv = renew.split(' ').map(str::to_string).collect();
            let step = Step::Order(self.order(task, &Line::default(), argv));
            jobs.insert(first, Job { step, line: None });
        }
        Some(jobs)
    }

    fn order(&self, task: &Task, line: &Line, mut argv: Vec<String>) -> Order {
        let root = argv.first().is_some_and(|word| word == "sudo");
        if root && self.is_bare() {
            argv.remove(0);
        }
        // Başka bir hesapla çalışan komutu Nova durduramaz.
        let own = argv.first().is_none_or(|word| word != "sudo");
        Order {
            argv,
            fine: line.fine.clone(),
            keep: line.keep.clone(),
            registry: line.registry,
            view: line.view,
            cut: own && task.looks_only(),
            root,
            tidies: false,
        }
    }

    /// Koşul bu makinede tutuyor mu?
    fn holds(&self, task: &Task, condition: &str) -> bool {
        debug_assert!(
            !condition.starts_with('@') || FLAGS.contains(&condition),
            "{condition} bilinmiyor"
        );
        if let Some(name) = condition.strip_prefix("user:") {
            return self.seen.is_some_and(|seen| seen.has_person(name));
        }
        match condition {
            "@apt" => return self.family == Family::Apt,
            "@dnf" => return self.family == Family::Dnf,
            "@pacman" => return self.family == Family::Pacman,
            "@zypper" => return self.family == Family::Zypper,
            "@ubuntu" => return self.ubuntu,
            _ => {}
        }
        let Some(seen) = self.seen else {
            // Bakan işin araçları var, kuran işinkiler yok sayılır.
            return match condition {
                "@no-password" => true,
                "@ufw" => matches!(self.family, Family::Apt | Family::Pacman),
                "@firewalld" => matches!(self.family, Family::Dnf | Family::Zypper),
                "@no-ntp" | "@resolved" | "@once" | "@sshd" | "@no-scripts" | "@docker-ufw"
                | "@second-trying" | "@private-trying" | "@rolling" | "@btrfs" | "@nonfree"
                | "@lts" => false,
                "@fedora" | "@nvidia" | "@real" | "@can-swap" | "@can-dns" | "@dns-resolved"
                | "@private-net" | "@release" | "@to-fedora" | "@shell" => true,
                "@to-debian" => !self.ubuntu,
                "@to-ubuntu" => self.ubuntu,
                name => task.looks_only() || EXPECTED.contains(&name),
            };
        };
        match condition {
            "@no-password" => {
                let user = self
                    .values("user")
                    .and_then(|names| names.into_iter().next());
                let person = seen
                    .people
                    .iter()
                    .find(|person| Some(&person.name) == user.as_ref());
                person.is_none_or(|person| person.no_password)
            }
            "@backed-up" => {
                let place = self.values("place");
                let same = |known: &str| place.is_some_and(|place| place == [known]);
                self.known.repository || self.backup.is_some_and(same)
            }
            "@once" => self.known.once,
            "@no-ntp" => seen.clock == Some(Clock::NoProgram),
            "@ufw" => seen.wall == Some(Wall::Ufw),
            "@firewalld" => seen.wall == Some(Wall::Firewalld),
            "@resolved" => seen.resolved,
            "@can-dns" => seen.dns_via.is_some(),
            "@dns-resolved" => seen.dns_via == Some(DnsVia::Resolved),
            "@sshd" => seen.ssh.installed,
            "@rolling" => seen.rolling,
            "@can-swap" => {
                seen.swap.is_some_and(|swap| swap != Swap::Off) || seen.swap_mb.is_some()
            }
            "@btrfs" => seen.btrfs,
            "@real" => seen.real,
            "@fedora" => seen.fedora.is_some(),
            "@nvidia" => seen.nvidia.is_some(),
            "@nonfree" => seen.nonfree,
            "@lts" => seen.lts,
            "@release" => seen.release.is_some(),
            "@to-debian" => seen.is_behind() && !self.ubuntu,
            "@to-ubuntu" => seen.is_behind() && self.ubuntu,
            "@to-fedora" => seen.is_behind(),
            "@shell" => !seen.shells.is_empty(),
            "@no-scripts" => seen.no_scripts,
            "@second-trying" => seen.second == Some(Second::Trying),
            "@private-net" => seen.net.is_some(),
            "@private-trying" => {
                let ssh = seen.net.as_ref().map(|net| net.ssh);
                ssh == Some(Second::Trying)
            }
            "@docker-ufw" => seen.switches.contains_key("docker-wall"),
            name => seen.has(name),
        }
    }
}

/// Geçilecek sürümün komutlardaki yerleri.
fn of_next(next: &Next, name: &str) -> Vec<String> {
    let codenames = next.codenames.iter();
    match name {
        "release" => vec![next.version.clone()],
        "codename" => codenames.map(|(now, _)| now.to_string()).collect(),
        "next_codename" => codenames.map(|(_, next)| next.to_string()).collect(),
        _ => next.sources.clone(),
    }
}

/// Dosyanın yerleri dolu satırları. Bir yerin değerleri aynı satıra virgülle
/// yazılır; hiç değeri olmayan satır yazılmaz.
fn written(lines: &[String], values: &dyn Fn(&str) -> Option<Vec<String>>) -> Option<Vec<String>> {
    let mut filled = Vec::new();
    for line in lines {
        let mut known = true;
        for place in places(line) {
            known &= !values(place)?.is_empty();
        }
        if known {
            filled.push(fill(line, &|name| Some(values(name)?.join(",")))?);
        }
    }
    Some(filled)
}

/// Komutun yerleri dolu hâlleri. Bir yerin birden çok değeri varsa her biri
/// için bir tane, hiç değeri yoksa hiç.
fn repeated(
    words: &[String],
    values: &dyn Fn(&str) -> Option<Vec<String>>,
) -> Option<Vec<Vec<String>>> {
    if words.is_empty() {
        return Some(Vec::new());
    }
    let mut count = 1;
    for place in words.iter().flat_map(|word| places(word)) {
        match values(place)?.len() {
            0 => return Some(Vec::new()),
            many => count = count.max(many),
        }
    }
    let command = |n: usize| -> Option<Vec<String>> {
        let value = |name: &str| {
            let values = values(name)?;
            values.get(n).or(values.first()).cloned()
        };
        words.iter().map(|word| fill(word, &value)).collect()
    };
    (0..count).map(command).collect()
}

#[cfg(test)]
mod tests {
    use super::super::seen::{Nvidia, Person, Release, Shell, Ssh, Wrote};
    use super::*;
    use crate::command_line::join;

    /// SSH'ı açık, duvarı kapalı, `ayse` ile girilmiş bir sunucu.
    fn server() -> Seen {
        Seen {
            systemd: true,
            me: "ayse".into(),
            user: Some("ayse".into()),
            people: vec![Person {
                name: "ayse".into(),
                home: "/home/ayse".into(),
                admin: true,
                keys: Some(1),
                no_password: false,
            }],
            can_sudo: true,
            ssh: Ssh {
                installed: true,
                active: true,
                ports: vec![22, 2222],
                password: Some(true),
            },
            wall: Some(Wall::Off),
            present: ["sudo", "sshd", "/run/sshd"].map(str::to_string).into(),
            ..Seen::default()
        }
    }

    fn ground(seen: &Seen, family: Family) -> Ground<'_> {
        Ground {
            family,
            seen: Some(seen),
            backup: None,
            answer: None,
            known: Known::default(),
            old_lists: false,
            ubuntu: false,
            lang: "tr",
        }
    }

    fn task(id: &str) -> &'static Task {
        settings().task(id).unwrap()
    }

    fn said(jobs: &[Job]) -> Vec<String> {
        let say = |job: &Job| match &job.step {
            Step::Order(order) => join(order.argv.iter().map(String::as_str)),
            Step::Place(file) => format!("+ {}: {}", file.path, file.lines.join(" / ")),
            Step::Sweep(folder) => format!("- {} {}", folder.path.display(), folder.older),
            Step::Keys(file) => format!("{}: {}", file.home.display(), file.keys.join(" / ")),
            Step::Section(section) => {
                format!("{} {}", section.path.display(), section.lines.len())
            }
            step => panic!("{step:?}"),
        };
        jobs.iter().map(say).collect()
    }

    fn run(ground: &Ground, id: &str) -> Vec<String> {
        said(&ground.plan(task(id)).unwrap().steps)
    }

    fn undo(ground: &Ground, id: &str) -> Vec<String> {
        said(&ground.plan(task(id)).unwrap().undo)
    }

    /// DNS, onu kim belirliyorsa oradan değişir; belirsizse hiç sunulmaz.
    #[test]
    fn a_dns_server_is_written_where_it_counts() {
        let mut seen = server();
        assert!(!ground(&seen, Family::Apt).has_the_tool(task("dns-choose")));
        seen.dns_via = Some(DnsVia::Resolved);
        let mut resolved = ground(&seen, Family::Apt);
        assert!(resolved.has_the_tool(task("dns-choose")));
        resolved.answer = Some((Ask::Dns, "192.168.1.5"));
        assert_eq!(
            run(&resolved, "dns-choose"),
            [
                "+ /etc/systemd/resolved.conf.d/nova-dns.conf: [Resolve] / DNS=192.168.1.5 / Domains=~.",
                "sudo systemctl restart systemd-resolved",
                "getent hosts debian.org",
            ]
        );
        let mut seen = server();
        seen.dns_via = Some(DnsVia::NetworkManager);
        let mut manager = ground(&seen, Family::Dnf);
        manager.answer = Some((Ask::Dns, "9.9.9.9 1.1.1.1"));
        let steps = run(&manager, "dns-choose");
        assert_eq!(
            steps[0],
            "+ /etc/NetworkManager/conf.d/nova-dns.conf: [global-dns] /  / [global-dns-domain-*] / servers=9.9.9.9,1.1.1.1"
        );
        assert_eq!(steps[1], "sudo systemctl reload NetworkManager");
        // Yanıt unutulmuş olsa da geri alınır.
        manager.answer = None;
        let undo: Vec<String> = said(&manager.undo(task("dns-choose")).unwrap());
        assert_eq!(undo.len(), 2, "{undo:?}");
    }

    #[test]
    fn every_network_of_a_mac_gets_the_dns() {
        let mut seen = server();
        seen.networks = vec!["Wi-Fi".into(), "USB 10/100 LAN".into()];
        let mut mac = ground(&seen, Family::Mac);
        mac.answer = Some((Ask::Dns, "9.9.9.9 1.1.1.1"));
        let steps = run(&mac, "dns-choose");
        assert_eq!(
            steps[..2],
            [
                "sudo networksetup -setdnsservers Wi-Fi 9.9.9.9 1.1.1.1",
                "sudo networksetup -setdnsservers 'USB 10/100 LAN' 9.9.9.9 1.1.1.1",
            ]
        );
        assert_eq!(
            undo(&mac, "dns-choose")[1],
            "sudo networksetup -setdnsservers 'USB 10/100 LAN' Empty"
        );
    }

    /// Boş bir ev yolu, `rm -rf /.cache` demek olurdu.
    #[test]
    fn nothing_is_deleted_when_the_home_is_not_known() {
        let mut seen = server();
        for home in ["", "/", "//"] {
            for person in &mut seen.people {
                person.home = home.into();
            }
            for id in ["trash", "thumbnails"] {
                assert!(
                    ground(&seen, Family::Apt).plan(task(id)).is_none(),
                    "{home}"
                );
            }
        }
        seen.people[0].home = "/home/a b/".into();
        let trash = "'/home/a b/.local/share/Trash/";
        assert_eq!(
            run(&ground(&seen, Family::Apt), "trash"),
            [format!("rm -rf {trash}files' {trash}info'")]
        );
        assert!(ground(&seen, Family::Windows)
            .plan(task("temp-files"))
            .is_none());
        seen.places = [("temp", r"C:\T".to_string()), ("local", r"C:\L".into())].into();
        let windows = ground(&seen, Family::Windows);
        assert_eq!(run(&windows, "temp-files"), [r"- C:\T 1"]);
        assert_eq!(
            run(&windows, "error-reports"),
            [r"- C:\L\CrashDumps 0", r"- C:\L\Microsoft\Windows\WER 0"]
        );
    }

    /// İşini yapıp kapanan servis "çalışıyor mu?" diye sorulunca hatalı
    /// görünür; başarısını `restart` söyler.
    #[test]
    fn a_service_that_closes_by_itself_is_not_checked() {
        let seen = server();
        let mut ground = ground(&seen, Family::Apt);
        ground.answer = Some((Ask::Service, "certbot"));
        let restart = "sudo systemctl restart certbot";
        let check = "systemctl is-active certbot";
        assert_eq!(run(&ground, "restart-service"), [restart, check]);
        ground.known.once = true;
        assert_eq!(run(&ground, "restart-service"), [restart]);
    }

    #[test]
    fn every_ssh_port_is_allowed_before_the_wall_goes_up() {
        let mut seen = server();
        assert_eq!(
            run(&ground(&seen, Family::Apt), "firewall"),
            [
                "sudo apt install -y ufw",
                "sudo ufw allow 22/tcp",
                "sudo ufw allow 2222/tcp",
                "sudo ufw --force enable",
            ]
        );
        assert_eq!(
            run(&ground(&seen, Family::Dnf), "firewall"),
            [
                "sudo dnf install -y firewalld",
                "sudo firewall-offline-cmd --add-port=22/tcp",
                "sudo firewall-offline-cmd --add-port=2222/tcp",
                "sudo systemctl enable --now firewalld",
            ]
        );
        seen.present.insert("ufw".into());
        seen.ssh = Ssh::default();
        let steps = run(&ground(&seen, Family::Apt), "firewall");
        assert_eq!(steps, ["sudo ufw --force enable"], "SSH yoksa izin de yok");
    }

    #[test]
    fn the_wall_that_is_up_is_the_one_changed() {
        let mut seen = server();
        assert_eq!(
            undo(&ground(&seen, Family::Apt), "firewall"),
            ["sudo ufw disable"]
        );
        seen.wall = Some(Wall::Firewalld);
        let mut debian = ground(&seen, Family::Apt);
        let off = "sudo systemctl disable --now firewalld";
        assert_eq!(undo(&debian, "firewall"), [off]);
        debian.answer = Some((Ask::Port, "443/tcp"));
        assert_eq!(
            run(&debian, "open-port"),
            [
                "sudo firewall-cmd --permanent --add-port=443/tcp",
                "sudo firewall-cmd --reload"
            ]
        );
        seen.wall = Some(Wall::Ufw);
        let mut fedora = ground(&seen, Family::Dnf);
        fedora.answer = Some((Ask::Port, "443/tcp"));
        assert_eq!(run(&fedora, "open-port"), ["sudo ufw allow 443/tcp"]);
        assert_eq!(
            undo(&fedora, "open-port"),
            ["sudo ufw delete allow 443/tcp"]
        );
    }

    /// Web sitesi iki kapı ister; ikisi tek yanıttır.
    #[test]
    fn several_ports_are_opened_and_closed_one_by_one() {
        let mut seen = server();
        seen.wall = Some(Wall::Firewalld);
        let mut fedora = ground(&seen, Family::Dnf);
        fedora.answer = Some((Ask::Port, "80/tcp, 53/udp"));
        assert_eq!(
            run(&fedora, "open-port"),
            [
                "sudo firewall-cmd --permanent --add-port=80/tcp",
                "sudo firewall-cmd --permanent --add-port=53/udp",
                "sudo firewall-cmd --reload"
            ]
        );
        assert_eq!(
            undo(&fedora, "open-port"),
            [
                "sudo firewall-cmd --permanent --remove-port=80/tcp",
                "sudo firewall-cmd --permanent --remove-port=53/udp",
                "sudo firewall-cmd --reload"
            ]
        );
    }

    #[test]
    fn an_old_list_is_renewed_just_before_installing() {
        let seen = server();
        let mut ground = ground(&seen, Family::Apt);
        ground.old_lists = true;
        assert_eq!(
            run(&ground, "monitor"),
            ["sudo apt update", "sudo apt install -y btop"]
        );
        let steps = run(&ground, "fail2ban");
        assert!(steps[0].starts_with("+ /etc/fail2ban"), "{steps:?}");
        assert_eq!(
            steps[1..3],
            ["sudo apt update", "sudo apt install -y fail2ban"]
        );
        assert_eq!(run(&ground, "package-cache"), ["sudo apt clean"]);
        assert_eq!(run(&ground, "update").len(), 2, "zaten yeniliyor");
    }

    /// Kapısı yazılmayan fail2ban yalnızca 22'yi kapatır; SSH başka
    /// kapıdaysa engellenen adres denemeyi sürdürür.
    #[test]
    fn fail2ban_is_told_every_ssh_port() {
        let mut seen = server();
        let first = |seen: &Seen, family| run(&ground(seen, family), "fail2ban").remove(0);
        for family in [Family::Apt, Family::Dnf, Family::Pacman] {
            assert_eq!(
                first(&seen, family),
                "+ /etc/fail2ban/jail.d/nova.local: \
                 [sshd] / enabled = true / port = 22,2222 / backend = systemd"
            );
        }
        // SSH kurulu değilse kapısı da yoktur; satır yazılmaz, iş kaybolmaz.
        seen.ssh = Ssh::default();
        assert_eq!(
            first(&seen, Family::Apt),
            "+ /etc/fail2ban/jail.d/nova.local: [sshd] / enabled = true / backend = systemd"
        );
    }

    fn debian(sources: &[&str]) -> Seen {
        let next = Next {
            name: "Debian 13".into(),
            version: "13".into(),
            codenames: Some(("bookworm", "trixie")),
            sources: sources.iter().map(|path| path.to_string()).collect(),
        };
        Seen {
            release: Some(Release {
                now: "Debian 12".into(),
                next: Some(next),
                ended: false,
            }),
            ..server()
        }
    }

    const UPGRADE: [&str; 3] = [
        "sudo apt update",
        "sudo apt upgrade -y --without-new-pkgs -o Dpkg::Options::=--force-confold",
        "sudo apt full-upgrade -y -o Dpkg::Options::=--force-confold",
    ];

    /// Yarım kalan yükseltmede kaynaklar çoktan değişmiştir; gerisi sürer.
    #[test]
    fn debian_is_upgraded_and_an_interrupted_one_goes_on() {
        let seen = debian(&["/etc/apt/sources.list", "/etc/apt/sources.list.d/a b.list"]);
        let steps = run(&ground(&seen, Family::Apt), "release");
        let files = "/etc/apt/sources.list '/etc/apt/sources.list.d/a b.list'";
        assert_eq!(
            steps[..2],
            [
                format!("sudo cp --backup=numbered -t /var/backups {files}"),
                format!("sudo sed -i s/bookworm/trixie/g {files}"),
            ]
        );
        assert_eq!(steps[2..], UPGRADE);
        let seen = debian(&[]);
        assert_eq!(run(&ground(&seen, Family::Apt), "release"), UPGRADE);
    }

    #[test]
    fn each_system_moves_to_its_next_release_its_own_way() {
        let mut seen = server();
        let released = |next: Option<&str>| {
            Some(Release {
                now: "x".into(),
                next: next.map(|version| Next {
                    version: version.into(),
                    ..Next::default()
                }),
                ended: false,
            })
        };
        seen.release = released(Some("45"));
        assert_eq!(
            run(&ground(&seen, Family::Dnf), "release"),
            [
                "sudo dnf system-upgrade download -y --releasever=45",
                "sudo dnf system-upgrade reboot",
            ]
        );
        let ubuntu = Ground {
            ubuntu: true,
            ..ground(&seen, Family::Apt)
        };
        assert_eq!(run(&ubuntu, "release"), ["sudo do-release-upgrade"]);
        // Geçilecek sürüm yoksa yapılacak bir şey de yoktur.
        seen.release = released(None);
        for family in [Family::Apt, Family::Dnf] {
            for ubuntu in [false, true] {
                let ground = Ground {
                    ubuntu,
                    ..ground(&seen, family)
                };
                assert_eq!(run(&ground, "release"), [""; 0], "{family:?}");
            }
        }
        // Başka bir makineden bakana örnek gösterilir.
        let away = |family, ubuntu| {
            let ground = Ground {
                seen: None,
                ubuntu,
                ..ground(&seen, family)
            };
            said(&ground.sample(task("release")).steps)
        };
        assert_eq!(away(Family::Apt, true), ["sudo do-release-upgrade"]);
        assert_eq!(away(Family::Apt, false).len(), 5);
        assert_eq!(away(Family::Dnf, false).len(), 2);
    }

    #[test]
    fn a_task_waits_for_its_flag_too() {
        let mut seen = server();
        let release = task("release");
        assert!(!ground(&seen, Family::Apt).has_the_tool(release));
        seen.release = Some(Release::default());
        assert!(ground(&seen, Family::Apt).has_the_tool(release));
        assert!(!ground(&seen, Family::Windows).has_the_tool(task("wsl")));
    }

    #[test]
    fn every_shell_found_gets_its_own_lines() {
        let shell = |file: &str, id: &str| Shell {
            file: file.into(),
            lines: settings().shell(id),
            wrote: Wrote::Nothing,
        };
        let count = |id: &str| settings().shell(id).len();
        let mut seen = server();
        assert!(!ground(&seen, Family::Apt).has_the_tool(task("shell")));
        seen.shells = vec![shell("/home/ayse/.bashrc", "bash")];
        let debian = ground(&seen, Family::Apt);
        assert!(debian.has_the_tool(task("shell")));
        let written = format!("/home/ayse/.bashrc {}", count("bash"));
        assert_eq!(run(&debian, "shell"), [written]);
        assert_eq!(undo(&debian, "shell"), ["/home/ayse/.bashrc 0"]);

        seen.shells = vec![shell("a.ps1", "powershell"), shell("b.ps1", "powershell")];
        let windows = [
            format!("a.ps1 {}", count("powershell")),
            format!("b.ps1 {}", count("powershell")),
        ];
        assert_eq!(run(&ground(&seen, Family::Windows), "shell"), windows);
        // İzin alınamazsa açılışta hata verecek dosya da yazılmaz.
        seen.no_scripts = true;
        let steps = run(&ground(&seen, Family::Windows), "shell");
        assert_eq!(
            steps[0],
            "powershell -NoProfile -Command 'Set-ExecutionPolicy -Scope CurrentUser RemoteSigned -Force'"
        );
        assert_eq!(steps[1..], windows);
        assert_eq!(
            undo(&ground(&seen, Family::Windows), "shell"),
            ["a.ps1 0", "b.ps1 0"]
        );

        let away = |family| {
            let ground = Ground {
                seen: None,
                ..ground(&seen, family)
            };
            said(&ground.sample(task("shell")).steps)
        };
        assert_eq!(away(Family::Dnf), [format!("~/.bashrc {}", count("bash"))]);
        assert_eq!(away(Family::Mac), [format!("~/.zshrc {}", count("zsh"))]);
        assert_eq!(
            away(Family::Windows),
            [format!("$PROFILE {}", count("powershell"))]
        );
    }

    #[test]
    fn firmware_is_updated_on_real_machines_only() {
        let mut seen = server();
        let real = ground(&seen, Family::Apt).has_the_tool(task("firmware"));
        assert!(!real, "sanal makinenin donanım yazılımı yok");
        seen.real = true;
        assert!(ground(&seen, Family::Apt).has_the_tool(task("firmware")));
        let steps = |seen: &Seen, family| run(&ground(seen, family), "firmware");
        assert_eq!(
            steps(&seen, Family::Zypper),
            [
                "sudo zypper --non-interactive install fwupd",
                "sudo fwupdmgr refresh",
                "sudo fwupdmgr update --no-reboot-check",
            ]
        );
        seen.present.insert("fwupdmgr".into());
        assert_eq!(steps(&seen, Family::Pacman).len(), 2);
    }

    /// Her dağıtım sürücüyü başka yerden alır.
    #[test]
    fn the_graphics_driver_comes_the_way_each_system_has_it() {
        let seen = |change: &dyn Fn(&mut Seen)| {
            let mut seen = Seen {
                nvidia: Some(Nvidia::Missing),
                fedora: Some("45".into()),
                suite: Some("trixie".into()),
                ..server()
            };
            change(&mut seen);
            seen
        };
        assert!(!ground(&server(), Family::Apt).has_the_tool(task("nvidia")));
        let plain = seen(&|_| ());
        let debian = ground(&plain, Family::Apt);
        assert!(debian.has_the_tool(task("nvidia")));
        assert_eq!(
            run(&debian, "nvidia"),
            [
                "+ /etc/apt/sources.list.d/nova-nonfree.sources: # Nova / Types: deb / URIs: https://deb.debian.org/debian / Suites: trixie / Components: contrib non-free non-free-firmware / Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg",
                "sudo apt update",
                "sudo apt install -y linux-image-amd64 linux-headers-amd64 nvidia-driver firmware-misc-nonfree",
            ]
        );
        let full = seen(&|seen| seen.nonfree = true);
        assert_eq!(run(&ground(&full, Family::Apt), "nvidia").len(), 2);
        let ubuntu = Ground {
            ubuntu: true,
            ..debian
        };
        assert_eq!(
            run(&ubuntu, "nvidia"),
            [
                "sudo apt install -y ubuntu-drivers-common",
                "sudo ubuntu-drivers install",
            ]
        );
        let removes = undo(&ubuntu, "nvidia");
        assert_eq!(removes.len(), 1);
        assert!(removes[0].starts_with("sudo apt purge -y '^(lib|linux-"));
        let removes = undo(&debian, "nvidia");
        assert!(removes[0].starts_with("sudo apt purge -y nvidia-alternative "));
        assert_eq!(
            removes[1..],
            ["sudo rm -f /etc/apt/sources.list.d/nova-nonfree.sources"]
        );

        let fedora = run(&ground(&plain, Family::Dnf), "nvidia");
        assert_eq!(fedora.len(), 5);
        assert_eq!(fedora[0], "sudo dnf upgrade -y --refresh");
        assert!(fedora[2].ends_with("/rpmfusion-nonfree-release-45.noarch.rpm"));
        assert_eq!(
            run(&ground(&plain, Family::Pacman), "nvidia"),
            ["sudo pacman -Syu --needed --noconfirm nvidia-open"]
        );
        let lts = seen(&|seen| seen.lts = true);
        let lts = ground(&lts, Family::Pacman);
        assert_eq!(
            run(&lts, "nvidia"),
            ["sudo pacman -Syu --needed --noconfirm nvidia-open-lts"]
        );
        assert_eq!(
            undo(&lts, "nvidia"),
            ["sudo pacman -Rns --noconfirm nvidia-open-lts nvidia-utils"]
        );
    }

    /// RPM Fusion, Red Hat ailesinde yalnızca Fedora için kurulur.
    #[test]
    fn codecs_come_from_rpm_fusion_only_on_fedora() {
        let mut seen = server();
        assert!(!ground(&seen, Family::Dnf).has_the_tool(task("codecs")));
        assert!(ground(&seen, Family::Apt).has_the_tool(task("codecs")));
        seen.fedora = Some("45".into());
        assert!(ground(&seen, Family::Dnf).has_the_tool(task("codecs")));
        let steps = run(&ground(&seen, Family::Dnf), "codecs");
        assert!(steps[0].contains("rpmfusion-free-release-45."));
        seen.present
            .insert("/etc/yum.repos.d/rpmfusion-free.repo".into());
        assert_eq!(run(&ground(&seen, Family::Dnf), "codecs"), steps[1..]);
    }

    /// btrfs'te dosya kendi bölümünde durur; geri alınca yer de boşalır.
    #[test]
    fn a_swap_file_is_made_the_way_its_disk_needs() {
        let mut seen = Seen {
            swap: Some(Swap::Off),
            swap_mb: Some(2048),
            ..server()
        };
        let steps = |seen: &Seen| run(&ground(seen, Family::Dnf), "swap-file");
        let plain = steps(&seen);
        assert_eq!(plain[0], "sudo mkdir -p /swap.nova");
        assert_eq!(
            plain[2],
            "sudo dd if=/dev/zero of=/swap.nova/file bs=1M count=2048 status=none"
        );
        seen.btrfs = true;
        let btrfs = steps(&seen);
        assert_eq!(btrfs[0], "sudo btrfs subvolume create /swap.nova");
        assert_eq!(btrfs[2], "sudo chattr +C /swap.nova/file");
        // Yarım kalan iş bir daha başlatılabilir.
        seen.present.insert("/swap.nova".into());
        assert!(steps(&seen)[0].starts_with("sudo install"));
        assert_eq!(
            undo(&ground(&seen, Family::Dnf), "swap-file")[2..4],
            [
                "sudo rm -f /etc/systemd/system/swap.nova-file.swap /swap.nova/file",
                "sudo rmdir /swap.nova",
            ]
        );
        let offered = |seen: &Seen| ground(seen, Family::Dnf).has_the_tool(task("swap-file"));
        assert!(offered(&seen));
        seen.swap_mb = None;
        assert!(!offered(&seen), "yer yok");
        seen.swap = Some(Swap::Nova(1));
        assert!(offered(&seen), "geri alınabilmeli");
    }

    /// Paketin kendi ayarı kalırsa zram bir sonraki açılışta geri gelirdi.
    #[test]
    fn taking_zram_back_takes_its_package_too() {
        let seen = server();
        let apt = ground(&seen, Family::Apt);
        let file = "+ /etc/systemd/zram-generator.conf.d/nova.conf: # Nova / [zram0] / zram-size = min(ram / 2, 4096) / compression-algorithm = zstd";
        assert_eq!(
            run(&apt, "zram"),
            [
                "sudo apt install -y systemd-zram-generator",
                file,
                "sudo systemctl daemon-reload",
                "sudo systemctl start dev-zram0.swap",
            ]
        );
        assert_eq!(
            undo(&apt, "zram"),
            [
                "sudo systemctl stop systemd-zram-setup@zram0.service",
                "sudo rm -f /etc/systemd/zram-generator.conf.d/nova.conf",
                "sudo apt remove -y systemd-zram-generator",
                "sudo systemctl daemon-reload",
            ]
        );
        for family in [Family::Dnf, Family::Pacman] {
            assert_eq!(run(&ground(&seen, family), "zram")[1], file);
        }
        let suse = run(&ground(&seen, Family::Zypper), "zram");
        assert_eq!(suse[0], "sudo modprobe zram", "önce çekirdeğe bakılır");
        assert_eq!(suse[2], file);
    }

    /// Arch'ta listeyi yenileyip tek program kurmak öbürlerini bozar; liste
    /// eskiyse bütün sistem güncellenir.
    #[test]
    fn on_arch_an_old_list_means_a_whole_update() {
        let mut seen = server();
        seen.present.insert("systemd".into());
        let mut ground = ground(&seen, Family::Pacman);
        let install = "sudo pacman -S --needed --noconfirm btop";
        assert_eq!(run(&ground, "monitor"), [install]);
        ground.old_lists = true;
        let update = "sudo pacman -Syu --noconfirm";
        assert_eq!(run(&ground, "monitor"), [update, install]);
        assert_eq!(run(&ground, "update"), [update]);
        for task in settings().tasks() {
            let way = task.way(Family::Pacman);
            for line in way
                .into_iter()
                .flat_map(|way| way.run.iter().chain(&way.undo))
            {
                let run = line.run.as_deref().unwrap_or_default();
                assert!(!run.contains("pacman -Sy "), "{}: {run}", task.id);
            }
        }
    }

    #[test]
    fn on_arch_unused_packages_go_in_one_command() {
        let mut seen = server();
        seen.unused = Some(vec!["go".into(), "python-foo".into()]);
        assert_eq!(
            run(&ground(&seen, Family::Pacman), "unused-packages"),
            ["sudo pacman -Rs --noconfirm go python-foo"]
        );
        seen.unused = Some(Vec::new());
        assert!(run(&ground(&seen, Family::Pacman), "unused-packages").is_empty());
    }

    /// `sudo` olmayan makinede de komutları root çalıştıracaktır; hangisinin
    /// onu istediği yine bilinir.
    #[test]
    fn without_sudo_the_commands_are_what_root_types() {
        let mut seen = server();
        let with: Vec<bool> = needs(&ground(&seen, Family::Apt));
        seen.present.remove("sudo");
        let ground = ground(&seen, Family::Apt);
        assert_eq!(needs(&ground), with);
        assert_eq!(
            run(&ground, "update"),
            [
                "apt update",
                "apt upgrade -y -o Dpkg::Options::=--force-confold"
            ]
        );
        let kinds = |id: &str| -> Vec<bool> {
            let steps = ground.sample(task(id)).steps;
            steps.iter().map(|job| job.step.needs_root()).collect()
        };
        assert_eq!(kinds("update"), [true, true]);
        assert_eq!(kinds("disk"), [false], "yalnızca bakar");
        assert!(kinds("ssh-password").into_iter().all(|root| root));
    }

    /// Bütün işlerin adımlarından hangileri root ister? `sudo`yu kuran iş
    /// dışında adımlar aynıdır.
    fn needs(ground: &Ground) -> Vec<bool> {
        let tasks = settings().tasks().iter().filter(|task| task.id != "user");
        let plans = tasks.map(|task| ground.sample(task));
        let jobs = plans.flat_map(|plan| plan.steps.into_iter().chain(plan.undo));
        jobs.map(|job| job.step.needs_root()).collect()
    }

    #[test]
    fn root_needs_no_sudo() {
        let mut count = 0;
        let mut seen = server();
        seen.root = true;
        seen.me = "root".into();
        for family in [Family::Apt, Family::Dnf] {
            let ground = ground(&seen, family);
            for task in settings().tasks() {
                let plan = ground.sample(task);
                for line in said(&plan.steps).iter().chain(&said(&plan.undo)) {
                    assert!(!line.starts_with("sudo "), "{}: {line}", task.id);
                    count += 1;
                }
                for job in plan.steps.iter().chain(&plan.undo) {
                    assert!(!job.step.uses_sudo(), "{}", task.id);
                }
            }
        }
        assert!(count > 100, "{count} komuta bakıldı");
    }

    #[test]
    fn a_new_account_gets_a_password_and_an_old_one_only_the_right() {
        let mut seen = server();
        let mut debian = ground(&seen, Family::Apt);
        debian.answer = Some((Ask::User, "mehmet"));
        assert_eq!(
            run(&debian, "user"),
            [
                "sudo useradd -m -s /bin/bash -G sudo mehmet",
                "sudo passwd mehmet"
            ]
        );
        assert_eq!(undo(&debian, "user"), ["sudo userdel mehmet"]);
        let view: Vec<bool> = debian
            .plan(task("user"))
            .unwrap()
            .steps
            .iter()
            .map(|job| job.step.needs_view())
            .collect();
        assert_eq!(view, [false, true], "parolayı passwd sorar");

        // Yanıt verilmeden kişinin kendi hesabı alınır.
        let fedora = ground(&seen, Family::Dnf);
        assert_eq!(run(&fedora, "user"), ["sudo usermod -aG wheel ayse"]);
        assert!(undo(&fedora, "user").is_empty(), "var olan hesap silinmez");
        seen.people[0].no_password = true;
        assert_eq!(
            run(&ground(&seen, Family::Apt), "user"),
            ["sudo usermod -aG sudo ayse", "sudo passwd ayse"]
        );
        seen.user = None;
        assert!(ground(&seen, Family::Apt).plan(task("user")).is_none());
    }

    /// Arch'ta ve openSUSE'de yönetici grubuna sudo'yu açan kuralı Nova yazar;
    /// openSUSE'de grup da yoktur, sudo da root'un parolasını sorar.
    #[test]
    fn wheel_gets_its_rule_where_it_has_none() {
        let mut seen = server();
        seen.user = Some("ayse".into());
        let arch = "+ /etc/sudoers.d/00-nova-wheel: # Nova / %wheel ALL=(ALL:ALL) ALL";
        let add = "sudo usermod -aG wheel ayse";
        assert_eq!(run(&ground(&seen, Family::Pacman), "user"), [arch, add]);
        assert_eq!(
            run(&ground(&seen, Family::Zypper), "user"),
            [
                "sudo groupadd -f -r wheel",
                "+ /etc/sudoers.d/00-nova-wheel: # Nova / Defaults:%wheel !targetpw / \
                 %wheel ALL=(ALL:ALL) ALL",
                add
            ]
        );
    }

    #[test]
    fn tumbleweed_is_updated_as_a_whole() {
        let mut seen = server();
        let update = |seen: &Seen| run(&ground(seen, Family::Zypper), "update");
        assert_eq!(update(&seen), ["sudo zypper --non-interactive update"]);
        seen.rolling = true;
        assert_eq!(
            update(&seen),
            ["sudo zypper --non-interactive dist-upgrade --no-allow-vendor-change"]
        );
    }

    #[test]
    fn the_ssh_file_is_tested_before_it_counts() {
        let mut seen = server();
        let file = "+ /etc/ssh/sshd_config.d/00-nova.conf: PasswordAuthentication no / \
                    KbdInteractiveAuthentication no / PermitRootLogin no";
        assert_eq!(
            run(&ground(&seen, Family::Apt), "ssh-password"),
            [
                file,
                "sudo sshd -t",
                "sudo systemctl try-reload-or-restart ssh"
            ]
        );
        // Ubuntu'da soket beklerken klasör yoktur; sshd onsuz denetlemez.
        seen.present.remove("/run/sshd");
        let steps = run(&ground(&seen, Family::Apt), "ssh-password");
        assert_eq!(steps[1], "sudo install -d -m 755 /run/sshd");
        let plan = ground(&seen, Family::Apt)
            .plan(task("ssh-password"))
            .unwrap();
        let Step::Place(file) = &plan.steps[0].step else {
            panic!("{plan:?}")
        };
        assert!(file.sudo && file.swap.is_none());
    }

    #[test]
    fn an_answer_stays_one_word() {
        let seen = server();
        for answer in ["a; rm -rf /", "$(reboot) x", "-rf /", "{user}"] {
            let mut ground = ground(&seen, Family::Apt);
            ground.answer = Some((Ask::Place, answer));
            let plan = ground.plan(task("backup")).unwrap();
            for job in &plan.steps[1..] {
                let Step::Order(order) = &job.step else {
                    panic!("{job:?}")
                };
                assert_eq!(order.argv[2..4], ["--repo", answer]);
            }
        }
    }

    #[test]
    fn nothing_is_planned_without_the_answer() {
        let seen = server();
        let mut ground = ground(&seen, Family::Apt);
        for id in [
            "open-port",
            "zone",
            "name",
            "backup",
            "service-fails",
            "ssh-key",
        ] {
            assert!(ground.plan(task(id)).is_none(), "{id}");
        }
        // Yedek bir kez alındıysa yeri bilinir; yeniden açılmaz.
        ground.backup = Some("/mnt/yedek");
        let steps = run(&ground, "backup");
        assert!(
            !steps.iter().any(|step| step.contains(" init")),
            "{steps:?}"
        );
        ground.answer = Some((Ask::Place, "/mnt/yeni"));
        let steps = run(&ground, "backup");
        assert_eq!(steps[1], "sudo restic --repo /mnt/yeni init");
        ground.known.repository = true;
        assert!(!run(&ground, "backup")[1].contains(" init"));
    }

    #[test]
    fn a_pasted_key_goes_to_the_persons_account() {
        let seen = server();
        let mut ground = ground(&seen, Family::Apt);
        ground.answer = Some((Ask::Key, "ssh-ed25519 AAAAbir ev\n\nssh-rsa AAAAiki is\n"));
        assert_eq!(
            run(&ground, "ssh-key"),
            ["/home/ayse: ssh-ed25519 AAAAbir ev / ssh-rsa AAAAiki is"]
        );
    }

    #[test]
    fn what_a_line_says_reaches_the_command() {
        let mut seen = server();
        seen.wall = Some(Wall::Ufw);
        let ground = ground(&seen, Family::Dnf);
        let order = |id: &str, n: usize| match &ground.plan(task(id)).unwrap().steps[n].step {
            Step::Order(order) => order.clone(),
            step => panic!("{step:?}"),
        };
        let updates = order("check-updates", 0);
        assert_eq!((updates.fine.as_slice(), updates.cut), (&[100][..], true));
        assert!(order("check-ssh", 0).keep.contains(&"port ".to_string()));
        assert!(
            !order("check-ssh", 0).cut,
            "sudo ile çalışanı Nova durduramaz"
        );
        assert!(!order("update", 0).cut);
        let line = ground.plan(task("check-updates")).unwrap().steps[0].line;
        assert!(line.unwrap().empty.is_some());
    }

    #[test]
    fn texts_and_own_commands_are_filled() {
        let mut seen = server();
        let guard = "Kapı ({ssh_port}) açık kalır";
        assert_eq!(
            ground(&seen, Family::Apt).text(guard).as_deref(),
            Some("Kapı (22, 2222) açık kalır")
        );
        let own = |seen: &Seen| ground(seen, Family::Apt).own("ssh {ssh}{user}@{address}");
        assert_eq!(own(&seen), "ssh ayse@sunucu-adresi");
        seen.address = Some("192.168.1.20".into());
        seen.ssh.ports = vec![2222];
        assert_eq!(own(&seen), "ssh -p 2222 ayse@192.168.1.20");
        seen.ssh = Ssh::default();
        assert_eq!(
            ground(&seen, Family::Apt).text(guard),
            None,
            "SSH yoksa kapısı da yok"
        );
    }

    /// Başka bir sisteme bakarken komutlar eksiksiz ve örnek değerlidir.
    #[test]
    fn another_system_shows_whole_commands() {
        for family in Family::ALL {
            let ground = Ground {
                family,
                seen: None,
                backup: None,
                answer: None,
                known: Known::default(),
                old_lists: false,
                ubuntu: false,
                lang: "tr",
            };
            for task in settings().tasks() {
                let plan = ground.sample(task);
                let has_steps = task.way(family).is_some();
                assert_eq!(!plan.steps.is_empty(), has_steps, "{}: {family:?}", task.id);
                for line in said(&plan.steps).iter().chain(&said(&plan.undo)) {
                    // PowerShell kendi bloklarını "{ …" diye boşlukla açar.
                    // `${…}` systemd'nin ve betiğin kendi değişkenidir.
                    let line = line.replace("{{", "").replace("{ ", "").replace("${", "");
                    assert!(!line.contains('{'), "{}: {line}", task.id);
                }
            }
        }
        let on = |family, id, answer| {
            let ground = Ground {
                family,
                seen: None,
                backup: None,
                answer,
                known: Known::default(),
                old_lists: false,
                ubuntu: false,
                lang: "tr",
            };
            said(&ground.sample(task(id)).steps)
        };
        assert_eq!(
            on(Family::Apt, "open-port", None),
            ["sudo ufw allow 80/tcp"]
        );
        let ssh = Some((Ask::Port, "443/tcp"));
        assert_eq!(
            on(Family::Apt, "open-port", ssh),
            ["sudo ufw allow 443/tcp"]
        );
        assert_eq!(
            on(Family::Dnf, "firewall", None),
            [
                "sudo dnf install -y firewalld",
                "sudo firewall-offline-cmd --add-port=22/tcp",
                "sudo systemctl enable --now firewalld"
            ]
        );
        let automatic = on(Family::Dnf, "auto-update", None);
        assert!(
            automatic[0].contains("dnf5-plugin-automatic"),
            "{automatic:?}"
        );
        assert_eq!(on(Family::Apt, "check-ssh", None), ["sudo sshd -T"]);
    }

    #[test]
    fn every_flag_in_the_content_is_known() {
        for task in settings().tasks() {
            for family in Family::ALL {
                let Some(way) = task.way(family) else {
                    continue;
                };
                for line in way.run.iter().chain(&way.undo) {
                    for name in line.when.iter().chain(&line.unless) {
                        let flag = name.starts_with('@');
                        assert!(
                            !flag || FLAGS.contains(&name.as_str()),
                            "{}: {name}",
                            task.id
                        );
                    }
                }
            }
        }
    }
}
