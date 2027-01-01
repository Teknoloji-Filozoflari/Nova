//! Docker imajlarının yayın yerine sorulması: aynı etiketin ya da sürümün
//! yenisi çıkmış mı?
//!
//! Hiçbir şey indirilmez ve hesap kullanılmaz; yalnızca imajın özeti ve
//! sürümlerinin adları okunur. İzin isteyen yerler "bilinmiyor" kalır.

use std::collections::hash_map::{Entry, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use super::guard::{self, public_name};
use super::net::{require_https, rules, MAX_TEXT_BYTES};

/// Tek yanıtın beklendiği süre.
const PATIENCE: Duration = Duration::from_secs(10);
/// Aynı anda sorulan imajlar.
const AT_ONCE: usize = 6;
/// Sürüm adları bundan çok sayfadaysa gerisine bakılmaz.
const PAGES: usize = 12;
const KINDS: &str = "application/vnd.oci.image.index.v1+json, \
    application/vnd.docker.distribution.manifest.list.v2+json, \
    application/vnd.oci.image.manifest.v1+json, \
    application/vnd.docker.distribution.manifest.v2+json";

/// Yayın yerinin dediği.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fresh {
    /// Eldeki en yenisi.
    Same,
    /// Aynı adla yenisi yayınlandı.
    Newer,
    /// Daha büyük numaralı sürüm.
    Version(String),
    /// Yayın yeri yanıt vermedi ya da izin istiyor.
    Unknown,
    /// Yayınlanmamış: bu makinede yapılmış.
    Local,
}

impl Fresh {
    /// Çıktıya yazılan hâli; [`Fresh::read`] geri okur.
    fn written(&self) -> String {
        match self {
            Self::Same => "up to date".into(),
            Self::Newer => "newer image available".into(),
            Self::Version(tag) => format!("newer version available: {tag}"),
            Self::Unknown => "could not check".into(),
            Self::Local => "not from a registry".into(),
        }
    }

    pub fn read(text: &str) -> Option<Self> {
        if let Some(tag) = text.strip_prefix("newer version available: ") {
            return Some(Self::Version(tag.into()));
        }
        let all = [Self::Same, Self::Newer, Self::Unknown, Self::Local];
        all.into_iter().find(|fresh| fresh.written() == text)
    }
}

/// Bir istek; `token` verilmişse izinle sorulur.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Call {
    /// İmajın yayın yeri; nerelere gidilebileceğini o belirler.
    host: String,
    url: String,
    query: Vec<(&'static str, String)>,
    token: Option<String>,
    /// Yalnızca başlıklar istenir.
    head: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Reply {
    status: u16,
    /// `docker-content-digest`
    digest: Option<String>,
    /// `www-authenticate`
    asks: Option<String>,
    /// `link`
    link: Option<String>,
    body: String,
}

type Fetch<'a> = dyn Fn(&Call) -> Option<Reply> + Sync + 'a;

/// `docker image ls --digests` satırları ("nginx:latest sha256:…") için yayın
/// yerlerine sorar, her imajın sonucunu bir satırda verir.
pub fn ask(images: &[String], on_line: &mut dyn FnMut(&str), stop: &AtomicBool) {
    let mut agents = HashMap::new();
    for line in images {
        let Some((host, ..)) = line
            .trim()
            .split_once(' ')
            .and_then(|(name, _)| parts(name))
        else {
            continue;
        };
        if let Entry::Vacant(free) = agents.entry(host) {
            let agent = guard::agent(rules(PATIENCE), free.key());
            free.insert(agent);
        }
    }
    let fetch = |call: &Call| fetch(agents.get(&call.host)?.as_ref()?, call);
    ask_with(images, &fetch, on_line, stop);
}

fn ask_with(images: &[String], fetch: &Fetch, on_line: &mut dyn FnMut(&str), stop: &AtomicBool) {
    // Etiketi kalmamış imajın adı yoktur, sorulacak bir şeyi de.
    let images: Vec<(&str, &str)> = images
        .iter()
        .filter_map(|line| line.trim().split_once(' '))
        .filter(|(name, _)| !name.contains("<none>"))
        .collect();
    let next = AtomicUsize::new(0);
    let found = Mutex::new(vec![None; images.len()]);
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE.min(images.len()) {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some((name, digest)) = images.get(at) else {
                    return;
                };
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let fresh = fresh(name, digest.trim(), fetch);
                if let Ok(mut found) = found.lock() {
                    found[at] = Some(fresh);
                }
            });
        }
    });
    let found = found.into_inner().unwrap_or_default();
    for ((name, _), fresh) in images.iter().zip(found) {
        if let Some(fresh) = fresh {
            on_line(&format!("{name}  {}", fresh.written()));
        }
    }
}

