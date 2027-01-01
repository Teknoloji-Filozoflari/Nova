//! Sorulara yazılan yanıtların kuralları.

use std::net::{Ipv4Addr, Ipv6Addr};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

use crate::content::settings::Ask;
use crate::search::words::fold;

/// Linux bundan uzun makine adı almaz.
const NAME_MAX: usize = 64;

/// "80 ve 443": yedi dilde "ve".
const AND: [&str; 6] = ["ve", "and", "и", "va", "және", "we"];

/// sshd'nin kabul ettiği anahtar türleri ve türün adından sonra gelen
/// alanların sayısı.
const KEYS: [(&str, usize); 7] = [
    ("ssh-ed25519", 1),
    ("ssh-rsa", 2),
    ("ecdsa-sha2-nistp256", 2),
    ("ecdsa-sha2-nistp384", 2),
    ("ecdsa-sha2-nistp521", 2),
    ("sk-ssh-ed25519@openssh.com", 2),
    ("sk-ecdsa-sha2-nistp256@openssh.com", 3),
];

/// Bildirimlerin adresi yalnızca konusuyla yazılınca gittiği yer.
const NTFY: &str = "https://ntfy.sh/";

const PUTTY: &str = "PuTTY-User-Key-File";

/// Yazılan neden yanıt olamaz?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrong {
    No,
    /// Gizli anahtar yapıştırıldı.
    Private,
}

/// Yazılanın komutlara girecek hâli.
pub fn checked(ask: Ask, text: &str) -> Result<String, Wrong> {
    let text = text.trim();
    if ask == Ask::Key && secret_header(text).is_some() {
        return Err(Wrong::Private);
    }
    let answer = match ask {
        Ask::User | Ask::Person => user(text),
        Ask::Name => machine(text),
        Ask::Port => ports(text),
        Ask::Place => place(text),
        Ask::Zone => zone(text),
        Ask::Service => service(text),
        Ask::Key => key(text),
        Ask::Away => away(text),
        Ask::Phone => phone(text),
        Ask::Dns => super::dns::chosen(text),
        Ask::Site => site(text),
        Ask::Host => host(text),
        Ask::Device => user(text),
    };
    answer.ok_or(Wrong::No)
}

/// Yazı gizli anahtarsa yalnızca başlığı kalır; anahtarın kendisi ekranda
/// görünmez, saklanmaz.
pub fn without_secret(text: &str) -> &str {
    secret_header(text.trim_start()).unwrap_or(text)
}

fn secret_header(text: &str) -> Option<&str> {
    if text.starts_with(PUTTY) {
        return Some(&text[..PUTTY.len()]);
    }
    let end = "PRIVATE KEY-----";
    let named = text.strip_prefix("-----BEGIN ")?;
    let name = named.split("-----").next()?;
    let whole = text.len() - named.len() + name.len() + "-----".len();
    let header = text.get(..whole)?;
    header.ends_with(end).then_some(header)
}

fn user(text: &str) -> Option<String> {
    let name = fold(text);
    let first = name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_');
    let plain = name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'));
    (first && plain && name.len() <= 32).then_some(name)
}

fn machine(text: &str) -> Option<String> {
    let name = fold(text);
    let plain = |part: &str| {
        let letters = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        (1..=63).contains(&part.len())
            && part.chars().all(letters)
            && !part.starts_with('-')
            && !part.ends_with('-')
    };
    let last = name.rsplit('.').next()?;
    // "1.2.3.4" ve "20" ad değil adres sayılır.
    let number = last.chars().all(|c| c.is_ascii_digit());
    let fits = name.len() <= NAME_MAX && name != "localhost" && !number;
    (fits && name.split('.').all(plain)).then_some(name)
}

