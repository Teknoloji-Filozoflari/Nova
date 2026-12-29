//! macOS: Uygulamalar klasörü ve Homebrew'un getirdikleri.

use super::{Program, Source};
use crate::content;
use crate::settings::Eyes;
use serde_json::Value;

pub(super) fn programs(eyes: &dyn Eyes) -> Vec<Program> {
    let casks = match eyes.has("brew") {
        true => eyes.run(&["brew", "info", "--json=v2", "--cask", "--installed"]),
        false => None,
    };
    let casks = casks.map_or_else(Vec::new, |(_, text)| casks_of(&text));
    let home = eyes.env("HOME").unwrap_or_default();
    let mut programs = Vec::new();
    for folder in ["/Applications".to_string(), format!("{home}/Applications")] {
        for file in eyes.names(&folder) {
            // Safari sistemin parçasıdır, silinemez.
            let Some(name) = file.strip_suffix(".app").filter(|name| *name != "Safari") else {
                continue;
            };
            let mut apps = content::desktop().apps().iter();
            let app = apps.find(|app| app.app.as_deref() == Some(name));
            let own = app.and_then(|app| app.cask.as_deref());
            let cask = casks
                .iter()
                .find(|(token, files)| files.iter().any(|one| *one == file) || own == Some(token));
            let (source, package) = match cask {
                Some((token, _)) => (Source::Brew, token.clone()),
                None => (Source::Folder, format!("{folder}/{file}")),
            };
            programs.push(Program {
                name: name.into(),
                source,
                package,
                app: app.map(|app| app.id.clone()),
            });
        }
    }
    programs
}

/// Homebrew'un kurdukları ve Uygulamalar klasörüne koydukları dosyalar.
fn casks_of(text: &str) -> Vec<(String, Vec<String>)> {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let casks = value["casks"].as_array().into_iter().flatten();
    casks
        .filter_map(|cask| {
            let parts = cask["artifacts"].as_array().into_iter().flatten();
            let files = parts.filter_map(|part| part["app"].as_array()).flatten();
            let names = files.filter_map(|file| file.as_str()?.rsplit('/').next());
            Some((
                cask["token"].as_str()?.into(),
                names.map(String::from).collect(),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::eyes::fake::Fake;

    const CASKS: &str = r#"{"formulae":[],"casks":[
        {"token":"vlc","name":["VLC media player"],"artifacts":[{"uninstall":[{"quit":"x"}]},{"app":["VLC.app"]},{"binary":["x",{"target":"vlc"}]}]},
        {"token":"wezterm","name":["WezTerm"],"artifacts":[{"app":["WezTerm-macos-1/WezTerm.app"]}]},
        {"token":"font-x","name":["X"],"artifacts":[{"font":["X.ttf"]}]}
    ]}"#;

    #[test]
    fn apps_of_the_folder_and_of_brew_are_told_apart() {
        let eyes = Fake {
            folders: vec![
                (
                    "/Applications",
                    &[
                        "VLC.app",
                        "WezTerm.app",
                        "Firefox.app",
                        "Safari.app",
                        "Utilities",
                    ],
                ),
                ("/Users/ayse/Applications", &["Oyun.app"]),
            ],
            answers: vec![("brew info --json=v2 --cask --installed", 0, CASKS)],
            programs: &["brew"],
            env: vec![("HOME", "/Users/ayse")],
            ..Fake::default()
        };
        let found = programs(&eyes);
        let told: Vec<_> = found
            .iter()
            .map(|p| (p.id(), p.name.as_str(), p.app.as_deref()))
            .collect();
        assert_eq!(
            told,
            [
                ("brew:vlc".to_string(), "VLC", Some("vlc")),
                ("brew:wezterm".into(), "WezTerm", Some("wezterm")),
                (
                    "folder:/Applications/Firefox.app".into(),
                    "Firefox",
                    Some("firefox")
                ),
                (
                    "folder:/Users/ayse/Applications/Oyun.app".into(),
                    "Oyun",
                    None
                ),
            ]
        );
        assert_eq!(found[2].source, Source::Folder);
    }

    #[test]
    fn homebrew_is_not_needed() {
        let eyes = Fake {
            folders: vec![("/Applications", &["Izlek.app"])],
            ..Fake::default()
        };
        let found = programs(&eyes);
        assert_eq!(found[0].app.as_deref(), Some("izlek"));
    }
}
