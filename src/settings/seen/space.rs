//! Neyin ne kadar yer kapladığı.
//!
//! Boyutlar onu boşaltan işin kimliğiyle durur. Ölçülemeyen burada yoktur.

use super::{Eyes, Seen, Text, DAY, LOGS_KEPT};
use crate::machine::Family;

const ASK_DOCKER: &[&str] = &[
    "docker",
    "system",
    "df",
    "--format",
    "{{.Type}}\t{{.Reclaimable}}",
];

impl Seen {
    /// Bu işin boşaltacağı yer, bayt.
    pub fn size_of(&self, task: &str) -> Option<u64> {
        self.sizes.get(task).copied()
    }

    fn weighed(&mut self, task: &'static str, size: Option<u64>) {
        self.sizes.extend(size.map(|size| (task, size)));
    }

    /// Kişinin klasörü. Bilinmiyorsa oradan hiçbir şey ölçülmez ve silinmez.
    pub fn home(&self) -> Option<&str> {
        let home = self.person()?.home.trim_end_matches(['/', '\\']);
        (!home.is_empty()).then_some(home)
    }

    /// Sistemin paketleri ve günlükleri; birkaç klasörde durur.
    pub(super) fn weigh_system_files(&mut self, eyes: &dyn Eyes, family: Family) {
        self.weighed("package-cache", Some(cached_packages(eyes, family)));
        let kept_from = eyes.now().saturating_sub(LOGS_KEPT);
        // Açık günlüğün adında `@` yoktur; journalctl onu silmez.
        let is_old = |name: &str, at| name.contains('@') && at < kept_from;
        self.weighed("old-logs", Some(eyes.weigh("/var/log/journal", &is_old)));
    }

    /// Yavaş ölçülenler: kalabalık klasörler ve programlara sorulanlar.
    pub(super) fn weigh_the_rest(&mut self, eyes: &dyn Eyes, family: Family) {
        let home = self.home().map(str::to_string);
        let all = |dir: String| eyes.weigh(&dir, &|_, _| true);
        match family {
            Family::Mac => {
                if eyes.has("brew") {
                    self.weighed("package-cache", brew_leftovers(eyes));
                }
                if let Some(home) = home {
                    let built = format!("{home}/Library/Developer/Xcode/DerivedData");
                    self.weighed("xcode-leftovers", Some(all(built)));
                    let trash = format!("{home}/.Trash");
                    // Diske tam erişimi olmayan terminal çöp kutusunu okuyamaz.
                    let opens = eyes.text(&["ls", "-A", &trash]).is_some();
                    self.weighed("trash", opens.then(|| all(trash)));
                }
            }
            Family::Windows => self.weigh_windows(eyes),
            Family::Termux => {
                let root = eyes.env("PREFIX");
                let root = root.and_then(|prefix| Some(prefix.strip_suffix("/files/usr")?.into()));
                let packages = |root: String| {
                    let dir = format!("{root}/cache/apt/archives");
                    eyes.weigh(&dir, &|name, _| name.ends_with(".deb"))
                };
                self.weighed("package-cache", root.map(packages));
            }
            _ => {
                if let Some(home) = home {
                    let trash = format!("{home}/.local/share/Trash");
                    let trash = all(format!("{trash}/files")) + all(format!("{trash}/info"));
                    self.weighed("trash", Some(trash));
                    let images = all(format!("{home}/.cache/thumbnails"));
                    self.weighed("thumbnails", Some(images));
                }
                if eyes.has("flatpak") {
                    self.weighed("flatpak-unused", unused_parts(eyes));
                }
                let unused = self.unused.as_ref();
                let unused = unused.and_then(|names| packages(eyes, family, names));
                self.weighed("unused-packages", unused);
            }
        }
        self.weigh_dev_caches(eyes, family);
        if eyes.has("docker") {
            self.weighed("docker-unused", docker_leftovers(eyes));
        }
    }

