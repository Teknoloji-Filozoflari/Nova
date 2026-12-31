//! Bağlantı bekleyen kapılar: hangi program, kimin adına, nereden ulaşılıyor?

/// Kapıyı açan programın arkasındaki.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner {
    Service(String),
    Container(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Door {
    pub port: u16,
    pub udp: bool,
    /// Programı görünmeyen kapı da vardır: çekirdeğin kendi açtığı.
    pub program: Option<String>,
    pub pids: Vec<u32>,
    /// Başka makineden ulaşılabilir mi?
    pub outside: bool,
    pub owner: Option<Owner>,
}

/// Çalışan bir Docker konteyneri ve dışarıya açtığı kapılar.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Container {
    id: String,
    name: String,
    /// Kapı, udp mi, dışarıdan ulaşılıyor mu?
    doors: Vec<(u16, bool, bool)>,
}

/// Aynı programın IPv4 ve IPv6 satırları tek kapıdır.
fn gather(found: impl Iterator<Item = Door>) -> Vec<Door> {
    let mut doors: Vec<Door> = Vec::new();
    for door in found {
        let same = |other: &&mut Door| {
            (other.port, other.udp, &other.program) == (door.port, door.udp, &door.program)
        };
        let Some(known) = doors.iter_mut().find(same) else {
            doors.push(door);
            continue;
        };
        known.outside |= door.outside;
        known.owner = known.owner.take().or(door.owner);
        for pid in door.pids {
            if !known.pids.contains(&pid) {
                known.pids.push(pid);
            }
        }
    }
    doors.sort_by(|a, b| (a.port, a.udp, &a.program).cmp(&(b.port, b.udp, &b.program)));
    doors
}

/// `0.0.0.0:22`, `[::1]:631`, `127.0.0.53%lo:53`, `*:80`: kapı ve dışarıdan
/// ulaşılıp ulaşılmadığı.
fn place(text: &str) -> Option<(u16, bool)> {
    let (address, port) = text.rsplit_once(':')?;
    Some((port.parse().ok()?, is_outside(address)))
}

fn is_outside(address: &str) -> bool {
    let address = address.trim_start_matches('[').replace(']', "");
    let address = address.split('%').next().unwrap_or_default();
    let address = address.strip_prefix("::ffff:").unwrap_or(address);
    !(address.starts_with("127.") || address == "::1" || address == "localhost")
}

/// Linux: `ss -tulpn`.
pub fn from_ss(text: &str) -> Vec<Door> {
    gather(text.lines().filter_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let udp = match *words.first()? {
            "tcp" => false,
            "udp" => true,
            _ => return None,
        };
        let (port, outside) = place(words.get(4)?)?;
        let users = line.split_once("users:((").map(|(_, users)| users);
        let program = users.and_then(|users| users.split('"').nth(1));
        let pids = users
            .into_iter()
            .flat_map(|users| users.split("pid=").skip(1));
        let mut pids: Vec<u32> = pids
            .filter_map(|text| text.split([',', ')']).next()?.parse().ok())
            .collect();
        pids.dedup();
        Some(Door {
            port,
            udp,
            program: program.map(str::to_string),
            pids,
            outside,
            owner: None,
        })
    }))
}

/// macOS: `lsof -iTCP -sTCP:LISTEN -n -P`.
pub fn from_lsof(text: &str) -> Vec<Door> {
    gather(text.lines().filter_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [program, pid, ..] = words[..] else {
            return None;
        };
        let at = words.iter().rposition(|word| *word == "(LISTEN)")?;
        let (port, outside) = place(words.get(at.checked_sub(1)?)?)?;
        Some(Door {
            port,
            program: Some(program.replace("\\x20", " ")),
            pids: pid.parse().into_iter().collect(),
            outside,
            ..Door::default()
        })
    }))
}

/// Windows: Nova'nın PowerShell satırı "adres|kapı|program|servisler" yazar.
pub fn from_windows(text: &str) -> Vec<Door> {
    gather(text.lines().filter_map(|line| {
        let mut parts = line.trim().split('|');
        let outside = is_outside(parts.next()?);
        let port = parts.next()?.parse().ok()?;
        let mut name = || parts.next().filter(|name| !name.is_empty());
        let (program, service) = (name(), name());
        Some(Door {
            port,
            program: program.map(str::to_string),
            outside,
            owner: service.map(|name| Owner::Service(name.replace(',', ", "))),
            ..Door::default()
        })
    }))
}