/// İmajın yayın yeri, deposu ve etiketi.
fn parts(name: &str) -> Option<(String, String, &str)> {
    let (repo, tag) = name
        .rsplit_once(':')
        .filter(|(_, tag)| !tag.contains('/'))?;
    let (host, path) = match repo.split_once('/') {
        Some((host, path)) if host.contains(['.', ':']) || host == "localhost" => (host, path),
        _ => ("docker.io", repo),
    };
    if host != "docker.io" {
        return Some((host.into(), path.into(), tag));
    }
    let whole = if path.contains('/') { "" } else { "library/" };
    let host = "registry-1.docker.io".into();
    Some((host, format!("{whole}{path}"), tag))
}

fn fresh(name: &str, digest: &str, fetch: &Fetch) -> Fresh {
    if digest == "<none>" {
        return Fresh::Local;
    }
    compare(name, digest, fetch).unwrap_or(Fresh::Unknown)
}

fn compare(name: &str, digest: &str, fetch: &Fetch) -> Option<Fresh> {
    let (host, repo, tag) = parts(name)?;
    let mut call = Call {
        host: host.clone(),
        url: format!("https://{host}/v2/{repo}/manifests/{tag}"),
        query: Vec::new(),
        token: None,
        head: true,
    };
    let mut reply = fetch(&call)?;
    if reply.status == 401 {
        call.token = Some(token(reply.asks.as_deref()?, &host, fetch)?);
        reply = fetch(&call)?;
    }
    if reply.status != 200 {
        return None;
    }
    let published = reply.digest?;
    if Version::read(tag).is_some() {
        let tags = tags(&host, &repo, call.token, fetch);
        if let Some(newest) = newest(tag, &tags) {
            return Some(Fresh::Version(newest));
        }
    }
    Some(match published == digest {
        true => Fresh::Same,
        false => Fresh::Newer,
    })
}

/// Herkese verilen okuma izni: `Bearer realm="…",service="…",scope="…"`.
fn token(asks: &str, host: &str, fetch: &Fetch) -> Option<String> {
    let asks = asks.strip_prefix("Bearer ")?;
    let value = |key: &str| {
        let (_, rest) = asks.split_once(&format!("{key}=\""))?;
        Some(rest.split_once('"')?.0.to_string())
    };
    let keys = ["service", "scope"];
    let realm = value("realm")?;
    let own = format!("https://{host}/");
    if !realm.starts_with(&own) && !public(&realm) {
        return None;
    }
    let reply = fetch(&Call {
        host: host.into(),
        url: realm,
        query: keys
            .iter()
            .filter_map(|key| Some((*key, value(key)?)))
            .collect(),
        token: None,
        head: false,
    })?;
    let body: serde_json::Value = serde_json::from_str(&reply.body).ok()?;
    let token = body.get("token").or_else(|| body.get("access_token"))?;
    token.as_str().map(str::to_string)
}

/// İzin yerini yayın yeri söyler; ev ağındaki bir cihaza ya da bu makineye
/// göndermesine uyulmaz. Yayın yerinin kendisi bunun dışındadır.
fn public(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let place = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (name, door) = place.split_once(':').unwrap_or((place, "443"));
    // "ad:443@10.0.0.1" aslında 10.0.0.1'e gider; kapı yalnızca sayı olabilir.
    if !door.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    public_name(name)
}

/// Yayınlanmış sürümlerin adları; okunabildiği kadarı.
fn tags(host: &str, repo: &str, token: Option<String>, fetch: &Fetch) -> Vec<String> {
    let mut call = Call {
        host: host.into(),
        url: format!("https://{host}/v2/{repo}/tags/list"),
        query: vec![("n", "1000".into())],
        token,
        head: false,
    };
    let mut tags = Vec::new();
    for _ in 0..PAGES {
        let Some(reply) = fetch(&call).filter(|reply| reply.status == 200) else {
            break;
        };
        let body: serde_json::Value = serde_json::from_str(&reply.body).unwrap_or_default();
        let found = body["tags"].as_array().into_iter().flatten();
        tags.extend(found.filter_map(|tag| tag.as_str().map(str::to_string)));
        // </v2/depo/tags/list?last=1.2&n=1000>; rel="next"
        let next = reply.link.as_deref().unwrap_or_default();
        let next = next
            .split_once('<')
            .and_then(|(_, rest)| rest.split_once('>'));
        // Başka bir yere gönderen bağ izlenmez.
        let Some((next, _)) = next.filter(|(next, _)| next.starts_with("/v2/")) else {
            break;
        };
        call.url = format!("https://{host}{next}");
        call.query.clear();
    }
    tags
}