fn ports(text: &str) -> Option<String> {
    let mut found: Vec<String> = Vec::new();
    let text = fold(text);
    let parts = text.split(|c: char| c == ',' || c.is_whitespace());
    for part in parts.filter(|part| !part.is_empty() && !AND.contains(part)) {
        let (number, protocol) = part.split_once('/').unwrap_or((part, "tcp"));
        let digits = number.chars().all(|c| c.is_ascii_digit());
        let port: u16 = number.parse().ok().filter(|port| digits && *port > 0)?;
        if !["tcp", "udp"].contains(&protocol) {
            return None;
        }
        let door = format!("{port}/{protocol}");
        if !found.contains(&door) {
            found.push(door);
        }
    }
    (!found.is_empty()).then(|| found.join(", "))
}

fn place(text: &str) -> Option<String> {
    let parts = text.strip_prefix('/')?.split('/');
    let parts: Vec<&str> = parts.filter(|part| !["", "."].contains(part)).collect();
    let clear = !parts.contains(&"..") && !text.contains(char::is_control);
    (clear && !parts.is_empty()).then(|| format!("/{}", parts.join("/")))
}

fn zone(text: &str) -> Option<String> {
    let plain = |part: &str| {
        let letters = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+');
        part.starts_with(|c: char| c.is_ascii_uppercase()) && part.chars().all(letters)
    };
    let whole = text == "UTC" || (text.contains('/') && text.split('/').all(plain));
    whole.then(|| text.into())
}

fn service(text: &str) -> Option<String> {
    let name = text.strip_suffix(".service").unwrap_or(text);
    let letters = |c: char| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '@' | '-');
    let plain = !name.is_empty() && name.chars().all(letters) && !name.starts_with('-');
    plain.then(|| name.into())
}

/// `kullanıcı@sunucu` ya da `kullanıcı@sunucu:kapı`.
fn away(text: &str) -> Option<String> {
    let (user, server) = text.split_once('@')?;
    let letters = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
    let plain = (1..=32).contains(&user.len()) && user.chars().all(letters);
    // Köşeli ayraç IPv6 adresinin iki noktalarını kapınınkinden ayırır.
    let (server, port) = match server.strip_prefix('[') {
        Some(inside) => {
            let (address, port) = inside.split_once(']')?;
            let address: Ipv6Addr = address.parse().ok()?;
            (format!("[{address}]"), port.strip_prefix(':'))
        }
        None => {
            let (name, port) = match server.split_once(':') {
                Some((name, port)) => (name, Some(port)),
                None => (server, None),
            };
            let address = name.parse::<Ipv4Addr>().ok();
            let address = address.map(|address| address.to_string());
            (address.or_else(|| machine(name))?, port)
        }
    };
    let port = match port {
        Some(port) if port.chars().all(|c| c.is_ascii_digit()) => {
            port.parse::<u16>().ok().filter(|port| *port > 0)?
        }
        Some(_) => return None,
        None => 22,
    };
    let door = match port {
        22 => String::new(),
        port => format!(":{port}"),
    };
    (plain && !user.starts_with('-')).then(|| format!("{user}@{server}{door}"))
}

/// Uzaktaki sunucunun hesabı, adı ve kapısı.
pub fn away_parts(answer: &str) -> Option<(&str, &str, &str)> {
    let (user, server) = answer.split_once('@')?;
    if let Some(inside) = server.strip_prefix('[') {
        let (address, port) = inside.split_once(']')?;
        return Some((user, address, port.strip_prefix(':').unwrap_or("22")));
    }
    let (server, port) = server.split_once(':').unwrap_or((server, "22"));
    Some((user, server, port))
}

/// Yayınlanacak alan adı ve programın kapısı: "ornek.com 3000". Tarayıcıdan
/// kopyalanan adres de olur.
fn site(text: &str) -> Option<String> {
    let text = text.split_once("://").map_or(text, |(_, rest)| rest);
    let (domain, port) = text.split_once([' ', ':'])?;
    let domain = domain_of(domain)?;
    let port = port.trim().trim_end_matches('/');
    let digits = port.chars().all(|c| c.is_ascii_digit());
    let port: u16 = port.parse().ok().filter(|port| digits && *port > 0)?;
    Some(format!("{domain} {port}"))
}

