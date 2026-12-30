//! AppImage: dağıtım fark etmeden açılan tek dosyalık Linux uygulaması.
//!
//! Dosya Nova'nın klasöründe durur; menüdeki adı ve simgesi kendi içinden
//! çıkar. Yalnızca bu hesaba kurulur, yönetici parolası istemez.

use crate::process::command;
use crate::settings::Eyes;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// Menü dosyasında Nova'nın kurduğu uygulamanın kimliği.
const MARK: &str = "X-Nova-App";
const SECTION: &str = "[Desktop Entry]";
/// Menü dosyalarının klasörü, veri klasörünün içinde.
const MENU: &str = "applications";
/// `--appimage-extract` dosyaları buraya çıkarır.
const INSIDE: &str = "squashfs-root";

/// Kurulan ya da kaldırılan uygulama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppImage {
    pub id: String,
    /// Uygulamaların durduğu klasör.
    pub folder: PathBuf,
    /// Menü dosyalarının klasörü.
    pub menu: PathBuf,
}

impl AppImage {
    /// Bu hesaptaki yeri.
    pub fn here(id: &str) -> Option<Self> {
        let given = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty());
        let data = match given {
            Some(given) => PathBuf::from(given),
            None => crate::config::home_dir()?.join(".local").join("share"),
        };
        Some(Self {
            id: id.into(),
            folder: crate::store::store_install_dir()?.join(".appimage"),
            menu: data.join(MENU),
        })
    }

    fn file(&self) -> PathBuf {
        self.folder.join(format!("{}.AppImage", self.id))
    }

    fn icon(&self) -> PathBuf {
        self.folder.join(format!("{}.png", self.id))
    }

    fn entry(&self) -> PathBuf {
        self.menu.join(format!("nova-{}.desktop", self.id))
    }

    /// İndirilmiş dosyayı yerine koyar ve menüye ekler. İçi okunamayan dosya
    /// kurulmaz; o ana kadar eskisi yerinde durur.
    pub fn install(&self, from: &Path) -> Result<(), String> {
        // Aynı klasörde hazırlanır: yerine taşımak kopyalamak değildir.
        let work = self.folder.join(format!(".{}", self.id));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).map_err(|error| told(&work, &error))?;
        let done = self.install_with(from, &work);
        let _ = std::fs::remove_dir_all(&work);
        done
    }

    fn install_with(&self, from: &Path, work: &Path) -> Result<(), String> {
        make_runnable(from).map_err(|error| told(from, &error))?;
        extract(from, "*.desktop", work)?;
        let inside = work.join(INSIDE);
        let own = first_entry(&inside).ok_or("AppImage içinde menü dosyası yok")?;
        let icon = take_icon(from, work);
        if let Some(icon) = &icon {
            std::fs::copy(icon, self.icon()).map_err(|error| told(&self.icon(), &error))?;
        }
        let (file, entry) = (self.file(), self.entry());
        let icon = icon.map(|_| self.icon());
        let text = menu_text(&own, &self.id, &file, icon.as_deref(), !can_mount())
            .ok_or("AppImage’ın menü dosyası okunamadı")?;
        std::fs::create_dir_all(&self.menu).map_err(|error| told(&self.menu, &error))?;
        std::fs::rename(from, &file).map_err(|error| told(&file, &error))?;
        let half = self.menu.join(format!(".nova-{}", std::process::id()));
        std::fs::write(&half, text)
            .and_then(|()| std::fs::rename(&half, &entry))
            .map_err(|error| {
                let _ = std::fs::remove_file(&half);
                told(&entry, &error)
            })
    }

    /// Dosyayı, simgesini ve menüdeki satırını siler. Uygulamanın kendi
    /// kayıtlarına dokunmaz.
    pub fn remove(&self) -> Result<(), String> {
        // Menü en son silinir: yarıda kalırsa uygulama listeden kaybolmaz.
        for path in [self.file(), self.icon(), self.entry()] {
            match std::fs::remove_file(&path) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    return Err(told(&path, &error));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Nova'nın bu hesaba kurdukları: menü dosyasının yazısı ve kimlik.
pub(super) fn installed(eyes: &dyn Eyes) -> Vec<(String, String)> {
    let given = eyes.env("XDG_DATA_HOME").filter(|value| !value.is_empty());
    let home = eyes.env("HOME").unwrap_or_default();
    let menu = given.unwrap_or(format!("{home}/.local/share")) + "/" + MENU;
    let mut names = eyes.names(&menu);
    names.retain(|name| name.starts_with("nova-") && name.ends_with(".desktop"));
    names.sort();
    let paths = names.into_iter().map(|name| format!("{menu}/{name}"));
    paths
        .filter_map(|path| {
            let text = eyes.read(&path)?;
            let id = text
                .lines()
                .find_map(|line| line.strip_prefix(MARK)?.strip_prefix('='));
            Some((text.clone(), id?.trim().to_string()))
        })
        .collect()
}

fn told(path: &Path, error: &std::io::Error) -> String {
    format!("{}: {error}", path.display())
}

#[cfg(unix)]
fn make_runnable(file: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_runnable(_: &Path) -> std::io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

/// Dosyanın içinden `what` ile adı tutanları `to` klasörüne çıkarır.
fn extract(file: &Path, what: &str, to: &Path) -> Result<(), String> {
    let mut program = command(&file.display().to_string());
    program
        .args(["--appimage-extract", what])
        .current_dir(to)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Dosya yazılırken başlayan başka bir komut onu bir an açık tutabilir.
    let mut tries = 0;
    let status = loop {
        match program.status() {
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy && tries < 20 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            ended => break ended.map_err(|error| told(file, &error))?,
        }
    };
    match status.success() {
        true => Ok(()),
        false => Err(format!("{}: AppImage açılamadı ({status})", file.display())),
    }
}

/// En üstteki menü dosyasının yazısı.
fn first_entry(inside: &Path) -> Option<String> {
    let entries = std::fs::read_dir(inside).ok()?.flatten();
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    paths.retain(|path| path.extension().is_some_and(|ending| ending == "desktop"));
    paths.sort();
    std::fs::read_to_string(paths.first()?).ok()
}

/// Uygulamanın simgesi; çoğu zaman `.DirIcon` asıl resme bağdır. PNG değilse
/// ya da çıkmazsa yoktur, uygulama simgesiz kurulur.
fn take_icon(file: &Path, work: &Path) -> Option<PathBuf> {
    let inside = work.join(INSIDE);
    let mut name = PathBuf::from(".DirIcon");
    for _ in 0..3 {
        extract(file, name.to_str()?, work).ok()?;
        let path = inside.join(&name);
        let Ok(next) = std::fs::read_link(&path) else {
            let bytes = std::fs::read(&path).ok()?;
            return bytes.starts_with(b"\x89PNG").then_some(path);
        };
        // Bağ, çıkarılan klasörün dışını gösteremez.
        let plain = |part: std::path::Component| matches!(part, std::path::Component::Normal(_));
        if !next.components().all(plain) {
            return None;
        }
        name = name.parent()?.join(next);
    }
    None
}

/// AppImage'ı klasör gibi bağlayan yardımcı var mı? Masaüstlerinde hazır
/// gelir; yoksa uygulama her açılışta geçici klasöre açılır.
fn can_mount() -> bool {
    ["fusermount3", "fusermount"]
        .iter()
        .any(|name| which::which(name).is_ok())
}

/// Uygulamanın kendi menü dosyasından Nova'nınki: programı ve simgesi yeni
/// yerlerini gösterir, sağ tık menüsü yoktur.
fn menu_text(
    own: &str,
    id: &str,
    file: &Path,
    icon: Option<&Path>,
    unpacks: bool,
) -> Option<String> {
    let lines = own.lines().skip_while(|line| line.trim() != SECTION);
    let mut text = vec![SECTION.to_string()];
    let mut runs = false;
    for line in lines.skip(1).take_while(|line| !line.starts_with('[')) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "Exec" => {
                let before = if unpacks {
                    "env APPIMAGE_EXTRACT_AND_RUN=1 "
                } else {
                    ""
                };
                let after = value.trim().split_once(' ').map_or("", |(_, rest)| rest);
                let program = quoted(file.to_str()?);
                let line = format!("Exec={before}{program} {after}");
                text.push(line.trim_end().into());
                runs = true;
            }
            "Icon" | "TryExec" | "Actions" | "DBusActivatable" | MARK => {}
            _ => text.push(line.trim_end().into()),
        }
    }
    text.extend(icon.map(|icon| format!("Icon={}", icon.display())));
    text.push(format!("{MARK}={id}"));
    runs.then(|| text.join("\n") + "\n")
}

/// Menü dosyasında tırnak içinde yazılan yol. Ters eğik çizgi iki kez
/// okunur: önce değerde, sonra komutta.
fn quoted(path: &str) -> String {
    let mut text = String::from("\"");
    for letter in path.chars() {
        match letter {
            '"' | '`' | '$' => text.extend(["\\\\", &letter.to_string()]),
            '\\' => text.push_str("\\\\\\\\"),
            '%' => text.push_str("%%"),
            _ => text.push(letter),
        }
    }
    text + "\""
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::eyes::fake::Fake;

    const OWN: &str = "[Desktop Entry]\nType=Application\nName=Deneme\nName[tr]=Deneme Oyunu\n\
        Exec=deneme %f\nTryExec=deneme\nIcon=deneme\nTerminal=false\nCategories=Game;\n\
        Actions=new;\nStartupWMClass=Deneme\n\n[Desktop Action new]\nName=Yeni\nExec=deneme --new\n";

    #[test]
    fn the_menu_opens_the_file_where_nova_put_it() {
        let (file, icon) = (Path::new("/ev/a b/x.AppImage"), Path::new("/ev/a b/x.png"));
        let text = menu_text(OWN, "deneme", file, Some(icon), false).unwrap();
        let expected = "[Desktop Entry]\nType=Application\nName=Deneme\nName[tr]=Deneme Oyunu\n\
            Exec=\"/ev/a b/x.AppImage\" %f\nTerminal=false\nCategories=Game;\n\
            StartupWMClass=Deneme\nIcon=/ev/a b/x.png\nX-Nova-App=deneme\n";
        assert_eq!(text, expected);
        let unpacks = menu_text(OWN, "deneme", file, None, true).unwrap();
        let line = "Exec=env APPIMAGE_EXTRACT_AND_RUN=1 \"/ev/a b/x.AppImage\" %f\n";
        assert!(unpacks.contains(line), "{unpacks}");
        assert!(!unpacks.contains("Icon="), "{unpacks}");
        assert_eq!(menu_text("bozuk", "deneme", file, None, false), None);
    }

    #[test]
    fn a_strange_folder_is_written_as_the_menu_reads_it() {
        assert_eq!(quoted("/ev/50%/x"), "\"/ev/50%%/x\"");
        assert_eq!(quoted("/ev/$a`b\"c"), r#""/ev/\\$a\\`b\\"c""#);
        assert_eq!(quoted(r"/ev/a\b"), r#""/ev/a\\\\b""#);
    }

    #[test]
    fn only_what_nova_put_in_the_menu_is_its_own() {
        let eyes = Fake {
            env: vec![("HOME", "/home/ayse")],
            folders: vec![(
                "/home/ayse/.local/share/applications",
                &["nova-x.desktop", "nova-baska.desktop", "steam.desktop"],
            )],
            files: vec![
                (
                    "/home/ayse/.local/share/applications/nova-x.desktop",
                    "[Desktop Entry]\nName=X\nX-Nova-App=x\n",
                ),
                (
                    "/home/ayse/.local/share/applications/nova-baska.desktop",
                    "[Desktop Entry]\nName=Nova Baska\n",
                ),
            ],
            ..Fake::default()
        };
        let found = installed(&eyes);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, "x");
    }

    /// Gerçek AppImage gibi davranan betik: menü dosyasını ve bağlı simgesini
    /// istenince çıkarır.
    #[cfg(unix)]
    fn fake_image(folder: &Path, icon: &str) -> PathBuf {
        let file = folder.join("inen.AppImage");
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = --appimage-extract ] || exit 9\nmkdir -p squashfs-root\n\
             cd squashfs-root\ncase \"$2\" in\n\
             '*.desktop') printf '[Desktop Entry]\\nName=Deneme\\nExec=deneme\\n' > d.desktop ;;\n\
             .DirIcon) ln -sf '{icon}' .DirIcon ;;\n\
             deneme.png) printf '\\211PNG' > deneme.png ;;\n*) exit 1 ;;\nesac\n"
        );
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(&file, script).unwrap();
        file
    }

    #[cfg(unix)]
    fn image(test: &str) -> (PathBuf, AppImage) {
        let home = std::env::temp_dir().join(format!("nova-image-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let image = AppImage {
            id: "deneme".into(),
            folder: home.join("uygulamalar"),
            menu: home.join("menu"),
        };
        (home, image)
    }

    #[cfg(unix)]
    #[test]
    fn an_image_is_put_in_place_and_taken_away() {
        use std::os::unix::fs::PermissionsExt;
        let (home, image) = image("kur");
        // İkinci kez kurmak yenisini koyar.
        for _ in 0..2 {
            image.install(&fake_image(&home, "deneme.png")).unwrap();
        }
        let file = image.folder.join("deneme.AppImage");
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o755);
        let text = std::fs::read_to_string(image.menu.join("nova-deneme.desktop")).unwrap();
        assert!(text.contains(file.to_str().unwrap()), "{text}");
        assert!(text.contains("deneme.png\n"), "{text}");
        let mut left: Vec<_> = std::fs::read_dir(&image.folder)
            .unwrap()
            .flatten()
            .collect();
        left.sort_by_key(|entry| entry.file_name());
        assert_eq!(left.len(), 2, "geçici klasör kalmış: {left:?}");

        image.remove().unwrap();
        assert_eq!(std::fs::read_dir(&image.folder).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(&image.menu).unwrap().count(), 0);
        // Elle silinmiş olanı kaldırmak hata değildir.
        image.remove().unwrap();
        std::fs::remove_dir_all(home).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_broken_image_leaves_the_old_one_alone() {
        let (home, image) = image("bozuk");
        image.install(&fake_image(&home, "deneme.png")).unwrap();
        let file = image.folder.join("deneme.AppImage");
        let old = std::fs::read(&file).unwrap();
        let broken = home.join("bozuk.AppImage");
        std::fs::write(&broken, "#!/bin/sh\nexit 1\n").unwrap();
        assert!(image.install(&broken).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), old);
        std::fs::remove_dir_all(home).unwrap();
    }

    /// Simge, çıkarılan klasörün dışındaki bir dosyayı gösteremez.
    #[cfg(unix)]
    #[test]
    fn an_icon_outside_the_image_is_not_used() {
        for icon in ["/etc/passwd", "../../gizli.png"] {
            let (home, image) = image("disari");
            image.install(&fake_image(&home, icon)).unwrap();
            assert!(!image.icon().exists(), "{icon}");
            let text = std::fs::read_to_string(image.entry()).unwrap();
            assert!(!text.contains("Icon="), "{text}");
            std::fs::remove_dir_all(home).unwrap();
        }
    }
}