    /// cargo, npm ve pip'in indirdikleri; yerleri değiştirilmişse sayılmaz.
    fn weigh_dev_caches(&mut self, eyes: &dyn Eyes, family: Family) {
        let Some(home) = self.home() else { return };
        let folders = match (family, self.places.get("local")) {
            (Family::Windows, None) => return,
            (Family::Windows, Some(local)) => [
                format!(r"{home}\.cargo\registry\cache"),
                format!(r"{home}\.cargo\registry\src"),
                format!(r"{local}\npm-cache\_cacache"),
                format!(r"{local}\pip\cache"),
            ],
            _ => {
                let pip = match family {
                    Family::Mac => "Library/Caches/pip",
                    _ => ".cache/pip",
                };
                [
                    format!("{home}/.cargo/registry/cache"),
                    format!("{home}/.cargo/registry/src"),
                    format!("{home}/.npm/_cacache"),
                    format!("{home}/{pip}"),
                ]
            }
        };
        let sizes = folders.iter().map(|dir| eyes.weigh(dir, &|_, _| true));
        self.weighed("dev-caches", Some(sizes.sum()));
    }

    fn weigh_windows(&mut self, eyes: &dyn Eyes) {
        // Bir günden yenisi açık bir programın olabilir.
        let kept_from = eyes.now().saturating_sub(DAY);
        let temp = self.places.get("temp");
        let temp = temp.map(|dir| eyes.weigh(dir, &|_, at| at < kept_from));
        self.weighed("temp-files", temp);
        let reports = self.places.get("local").map(|dir| {
            let folders = ["CrashDumps", r"Microsoft\Windows\WER"].into_iter();
            let folders = folders.map(|name| eyes.weigh(&format!(r"{dir}\{name}"), &|_, _| true));
            folders.sum()
        });
        self.weighed("error-reports", reports);
        let trash = eyes.env("SystemDrive").and_then(|drive| {
            let me = eyes.text(&["whoami", "/user", "/fo", "csv", "/nh"])?;
            let id = me.trim().trim_end_matches('"').rsplit('"').next()?;
            let id = id.starts_with("S-1-").then_some(id)?;
            // Klasörün kendi dosyası çöp değildir.
            let is_trash = |name: &str, _| !name.eq_ignore_ascii_case("desktop.ini");
            Some(eyes.weigh(&format!(r"{drive}\$Recycle.Bin\{id}"), &is_trash))
        });
        self.weighed("trash", trash);
    }
}

/// Paket önbelleği boşaltılınca silinecek kurulum dosyaları.
fn cached_packages(eyes: &dyn Eyes, family: Family) -> u64 {
    if family == Family::Pacman {
        // "vim-9.1-1-x86_64.pkg.tar.zst"; kurulu olanın dosyası kalır.
        let kept = eyes.names("/var/lib/pacman/local");
        let goes = |name: &str, _| {
            let whole = name.split_once(".pkg.tar").map(|(name, _)| name);
            let package = whole.and_then(|name| Some(name.rsplit_once('-')?.0));
            package.is_some_and(|package| !kept.iter().any(|name| name == package))
        };
        return eyes.weigh("/var/cache/pacman/pkg", &goes);
    }
    let (folders, package) = match family {
        Family::Dnf => (&["/var/cache/libdnf5", "/var/cache/dnf"][..], ".rpm"),
        Family::Zypper => (&["/var/cache/zypp/packages"][..], ".rpm"),
        _ => (&["/var/cache/apt/archives"][..], ".deb"),
    };
    let folders = folders.iter();
    let packages = folders.map(|dir| eyes.weigh(dir, &|name, _| name.ends_with(package)));
    packages.sum()
}

/// Artık kullanılmayan paketlerin kurulu boyutu.
fn packages(eyes: &dyn Eyes, family: Family, names: &[String]) -> Option<u64> {
    if names.is_empty() {
        return Some(0);
    }
    let (asked, unit) = match family {
        Family::Apt => (
            ["dpkg-query", "-W", "-f=${Installed-Size}\\n"].as_slice(),
            1024,
        ),
        Family::Dnf | Family::Zypper => (["rpm", "-q", "--qf", "%{SIZE}\\n"].as_slice(), 1),
        Family::Pacman => (["pacman", "-Qi"].as_slice(), 1),
        _ => return None,
    };
    let names = names.iter().map(String::as_str);
    let asked: Vec<&str> = asked.iter().copied().chain(names).collect();
    let text = eyes.text(&asked)?;
    let sizes = text.lines().filter_map(|line| match line.split_once(':') {
        // "Installed Size  : 528.79 KiB"
        Some((what, size)) if what.trim() == "Installed Size" => amount(size),
        _ => line.trim().parse().ok(),
    });
    Some(sizes.sum::<u64>() * unit)
}

