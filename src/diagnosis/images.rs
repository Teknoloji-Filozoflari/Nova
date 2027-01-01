//! Çalışan Docker uygulamaları: hangisinin yenisi çıktı?

use crate::store::registry::Fresh;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub name: String,
    pub image: String,
    /// `compose` dosyasının klasörü; elle açılan kabın yoktur.
    pub folder: Option<String>,
    pub news: News,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum News {
    Asked(Fresh),
    /// Yenisi inmiş ama kap eskisiyle çalışıyor.
    Waiting,
    /// Belli bir imaja sabitlenmiş; kendiliğinden eskimez.
    Fixed,
}

/// `docker ps` ("ad|imaj|klasör") ve imajların yayın yerindeki durumu.
pub fn read(containers: &str, images: &str) -> Vec<Container> {
    let images: Vec<(&str, Fresh)> = images
        .lines()
        .filter_map(|line| {
            let (name, fresh) = line.trim().split_once("  ")?;
            Some((name, Fresh::read(fresh)?))
        })
        .collect();
    let mut found: Vec<Container> = containers
        .lines()
        .filter_map(|line| {
            let mut parts = line.trim().split('|');
            let (name, image) = (parts.next()?, parts.next()?);
            let folder = parts.next().filter(|folder| !folder.is_empty());
            Some(Container {
                name: name.into(),
                image: image.into(),
                folder: folder.map(str::to_string),
                news: news(image, folder.is_some(), &images),
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn news(image: &str, composed: bool, images: &[(&str, Fresh)]) -> News {
    if image.contains('@') {
        return News::Fixed;
    }
    // "nginx" ile "nginx:latest" aynıdır.
    let (_, last) = image.rsplit_once('/').unwrap_or(("", image));
    let whole = match last.contains(':') {
        true => image.to_string(),
        false => format!("{image}:latest"),
    };
    let known = images.iter().find(|(name, _)| *name == whole);
    if let Some((_, fresh)) = known {
        return News::Asked(fresh.clone());
    }
    // Adı yeni imaja geçmiş olanın yalnızca numarası kalır.
    let number = image.strip_prefix("sha256:").unwrap_or(image);
    let bare = number.len() >= 12 && number.chars().all(|c| c.is_ascii_hexdigit());
    match bare && composed {
        true => News::Waiting,
        false => News::Asked(Fresh::Unknown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containers_meet_their_images() {
        let containers = "web|nginx|\n\
            db|postgres:16.3|/srv/app\n\
            old|4f06b3e7ac5d|/srv/old\n\
            mine|4f06b3e7ac5d|\n\
            fixed|redis@sha256:aa|\n\
            api|ghcr.io/a/api:1.2|/srv/app\n";
        let images = "nginx:latest  newer image available\n\
            postgres:16.3  newer version available: 16.9\n\
            ghcr.io/a/api:1.2  up to date\n\
            unused:1  newer image available";
        let found: Vec<(String, News)> = read(containers, images)
            .into_iter()
            .map(|container| (container.name, container.news))
            .collect();
        let wanted = [
            ("api", News::Asked(Fresh::Same)),
            ("db", News::Asked(Fresh::Version("16.9".into()))),
            ("fixed", News::Fixed),
            ("mine", News::Asked(Fresh::Unknown)),
            ("old", News::Waiting),
            ("web", News::Asked(Fresh::Newer)),
        ];
        assert_eq!(found, wanted.map(|(name, news)| (name.to_string(), news)));
        assert_eq!(read("", images), []);
        let db = &read(containers, images)[1];
        assert_eq!(db.folder.as_deref(), Some("/srv/app"));
    }
}