/// Kapısı daha yazılmamış alan adı.
pub fn domain_of(text: &str) -> Option<String> {
    let text = text.trim();
    let text = text.split_once("://").map_or(text, |(_, rest)| rest);
    let text = text.trim_end_matches('/').trim_end_matches('.');
    // "örnek.com" ile "ornek.com" ayrı adlardır; harfler sadeleştirilmez.
    let name = text.to_ascii_lowercase();
    let whole = |part: &str| {
        let letters = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        (1..=63).contains(&part.len())
            && part.chars().all(letters)
            && !part.starts_with('-')
            && !part.ends_with('-')
    };
    let (_, last) = name.rsplit_once('.')?;
    let number = last.chars().all(|c| c.is_ascii_digit());
    (name.len() <= 253 && !number && name.split('.').all(whole)).then_some(name)
}

/// Yayınlanan alan adı ve kapısı.
pub fn site_parts(answer: &str) -> Option<(&str, &str)> {
    answer.split_once(' ')
}

/// Sunucunun dışarıdan görünen adresi ya da adı.
fn host(text: &str) -> Option<String> {
    let bare = text
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'));
    let address = bare.unwrap_or(text).parse::<std::net::IpAddr>();
    // "::ffff:127.0.0.1" de bu makinedir.
    match address.ok().map(|address| address.to_canonical()) {
        Some(address) if address.is_loopback() || address.is_unspecified() => None,
        Some(address) => Some(address.to_string()),
        None => domain_of(text),
    }
}

/// ntfy'de seçilen konu ya da kişinin kendi ntfy sunucusundaki adresi.
fn phone(text: &str) -> Option<String> {
    let letters = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    // Kısa konuyu başkası da tutturabilir.
    if (8..=64).contains(&text.len()) && text.chars().all(letters) {
        return Some(format!("{NTFY}{text}"));
    }
    let (scheme, rest) = text.split_once("://")?;
    let (server, topic) = rest.split_once('/')?;
    let topic = topic.trim_end_matches('/');
    let server_letters = |c: char| letters(c) || matches!(c, '.' | ':' | '@' | '[' | ']' | '%');
    let known = ["https", "http"].contains(&scheme);
    let whole = !server.is_empty() && server.chars().all(server_letters);
    let named = !topic.is_empty() && topic.chars().all(|c| letters(c) || c == '/');
    (known && whole && named).then(|| format!("{scheme}://{server}/{topic}"))
}

/// Tek bir açık anahtar. Dar pencereden kopyalanıp bölünmüş olanın parçaları
/// birleşir.
fn key(text: &str) -> Option<String> {
    let known = |word: &str| KEYS.iter().find(|(kind, _)| *kind == word);
    let mut words = text.split_whitespace();
    let (kind, fields) = known(words.next()?)?;
    let mut body = String::new();
    while !is_whole(&body, kind, *fields) {
        body.push_str(words.next()?);
    }
    let name: Vec<&str> = words.collect();
    let two = name.iter().any(|word| known(word).is_some());
    let line = [&[*kind, body.as_str()], &name[..]].concat().join(" ");
    (!two && !line.contains(char::is_control)).then_some(line)
}

