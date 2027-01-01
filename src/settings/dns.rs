//! Site adlarını adreslere çeviren sunucular: seçilen ad ve adresleri.

use std::net::{IpAddr, Ipv4Addr};

use crate::content::settings;
use crate::search::words::fold;

/// Elle yazılabilecek en çok adres.
const MOST: usize = 4;

/// Yazılanın saklanacak hâli: bilinen birinin adı ya da boşlukla ayrılmış
/// adresler.
pub fn chosen(text: &str) -> Option<String> {
    let typed = fold(text.trim());
    let mut known = settings().resolvers.iter();
    if let Some(known) = known.find(|known| fold(&known.name) == typed) {
        return Some(known.name.clone());
    }
    let words = text.split(|c: char| c == ',' || c.is_whitespace());
    let words = words.filter(|word| !word.is_empty());
    let mut found = Vec::new();
    for word in words {
        let address: IpAddr = word.parse().ok()?;
        let nobody = address.is_unspecified() || address == Ipv4Addr::BROADCAST;
        if nobody || address.is_multicast() {
            return None;
        }
        let address = address.to_string();
        if !found.contains(&address) {
            found.push(address);
        }
    }
    (1..=MOST).contains(&found.len()).then(|| found.join(" "))
}

/// Yanıtın adresleri.
pub fn servers(answer: &str) -> Vec<String> {
    let mut known = settings().resolvers.iter();
    match known.find(|known| known.name == answer) {
        Some(known) => known.servers.clone(),
        None => answer.split_whitespace().map(str::to_string).collect(),
    }
}

/// Adresler bu yanıtınki mi? Windows yalnızca IPv4 adreslerini gösterir, elle
/// yazanın da IPv6'sı olmayabilir: görünmeyen türün eksiği sayılmaz.
pub fn is(answer: &str, now: &[String]) -> bool {
    let wanted = servers(answer);
    let v6 = |server: &String| server.contains(':');
    let seen = |server: &&String| now.iter().any(|known| v6(known) == v6(server));
    !now.is_empty()
        && now.iter().all(|server| wanted.contains(server))
        && wanted
            .iter()
            .filter(seen)
            .all(|server| now.contains(server))
}

/// Adreslerin ekrandaki adı.
pub fn name(now: &[String]) -> String {
    let mut known = settings().resolvers.iter();
    let known = known.find(|known| is(&known.name, now));
    known.map_or_else(|| now.join(", "), |known| known.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_or_addresses_are_an_answer() {
        assert_eq!(chosen("cloudflare").as_deref(), Some("Cloudflare"));
        assert_eq!(chosen(" QUAD9 ").as_deref(), Some("Quad9"));
        assert_eq!(
            chosen("192.168.1.5, FD00::1").as_deref(),
            Some("192.168.1.5 fd00::1")
        );
        assert_eq!(chosen("1.1.1.1 1.1.1.1").as_deref(), Some("1.1.1.1"));
        for bad in [
            "",
            "dns",
            "1.1.1",
            "0.0.0.0",
            "1.1.1.1;reboot",
            "224.0.0.1",
            "255.255.255.255",
        ] {
            assert_eq!(chosen(bad), None, "{bad}");
        }
        assert_eq!(chosen("1.1.1.1 1.0.0.1 8.8.8.8 8.8.4.4 9.9.9.9"), None);
    }

    #[test]
    fn known_addresses_are_shown_by_name() {
        let now = |text: &str| text.split(' ').map(str::to_string).collect::<Vec<_>>();
        assert_eq!(name(&now("1.0.0.1 1.1.1.1")), "Cloudflare");
        assert_eq!(name(&now("1.1.1.1 192.168.1.5")), "1.1.1.1, 192.168.1.5");
        assert!(is("Cloudflare", &servers("Cloudflare")));
        assert!(is("192.168.1.5", &now("192.168.1.5")));
        // Windows IPv6 adreslerini ayrı yerde tutar.
        assert!(is("192.168.1.5 fd00::1", &now("192.168.1.5")));
        // İkinci sunucusu eksik olan, seçilince tamamlanır.
        assert!(!is("Cloudflare", &now("1.1.1.1")));
        assert_eq!(name(&now("1.1.1.1")), "1.1.1.1");
        assert!(!is("Google", &now("1.1.1.1")) && !is("Google", &[]));
    }

    #[test]
    fn every_known_one_has_good_addresses() {
        for known in &settings().resolvers {
            assert_eq!(chosen(&known.name).as_ref(), Some(&known.name));
            assert!((2..=MOST).contains(&known.servers.len()), "{}", known.name);
            for server in &known.servers {
                assert_eq!(chosen(server).as_ref(), Some(server), "{}", known.name);
            }
        }
    }
}
