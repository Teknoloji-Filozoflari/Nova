//! Linux masaüstü: oturumun başlattığı `.desktop` dosyaları.
//!
//! Kullanıcının klasöründeki dosya, sistemdeki aynı adlı dosyanın yerine
//! geçer. Kapatmak için oraya kapalı bir kopya konur; sistemin dosyası
//! değişmez.

use super::{Starter, Switch};
use crate::settings::Eyes;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

const SECTION: &str = "[Desktop Entry]";
const HIDDEN: &str = "Hidden";
/// GNOME ve ondan gelen masaüstlerinin kendi düğmesi.
const GNOME: &str = "X-GNOME-Autostart-enabled";

/// Dosyayı açan ya da kapatan iş.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Autostart {
    /// Kullanıcının klasöründeki dosya.
    pub path: String,
    /// O dosya yoksa ya da içinde program yazmıyorsa kopyalanacak olan.
    pub from: Option<String>,
    pub on: bool,
}

impl Autostart {
    /// Dosya bir bağsa gösterdiği değil, kendisi değişir: çoğu zaman menüdeki
    /// dosyaya bağdır.
    pub fn write(&self) -> io::Result<()> {
        let own = std::fs::read_to_string(&self.path);
        let own = own.and_then(|text| match has_a_program(&text) {
            true => Ok(text),
            false => Err(io::ErrorKind::NotFound.into()),
        });
        let text = match (own, &self.from) {
            (Err(error), Some(from)) if error.kind() == io::ErrorKind::NotFound => {
                std::fs::read_to_string(from)?
            }
            (own, _) => own?,
        };
        let path = Path::new(&self.path);
        let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        std::fs::create_dir_all(folder)?;
        // Adı `.desktop` ile bitmediği için yarım kalsa da oturum onu açmaz.
        let half = folder.join(format!(".nova-{}", std::process::id()));
        let done = std::fs::write(&half, switched(&text, self.on))
            .and_then(|()| std::fs::rename(&half, path));
        if done.is_err() {
            let _ = std::fs::remove_file(&half);
        }
        done
    }
}

fn has_a_program(text: &str) -> bool {
    text.lines().any(|line| line.starts_with("Exec="))
}

/// Dosyanın açılmış ya da kapatılmış hâli; başka satırı değişmez.
fn switched(text: &str, on: bool) -> String {
    let own = |line: &str| {
        let key = line.split('=').next().unwrap_or_default().trim();
        key == HIDDEN || key == GNOME
    };
    let mut lines: Vec<String> = Vec::new();
    let mut inside = false;
    // Bölümün son dolu satırından sonrası.
    let mut end = None;
    for line in text.lines() {
        if line.starts_with('[') {
            inside = line.trim() == SECTION;
        }
        if inside && own(line) {
            continue;
        }
        lines.push(line.into());
        if inside && !line.trim().is_empty() {
            end = Some(lines.len());
        }
    }
    let end = end.unwrap_or(lines.len());
    let new = [format!("{HIDDEN}={}", !on), format!("{GNOME}={on}")];
    lines.splice(end..end, new);
    lines.join("\n") + "\n"
}

/// Dosyanın gerekenleri.
#[derive(Default)]
struct Entry {
    name: String,
    command: String,
    hidden: bool,
    /// GNOME'un düğmesi kapalı.
    paused: bool,
    /// Masaüstünün kendi parçası.
    part: bool,
    /// Bu masaüstünde ya da bu makinede başlamaz.
    elsewhere: bool,
}

pub(super) fn programs(eyes: &dyn Eyes, language: &str) -> Vec<Starter> {
    // root'un kendi masaüstü yoktur; asıl kullanıcınınki değişmiş görünürdü.
    let Some(home) = eyes.env("HOME").filter(|_| eyes.uid() != 0) else {
        return Vec::new();
    };
    let given = |name| eyes.env(name).filter(|value| !value.is_empty());
    let own = given("XDG_CONFIG_HOME").unwrap_or(format!("{home}/.config")) + "/autostart";
    let shared = given("XDG_CONFIG_DIRS").unwrap_or("/etc/xdg".into());
    let session = given("XDG_CURRENT_DESKTOP").unwrap_or_default();

    let desktop_files = |folder: &str| {
        let mut names = eyes.names(folder);
        names.retain(|name| name.ends_with(".desktop"));
        names
    };
    // Aynı adlı dosyalardan önce gelen klasördeki geçerlidir.
    let mut system: BTreeMap<String, String> = BTreeMap::new();
    for folder in shared.split(':') {
        let folder = format!("{}/autostart", folder.trim_end_matches('/'));
        for name in desktop_files(&folder) {
            let path = format!("{folder}/{name}");
            system.entry(name).or_insert(path);
        }
    }
    let mut names = desktop_files(&own);
    names.extend(system.keys().cloned());
    names.sort();
    names.dedup();

    let parse = |path: &str| Some(parse(&eyes.read(path)?, language, &session, eyes));
    let starter = |name: String| {
        let path = format!("{own}/{name}");
        let from = system.get(&name).cloned();
        let original = from.as_deref().and_then(parse);
        let mine = parse(&path);
        // Kapatmak için yalnızca "Hidden=true" yazan dosyanın adı yoktur.
        let named = |entry: &&Entry| !entry.name.is_empty() && !entry.command.is_empty();
        let told = mine.as_ref().filter(named).or(original.as_ref())?;
        let skipped = match &original {
            Some(original) => original.part || original.elsewhere,
            None => told.elsewhere,
        };
        if skipped || !named(&told) {
            return None;
        }
        let used = mine.as_ref().or(original.as_ref())?;
        Some(Starter {
            id: format!("desktop:{}", name.trim_end_matches(".desktop")),
            name: told.name.clone(),
            on: !used.hidden && !used.paused,
            state: None,
            about: told.command.clone(),
            switch: Switch::Desktop { path, from },
        })
    };
    names.into_iter().filter_map(starter).collect()
}

fn parse(text: &str, language: &str, session: &str, eyes: &dyn Eyes) -> Entry {
    let mut entry = Entry::default();
    let mut own_name = None;
    let is_here = |list: &str| {
        let mut desktops = session.split(':').filter(|name| !name.is_empty());
        desktops.any(|name| list.split(';').any(|one| one == name))
    };
    let lines = text.lines().skip_while(|line| line.trim() != SECTION);
    for line in lines.skip(1).take_while(|line| !line.starts_with('[')) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "Name" => entry.name = value.into(),
            "Exec" => entry.command = value.into(),
            "Type" => entry.elsewhere |= value != "Application",
            HIDDEN => entry.hidden = value == "true",
            GNOME => entry.paused = value == "false" && !is_here("KDE"),
            "NoDisplay" => entry.part |= value == "true",
            "X-GNOME-Autostart-Phase" | "X-KDE-autostart-phase" => entry.part = true,
            "OnlyShowIn" => entry.elsewhere |= !is_here(value),
            "NotShowIn" => entry.elsewhere |= is_here(value),
            "TryExec" => entry.elsewhere |= !eyes.has(value),
            _ if key.strip_prefix("Name[") == Some(&format!("{language}]")) => {
                own_name = Some(value.to_string());
            }
            _ => {}
        }
    }
    entry.name = own_name.unwrap_or(entry.name);
    entry
}
