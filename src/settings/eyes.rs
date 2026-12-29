//! Ayarların makineye uzanan yanı: okur, sorar, değiştirmez.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Takılan komut bu sürede bırakılır.
const LIMIT: Duration = Duration::from_secs(20);
/// Boyut toplanırken inilen en derin klasör: çöp kutusundaki bir proje bile
/// bundan sığdır, dönüp duran bir ağaç ise sonsuza gitmez.
const DEPTH: usize = 64;

/// Bakışın makineye uzanan yanı; testler sahtesini verir.
pub trait Eyes {
    /// Komutun çıkış kodu ve yazdıkları; program yoksa ya da takılırsa yoktur.
    fn run(&self, argv: &[&str]) -> Option<(i32, String)>;
    fn read(&self, path: &str) -> Option<String>;
    /// Klasördeki adlar.
    fn names(&self, dir: &str) -> Vec<String>;
    /// Dosyanın ya da klasörün son değişimi, UNIX saniye.
    fn changed(&self, path: &str) -> Option<u64>;
    /// Klasörde ve altında `counts` dediği dosyaların toplam boyutu. Dosyanın
    /// adını ve son değişimini alır.
    fn weigh(&self, dir: &str, counts: &dyn Fn(&str, u64) -> bool) -> u64;
    fn has(&self, program: &str) -> bool;
    fn env(&self, name: &str) -> Option<String>;
    fn uid(&self) -> u32;
    fn now(&self) -> u64;
}

/// Nova'nın açık olduğu makine.
pub struct Here;

impl Eyes for Here {
    fn run(&self, argv: &[&str]) -> Option<(i32, String)> {
        let (program, args) = argv.split_first()?;
        crate::progress::capture(program, args, &[("LC_ALL", "C.UTF-8")], LIMIT)
    }

    fn read(&self, path: &str) -> Option<String> {
        let bytes = std::fs::read(path).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn names(&self, dir: &str) -> Vec<String> {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        entries
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    }

    fn changed(&self, path: &str) -> Option<u64> {
        std::fs::metadata(path).ok()?.modified().ok().map(seconds)
    }

    fn weigh(&self, dir: &str, counts: &dyn Fn(&str, u64) -> bool) -> u64 {
        weigh(Path::new(dir), counts, DEPTH)
    }

    fn has(&self, program: &str) -> bool {
        which::which(program).is_ok()
    }

    fn env(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    #[cfg(unix)]
    fn uid(&self) -> u32 {
        rustix::process::geteuid().as_raw()
    }

    #[cfg(not(unix))]
    fn uid(&self) -> u32 {
        u32::MAX
    }

    fn now(&self) -> u64 {
        seconds(SystemTime::now())
    }
}

/// Bağlantılar izlenmez: kendi üstüne dönen klasör iki kez sayılmaz.
fn weigh(dir: &Path, counts: &dyn Fn(&str, u64) -> bool, depth: usize) -> u64 {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let size = |entry: std::fs::DirEntry| {
        let facts = entry.metadata().ok()?;
        if facts.is_dir() {
            return (depth > 0).then(|| weigh(&entry.path(), counts, depth - 1));
        }
        let at = facts.modified().map_or(0, seconds);
        let counted = facts.is_file() && counts(&entry.file_name().to_string_lossy(), at);
        counted.then_some(facts.len())
    };
    entries.filter_map(size).sum()
}

fn seconds(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[cfg(test)]
pub(crate) mod fake {
    use super::Eyes;

    pub const NOW: u64 = 1_800_000_000;

    /// Yazılı yanıtlarla bir makine.
    #[derive(Default)]
    pub struct Fake {
        pub answers: Vec<(&'static str, i32, &'static str)>,
        pub files: Vec<(&'static str, &'static str)>,
        pub folders: Vec<(&'static str, &'static [&'static str])>,
        pub changed: Vec<(&'static str, u64)>,
        pub sizes: Vec<(&'static str, &'static str, u64, u64)>,
        pub programs: &'static [&'static str],
        pub env: Vec<(&'static str, &'static str)>,
        pub uid: u32,
    }

    impl Eyes for Fake {
        fn run(&self, argv: &[&str]) -> Option<(i32, String)> {
            let asked = argv.join(" ");
            let found = self.answers.iter().find(|(command, ..)| asked == *command);
            found.map(|(_, code, text)| (*code, text.to_string()))
        }
        fn read(&self, path: &str) -> Option<String> {
            let found = self.files.iter().find(|(name, _)| *name == path);
            found.map(|(_, text)| text.to_string())
        }
        fn names(&self, dir: &str) -> Vec<String> {
            let found = self.folders.iter().find(|(name, _)| *name == dir);
            found.map_or_else(Vec::new, |(_, names)| {
                names.iter().map(|name| name.to_string()).collect()
            })
        }
        fn changed(&self, path: &str) -> Option<u64> {
            let own = self.changed.iter().find(|(name, _)| *name == path);
            let file = || self.files.iter().any(|(name, _)| *name == path);
            own.map(|(_, at)| *at).or_else(|| file().then_some(NOW))
        }
        fn weigh(&self, dir: &str, counts: &dyn Fn(&str, u64) -> bool) -> u64 {
            let inside = self.sizes.iter().filter(|(folder, ..)| *folder == dir);
            inside
                .filter(|(_, name, _, at)| counts(name, *at))
                .map(|(_, _, size, _)| size)
                .sum()
        }
        fn has(&self, program: &str) -> bool {
            self.programs.contains(&program)
        }
        fn env(&self, name: &str) -> Option<String> {
            let found = self.env.iter().find(|(key, _)| *key == name);
            found.map(|(_, value)| value.to_string())
        }
        fn uid(&self) -> u32 {
            self.uid
        }
        fn now(&self) -> u64 {
            NOW
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_real_machine_answers() {
        let here = Here;
        assert_eq!(here.run(&["echo", "a b"]), Some((0, "a b\n".into())));
        assert_eq!(here.run(&[]), None);
        assert!(here.has("sh") && !here.has("nova-boyle-program-yok"));
        assert!(here.now() > 1_700_000_000);
        assert_eq!(here.uid(), rustix::process::geteuid().as_raw());
        assert_eq!(here.env("PATH"), std::env::var("PATH").ok());
        assert_eq!(here.env("NOVA_BOYLE_AD_YOK"), None);
    }

    #[test]
    fn files_are_weighed_with_their_folders() {
        let dir = std::env::temp_dir().join(format!("nova-eyes-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("depo/paketler")).unwrap();
        std::fs::write(dir.join("a.rpm"), "12345").unwrap();
        std::fs::write(dir.join("depo/paketler/b.rpm"), "123").unwrap();
        std::fs::write(dir.join("depo/liste.xml"), "1234567").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, dir.join("depo/dongu")).unwrap();
        let here = Here;
        let path = dir.to_str().unwrap();
        assert_eq!(here.weigh(path, &|name, _| name.ends_with(".rpm")), 8);
        assert_eq!(here.weigh(path, &|_, at| at == 0), 0, "tarih de sorulur");
        let mut names = here.names(path);
        names.sort();
        assert_eq!(names, ["a.rpm", "depo"]);
        let file = format!("{path}/a.rpm");
        assert_eq!(here.read(&file).as_deref(), Some("12345"));
        assert!(here.changed(&file).is_some_and(|at| at > 1_700_000_000));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((here.read(&file), here.changed(&file)), (None, None));
        assert_eq!(
            (here.weigh(path, &|_, _| true), here.names(path).len()),
            (0, 0)
        );
    }
}