/// Anahtarın gövdesi kendi türüyle başlar ve bütün alanları tamdır.
fn is_whole(body: &str, kind: &str, fields: usize) -> bool {
    let Ok(bytes) = STANDARD.decode(body) else {
        return false;
    };
    let mut rest = bytes.as_slice();
    let mut field = || {
        let (size, after) = rest.split_first_chunk::<4>()?;
        let size = usize::try_from(u32::from_be_bytes(*size)).ok()?;
        let (field, after) = after.split_at_checked(size).filter(|_| size > 0)?;
        rest = after;
        Some(field)
    };
    let named = field() == Some(kind.as_bytes());
    let full = (0..fields).all(|_| field().is_some());
    named && full && rest.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;

    /// Uzunluklarıyla yazılmış alanlardan oluşan gerçek bir anahtar.
    fn key(kind: &str, fields: &[&[u8]]) -> String {
        let mut body = Vec::new();
        for field in std::iter::once(kind.as_bytes()).chain(fields.iter().copied()) {
            body.extend(u32::try_from(field.len()).unwrap().to_be_bytes());
            body.extend(field);
        }
        format!("{kind} {}", STANDARD.encode(body))
    }

    fn ed25519() -> String {
        key("ssh-ed25519", &[&[7; 32]])
    }

    /// `ok`: yazılan ve komuta giren; `bad`: olmayanlar.
    fn rules(ask: Ask, ok: &[(&str, &str)], bad: &[&str]) {
        for (text, wanted) in ok {
            assert_eq!(
                checked(ask, text).as_deref(),
                Ok(*wanted),
                "{ask:?} {text:?}"
            );
        }
        for text in bad {
            assert_eq!(checked(ask, text), Err(Wrong::No), "{ask:?} {text:?}");
        }
    }

    #[test]
    fn a_user_name_is_one_plain_word() {
        let (longest, longer) = ("a".repeat(32), "a".repeat(33));
        rules(
            Ask::User,
            &[
                ("ayse", "ayse"),
                ("_yedek", "_yedek"),
                ("web-2", "web-2"),
                // Türkçe harfler ve büyük harf sadeleşir; satırda görünen odur.
                ("Ayşe", "ayse"),
                ("IŞIK", "isik"),
                ("  mehmet ", "mehmet"),
                (&longest, &longest),
            ],
            &[
                "",
                " ",
                "1ayse",
                "-ayse",
                "ayse yilmaz",
                "ayse;reboot",
                "ayse$",
                "a.b",
                "Айше",
                "root:x",
                &longer,
            ],
        );
    }

    #[test]
    fn a_machine_name_has_plain_parts() {
        let (part, long) = ("a".repeat(63), "a".repeat(64));
        // Linux 64 harften uzun makine adı almaz.
        let whole = format!("{}.{}", "a".repeat(40), "b".repeat(23));
        let longer = format!("{}.{}", "a".repeat(40), "b".repeat(24));
        rules(
            Ask::Name,
            &[
                ("evsunucu", "evsunucu"),
                ("Ev-Sunucu", "ev-sunucu"),
                ("ışık2", "isik2"),
                ("web1.ornek.com", "web1.ornek.com"),
                ("3d-yazici", "3d-yazici"),
                (&part, &part),
                (&whole, &whole),
            ],
            &[
                "",
                "ev sunucu",
                "-ev",
                "ev-",
                "ev_sunucu",
                "ev..com",
                ".ev",
                "ev.",
                "ev/sunucu",
                "сервер",
                // "Adı yok" demektir.
                "localhost",
                "192.168.1.20",
                &long,
                &longer,
            ],
        );
    }

    #[test]
    fn ports_are_numbers_with_a_protocol() {
        rules(
            Ask::Port,
            &[
                ("80", "80/tcp"),
                ("1", "1/tcp"),
                ("65535", "65535/tcp"),
                ("0443", "443/tcp"),
                ("53/udp", "53/udp"),
                ("51820/UDP", "51820/udp"),
                ("80, 443", "80/tcp, 443/tcp"),
                ("80 443", "80/tcp, 443/tcp"),
                // Sorunun kendisi "80 ve 443" der.
                ("80 ve 443", "80/tcp, 443/tcp"),
                ("80 and 443", "80/tcp, 443/tcp"),
                ("80 и 443", "80/tcp, 443/tcp"),
                ("80, ", "80/tcp"),
                ("80,80/tcp,53/udp", "80/tcp, 53/udp"),
            ],
            &[
                "",
                "0",
                "65536",
                "99999999999",
                "-80",
                "+80",
                "http",
                "80/icmp",
                "80/",
                "/tcp",
                "8000:8100",
                "8000-8100",
                "80;reboot",
                "80 v",
                "ve",
                ",",
            ],
        );
    }

    #[test]
    fn a_place_is_a_full_path() {
        rules(
            Ask::Place,
            &[
                ("/mnt/yedek", "/mnt/yedek"),
                ("/mnt/yedek/", "/mnt/yedek"),
                ("//mnt/./yedek//", "/mnt/yedek"),
                ("/mnt/yeni disk", "/mnt/yeni disk"),
                ("/mnt/Yedek-2/ş", "/mnt/Yedek-2/ş"),
            ],
            &[
                "",
                "yedek",
                "~/yedek",
                "./yedek",
                "/",
                "//",
                "/.",
                "/mnt/../etc",
                "sftp:ev:/yedek",
                "/mnt/ye\ndek",
                "-rf",
            ],
        );
    }

    #[test]
    fn another_server_is_a_user_and_a_machine() {
        rules(
            Ask::Away,
            &[
                ("yedek@ornek.com", "yedek@ornek.com"),
                ("yedek@ornek.com:22", "yedek@ornek.com"),
                ("u1234@kutu.ornek.com:23", "u1234@kutu.ornek.com:23"),
                ("yedek@192.168.1.20", "yedek@192.168.1.20"),
                ("yedek@192.168.1.20:2222", "yedek@192.168.1.20:2222"),
                ("yedek@[2001:db8::1]", "yedek@[2001:db8::1]"),
                ("yedek@[2001:db8::1]:2222", "yedek@[2001:db8::1]:2222"),
            ],
            &[
                "",
                "ornek.com",
                "@ornek.com",
                "yedek@",
                "yedek@2001:db8::1",
                "yedek@[ornek.com]",
                "yedek@ornek.com:",
                "yedek@ornek.com:0",
                "yedek@ornek.com:+22",
                "yedek@ornek.com:70000",
                "yedek@ornek.com/klasör",
                // ssh'nin seçeneği gibi okunurdu.
                "-oProxyCommand=x@ornek.com",
                "yedek@-ornek.com",
                "yedek;reboot@ornek.com",
                "yedek@ornek.com ls",
            ],
        );
        for (answer, parts) in [
            ("yedek@ornek.com", ("yedek", "ornek.com", "22")),
            ("yedek@ornek.com:23", ("yedek", "ornek.com", "23")),
            ("yedek@[2001:db8::1]", ("yedek", "2001:db8::1", "22")),
            ("yedek@[2001:db8::1]:23", ("yedek", "2001:db8::1", "23")),
        ] {
            assert_eq!(away_parts(answer), Some(parts), "{answer}");
        }
    }

    #[test]
    fn a_phone_is_a_topic_or_its_address() {
        rules(
            Ask::Phone,
            &[
                (
                    "nova-0123456789abcdef",
                    "https://ntfy.sh/nova-0123456789abcdef",
                ),
                ("https://ntfy.sh/evsunucu", "https://ntfy.sh/evsunucu"),
                ("https://ntfy.ornek.com/ev/", "https://ntfy.ornek.com/ev"),
                ("http://192.168.1.20:8080/ev", "http://192.168.1.20:8080/ev"),
            ],
            &[
                "",
                // Kısa konuyu başkası da tutturur.
                "evim",
                "ev sunucum",
                "https://ntfy.sh",
                "https://ntfy.sh/",
                "ftp://ntfy.sh/evsunucu",
                "file:///etc/passwd",
                "https://ntfy.sh/ev?x=1",
                "https://ntfy.sh/ev\nurl=x",
                "https://ntfy.sh/\"ev",
                "-o/etc/passwd",
            ],
        );
    }

    #[test]
    fn a_zone_is_a_place_name() {
        assert_eq!(checked(Ask::Zone, "Istanbul"), Err(Wrong::No));
        rules(
            Ask::Zone,
            &[
                ("Europe/Istanbul", "Europe/Istanbul"),
                (
                    "America/Argentina/Buenos_Aires",
                    "America/Argentina/Buenos_Aires",
                ),
                ("America/Port-au-Prince", "America/Port-au-Prince"),
                ("UTC", "UTC"),
            ],
            &[
                "",
                "istanbul",
                "europe/istanbul",
                "/etc/passwd",
                "Europe/",
                "../Europe/Istanbul",
                "Europe/../UTC",
                "Europe Istanbul",
                "-Europe/Istanbul",
            ],
        );
    }

    #[test]
    fn a_service_name_is_not_an_option() {
        rules(
            Ask::Service,
            &[
                ("nginx", "nginx"),
                ("nginx.service", "nginx"),
                ("getty@tty1", "getty@tty1"),
                ("NetworkManager", "NetworkManager"),
                ("dbus-org.freedesktop.login1", "dbus-org.freedesktop.login1"),
            ],
            &[
                "",
                "-H",
                "--now",
                "nginx ssh",
                "nginx;reboot",
                "a/b",
                ".service",
                "ş",
            ],
        );
    }

    #[test]
    fn a_site_is_a_domain_and_a_port() {
        rules(
            Ask::Site,
            &[
                ("ornek.com 3000", "ornek.com 3000"),
                ("ornek.com:3000", "ornek.com 3000"),
                ("  Blog.Ornek.com   8080 ", "blog.ornek.com 8080"),
                ("https://ornek.com:3000/", "ornek.com 3000"),
                ("https://ornek.com/ 3000", "ornek.com 3000"),
                ("xn--rnek-5qa.com 80", "xn--rnek-5qa.com 80"),
            ],
            &[
                "",
                "ornek.com",
                "ornek 3000",
                "https://ornek.com",
                "ornek.com 0",
                "ornek.com 70000",
                "ornek.com +80",
                "ornek.com 80 443",
                "-a.com 80",
                "örnek.com 80",
                "1.2.3.4 80",
                "a..com 80",
                "ornek.com/yol 80",
                "ornek.com{ 80",
                "3000",
            ],
        );
        assert_eq!(site_parts("ornek.com 3000"), Some(("ornek.com", "3000")));
        assert_eq!(domain_of("https://ornek.com").as_deref(), Some("ornek.com"));
    }

    #[test]
    fn a_server_is_reached_by_its_address_or_its_name() {
        rules(
            Ask::Host,
            &[
                ("203.0.113.7", "203.0.113.7"),
                ("2001:DB8::1", "2001:db8::1"),
                ("[2001:db8::1]", "2001:db8::1"),
                ("Ev.Ornek.com", "ev.ornek.com"),
            ],
            &[
                "",
                "ev",
                "127.0.0.1",
                "0.0.0.0",
                "::ffff:127.0.0.1",
                "203.0.113",
                "a b.com",
                "1.2.3.4:5",
            ],
        );
        rules(
            Ask::Device,
            &[("Telefon", "telefon")],
            &["", "iki telefon", "a.b"],
        );
    }

    /// Başka bir sisteme bakarken yazılan hesap adı.
    #[test]
    fn a_person_is_named_like_a_user() {
        rules(
            Ask::Person,
            &[("mehmet", "mehmet"), ("Ayşe", "ayse")],
            &["", "-a", "ayse mehmet"],
        );
    }

    #[test]
    fn a_public_key_is_whole_and_says_its_own_kind() {
        let (point, number) = ([4; 65], [1; 257]);
        for whole in [
            ed25519(),
            key("ssh-rsa", &[&[1, 0, 1], &number]),
            key("ecdsa-sha2-nistp256", &[b"nistp256", &point]),
            key("ecdsa-sha2-nistp384", &[b"nistp384", &[4; 97]]),
            key("ecdsa-sha2-nistp521", &[b"nistp521", &[4; 133]]),
            key("sk-ssh-ed25519@openssh.com", &[&[7; 32], b"ssh:"]),
            key(
                "sk-ecdsa-sha2-nistp256@openssh.com",
                &[b"nistp256", &point, b"ssh:"],
            ),
        ] {
            let named = format!("{whole} Ayşe@laptop");
            let spread = format!("  {}   Ayşe@laptop\n", whole.replace(' ', "  "));
            rules(
                Ask::Key,
                &[(&whole, &whole), (&named, &named), (&spread, &named)],
                &[],
            );
            // Yarım kopyalanan anahtarla sunucuya girilmez.
            let short = [1, 4, 8, 24].map(|less| whole[..whole.len() - less].to_string());
            rules(Ask::Key, &[], &short.each_ref().map(String::as_str));
        }
        let whole = ed25519();
        let (_, body) = whole.split_once(' ').unwrap();
        // Adı bir türün, içi başka bir türün olan anahtar çalışmaz.
        let other = key("ssh-ed25518", &[&[7; 32]]);
        let other = other.replace("ssh-ed25518 ", "ssh-ed25519 ");
        rules(Ask::Key, &[], &[&other]);
        let bad = [
            "".into(),
            "merhaba".into(),
            "ssh-ed25519".into(),
            body.into(),
            "ssh-ed25519 ayse@laptop".into(),
            "ssh-ed25519 !!!!".into(),
            "SHA256:n4bQgYhMfWWaL+qgxVrQFaO/TxsrC4Is0V1sFbDwCgg ayse@laptop".into(),
            "/home/ayse/.ssh/id_ed25519.pub".into(),
            format!("ssh-rsa {body}"),
            format!("{whole}AAAA"),
            format!("command=\"reboot\" {whole}"),
            format!("{whole} ayse\u{1b}[2J"),
            // sshd'nin artık kabul etmediği tür.
            key("ssh-dss", &[&[1; 129], &[1; 21], &[1; 128], &[1; 128]]),
            key("ssh-ed25519", &[&[7; 32], b"fazla"]),
            key("ssh-ed25519", &[b""]),
        ];
        rules(Ask::Key, &[], &bad.each_ref().map(String::as_str));
    }

    /// Dar pencereden kopyalanan satır birkaç parçaya bölünür; yapıştırınca
    /// satır sonları boşluk olur.
    #[test]
    fn a_key_broken_into_lines_is_put_together() {
        let whole = format!("{} ayse@laptop", ed25519());
        let (one, two) = whole.split_at(40);
        let (two, three) = two.split_at(22);
        let broken = format!("{one}\n{two}\n{three}");
        rules(Ask::Key, &[(&broken, &whole)], &[]);
    }

    /// İkinci anahtar birincinin adı sanılıp kaybolmaz.
    #[test]
    fn one_key_at_a_time() {
        let two = format!(
            "{} ev\n{} is",
            ed25519(),
            key("ssh-rsa", &[&[3], &[1; 129]])
        );
        rules(Ask::Key, &[], &[&two]);
    }

    #[test]
    fn a_private_key_is_recognised_and_not_kept() {
        let open_ssh = "-----BEGIN OPENSSH PRIVATE KEY-----";
        let putty = "PuTTY-User-Key-File";
        for (secret, kept) in [
            (
                format!("{open_ssh} b3BlbnNzaC1rZXktdjE -----END OPENSSH PRIVATE KEY-----"),
                open_ssh,
            ),
            (format!("  {open_ssh}\nb3BlbnNzaC1rZXktdjE\n"), open_ssh),
            (
                "-----BEGIN RSA PRIVATE KEY-----MIIEpAIB".into(),
                "-----BEGIN RSA PRIVATE KEY-----",
            ),
            (
                format!("{putty}-3: ssh-ed25519 Encryption: none Private-Lines: 1 AAAA"),
                putty,
            ),
        ] {
            assert_eq!(checked(Ask::Key, &secret), Err(Wrong::Private), "{secret}");
            let left = without_secret(&secret);
            assert_eq!(left, kept);
            assert_eq!(checked(Ask::Key, left), Err(Wrong::Private), "uyarı kalır");
            assert_eq!(without_secret(left), left);
        }
        // Daha başlığı bitmemiş yazı ve sıradan yazılar olduğu gibi kalır.
        let whole = ed25519();
        let public = "-----BEGIN PUBLIC KEY-----MCowBQYDK2VwAyEA";
        for text in [
            "-----BEGIN OPENSSH PRI",
            "-----",
            public,
            &whole,
            " disk doldu",
            "",
        ] {
            assert_eq!(without_secret(text), text);
            assert_ne!(checked(Ask::Key, text), Err(Wrong::Private), "{text}");
        }
        assert_eq!(checked(Ask::Name, open_ssh), Err(Wrong::No));
    }
}
