//! Sıfırdan dersler: hiç terminal kullanmamış birine.

use serde::Deserialize;

use super::Text;
use crate::machine::System;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lessons {
    #[serde(default)]
    lessons: Vec<Lesson>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    /// Bankadaki konu; ayrıntısı orada okunur. Windows'un derslerinin bankada
    /// karşılığı yoktur, oradaki konular Linux'u anlatır.
    pub topic: String,
    /// Bankada konusu olmayan dersin adı.
    #[serde(default)]
    pub name: Option<Text>,
    pub question: Text,
    /// Güvenli klasörde denenecek komut.
    #[serde(default)]
    pub practice: Option<String>,
    /// Yalnızca bu sistemlerin dersi; boşsa hepsinin.
    #[serde(default)]
    on: Vec<String>,
    /// Dersin bir şey anlatmadığı sistemler.
    #[serde(default)]
    without: Vec<String>,
    parts: Vec<Part>,
}

/// Dersin bir parçası: ara başlık, paragraf, komut ya da bir adın karşılığı.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    #[serde(default)]
    pub title: Option<Text>,
    /// Karşılığı yazılan ad: "/etc", "755".
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub run: Option<String>,
    #[serde(default)]
    pub text: Option<Text>,
    #[serde(default)]
    pub warn: bool,
    #[serde(default)]
    on: Vec<String>,
    #[serde(default)]
    without: Vec<String>,
}

impl Lessons {
    /// Bu sistemin dersleri, sırayla.
    pub fn on(&self, system: System) -> impl Iterator<Item = &Lesson> {
        let lessons = self.lessons.iter();
        lessons.filter(move |lesson| is_shown(&lesson.on, &lesson.without, system))
    }

    pub fn get(&self, topic: &str, system: System) -> Option<&Lesson> {
        self.on(system).find(|lesson| lesson.topic == topic)
    }
}

impl Lesson {
    /// Dersin bu sistemde görünen parçaları.
    pub fn parts(&self, system: System) -> impl Iterator<Item = &Part> {
        let parts = self.parts.iter();
        parts.filter(move |part| is_shown(&part.on, &part.without, system))
    }
}

/// `on` boşsa her sistemde, değilse yalnızca oradakilerde.
fn is_shown(on: &[String], without: &[String], system: System) -> bool {
    let named = |list: &[String]| list.iter().any(|id| id == system.id());
    (on.is_empty() || named(on)) && !named(without)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::loader::load_bank;
    use crate::content::{assert_plain, commands, lessons};
    use crate::machine::System;

    #[test]
    fn nine_lessons_start_with_the_terminal() {
        let bank = load_bank().unwrap();
        for system in [System::Debian, System::Fedora, System::Linux] {
            let topics: Vec<&str> = lessons().on(system).map(|l| l.topic.as_str()).collect();
            assert_eq!(topics.len(), 9, "{system:?}");
            assert_eq!(topics[0], "terminal-basics");
        }
        for lesson in &lessons().lessons {
            // Adı ya bankadaki konudan gelir ya da dersin kendisinde yazar.
            let is_topic = bank.concepts.iter().any(|c| c.id == lesson.topic);
            assert_eq!(is_topic, commands().topic(&lesson.topic).is_some());
            assert_eq!(is_topic, lesson.name.is_none(), "{}", lesson.topic);
            if let Some(name) = &lesson.name {
                assert_plain(&lesson.topic, name);
            }
            assert_plain(&lesson.topic, &lesson.question);
            if let Some(id) = &lesson.practice {
                let command = bank.commands.iter().find(|c| &c.id == id).unwrap();
                assert!(!command.practice.is_empty(), "alıştırması yok: {id}");
            }
        }
    }

    #[test]
    fn a_lesson_speaks_of_this_system() {
        let shown = |topic: &str, system| -> String {
            let lesson = lessons().get(topic, system).unwrap();
            let runs = lesson.parts(system).filter_map(|part| part.run.as_deref());
            runs.collect::<Vec<_>>().join("\n")
        };
        let topic = "package-managers";
        assert!(shown(topic, System::Debian).contains("sudo apt install"));
        assert!(!shown(topic, System::Debian).contains("dnf"));
        assert!(shown(topic, System::Fedora).contains("sudo dnf install"));
        assert!(!shown(topic, System::Fedora).contains("apt"));
        assert!(!shown(topic, System::Android).contains("sudo"));
        assert!(shown("systemd", System::Debian).contains("status ssh\n"));
        assert!(shown("systemd", System::Fedora).contains("status sshd\n"));
        // macOS'ta servisleri başka bir program yönetir.
        assert!(lessons().get("systemd", System::MacOs).is_none());
    }

    #[test]
    fn windows_has_lessons_of_its_own() {
        let ids = |system| -> Vec<&str> {
            let lessons = lessons().on(system);
            lessons.map(|lesson| lesson.topic.as_str()).collect()
        };
        let windows = ids(System::Windows);
        assert_eq!(windows.len(), 9);
        assert_eq!(windows[0], "windows-terminal");
        for system in System::ALL.into_iter().filter(|s| *s != System::Windows) {
            assert!(!ids(system).iter().any(|id| windows.contains(id)));
        }
        for lesson in lessons().on(System::Windows) {
            for part in lesson.parts(System::Windows) {
                let run = part.run.as_deref().unwrap_or_default();
                for word in ["sudo", "grep", "chmod", "/etc", " && "] {
                    assert!(!run.contains(word), "{}: {run}", lesson.topic);
                }
            }
        }
    }

    #[test]
    fn every_part_says_something_in_both_languages() {
        for lesson in &lessons().lessons {
            for system in System::ALL {
                let parts: Vec<&Part> = lesson.parts(system).collect();
                if lessons().get(&lesson.topic, system).is_some() {
                    assert!(parts.len() > 5, "{} {system:?}", lesson.topic);
                    let bare = |pair: &[&Part]| pair.iter().all(|part| part.title.is_some());
                    assert!(!parts.windows(2).any(bare), "altı boş başlık");
                    assert!(parts.last().unwrap().title.is_none(), "altı boş başlık");
                }
            }
            for part in &lesson.parts {
                let what = format!("{}: {part:?}", lesson.topic);
                let words = part.title.as_ref().or(part.text.as_ref());
                let words = words.unwrap_or_else(|| panic!("boş parça: {what}"));
                assert!(words.tr.is_some() && words.en.is_some(), "{what}");
                assert!(part.title.is_none() || part.text.is_none(), "{what}");
                assert!(part.run.is_none() || part.name.is_none(), "{what}");
                for language in ["tr", "en"] {
                    let text = words.pick(language);
                    assert_eq!(text.matches('`').count() % 2, 0, "{what}");
                    // Cümle noktayla biter; sonda duran adres tek istisnadır.
                    let ends = text.ends_with(['.', '?', '0']);
                    assert!(part.title.is_some() || ends, "{what}");
                    assert!(part.title.is_none() || !text.ends_with('.'), "{what}");
                }
                for system in part.on.iter().chain(&part.without) {
                    assert!(System::parse(system).is_some(), "{what}");
                }
            }
        }
    }
}