/// "v2.10.1-alpine": numaraları ve çevresi. Tek numara ("16") sürüm değil,
/// yenilenen bir addır.
#[derive(Debug, PartialEq, Eq)]
struct Version<'a> {
    before: &'a str,
    numbers: Vec<u64>,
    after: &'a str,
}

impl<'a> Version<'a> {
    fn read(tag: &'a str) -> Option<Self> {
        let before = if tag.starts_with('v') { "v" } else { "" };
        let rest = &tag[before.len()..];
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.');
        let (numbers, after) = rest.split_at(end.unwrap_or(rest.len()));
        let numbers: Option<Vec<u64>> = numbers
            .split('.')
            .map(|number| number.parse().ok())
            .collect();
        let numbers = numbers.filter(|numbers| numbers.len() > 1)?;
        Some(Self {
            before,
            numbers,
            after,
        })
    }

    /// "20240101" gibi tarihler sürüm numarasıyla yarışmaz.
    fn dated(&self) -> bool {
        self.numbers.iter().any(|number| *number > 99_999)
    }

    fn like(&self, other: &Self) -> bool {
        (self.before, self.after, self.numbers.len(), self.dated())
            == (
                other.before,
                other.after,
                other.numbers.len(),
                other.dated(),
            )
    }
}

/// Aynı biçimdeki etiketlerin en büyüğü; eldekinden büyükse.
fn newest(tag: &str, tags: &[String]) -> Option<String> {
    let mine = Version::read(tag)?;
    tags.iter()
        .filter_map(|tag| Some((Version::read(tag)?, tag)))
        .filter(|(version, _)| version.like(&mine) && version.numbers > mine.numbers)
        .max_by(|(a, _), (b, _)| a.numbers.cmp(&b.numbers))
        .map(|(_, tag)| tag.clone())
}