/// `docker ps --format '{{.ID}} {{.Names}} {{.Ports}}'`.
fn containers(text: &str) -> Vec<Container> {
    let container = |line: &str| {
        let mut words = line.trim().splitn(3, ' ');
        let id = words.next()?;
        if id.len() < 12 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let name = words.next()?.to_string();
        let doors = words.next().unwrap_or_default().split(", ");
        let doors = doors.filter_map(|door| {
            let (here, inside) = door.split_once("->")?;
            let udp = inside.ends_with("/udp");
            Some((here, udp))
        });
        let doors = doors.flat_map(|(here, udp)| {
            let (address, ports) = here.rsplit_once(':').unwrap_or(("", here));
            let outside = is_outside(address);
            let (first, last) = ports.split_once('-').unwrap_or((ports, ports));
            let range = first.parse::<u16>().ok().zip(last.parse::<u16>().ok());
            let range = range.into_iter().flat_map(|(first, last)| first..=last);
            range.map(move |port| (port, udp, outside))
        });
        Some(Container {
            id: id.into(),
            name,
            doors: doors.collect(),
        })
    };
    text.lines().filter_map(container).collect()
}

/// Kapıları açan konteynerleri yazar. Docker kapıyı kendi programıyla da
/// açabilir, yalnızca ağ kuralıyla da; ikincisi `ss` çıktısında görünmez.
pub fn name_containers(doors: &mut Vec<Door>, docker: &str, units: &dyn Fn(u32) -> Option<String>) {
    let running = containers(docker);
    for container in &running {
        for (port, udp, outside) in &container.doors {
            let owner = Some(Owner::Container(container.name.clone()));
            let same = |door: &&mut Door| {
                let docker = door
                    .program
                    .as_deref()
                    .is_none_or(|name| name.starts_with("docker"));
                (door.port, door.udp) == (*port, *udp) && docker
            };
            match doors.iter_mut().find(same) {
                Some(door) => {
                    door.owner = owner;
                    door.outside |= outside;
                }
                None => doors.push(Door {
                    port: *port,
                    udp: *udp,
                    program: Some("docker".into()),
                    outside: *outside,
                    owner,
                    ..Door::default()
                }),
            }
        }
    }
    for door in doors.iter_mut().filter(|door| door.owner.is_none()) {
        let group = door.pids.iter().find_map(|pid| units(*pid));
        door.owner = group.as_deref().and_then(|group| owner(group, &running));
    }
    doors.sort_by_key(|door| (door.port, door.udp));
}

fn owner(group: &str, running: &[Container]) -> Option<Owner> {
    let Some(id) = container_id(group) else {
        return service(group).map(Owner::Service);
    };
    if let Some(known) = running.iter().find(|known| id.starts_with(&known.id)) {
        return Some(Owner::Container(known.name.clone()));
    }
    // Nova konteynerin içindeyse programı oranın kendi servisi açmıştır.
    let inside = group.split(id).last().and_then(service);
    let named = || Owner::Container(id[..12].into());
    Some(inside.map_or_else(named, Owner::Service))
}

/// `/proc/<pid>/cgroup` içindeki yolda konteynerin 64 haneli kimliği.
fn container_id(group: &str) -> Option<&str> {
    let mut words = group.split(|c: char| !c.is_ascii_hexdigit());
    words.find(|word| word.len() == 64)
}

