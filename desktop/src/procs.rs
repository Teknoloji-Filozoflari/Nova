//! Bir programın altında çalışan süreçler (`/proc`).
//!
//! Kapatma onayı için: kabukta ya da Nova'da süren bir iş var mı? `/proc`
//! okunamazsa liste boş döner ve onay sorulmaz.

/// `parent`'ın yaşayan doğrudan alt süreçlerinin adları.
pub fn children(parent: u32) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.parse::<u32>().is_ok())
        })
        .filter_map(|e| std::fs::read(e.path().join("stat")).ok())
        .filter_map(|stat| live_child(&String::from_utf8_lossy(&stat), parent))
        .collect()
}

/// `/proc/<pid>/stat` satırı `parent`'ın yaşayan bir çocuğuysa adı.
///
/// Biçim `pid (ad) durum üst-pid …`; ad boşluk ve parantez içerebilir. Zombi
/// (`Z`) bitmiş ama toplanmamış süreçtir, Nova bunları bırakır; iş sayılmaz.
fn live_child(stat: &str, parent: u32) -> Option<String> {
    let (head, tail) = stat.rsplit_once(')')?;
    let mut fields = tail.split_ascii_whitespace();
    let state = fields.next()?;
    let is_child = fields.next()?.parse() == Ok(parent);
    (is_child && !matches!(state, "Z" | "X"))
        .then(|| head.split_once('(').map(|(_, name)| name.to_string()))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_lines_are_parsed() {
        assert_eq!(live_child("12 (vim) S 7 12 7", 7), Some("vim".into()));
        assert_eq!(live_child("12 (vim) S 77 12 7", 7), None);
        assert_eq!(live_child("12 (nova-desktop) Z 7 12 7", 7), None);
        assert_eq!(live_child("12 (a) b (c) R 7 1", 7), Some("a) b (c".into()));
        assert_eq!(live_child("bozuk", 7), None);
    }

    #[test]
    fn a_running_child_is_listed_until_it_ends() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let me = std::process::id();
        assert!(children(child.id()).is_empty());
        assert!(children(me).contains(&"sleep".to_string()));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!children(me).contains(&"sleep".to_string()));
    }
}