fn fetch(agent: &ureq::Agent, call: &Call) -> Option<Reply> {
    require_https(&call.url).ok()?;
    let mut request = match call.head {
        true => agent.head(&call.url),
        false => agent.get(&call.url),
    };
    for (key, value) in &call.query {
        request = request.query(key, value);
    }
    if call.head {
        request = request.header("Accept", KINDS);
    }
    if let Some(token) = &call.token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let request = request.config().http_status_as_error(false).build();
    let mut response = request.call().ok()?;
    let header = |name: &str| {
        let value = response.headers().get(name)?;
        value.to_str().ok().map(str::to_string)
    };
    let (digest, asks) = (header("docker-content-digest"), header("www-authenticate"));
    let link = header("link");
    let status = response.status().as_u16();
    let body = match call.head {
        true => String::new(),
        false => {
            let body = response.body_mut().with_config().limit(MAX_TEXT_BYTES);
            body.read_to_string().ok()?
        }
    };
    Some(Reply {
        status,
        digest,
        asks,
        link,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASKS: &str = "Bearer realm=\"https://auth.docker.io/token\",\
        service=\"registry.docker.io\",scope=\"repository:library/nginx:pull\"";

    fn reply(body: &str) -> Option<Reply> {
        Some(Reply {
            status: 200,
            body: body.into(),
            ..Reply::default()
        })
    }

    /// Docker Hub gibi: önce izin ister, sonra özeti ve sürümleri verir.
    fn hub(call: &Call) -> Option<Reply> {
        if call.url == "https://auth.docker.io/token" {
            assert_eq!(call.query.len(), 2);
            return reply(r#"{"token":"abc"}"#);
        }
        if call.token.as_deref() != Some("abc") {
            return Some(Reply {
                status: 401,
                asks: Some(ASKS.into()),
                ..Reply::default()
            });
        }
        if call.head {
            let gone = call.url.contains("private");
            return Some(Reply {
                status: if gone { 404 } else { 200 },
                digest: Some("sha256:new".into()),
                ..Reply::default()
            });
        }
        if call.url.ends_with("last=a") {
            return reply(r#"{"tags":["1.29.1","2.0.0-alpine","1.30.0-rc1","nightly"]}"#);
        }
        Some(Reply {
            link: Some("</v2/library/nginx/tags/list?last=a>; rel=\"next\"".into()),
            ..reply(r#"{"tags":["1.9.0","1.27.0","1.28","20260101.1.1"]}"#)?
        })
    }

    fn asked(images: &[&str]) -> Vec<String> {
        let images: Vec<String> = images.iter().map(|image| image.to_string()).collect();
        let mut lines = Vec::new();
        let mut on_line = |line: &str| lines.push(line.to_string());
        ask_with(&images, &hub, &mut on_line, &AtomicBool::new(false));
        lines
    }

    #[test]
    fn every_image_is_compared_with_what_is_published() {
        let lines = asked(&[
            "nginx:latest sha256:old",
            "redis:latest sha256:new",
            "nginx:1.27.0 sha256:new",
            "nginx:1.29.1 sha256:old",
            "me/private:latest sha256:old",
            "myapp:latest <none>",
            "nginx:<none> sha256:old",
        ]);
        assert_eq!(
            lines,
            [
                "nginx:latest  newer image available",
                "redis:latest  up to date",
                "nginx:1.27.0  newer version available: 1.29.1",
                "nginx:1.29.1  newer image available",
                "me/private:latest  could not check",
                "myapp:latest  not from a registry",
            ]
        );
        for line in lines {
            let (_, text) = line.split_once("  ").unwrap();
            assert_eq!(Fresh::read(text).unwrap().written(), text);
        }
        assert_eq!(Fresh::read("nginx"), None);
    }

    #[test]
    fn a_registry_cannot_send_the_question_into_the_home_network() {
        for url in [
            "https://auth.docker.io/token",
            "https://ghcr.io/token",
            "https://gitlab.example.com:5050/jwt/auth",
        ] {
            assert!(public(url), "{url}");
        }
        for url in [
            "http://auth.docker.io/token",
            "https://192.168.1.1/token",
            "https://127.1/",
            "https://0x7f.0x1/",
            "https://[::1]/token",
            "https://localhost/token",
            "https://router/token",
            "https://nas.local/token",
            "https://db.localhost./token",
            "https://auth.docker.io@10.0.0.1/token",
            "https://auth.docker.io:443@10.0.0.1/token",
            "https://auth.docker.io:443\\@10.0.0.1/token",
        ] {
            assert!(!public(url), "{url}");
        }
        let asked = Mutex::new(Vec::new());
        let sends = |call: &Call| {
            asked.lock().unwrap().push(call.url.clone());
            Some(Reply {
                status: 401,
                asks: Some("Bearer realm=\"https://10.0.0.1/token\"".into()),
                ..Reply::default()
            })
        };
        assert_eq!(fresh("me/app:1.0", "sha256:old", &sends), Fresh::Unknown);
        assert_eq!(asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_stopped_question_says_nothing() {
        let mut lines = 0;
        let images = ["nginx:latest sha256:old".to_string()];
        ask_with(&images, &hub, &mut |_| lines += 1, &AtomicBool::new(true));
        assert_eq!(lines, 0);
    }

    #[test]
    fn an_image_says_where_it_was_published() {
        let place = |name| parts(name).map(|(host, repo, tag)| format!("{host} {repo} {tag}"));
        for (name, wanted) in [
            ("nginx:latest", "registry-1.docker.io library/nginx latest"),
            ("me/app:1", "registry-1.docker.io me/app 1"),
            ("docker.io/me/app:1", "registry-1.docker.io me/app 1"),
            ("ghcr.io/a/b/c:v1", "ghcr.io a/b/c v1"),
            ("localhost:5000/app:1", "localhost:5000 app 1"),
        ] {
            assert_eq!(place(name).as_deref(), Some(wanted));
        }
        assert_eq!(place("localhost:5000/app"), None);
    }

    #[test]
    fn only_alike_versions_compete() {
        let tags = |tags: &[&str]| tags.iter().map(|tag| tag.to_string()).collect::<Vec<_>>();
        let all = tags(&[
            "v1.10.0",
            "1.11.0",
            "v1.9.9",
            "v2",
            "v1.10.0-beta",
            "v20260101.1.1",
        ]);
        assert_eq!(newest("v1.9.0", &all).as_deref(), Some("v1.10.0"));
        assert_eq!(newest("v1.10.0", &all), None);
        assert_eq!(newest("latest", &all), None);
        assert_eq!(newest("2", &all), None);
        let all = tags(&["16.4-alpine", "17.1", "16.4-alpine3.20"]);
        assert_eq!(newest("16.3-alpine", &all).as_deref(), Some("16.4-alpine"));
    }

    /// Ağ yoksa ya da adres şifresizse sonuç "bilinmiyor"dur.
    #[test]
    fn silence_is_not_up_to_date() {
        let mut lines = Vec::new();
        let images = ["nginx:latest sha256:old".to_string()];
        let mut on_line = |line: &str| lines.push(line.to_string());
        ask_with(&images, &|_| None, &mut on_line, &AtomicBool::new(false));
        assert_eq!(lines, ["nginx:latest  could not check"]);
        let call = Call {
            host: "example.org".into(),
            url: "http://example.org/v2/".into(),
            query: Vec::new(),
            token: None,
            head: true,
        };
        let agent = guard::agent(rules(PATIENCE), "example.org").unwrap();
        assert_eq!(fetch(&agent, &call), None);
    }
}