/// Hiçbir uygulamanın kullanmadığı Flatpak parçaları. Hangileri olduğunu
/// Flatpak'ın kendisi söyler: terminal yokken "Kaldırılsın mı?" sorusuna
/// kendiliğinden "hayır" der.
fn unused_parts(eyes: &dyn Eyes) -> Option<u64> {
    let mut unused: Vec<(String, String)> = Vec::new();
    for whose in ["--user", "--system"] {
        let (_, text) = eyes.run(&["flatpak", "uninstall", whose, "--unused"])?;
        for line in text.lines() {
            // " 1.\t   \torg.kde.Platform\t6.8\tr"
            let fields: Vec<&str> = line.split('\t').map(str::trim).collect();
            if let [number, _, name, branch, ..] = fields[..] {
                if number.ends_with('.') {
                    unused.push((name.into(), branch.into()));
                }
            }
        }
    }
    if unused.is_empty() {
        return Some(0);
    }
    let asked = [
        "flatpak",
        "list",
        "--all",
        "--columns=application,branch,size",
    ];
    let text = eyes.text(&asked)?;
    let size = |line: &str| {
        let mut fields = line.split('\t').map(str::trim);
        let part = (fields.next()?.to_string(), fields.next()?.to_string());
        // Dil dosyalarının yalnızca bir parçası iner, yazan boyut bütünüdür.
        let counted = unused.contains(&part) && !part.0.ends_with(".Locale");
        counted.then(|| amount(fields.next()?))?
    };
    Some(text.lines().filter_map(size).sum())
}

/// Hiçbir kabın kullanmadığı imajlar ve derleme artıkları.
fn docker_leftovers(eyes: &dyn Eyes) -> Option<u64> {
    let text = eyes.text(ASK_DOCKER)?;
    let rows = text.lines().filter_map(|line| line.split_once('\t'));
    let rows = rows.filter(|(kind, _)| ["Images", "Build Cache"].contains(kind));
    let sizes = rows.map(|(_, size)| amount(size.split(" (").next()?));
    sizes.sum()
}

/// `brew cleanup`ın sileceği indirmeler ve eski sürümler.
fn brew_leftovers(eyes: &dyn Eyes) -> Option<u64> {
    let asked = [
        "env",
        "HOMEBREW_NO_AUTO_UPDATE=1",
        "brew",
        "cleanup",
        "--prune=all",
        "-s",
        "-n",
    ];
    let text = eyes.text(&asked)?;
    match text.split("free approximately ").nth(1) {
        Some(rest) => amount(rest.split(" of ").next()?),
        None => Some(0),
    }
}