/// `0::/system.slice/nginx.service` → `nginx`.
fn service(group: &str) -> Option<String> {
    let mut paths = group.lines().map(|line| line.rsplit(':').next());
    paths.find_map(|path| {
        let mut parts = path?.trim().rsplit('/');
        let unit = parts.find_map(|part| part.strip_suffix(".service"))?;
        // Kişinin kendi oturumu bir servis sayılmaz.
        (!unit.starts_with("user@")).then(|| unit.replace("\\x2d", "-"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SS: &str = r#"Netid State  Recv-Q Send-Q Local Address:Port  Peer Address:PortProcess
udp   UNCONN 0      0      127.0.0.53%lo:53         0.0.0.0:*    users:(("systemd-resolve",pid=501,fd=13))
udp   UNCONN 0      0            0.0.0.0:51820      0.0.0.0:*
tcp   LISTEN 0      511          0.0.0.0:80         0.0.0.0:*    users:(("nginx",pid=812,fd=6),("nginx",pid=811,fd=6))
tcp   LISTEN 0      511             [::]:80            [::]:*    users:(("nginx",pid=812,fd=7),("nginx",pid=811,fd=7))
tcp   LISTEN 0      4096         0.0.0.0:8080       0.0.0.0:*    users:(("docker-proxy",pid=990,fd=4))
tcp   LISTEN 0      244        127.0.0.1:5432       0.0.0.0:*    users:(("postgres",pid=700,fd=5))
tcp   LISTEN 0      100 [::ffff:127.0.0.1]:9000        *:*       users:(("java",pid=71,fd=5))
tcp   LISTEN 0      128                *:3000             *:*    users:(("node",pid=1200,fd=18))
"#;

    fn unit(pid: u32) -> Option<String> {
        let group = match pid {
            811 | 812 => "0::/system.slice/nginx.service\n".to_string(),
            700 => "0::/system.slice/system-postgresql.slice/postgresql@16-main.service\n".into(),
            1200 => format!("0::/system.slice/docker-{}.scope\n", "ab".repeat(32)),
            71 => "0::/user.slice/user-1000.slice/user@1000.service/session-2.scope\n".into(),
            _ => return None,
        };
        Some(group)
    }

    fn find(doors: &[Door], port: u16) -> &Door {
        doors.iter().find(|door| door.port == port).unwrap()
    }

    #[test]
    fn both_addresses_of_a_program_are_one_door() {
        let doors = from_ss(SS);
        assert_eq!(doors.len(), 7, "{doors:?}");
        let web = find(&doors, 80);
        assert_eq!((web.outside, web.udp), (true, false));
        assert_eq!(web.program.as_deref(), Some("nginx"));
        assert_eq!(web.pids, [812, 811]);
        let outside: Vec<u16> = doors.iter().filter(|d| d.outside).map(|d| d.port).collect();
        assert_eq!(outside, [80, 3000, 8080, 51820]);
        assert_eq!(find(&doors, 51820).program, None);
    }

    #[test]
    fn a_door_leads_to_its_service_and_container() {
        let mut doors = from_ss(SS);
        let id = "ab".repeat(6);
        let docker = format!(
            "{id} app \n0123456789ab web 0.0.0.0:8080->80/tcp, [::]:8080->80/tcp, 443/tcp\n\
             123456789abc game 127.0.0.1:9001-9002->9001-9002/udp"
        );
        name_containers(&mut doors, &docker, &unit);
        let owner = |port| find(&doors, port).owner.clone();
        assert_eq!(owner(80), Some(Owner::Service("nginx".into())));
        assert_eq!(owner(8080), Some(Owner::Container("web".into())));
        assert_eq!(owner(3000), Some(Owner::Container("app".into())));
        assert_eq!(
            owner(5432),
            Some(Owner::Service("postgresql@16-main".into()))
        );
        assert_eq!(owner(9000), None);
        // Docker'ın yalnızca ağ kuralıyla açtığı kapı da listededir.
        assert_eq!(owner(9002), Some(Owner::Container("game".into())));
        assert!(find(&doors, 9002).udp && !find(&doors, 9002).outside);
        assert!(doors.iter().all(|door| door.port != 443));
    }

    #[test]
    fn a_mac_names_the_program() {
        let text = "COMMAND     PID USER   FD   TYPE  DEVICE SIZE/OFF NODE NAME\n\
            ControlCe   612 ayse    8u  IPv4 0xabc      0t0  TCP *:7000 (LISTEN)\n\
            Google\\x20C 700 ayse   8u  IPv6 0xabd      0t0  TCP [::1]:9222 (LISTEN)\n";
        let doors = from_lsof(text);
        assert_eq!(doors.len(), 2);
        assert!(find(&doors, 7000).outside && !find(&doors, 9222).outside);
        assert_eq!(find(&doors, 9222).program.as_deref(), Some("Google C"));
    }

    /// Konteynerin içindeki servis ancak konteyner tanınmıyorsa söylenir.
    #[test]
    fn a_service_inside_a_container_is_told_apart() {
        let id = "ab".repeat(32);
        let group = format!("0::/docker/{id}/system.slice/site.service\n");
        let service = Some(Owner::Service("site".into()));
        assert_eq!(owner(&group, &[]), service, "Nova konteynerin içinde");
        let running = containers(&format!("{} web 0.0.0.0:80->80/tcp", &id[..12]));
        assert_eq!(
            owner(&group, &running),
            Some(Owner::Container("web".into()))
        );
        let group = format!("0::/system.slice/containerd.service/{id}\n");
        let named = Some(Owner::Container(id[..12].into()));
        assert_eq!(owner(&group, &[]), named);
    }

    #[test]
    fn windows_names_the_service() {
        let doors = from_windows(
            "0.0.0.0|135|svchost|RpcEptMapper,RpcSs\r\n::|135|svchost|RpcEptMapper,RpcSs\r\n\
             127.0.0.1|5939||\r\n",
        );
        assert_eq!(doors.len(), 2);
        let owner = Owner::Service("RpcEptMapper, RpcSs".into());
        assert_eq!(find(&doors, 135).owner, Some(owner));
        assert_eq!(find(&doors, 5939).program, None);
    }
}
