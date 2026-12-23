//! Komut sayfalarının sade metinleri, grupları ve dersleri.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::Text;
use crate::machine::System;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandText {
    #[serde(default)]
    commands: BTreeMap<String, Text>,
    #[serde(default)]
    groups: Vec<Group>,
    #[serde(default)]
    jobs: BTreeMap<String, Text>,
    #[serde(default)]
    job_groups: Vec<JobGroup>,
    #[serde(default)]
    lessons: Vec<Lesson>,
    #[serde(default)]
    common_unix: Vec<Common>,
    #[serde(default)]
    common_windows: Vec<Common>,
}

/// Komutların bir türü; `first` en çok gereken komutlardır, sırayla.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub id: String,
    pub title: Text,
    pub first: Vec<String>,
}

/// "Ne yapmak istiyorsun?" sayfasının bir bölümü.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobGroup {
    pub title: Text,
    /// İşlerin bankadaki kategorileri.
    pub categories: Vec<String>,
}

/// Sırayla okunan bir ders; metni bankadaki konudur.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    pub topic: String,
    pub question: Text,
}

/// Komut sayfasının başında duran sık iş.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Common {
    pub title: Text,
    pub command: String,
}

impl CommandText {
    /// Komut ne işe yarar, tek cümle.
    pub fn command(&self, id: &str) -> Option<&Text> {
        self.commands.get(id)
    }

    /// Komut türleri, sayfadaki sırayla.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Bankadaki işin sade adı.
    pub fn job(&self, task_id: &str) -> Option<&Text> {
        self.jobs.get(task_id)
    }

    pub fn job_groups(&self) -> &[JobGroup] {
        &self.job_groups
    }

    /// Sıfırdan dersler, sırayla.
    pub fn lessons(&self) -> &[Lesson] {
        &self.lessons
    }

    /// O sistemde en sık yapılan işler.
    pub fn common(&self, system: System) -> &[Common] {
        match system {
            System::Windows => &self.common_windows,
            _ => &self.common_unix,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::loader::load_bank;
    use crate::content::{assert_plain, commands};

    #[test]
    fn every_command_text_belongs_to_a_bank_entry() {
        let bank = load_bank().unwrap();
        assert!(commands().commands.len() > 250);
        for (id, text) in &commands().commands {
            assert!(
                bank.commands.iter().any(|c| &c.id == id),
                "bankada yok: {id}"
            );
            assert_plain(id, text);
        }
    }

    #[test]
    fn every_bank_category_has_exactly_one_group() {
        let bank = load_bank().unwrap();
        for command in &bank.commands {
            let found = commands()
                .groups()
                .iter()
                .filter(|g| g.id == command.category)
                .count();
            assert_eq!(found, 1, "{}: {}", command.id, command.category);
        }
        for group in commands().groups() {
            assert_plain(&group.id, &group.title);
            for id in &group.first {
                let command = bank.commands.iter().find(|c| &c.id == id);
                assert_eq!(
                    command.map(|c| c.category.as_str()),
                    Some(group.id.as_str()),
                    "{id}"
                );
            }
        }
    }

    #[test]
    fn jobs_are_named_and_grouped() {
        let bank = load_bank().unwrap();
        for (id, text) in &commands().jobs {
            assert!(bank.tasks.iter().any(|t| &t.id == id), "bankada yok: {id}");
            assert_plain(id, text);
        }
        for task in &bank.tasks {
            // Güvenlik kontrolünün adımları kendi sayfasındadır.
            if task.id.starts_with("security-check-") {
                continue;
            }
            let found = commands()
                .job_groups()
                .iter()
                .filter(|g| g.categories.contains(&task.category))
                .count();
            assert_eq!(found, 1, "{}: {}", task.id, task.category);
        }
    }

    #[test]
    fn nine_lessons_start_with_the_terminal() {
        let bank = load_bank().unwrap();
        assert_eq!(commands().lessons().len(), 9);
        assert_eq!(commands().lessons()[0].topic, "terminal-basics");
        for lesson in commands().lessons() {
            assert!(bank.concepts.iter().any(|c| c.id == lesson.topic));
            assert_plain(&lesson.topic, &lesson.question);
        }
    }

    #[test]
    fn common_jobs_use_commands_of_that_system() {
        let bank = load_bank().unwrap();
        for (system, first) in [
            (System::Debian, "find"),
            (System::MacOs, "find"),
            (System::Windows, "get-childitem"),
        ] {
            let common = commands().common(system);
            assert_eq!(common.len(), 5);
            assert_eq!(common[0].command, first);
            for job in common {
                assert_plain(&job.command, &job.title);
                let command = bank.commands.iter().find(|c| c.id == job.command);
                assert!(command
                    .unwrap()
                    .platforms
                    .iter()
                    .any(|os| os == system.bank_os()));
            }
        }
    }
}
