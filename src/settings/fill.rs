//! İçerikteki `{ad}` yerlerinin doldurulması.

/// Metindeki yerlerin adları, sırayla. Docker'ın `{{.Names}}` yazımı yer
/// değildir.
pub fn places(text: &str) -> Vec<&str> {
    text.split('{').skip(1).filter_map(place_at).collect()
}

/// `{`'ten sonraki yazı bir yerin adıyla mı başlıyor?
fn place_at(after: &str) -> Option<&str> {
    let (name, _) = after.split_once('}')?;
    let plain = |letter: char| letter.is_ascii_lowercase() || letter == '_';
    (!name.is_empty() && name.chars().all(plain)).then_some(name)
}

/// Yerleri `value` ile doldurur; değeri olmayan yer varsa yoktur. Gelen
/// değerin içine bir daha bakılmaz.
pub fn fill(text: &str, value: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let mut parts = text.split('{');
    let mut filled = parts.next()?.to_string();
    for part in parts {
        match place_at(part) {
            Some(name) => {
                filled.push_str(&value(name)?);
                filled.push_str(&part[name.len() + 1..]);
            }
            None => {
                filled.push('{');
                filled.push_str(part);
            }
        }
    }
    Some(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_filled_once() {
        let value = |name: &str| match name {
            "user" => Some("ayse".to_string()),
            "place" => Some("/mnt/{user}".to_string()),
            _ => None,
        };
        let filled = |text| fill(text, &value);
        assert_eq!(filled("düz yazı").as_deref(), Some("düz yazı"));
        assert_eq!(filled("{user}@{user}").as_deref(), Some("ayse@ayse"));
        assert_eq!(
            filled("{place}/config").as_deref(),
            Some("/mnt/{user}/config")
        );
        assert_eq!(filled("sudo {yok}"), None);
        assert_eq!(
            filled("{{.Names}} {user}").as_deref(),
            Some("{{.Names}} ayse")
        );
        assert_eq!(filled("yarım {user").as_deref(), Some("yarım {user"));
        assert_eq!(filled("%{user}").as_deref(), Some("%ayse"));
    }

    #[test]
    fn places_are_listed() {
        assert_eq!(places("{ssh}{user}@{address}"), ["ssh", "user", "address"]);
        assert_eq!(places("{{.Names}}  {{.Ports}} {} {A}"), [""; 0]);
    }
}
