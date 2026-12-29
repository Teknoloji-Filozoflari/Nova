//! Komut sayfalarının sade metinleri, grupları ve hangi komutun hangi
//! sistemde listelendiği.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::Text;
use crate::commands::bank::CommandExample;
use crate::commands::CommandEntry;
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
    job_examples: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    examples: BTreeMap<String, Text>,
    #[serde(default)]
    explanations: BTreeMap<String, Text>,
    #[serde(default)]
    without_examples: Vec<HiddenExamples>,
    #[serde(default)]
    more: Vec<More>,
    #[serde(default)]
    common_unix: Vec<Common>,
    #[serde(default)]
    common_windows: Vec<Common>,
    #[serde(default)]
    only: Vec<Rule>,
    #[serde(default)]
    without: Vec<Rule>,
    #[serde(default)]
    topic_groups: Vec<TopicGroup>,
    #[serde(default)]
    topics: BTreeMap<String, Named>,
    #[serde(default)]
    lists: BTreeMap<String, Named>,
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

/// Bazı sistemlere özel komutlar.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    systems: Vec<String>,
    commands: Vec<String>,
}

/// Bazı sistemlerde işe yaramayan örnekler.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct HiddenExamples {
    systems: Vec<String>,
    /// Örneklerin komutları.
    examples: Vec<String>,
}

/// Bankada bulunmayan örnek.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct More {
    /// Komutun kimliği.
    of: String,
    /// Boşsa komutun listelendiği her sistem.
    #[serde(default)]
    systems: Vec<String>,
    example: CommandExample,
}

/// Konular sayfasının bir bölümü.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicGroup {
    pub title: Text,
    pub topics: Vec<String>,
}

