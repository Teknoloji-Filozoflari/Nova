//! macOS: launchd'nin işleri.
//!
//! Programların kendi eklediği oturum açma öğeleri burada yoktur: onları
//! okumak izin penceresi açar, sistem de dışarıdan değiştirtmez.

use super::{is_guard, Starter, Startup, Switch};
use crate::settings::Eyes;
use std::collections::BTreeMap;

pub(super) fn startup(eyes: &dyn Eyes) -> Startup {
    let mut found = Startup::default();
    let user = format!("gui/{}", eyes.uid());
    let home = eyes.env("HOME").unwrap_or_default();
    // root'un masaüstü yoktur; yalnızca herkes için çalışanlar kalır.
    let is_root = eyes.uid() == 0;
    let agents = [
        (format!("{home}/Library/LaunchAgents"), &user),
        ("/Library/LaunchAgents".into(), &user),
    ];
    let daemons = ("/Library/LaunchDaemons".to_string(), &"system".to_string());
    let folders = agents.into_iter().filter(|_| !is_root).chain([daemons]);
    let mut switches: BTreeMap<&str, BTreeMap<String, bool>> = BTreeMap::new();
    for (folder, domain) in folders {
        let switches = switches
            .entry(domain)
            .or_insert_with(|| overrides(eyes, domain));
        for file in eyes.names(&folder) {
            let Some(file_name) = file.strip_suffix(".plist") else {
                continue;
            };
            let text = eyes.read(&format!("{folder}/{file}")).unwrap_or_default();
            let label = after(&text, "Label")
                .and_then(|rest| rest.strip_prefix("<string>")?.split('<').next())
                .unwrap_or(file_name);
            if label.starts_with("com.apple.") {
                continue;
            }
            let name = name(label);
            if is_guard(&[label, &name]) {
                found.guards.push(name);
                continue;
            }
            let closed = after(&text, "Disabled").is_some_and(|rest| rest.starts_with("<true"));
            let target = format!("{domain}/{label}");
            found.programs.push(Starter {
                id: format!("agent:{target}"),
                name,
                on: switches.get(label).copied().unwrap_or(!closed),
                state: None,
                about: label.into(),
                switch: Switch::Agent(target),
            });
        }
    }
    found
}

/// Kullanıcının açtıkları ve kapattıkları: `"com.ornek" => disabled`. Eski
/// sürümler `true` yazar.
fn overrides(eyes: &dyn Eyes, domain: &str) -> BTreeMap<String, bool> {
    let answer = eyes.run(&["launchctl", "print-disabled", domain]);
    let text = answer.unwrap_or_default().1;
    let lines = text.lines().filter_map(|line| line.split_once("=>"));
    lines
        .map(|(label, state)| {
            let off = matches!(state.trim(), "disabled" | "true");
            (label.trim().trim_matches('"').to_string(), !off)
        })
        .collect()
}

/// plist'te bu anahtardan sonrası.
fn after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<key>{key}</key>"))?;
    Some(rest.trim_start())
}

/// Etiketin okunur hâli: "com.spotify.webhelper" → "Spotify Webhelper".
fn name(label: &str) -> String {
    if let Some(name) = label.strip_prefix("homebrew.mxcl.") {
        return name.into();
    }
    let words: Vec<&str> = label.split('.').collect();
    // Baştaki sözcük ters yazılmış alan adınındır.
    let words = if words.len() > 2 { &words[1..] } else { &words };
    let words = words.iter().map(|word| {
        let mut letters = word.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect::<String>()
    });
    words.collect::<Vec<_>>().join(" ")
}
