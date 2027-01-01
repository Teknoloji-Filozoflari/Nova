//! İmaj denetiminin gidebileceği yerler.
//!
//! İmajın yayın yeri internetteyse, söylediği hiçbir yer (izin adresi,
//! yönlendirme ya da herkese açık görünen bir ad) soruyu ev ağındaki bir
//! cihaza götüremez. Yayın yerinin kendisi ev ağındaysa orada konuşulur.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::OnceLock;

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{ConnectionDetails, Connector, DefaultConnector, NextTimeout};
use ureq::{Agent, Error};

/// `host` yayın yerindeki ("ghcr.io", "nas.local:5000") imajları soran ajan.
pub fn agent(config: Config, host: &str) -> Option<Agent> {
    with(
        config,
        host,
        DefaultResolver::default(),
        DefaultConnector::default(),
    )
}

fn with(
    config: Config,
    host: &str,
    names: impl Resolver,
    connector: impl Connector,
) -> Option<Agent> {
    let own = name(&format!("https://{host}/").parse().ok()?)?;
    let proxied = Proxied { own: own.clone() };
    let guarded = Guarded {
        own,
        at_home: OnceLock::new(),
        names,
    };
    Some(Agent::with_parts(config, proxied.chain(connector), guarded))
}

fn name(uri: &Uri) -> Option<String> {
    uri.host().map(str::to_ascii_lowercase)
}

/// Adları çözer, gidilmeyecek adresleri ayıklar. Her bağlantı, yönlendirmeler
/// de, buradan geçer; bağlantı burada bakılan adrese kurulur.
#[derive(Debug)]
struct Guarded<R> {
    /// Yayın yerinin adı.
    own: String,
    /// Yayın yeri ev ağında mı? İlk bakışta belli olur, sonra değişmez.
    at_home: OnceLock<bool>,
    names: R,
}

impl<R: Resolver> Resolver for Guarded<R> {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let found = self.names.resolve(uri, config, timeout)?;
        // Vekil sunucuyu kullanıcı seçti, ev ağında olabilir.
        if config.proxy().is_some_and(|proxy| proxy.uri() == uri) {
            return Ok(found);
        }
        let own = name(uri).as_deref() == Some(self.own.as_str());
        let at_home = match own {
            true => *self
                .at_home
                .get_or_init(|| !found.iter().any(|address| outside(address.ip()))),
            false => match self.at_home.get() {
                Some(at_home) => *at_home,
                None => !public_name(&self.own),
            },
        };
        let mut kept = self.empty();
        for address in found.iter() {
            // Ev ağındaki yayın yeri sonradan dışarıya taşınamaz: yoksa önce
            // ev adresi gösterip sonra dışarıdan yönlendirebilirdi.
            let fits = match at_home {
                true => !own || !outside(address.ip()),
                false => outside(address.ip()),
            };
            if fits {
                kept.push(*address);
            }
        }
        match kept.is_empty() {
            true => Err(Error::HostNotFound),
            false => Ok(kept),
        }
    }
}

/// Vekil sunucu varken adı o çözer, adres görülmez; ada bakılır.
#[derive(Debug)]
struct Proxied {
    own: String,
}

impl Connector for Proxied {
    type Out = ();

    fn connect(&self, details: &ConnectionDetails, _: Option<()>) -> Result<Option<()>, Error> {
        let by_proxy = details.config.proxy().is_some() && details.addrs.is_empty();
        let Some(name) = name(details.uri).filter(|name| by_proxy && *name != self.own) else {
            return Ok(None);
        };
        match public_name(&name) || !public_name(&self.own) {
            true => Ok(None),
            false => Err(Error::HostNotFound),
        }
    }
}

/// İnternetteki bir adres mi; ev ağında, bu makinede ya da ayrılmış değil mi?
fn outside(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || a == 0
                || a >= 224
                // Tailscale ve sağlayıcıların iç ağı.
                || (a == 100 && (64..128).contains(&b))
                || (a == 198 && (b == 18 || b == 19)))
        }
        IpAddr::V6(v6) => {
            let parts = v6.segments();
            // ::ffff:a.b.c.d ve 64:ff9b::a.b.c.d içinde IPv4 adresi taşır.
            let inner = match parts {
                [0, 0, 0, 0, 0, 0xffff, ..] | [0x64, 0xff9b, 0, 0, 0, 0, ..] => {
                    let [.., a, b, c, d] = v6.octets();
                    Some(Ipv4Addr::new(a, b, c, d))
                }
                _ => None,
            };
            match inner {
                Some(v4) => outside(v4.into()),
                None => parts[0] & 0xe000 == 0x2000,
            }
        }
    }
}