/// Bankadaki bir konunun ya da listenin sade adı ve tek satırlık karşılığı.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Named {
    pub name: Text,
    pub note: Text,
    /// Bankada dağıtımı yazsa da her Linux'ta işe yarayan liste.
    #[serde(default)]
    pub any: bool,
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

    /// Örnek, işin adının söylediğini yapanlardan mı?
    pub fn is_job_example(&self, task: &str, command: &str) -> bool {
        let examples = self.job_examples.get(task);
        examples.is_some_and(|examples| examples.iter().any(|example| example == command))
    }

    pub fn job_groups(&self) -> &[JobGroup] {
        &self.job_groups
    }

    /// Örneğin sade adı; bankadaki zaten açıksa yoktur.
    pub fn example(&self, command: &str) -> Option<&Text> {
        self.examples.get(command)
    }

    /// Örneğin sade açıklaması; bankadaki yeterince açıksa yoktur.
    pub fn explanation(&self, command: &str) -> Option<&Text> {
        self.explanations.get(command)
    }

    /// Örnek bu sistemde işe yarar mı?
    pub fn works(&self, example: &str, system: System) -> bool {
        let mut hidden = self.without_examples.iter();
        !hidden.any(|rule| {
            rule.systems.iter().any(|id| id == system.id())
                && rule.examples.iter().any(|command| command == example)
        })
    }

    /// Bankada olmayan örnekler.
    pub fn more<'a>(
        &'a self,
        id: &'a str,
        system: System,
    ) -> impl Iterator<Item = &'a CommandExample> {
        let here = move |more: &&More| {
            let mut systems = more.systems.iter();
            more.systems.is_empty() || systems.any(|id| id == system.id())
        };
        let own = self.more.iter().filter(move |more| more.of == id);
        own.filter(here).map(|more| &more.example)
    }

    /// Komut bu sistemin listelerinde yer alır mı?
    pub fn fits(&self, command: &CommandEntry, system: System) -> bool {
        if !command.platforms.iter().any(|os| os == system.bank_os()) {
            return false;
        }
        let named = |rule: &&Rule| rule.commands.contains(&command.id);
        let here = |rule: &Rule| rule.systems.iter().any(|id| id == system.id());
        if self.without.iter().filter(named).any(here) {
            return false;
        }
        match system {
            // Tanınmayan dağıtımda hangisinin işe yaradığı bilinmez.
            System::Linux => return true,
            // Yönetici izni yoktur.
            System::Android if command.requires_elevated => return false,
            _ => {}
        }
        let mut only = self.only.iter().filter(named).peekable();
        only.peek().is_none() || only.any(here)
    }

    pub fn topic_groups(&self) -> &[TopicGroup] {
        &self.topic_groups
    }

    pub fn topic(&self, id: &str) -> Option<&Named> {
        self.topics.get(id)
    }

    /// Bankadaki profilin sade adı.
    pub fn list(&self, id: &str) -> Option<&Named> {
        self.lists.get(id)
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
    fn every_command_is_explained_in_plain_words() {
        let bank = load_bank().unwrap();
        let missing: Vec<&str> = bank
            .commands
            .iter()
            .map(|command| command.id.as_str())
            .filter(|id| !commands().commands.contains_key(*id))
            .collect();
        assert!(
            missing.is_empty(),
            "{} komutun assets/content/commands.toml içinde metni yok: {missing:?}",
            missing.len()
        );
    }

    #[test]
    fn every_command_text_belongs_to_a_bank_entry() {
        let bank = load_bank().unwrap();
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
    fn job_examples_are_in_the_bank() {
        let bank = load_bank().unwrap();
        for (id, examples) in &commands().job_examples {
            let task = bank.tasks.iter().find(|task| &task.id == id).unwrap();
            for command in examples {
                let mut known = task.implementations.iter().flat_map(|way| &way.examples);
                assert!(known.any(|e| &e.command == command), "{id}: {command}");
            }
        }
    }

    /// Bankadaki örnekler: komutların, işlerin ve konuların.
    fn bank_examples() -> Vec<String> {
        let bank = load_bank().unwrap();
        let commands = bank.commands.iter().flat_map(|c| &c.examples);
        let topics = bank.concepts.iter().flat_map(|c| &c.graded_examples);
        let ways = bank.tasks.iter().flat_map(|task| &task.implementations);
        let jobs = ways.flat_map(|way| &way.examples);
        let known = commands.chain(topics).map(|e| e.command.clone());
        known.chain(jobs.map(|e| e.command.clone())).collect()
    }

    #[test]
    fn example_names_and_explanations_belong_to_the_bank() {
        let known = bank_examples();
        let ours = commands();
        assert!(ours.examples.len() > 50);
        for (command, text) in &ours.examples {
            assert!(known.contains(command), "bankada yok: {command}");
            assert_plain(command, text);
        }
        for (command, text) in &ours.explanations {
            assert!(known.contains(command), "bankada yok: {command}");
            assert!(text.tr.is_some() && text.en.is_some(), "{command}");
        }
        for rule in &ours.without_examples {
            for command in &rule.examples {
                assert!(known.contains(command), "bankada yok: {command}");
            }
            for id in &rule.systems {
                assert!(System::parse(id).is_some(), "{id}");
            }
        }
    }

    #[test]
    fn our_own_examples_are_complete() {
        let bank = load_bank().unwrap();
        for more in &commands().more {
            let command = bank.commands.iter().find(|c| c.id == more.of);
            let command = command.unwrap_or_else(|| panic!("bankada yok: {}", more.of));
            let example = &more.example;
            let mut known = command.examples.iter();
            assert!(
                known.all(|e| e.command != example.command),
                "bankada var: {}",
                example.command
            );
            assert_plain(&example.command, &example.title);
            let text = &example.explanation;
            assert!(text.tr.is_some() && text.en.is_some(), "{text:?}");
            for id in &more.systems {
                let system = System::parse(id).unwrap_or_else(|| panic!("{id}"));
                assert!(commands().fits(command, system), "{} {id}", more.of);
            }
        }
    }

    #[test]
    fn a_command_is_listed_only_where_it_works() {
        let bank = load_bank().unwrap();
        for (id, system, listed) in [
            ("apt", System::Debian, true),
            ("apt", System::Ubuntu, true),
            ("apt", System::Fedora, false),
            ("dnf", System::Fedora, true),
            ("dnf", System::Debian, false),
            ("pacman", System::Arch, true),
            ("pacman", System::Debian, false),
            ("ufw", System::Debian, true),
            ("ufw", System::Fedora, false),
            ("firewall-cmd", System::Fedora, true),
            // Tanınmayan dağıtımda hangisinin işe yaradığı bilinmez.
            ("ufw", System::NixOs, false),
            ("pacman", System::NixOs, false),
            ("ls", System::NixOs, true),
            ("apk", System::Debian, false),
            ("apk", System::Linux, true),
            ("dnf", System::Linux, true),
            ("ls", System::Debian, true),
            ("ls", System::MacOs, true),
            ("ls", System::Windows, false),
            ("winget", System::Windows, true),
            ("winget", System::Debian, false),
            ("grep", System::Android, true),
            // Android'de yönetici ve systemd yoktur.
            ("mount", System::Android, false),
            ("journalctl", System::Android, false),
        ] {
            let command = bank.commands.iter().find(|c| c.id == id).unwrap();
            assert_eq!(commands().fits(command, system), listed, "{id} {system:?}");
        }
    }

    #[test]
    fn the_rules_name_commands_of_the_bank() {
        let bank = load_bank().unwrap();
        for rule in commands().only.iter().chain(&commands().without) {
            for id in &rule.commands {
                assert!(
                    bank.commands.iter().any(|c| &c.id == id),
                    "bankada yok: {id}"
                );
            }
            for system in &rule.systems {
                assert!(System::parse(system).is_some(), "{system}");
            }
        }
    }

    #[test]
    fn every_topic_has_a_plain_name_and_one_place() {
        let bank = load_bank().unwrap();
        for topic in &bank.concepts {
            let named = commands().topic(&topic.id);
            let named = named.unwrap_or_else(|| panic!("adı yok: {}", topic.id));
            assert_plain(&topic.id, &named.name);
            assert_plain(&topic.id, &named.note);
            let groups = commands().topic_groups().iter();
            let found = groups.filter(|g| g.topics.contains(&topic.id)).count();
            assert_eq!(found, 1, "{}", topic.id);
        }
        for group in commands().topic_groups() {
            assert_plain("konu grubu", &group.title);
        }
        assert_eq!(commands().topics.len(), bank.concepts.len());
    }

    #[test]
    fn list_names_are_plain_and_belong_to_the_bank() {
        let bank = load_bank().unwrap();
        for (id, named) in &commands().lists {
            assert!(
                bank.profiles.iter().any(|p| &p.id == id),
                "bankada yok: {id}"
            );
            assert_plain(id, &named.name);
            assert_plain(id, &named.note);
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