/// "671.2 MB", "1.5kB" → bayt.
fn amount(text: &str) -> Option<u64> {
    let text = text.trim();
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let (number, unit) = text.split_at(end);
    let unit = match unit.trim() {
        "B" | "bytes" | "byte" => 1.0,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    let bytes = number.parse::<f64>().ok()? * unit;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let bytes = bytes.round() as u64;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::super::super::eyes::fake::{Fake, NOW};
    use super::*;

    const USER_PARTS: &str = "flatpak uninstall --user --unused";
    const SYSTEM_PARTS: &str = "flatpak uninstall --system --unused";
    const PARTS: &str = "flatpak list --all --columns=application,branch,size";
    const DOCKER: &str = "docker system df --format {{.Type}}\t{{.Reclaimable}}";
    const OLD: u64 = NOW - 30 * DAY;

    fn linux() -> Fake {
        Fake {
            files: vec![(
                "/etc/passwd",
                "root:x:0:0:root:/root:/bin/bash\nayse:x:1000:1000::/home/ayse:/bin/bash\n",
            )],
            uid: 1000,
            sizes: vec![
                ("/var/cache/apt/archives", "a.deb", 3_000_000, NOW),
                ("/var/cache/apt/archives", "lock", 1, NOW),
                ("/home/ayse/.cache/thumbnails", "a.png", 290_000, NOW),
                (
                    "/home/ayse/.local/share/Trash/files",
                    "film.mkv",
                    2_000_000,
                    NOW,
                ),
                (
                    "/home/ayse/.local/share/Trash/info",
                    "film.mkv.trashinfo",
                    100,
                    NOW,
                ),
            ],
            ..Fake::default()
        }
    }

    fn look(eyes: &Fake, family: Family) -> Seen {
        let mut seen = Seen::glance(eyes, family);
        seen.finish(eyes, family);
        seen
    }

    #[test]
    fn a_desktop_is_weighed() {
        let seen = look(&linux(), Family::Apt);
        assert_eq!(seen.size_of("package-cache"), Some(3_000_000));
        assert_eq!(seen.size_of("old-logs"), Some(0));
        assert_eq!(seen.size_of("thumbnails"), Some(290_000));
        assert_eq!(seen.size_of("trash"), Some(2_000_100));
        assert_eq!(seen.size_of("flatpak-unused"), None, "flatpak yok");
        assert_eq!(seen.size_of("docker-unused"), None, "docker yok");
    }

    #[test]
    fn without_a_home_nothing_of_it_is_weighed() {
        let mut eyes = linux();
        eyes.files.clear();
        let seen = look(&eyes, Family::Apt);
        assert_eq!(seen.size_of("trash"), None);
        assert_eq!(seen.size_of("thumbnails"), None);
    }

    #[test]
    fn flatpak_itself_says_what_is_unused() {
        let mut eyes = linux();
        eyes.programs = &["flatpak"];
        eyes.answers = vec![
            // Terminal olmayınca kendisi "n" der ve 1 ile biter.
            (USER_PARTS, 1, "\n\n 1.\t   \torg.freedesktop.Platform.GL.default\t25.08\tr\n 2.\t   \torg.freedesktop.Platform\t25.08\tr\n 3.\t   \torg.freedesktop.Platform.Locale\t25.08\tr\n\nProceed with these changes to the user installation? [Y/n]: n\n"),
            (SYSTEM_PARTS, 0, "Nothing unused to uninstall\n"),
            (PARTS, 0, "org.freedesktop.Platform\t25.08\t671.2\u{a0}MB\norg.freedesktop.Platform\t24.08\t600.0\u{a0}MB\norg.freedesktop.Platform.GL.default\t25.08\t1.5\u{a0}GB\norg.freedesktop.Platform.Locale\t25.08\t1.6\u{a0}GB\norg.gimp.GIMP\tstable\t300.0\u{a0}MB\n"),
        ];
        // Dil dosyalarının yalnızca bir parçası iner, yazan boyut bütünüdür.
        let seen = look(&eyes, Family::Dnf);
        assert_eq!(seen.size_of("flatpak-unused"), Some(2_171_200_000));
        eyes.answers[0] = (USER_PARTS, 0, "Nothing unused to uninstall\n");
        assert_eq!(look(&eyes, Family::Dnf).size_of("flatpak-unused"), Some(0));
        eyes.answers.clear();
        assert_eq!(look(&eyes, Family::Dnf).size_of("flatpak-unused"), None);
    }

    #[test]
    fn what_developers_download_is_weighed() {
        let mut eyes = linux();
        let empty = look(&eyes, Family::Apt).size_of("dev-caches");
        assert_eq!(empty, Some(0));
        eyes.sizes = vec![
            ("/home/ayse/.cargo/registry/cache", "serde.crate", 1000, 0),
            ("/home/ayse/.cargo/registry/src", "serde/lib.rs", 200, 0),
            ("/home/ayse/.cargo/registry/index", "sparse", 5000, 0),
            ("/home/ayse/.npm/_cacache", "content", 30, 0),
            ("/home/ayse/.cache/pip", "http", 4, 0),
        ];
        let seen = look(&eyes, Family::Apt);
        assert_eq!(seen.size_of("dev-caches"), Some(1234), "dizini sayılmaz");
    }

    #[test]
    fn docker_says_what_it_can_give_back() {
        let mut eyes = linux();
        eyes.programs = &["docker"];
        eyes.answers = vec![(
            DOCKER,
            0,
            "Images\t60.02MB (99%)\nContainers\t5GB (10%)\nLocal Volumes\t2GB\nBuild Cache\t1.5kB\n",
        )];
        let seen = look(&eyes, Family::Apt);
        assert_eq!(
            seen.size_of("docker-unused"),
            Some(60_021_500),
            "kaplar ve veriler sayılmaz"
        );
        eyes.answers = vec![(DOCKER, 1, "permission denied\n")];
        assert_eq!(look(&eyes, Family::Apt).size_of("docker-unused"), None);
    }

    /// `pacman -Sc` kurulu olanın dosyasını tutar; yalnızca gidecekler sayılır.
    #[test]
    fn arch_keeps_the_files_of_installed_packages() {
        let mut eyes = linux();
        let cache = "/var/cache/pacman/pkg";
        eyes.folders = vec![(
            "/var/lib/pacman/local",
            &["avahi-1:0.9rc5-2", "go-2:1.25.5-1"],
        )];
        eyes.sizes = vec![
            (cache, "avahi-1:0.9rc5-2-x86_64.pkg.tar.zst", 1000, 0),
            (cache, "avahi-1:0.9rc5-2-x86_64.pkg.tar.zst.sig", 1, 0),
            (cache, "avahi-1:0.9rc5-1-x86_64.pkg.tar.zst", 20, 0),
            (cache, "avahi-1:0.9rc5-1-x86_64.pkg.tar.zst.sig", 3, 0),
            (cache, "vim-9.1-1-x86_64.pkg.tar.xz", 400, 0),
            (cache, "not-a-package", 5000, 0),
        ];
        let seen = look(&eyes, Family::Pacman);
        assert_eq!(seen.size_of("package-cache"), Some(423));
    }

    #[test]
    fn unused_packages_are_weighed_by_their_manager() {
        let mut eyes = linux();
        eyes.answers = vec![
            ("apt-get -s autoremove", 0, "Remv a [1]\nRemv b [2]\n"),
            (
                "dpkg-query -W -f=${Installed-Size}\\n a b",
                0,
                "1000\n410\n",
            ),
        ];
        let seen = look(&eyes, Family::Apt);
        assert_eq!(seen.size_of("unused-packages"), Some(1410 * 1024));
        eyes.answers = vec![
            ("dnf -q -C repoquery --unneeded", 0, "a-0:1-2.fc43.x86_64\n"),
            ("rpm -q --qf %{SIZE}\\n a-0:1-2.fc43.x86_64", 0, "4096\n"),
        ];
        let seen = look(&eyes, Family::Dnf);
        assert_eq!(seen.size_of("unused-packages"), Some(4096));
        eyes.answers = vec![
            ("pacman -Qdtq", 0, "btop\nncdu\n"),
            ("pacman -Qi btop ncdu", 0, "Name            : btop\nInstalled Size  : 1.50 MiB\n\nName            : ncdu\nInstalled Size  : 528.79 KiB\n"),
        ];
        let seen = look(&eyes, Family::Pacman);
        assert_eq!(seen.size_of("unused-packages"), Some(1_572_864 + 541_481));
        eyes.answers = vec![("dnf -q -C repoquery --unneeded", 0, "")];
        let seen = look(&eyes, Family::Dnf);
        assert_eq!(seen.size_of("unused-packages"), Some(0));
    }

    #[test]
    fn windows_is_weighed() {
        let eyes = Fake {
            answers: vec![
                (
                    "whoami /user /fo csv /nh",
                    0,
                    "\"pc\\ayse\",\"S-1-5-21-1-2-3-1001\"\r\n",
                ),
                (DOCKER, 0, "Images\t2GB (50%)\nBuild Cache\t0B\n"),
            ],
            env: vec![
                ("TEMP", r"C:\Users\ayse\AppData\Local\Temp"),
                ("LOCALAPPDATA", r"C:\Users\ayse\AppData\Local"),
                ("SystemDrive", "C:"),
                ("USERNAME", "ayse"),
                ("USERPROFILE", r"C:\Users\ayse"),
            ],
            programs: &["docker"],
            sizes: vec![
                (r"C:\Users\ayse\AppData\Local\Temp", "eski.tmp", 500, OLD),
                (
                    r"C:\Users\ayse\AppData\Local\Temp",
                    "yeni.tmp",
                    900,
                    NOW - 60,
                ),
                (r"C:\Users\ayse\AppData\Local\CrashDumps", "a.dmp", 70, OLD),
                (
                    r"C:\Users\ayse\AppData\Local\Microsoft\Windows\WER",
                    "b.wer",
                    7,
                    NOW,
                ),
                (
                    r"C:\$Recycle.Bin\S-1-5-21-1-2-3-1001",
                    "$Rab.mkv",
                    4000,
                    OLD,
                ),
                (
                    r"C:\$Recycle.Bin\S-1-5-21-1-2-3-1001",
                    "desktop.ini",
                    129,
                    OLD,
                ),
            ],
            uid: u32::MAX,
            ..Fake::default()
        };
        let seen = look(&eyes, Family::Windows);
        assert_eq!(
            seen.size_of("temp-files"),
            Some(500),
            "yenisi kullanılıyor olabilir"
        );
        assert_eq!(seen.size_of("error-reports"), Some(77));
        assert_eq!(seen.size_of("trash"), Some(4000));
        assert_eq!(seen.size_of("docker-unused"), Some(2_000_000_000));
        let nothing = look(&Fake::default(), Family::Windows);
        assert!(nothing.sizes.is_empty(), "{:?}", nothing.sizes);
    }

    #[test]
    fn a_mac_is_weighed() {
        const BREW: &str = "env HOMEBREW_NO_AUTO_UPDATE=1 brew cleanup --prune=all -s -n";
        let mut eyes = Fake {
            answers: vec![
                ("id -un", 0, "ayse\n"),
                (BREW, 0, "Would remove: /x (3 files, 1MB)\n==> This operation would free approximately 1.2GB of disk space.\n"),
                ("ls -A /Users/ayse/.Trash", 0, "film.mkv\n"),
            ],
            programs: &["brew"],
            sizes: vec![
                ("/Users/ayse/Library/Developer/Xcode/DerivedData", "a.o", 800, OLD),
                ("/Users/ayse/.Trash", "film.mkv", 600, OLD),
            ],
            uid: 501,
            ..Fake::default()
        };
        let seen = look(&eyes, Family::Mac);
        assert_eq!(seen.size_of("package-cache"), Some(1_200_000_000));
        assert_eq!(seen.size_of("xcode-leftovers"), Some(800));
        assert_eq!(seen.size_of("trash"), Some(600));
        // Diske tam erişimi olmayan terminal çöp kutusunu okuyamaz.
        eyes.answers[1] = (BREW, 0, "");
        eyes.answers[2] = ("ls -A /Users/ayse/.Trash", 1, "Operation not permitted\n");
        let seen = look(&eyes, Family::Mac);
        assert_eq!(seen.size_of("package-cache"), Some(0));
        assert_eq!(seen.size_of("trash"), None);
    }

    #[test]
    fn android_is_weighed() {
        let eyes = Fake {
            env: vec![("PREFIX", "/data/data/com.termux/files/usr")],
            sizes: vec![("/data/data/com.termux/cache/apt/archives", "a.deb", 40, OLD)],
            uid: 10_100,
            ..Fake::default()
        };
        let seen = look(&eyes, Family::Termux);
        assert_eq!(seen.size_of("package-cache"), Some(40));
    }

    #[test]
    fn slow_sizes_stay_until_they_are_weighed_again() {
        let eyes = linux();
        let old = look(&eyes, Family::Apt);
        let mut seen = Seen::glance(&eyes, Family::Apt);
        assert_eq!(seen.size_of("trash"), None);
        seen.sizes.insert("package-cache", 0);
        seen.complete_from(old);
        assert_eq!(seen.size_of("trash"), Some(2_000_100));
        assert_eq!(seen.size_of("package-cache"), Some(0), "yenisi geçerli");
    }

    #[test]
    fn amounts_are_read_in_every_unit() {
        for (text, bytes) in [
            ("0B", 0),
            ("12B", 12),
            ("1.5kB", 1_500),
            ("60.02MB", 60_020_000),
            ("1.2 GB", 1_200_000_000),
            ("1.2\u{a0}GB", 1_200_000_000),
            ("2TB", 2_000_000_000_000),
            ("300 bytes", 300),
        ] {
            assert_eq!(amount(text), Some(bytes), "{text}");
        }
        assert_eq!(amount("yok"), None);
        assert_eq!(amount("5 elma"), None);
    }
}