/// İnternetteki bir yerin adı gibi mi; sayıyla yazılmış adres ya da ev
/// ağında kullanılan bir ad değil mi?
pub fn public_name(name: &str) -> bool {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    let letters = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.');
    let (_, last) = name.rsplit_once('.').unwrap_or_default();
    // Son parçası harfle başlamayan ad, sayıyla yazılmış bir adrestir.
    last.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.chars().all(letters)
        && !matches!(
            last,
            "localhost" | "local" | "internal" | "lan" | "home" | "arpa"
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use ureq::unversioned::transport::{Buffers, LazyBuffers, Transport};

    /// Ad sunucusu yerine: her adın sırayla verdiği yanıtlar, sonuncusu kalır.
    #[derive(Debug)]
    struct Names(Mutex<HashMap<&'static str, Vec<&'static str>>>);

    impl Resolver for Names {
        fn resolve(
            &self,
            uri: &Uri,
            _: &Config,
            _: NextTimeout,
        ) -> Result<ResolvedSocketAddrs, Error> {
            let host = uri.host().unwrap();
            let mut names = self.0.lock().unwrap();
            let answer = match names.get_mut(host) {
                Some(answers) if answers.len() > 1 => answers.remove(0),
                Some(answers) => answers[0],
                None => host,
            };
            let mut found = self.empty();
            for address in answer.split(' ') {
                found.push(SocketAddr::new(address.parse().unwrap(), 443));
            }
            Ok(found)
        }
    }

    /// Ağ yerine: bağlanılan yeri yazar, adresine göre hazır yanıtı verir.
    #[derive(Debug, Clone)]
    struct Net {
        reached: Arc<Mutex<Vec<String>>>,
        answers: HashMap<&'static str, &'static str>,
    }

    impl Connector for Net {
        type Out = Wire;

        fn connect(
            &self,
            details: &ConnectionDetails,
            _: Option<()>,
        ) -> Result<Option<Wire>, Error> {
            let host = details.uri.host().unwrap();
            let place = match details.addrs.first() {
                Some(address) => format!("{host} {}", address.ip()),
                None => host.to_string(),
            };
            self.reached.lock().unwrap().push(place);
            let answer = match self.answers.get(host) {
                Some(to) => format!("HTTP/1.1 307 Git\r\nLocation: {to}\r\n"),
                None => "HTTP/1.1 200 OK\r\n".to_string(),
            };
            Ok(Some(Wire {
                buffers: LazyBuffers::new(4096, 4096),
                answer: format!("{answer}Content-Length: 0\r\nConnection: close\r\n\r\n"),
            }))
        }
    }

    #[derive(Debug)]
    struct Wire {
        buffers: LazyBuffers,
        answer: String,
    }

    impl Transport for Wire {
        fn buffers(&mut self) -> &mut dyn Buffers {
            &mut self.buffers
        }
        fn transmit_output(&mut self, _: usize, _: NextTimeout) -> Result<(), Error> {
            Ok(())
        }
        fn await_input(&mut self, _: NextTimeout) -> Result<bool, Error> {
            let answer = std::mem::take(&mut self.answer);
            self.buffers.input_append_buf()[..answer.len()].copy_from_slice(answer.as_bytes());
            self.buffers.input_appended(answer.len());
            Ok(!answer.is_empty())
        }
        fn is_open(&mut self) -> bool {
            false
        }
        fn is_tls(&self) -> bool {
            true
        }
    }

    fn rules(proxy: Option<&str>) -> Config {
        let proxy = proxy.map(|proxy| ureq::Proxy::new(proxy).unwrap());
        Config::builder()
            .https_only(true)
            .timeout_global(Some(Duration::from_secs(5)))
            .proxy(proxy)
            .build()
    }

    /// `own` yayın yerine sırayla sorulunca bağlanılan yerler.
    fn reached(
        own: &str,
        urls: &[&str],
        names: &[(&'static str, &[&'static str])],
        answers: &[(&'static str, &'static str)],
        proxy: Option<&str>,
    ) -> Vec<String> {
        let net = Net {
            reached: Arc::default(),
            answers: answers.iter().copied().collect(),
        };
        let names = names.iter().map(|(name, all)| (*name, all.to_vec()));
        let names = Names(Mutex::new(names.collect()));
        let agent = with(rules(proxy), own, names, net.clone()).unwrap();
        for url in urls {
            let _ = agent.get(*url).call();
        }
        let reached = net.reached.lock().unwrap().clone();
        reached
    }

    const EVIL: &str = "https://evil.example/v2/";

    #[test]
    fn a_redirect_does_not_lead_into_the_home_network() {
        for to in [
            "https://192.168.1.1/",
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://[::ffff:10.0.0.1]/",
            "https://router.example/",
        ] {
            let names = [
                ("evil.example", &["8.8.8.8"][..]),
                ("[::1]", &["::1"]),
                ("[::ffff:10.0.0.1]", &["::ffff:10.0.0.1"]),
                ("router.example", &["192.168.1.1"]),
            ];
            let went = reached(
                "evil.example",
                &[EVIL],
                &names,
                &[("evil.example", to)],
                None,
            );
            assert_eq!(went, ["evil.example 8.8.8.8"], "{to}");
        }
    }

    #[test]
    fn a_redirect_to_another_public_place_is_followed() {
        let names = [
            ("evil.example", &["8.8.8.8"][..]),
            ("cdn.example", &["192.168.1.1 1.1.1.1"]),
        ];
        let answers = [("evil.example", "https://cdn.example/")];
        let went = reached("evil.example", &[EVIL], &names, &answers, None);
        assert_eq!(went, ["evil.example 8.8.8.8", "cdn.example 1.1.1.1"]);
    }

    #[test]
    fn a_public_name_does_not_lead_into_the_home_network() {
        let names = [
            ("evil.example", &["8.8.8.8", "192.168.1.1"][..]),
            ("auth.example", &["10.0.0.1"]),
        ];
        let urls = [EVIL, "https://auth.example/token", EVIL];
        let went = reached("evil.example", &urls, &names, &[], None);
        assert_eq!(went, ["evil.example 8.8.8.8"]);
    }

    /// Önce ev adresi gösterip sonra dışarıdan yönlendiren yayın yeri.
    #[test]
    fn a_registry_cannot_pretend_to_be_at_home() {
        let net = Net {
            reached: Arc::default(),
            answers: HashMap::from([("evil.example", "https://192.168.1.9/")]),
        };
        // İlk soruda ev adresi göstermişti.
        let guarded = Guarded {
            own: "evil.example".into(),
            at_home: OnceLock::from(true),
            names: Names(Mutex::new(HashMap::from([(
                "evil.example",
                vec!["8.8.8.8"],
            )]))),
        };
        let agent = Agent::with_parts(rules(None), net.clone(), guarded);
        assert!(agent.get(EVIL).call().is_err());
        assert!(net.reached.lock().unwrap().is_empty());
    }

    #[test]
    fn a_registry_at_home_keeps_working() {
        let names = [
            ("registry.example", &["192.168.1.5"][..]),
            ("gitlab.example", &["192.168.1.6"]),
            ("localhost", &["127.0.0.1"]),
        ];
        let urls = ["https://registry.example:5050/v2/"];
        let answers = [("registry.example", "https://gitlab.example/")];
        let went = reached("registry.example:5050", &urls, &names, &answers, None);
        let both = ["registry.example 192.168.1.5", "gitlab.example 192.168.1.6"];
        assert_eq!(went, both);
        for (own, place) in [
            ("192.168.1.5:5000", "192.168.1.5 192.168.1.5"),
            ("localhost:5000", "localhost 127.0.0.1"),
        ] {
            let went = reached(own, &[&format!("https://{own}/v2/")], &names, &[], None);
            assert_eq!(went, [place]);
        }
    }

    /// Vekil sunucu varken adres görülmez; adı ev ağını gösteren yere gidilmez.
    #[test]
    fn a_proxy_does_not_open_the_way() {
        let proxy = Some("http://127.0.0.1:3128");
        let ask = |own, url: &str, to| reached(own, &[url], &[], &[(own, to)], proxy);
        let went = ask("evil.example", EVIL, "https://192.168.1.1/");
        assert_eq!(went, ["evil.example"]);
        let went = ask("evil.example", EVIL, "https://cdn.example/");
        assert_eq!(went, ["evil.example", "cdn.example"]);
        let went = ask("nas.local", "https://nas.local/v2/", "https://192.168.1.9/");
        assert_eq!(went, ["nas.local", "192.168.1.9"]);
    }

    /// Vekil sunucunun kendisi ev ağında ya da bu makinede olabilir.
    #[test]
    fn the_proxy_itself_may_be_at_home() {
        let config = rules(Some("http://127.0.0.1:3128"));
        let guarded = Guarded {
            own: "evil.example".into(),
            at_home: OnceLock::from(false),
            names: Names(Mutex::default()),
        };
        let waits = || NextTimeout {
            after: Duration::from_secs(1).into(),
            reason: ureq::Timeout::Resolve,
            ..NextTimeout::default()
        };
        let uri = config.proxy().unwrap().uri().clone();
        assert!(guarded.resolve(&uri, &config, waits()).is_ok());
        let uri = "https://127.0.0.1/".parse().unwrap();
        assert!(guarded.resolve(&uri, &config, waits()).is_err());
    }

    #[test]
    fn home_and_outside_addresses_are_told_apart() {
        for address in ["8.8.8.8", "100.128.0.1", "2606:4700::1", "64:ff9b::808:808"] {
            assert!(outside(address.parse().unwrap()), "{address}");
        }
        for address in [
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "127.0.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "198.18.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "::",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:192.168.1.1",
            "64:ff9b::a00:1",
        ] {
            assert!(!outside(address.parse().unwrap()), "{address}");
        }
    }
}
