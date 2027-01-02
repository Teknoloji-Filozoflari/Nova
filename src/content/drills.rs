//! Denetimli alıştırmalar: servis ve Docker işleri gerçekten yapıldı mı?

use serde::{Deserialize, Serialize};

use super::Text;

/// Servislere ya da Docker'a ulaşılamadığında betiğin çıkış kodu.
pub const UNREACHED: i32 = 9;

/// Alıştırmaların neyle yapıldığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Field {
    Service,
    Docker,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drills {
    service: Shelf,
    docker: Shelf,
}

/// Aynı şeyle yapılan alıştırmalar. Betik parçaları `sh` satırlarıdır.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shelf {
    pub title: Text,
    pub text: Text,
    /// Ararken yazılanlar.
    pub words: String,
    /// Öbür parçaların kullandığı tanımlar; her betiğin başına gelir.
    pub setup: String,
    /// Denetlenecek şeye ulaşılabiliyor mu?
    pub probe: String,
    /// Alıştırmadan kalan her şeyi siler; kalan yoksa 0 ile biter.
    pub clean: String,
    /// Temizlik olmadıysa kullanıcının yazacağı komut.
    pub by_hand: String,
    pub drills: Vec<Drill>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drill {
    pub id: String,
    pub title: Text,
    pub task: Text,
    pub hint: Text,
    pub solution: Vec<String>,
    /// Görevin başladığı hâli kurar.
    pub prepare: String,
    pub checks: Vec<Check>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// Yalnızca yapıldıysa 0 ile biter.
    pub run: String,
    /// Yapılmadıysa eksik olan.
    pub miss: Text,
}

impl Field {
    pub const ALL: [Self; 2] = [Self::Service, Self::Docker];
}

impl Drills {
    pub fn shelf(&self, field: Field) -> &Shelf {
        match field {
            Field::Service => &self.service,
            Field::Docker => &self.docker,
        }
    }

    pub fn get(&self, id: &str) -> Option<(Field, &Drill)> {
        Field::ALL.into_iter().find_map(|field| {
            let mut drills = self.shelf(field).drills.iter();
            Some((field, drills.find(|drill| drill.id == id)?))
        })
    }
}

impl Shelf {
    /// Eskisinden kalanı silip görevi kurar.
    pub fn preparing(&self, drill: &Drill) -> String {
        let (setup, probe, clean) = (&self.setup, &self.probe, &self.clean);
        format!(
            "{setup}\n{probe} || exit {UNREACHED}\n{clean}\n{}",
            drill.prepare
        )
    }

    /// Her denetim için bir satıra 1 ya da 0 yazar. Denetlenecek şeye
    /// ulaşılamıyorsa bir şey yazmaz.
    pub fn checking(&self, drill: &Drill) -> String {
        let mut script = format!("{}\n{} || exit {UNREACHED}\n", self.setup, self.probe);
        for check in &drill.checks {
            let one = format!(
                "if {{ {}; }} >/dev/null; then echo 1; else echo 0; fi\n",
                check.run
            );
            script.push_str(&one);
        }
        script
    }

    pub fn cleaning(&self) -> String {
        format!("{}\n{}", self.setup, self.clean)
    }
}

/// Parola isteyen Docker'da betiğin başına gelen tanım.
pub const DOCKER_AS_ROOT: &str = "docker() { command sudo docker \"$@\"; }\n";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::drills;

    #[test]
    fn every_drill_is_complete_and_in_two_languages() {
        let mut ids = Vec::new();
        for field in Field::ALL {
            let shelf = drills().shelf(field);
            assert!(shelf.drills.len() >= 5, "{field:?}");
            for text in [&shelf.title, &shelf.text] {
                assert!(text.tr.is_some() && text.en.is_some(), "{field:?}");
            }
            assert!(!shelf.by_hand.is_empty() && !shelf.words.is_empty());
            for drill in &shelf.drills {
                let id = &drill.id;
                assert!(!ids.contains(&id), "iki kez: {id}");
                ids.push(id);
                crate::content::assert_plain(id, &drill.title);
                let misses = drill.checks.iter().map(|check| &check.miss);
                for text in [&drill.task, &drill.hint].into_iter().chain(misses) {
                    for words in [&text.tr, &text.en] {
                        let words = words.as_deref().unwrap_or_default();
                        assert!(words.ends_with('.'), "{id}: {words}");
                        assert!(words.chars().count() <= 260, "{id} uzun: {words}");
                    }
                }
                assert!(!drill.solution.is_empty() && !drill.checks.is_empty());
                assert!(!drill.prepare.is_empty(), "{id}");
            }
        }
    }

    /// Kullanıcının kendi servisine ve konteynerine dokunulmaz.
    #[test]
    fn only_the_practice_things_are_touched() {
        for field in Field::ALL {
            let shelf = drills().shelf(field);
            let scripts = shelf.drills.iter().map(|drill| shelf.preparing(drill));
            for script in scripts.chain([shelf.cleaning()]) {
                for line in script.lines() {
                    let risky = ["rm ", "rmi ", "disable", "enable", "docker run", "start "];
                    if risky.iter().any(|word| line.contains(word)) {
                        let own = ["nova-alistirma", "$unit"];
                        assert!(own.iter().any(|name| line.contains(name)), "{line}");
                    }
                    assert!(!line.contains("prune"), "{line}");
                    assert!(
                        !line.contains("systemctl") || line.contains("--user"),
                        "{line}"
                    );
                }
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_scripts_are_valid_shell() {
        for field in Field::ALL {
            let shelf = drills().shelf(field);
            let mut scripts = vec![shelf.cleaning()];
            for drill in &shelf.drills {
                scripts.push(shelf.preparing(drill));
                scripts.push(shelf.checking(drill));
                scripts.push(drill.solution.join("\n"));
            }
            for script in scripts {
                let script = format!("{DOCKER_AS_ROOT}{script}");
                let checked = std::process::Command::new("sh")
                    .args(["-n", "-c", &script])
                    .output()
                    .unwrap();
                let why = String::from_utf8_lossy(&checked.stderr);
                assert!(checked.status.success(), "{why}\n{script}");
            }
        }
    }

    /// Docker ya da systemd yanıt vermezse hiçbir iş yapılmış sayılmaz.
    #[cfg(unix)]
    #[test]
    fn nothing_passes_when_the_machine_does_not_answer() {
        let broken = "docker() { return 1; }\nsystemctl() { return 1; }\nsleep() { :; }\n";
        let run = |script: &str| {
            let output = std::process::Command::new("sh")
                .args(["-c", &format!("{broken}{script}")])
                .env("HOME", "/nova-yok")
                .env_remove("XDG_CONFIG_HOME")
                .output()
                .unwrap();
            String::from_utf8_lossy(&output.stdout).into_owned()
        };
        for field in Field::ALL {
            let shelf = drills().shelf(field);
            for drill in &shelf.drills {
                assert_eq!(run(&shelf.checking(drill)), "", "{}", drill.id);
                let checks = drill.checks.iter();
                // Ulaşıldıktan sonra kesilse bile "yapıldı" denmez.
                let all = checks.map(|check| format!("{{ {}; }} && ", check.run));
                let all: String = all.collect();
                let said = run(&format!("{}\n{all}echo oldu", shelf.setup));
                assert_eq!(said, "", "{}", drill.id);
            }
        }
    }
}
