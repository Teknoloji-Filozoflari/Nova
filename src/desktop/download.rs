//! GitHub'daki sürüm sayfasından paket indirme.
//!
//! Dosyanın o sürümdeki adı ve özeti aynı sayfadaki `SHA256SUMS`ta yazar;
//! özeti tutmayan dosya diskte kalmaz.
//!
//! Yalnızca önizlemesi çıkmış uygulamanın "son sürüm" sayfası yoktur; o zaman
//! önizlemenin kendi sayfasına bakılır.

use crate::store::install::{verify_checksum, Downloader, InstallError};
use std::path::PathBuf;

/// İndirilecek paket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    /// "sahip/depo".
    pub repo: String,
    /// Daha sürümü çıkmadıysa önizlemenin durduğu sayfanın etiketi.
    pub preview: Option<String>,
    /// Dosyanın adı; `*` sürüm yerinedir.
    pub file: String,
    pub to: PathBuf,
}

const SUMS: &str = "SHA256SUMS";
/// Bazı depolar listeyi bu adla yayımlar.
const SUMS_TXT: &str = "SHA256SUMS.txt";

impl Download {
    /// Son sürümün dosyasını indirir. Özeti tutmuyorsa siler.
    pub fn fetch(&self, downloader: &dyn Downloader) -> Result<(), InstallError> {
        let (page, sums) = self.sums(downloader)?;
        let Some((sum, name)) = self.find_in(&sums) else {
            let why = format!("{SUMS} içinde {} yok", self.file);
            return Err(InstallError::Download(why));
        };
        downloader.download(&format!("{page}/{name}"), &self.to)?;
        verify_checksum(&self.to, sum).inspect_err(|_| {
            let _ = std::fs::remove_file(&self.to);
        })
    }

    /// Dosyaların durduğu sayfa ve oradaki özetler. Yalnızca yerinde olmayan
    /// liste başka yerde aranır; hepsi yoksa ilkinin hatası söylenir.
    fn sums(&self, downloader: &dyn Downloader) -> Result<(String, String), InstallError> {
        let releases = format!("https://github.com/{}/releases", self.repo);
        let preview = self.preview.as_ref();
        let preview = preview.map(|tag| format!("{releases}/download/{tag}"));
        let pages = [Some(format!("{releases}/latest/download")), preview];
        let list = self.to.with_extension("sha256");
        let mut first = None;
        for page in pages.into_iter().flatten() {
            for name in [SUMS, SUMS_TXT] {
                match downloader.download(&format!("{page}/{name}"), &list) {
                    Ok(_) => {
                        let sums = std::fs::read_to_string(&list);
                        let _ = std::fs::remove_file(&list);
                        let failed = |error| InstallError::Download(format!("{name}: {error}"));
                        return Ok((page, sums.map_err(failed)?));
                    }
                    Err(error) if is_missing(&error) => {
                        first.get_or_insert(error);
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        Err(first.unwrap_or_else(|| InstallError::Internal("sayfa yok".into())))
    }

    /// Dosyanın özeti ve o sürümdeki adı.
    fn find_in<'a>(&self, sums: &'a str) -> Option<(&'a str, &'a str)> {
        let (before, after) = self.file.split_once('*').unwrap_or((&self.file, ""));
        let whole = !self.file.contains('*');
        let fits = |name: &str| {
            let plain = |c: char| c.is_ascii_alphanumeric() || "._+-".contains(c);
            let version = name.strip_prefix(before);
            let version = version.and_then(|rest| rest.strip_suffix(after));
            name.chars().all(plain) && version.is_some_and(|version| version.is_empty() == whole)
        };
        sums.lines().find_map(|line| {
            let (sum, name) = line.split_once(char::is_whitespace)?;
            let name = name.trim().trim_start_matches('*');
            let name = name.strip_prefix("./").unwrap_or(name);
            fits(name).then_some((sum, name))
        })
    }
}

/// Sunucu yanıt verdi ama dosya orada yok.
fn is_missing(error: &InstallError) -> bool {
    matches!(error, InstallError::Network(why) if why.ends_with("http status: 404"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const PAGE: &str = "https://github.com/Teknoloji-Filozoflari/Deneme/releases/latest/download";
    const PREVIEW: &str =
        "https://github.com/Teknoloji-Filozoflari/Deneme/releases/download/onizleme";

    /// İnternet yerine bellek.
    struct Shelf(Vec<(&'static str, &'static str)>);

    impl Downloader for Shelf {
        fn download(&self, url: &str, to: &Path) -> Result<PathBuf, InstallError> {
            // Önizlemenin dosyaları rafta "onizleme/…" diye durur.
            let name = match url.strip_prefix(PREVIEW) {
                Some(name) => format!("onizleme{name}"),
                None => url.strip_prefix(PAGE).unwrap()[1..].into(),
            };
            let found = self.0.iter().find(|(file, _)| *file == name);
            let missing = format!("'{url}' indirilemedi: http status: 404");
            let (_, text) = found.ok_or(InstallError::Network(missing))?;
            if *text == "kopuk" {
                return Err(InstallError::Network("bağlantı koptu".into()));
            }
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, text).unwrap();
            Ok(to.into())
        }
    }

    /// "abc" yazan dosyanın özeti.
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn download(test: &str, file: &str) -> Download {
        let folder = std::env::temp_dir().join(format!("nova-indir-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Download {
            repo: "Teknoloji-Filozoflari/Deneme".into(),
            preview: None,
            file: file.into(),
            to: folder.join("deneme.deb"),
        }
    }

    const SUMS_OF_ABC: &str =
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  deneme.deb\n";

    fn fetched(test: &str, preview: bool, shelf: Vec<(&'static str, &'static str)>) -> String {
        let mut wanted = download(test, "deneme.deb");
        wanted.preview = preview.then(|| "onizleme".into());
        let done = wanted.fetch(&Shelf(shelf));
        let text = done.map(|()| std::fs::read_to_string(&wanted.to).unwrap());
        let _ = std::fs::remove_dir_all(wanted.to.parent().unwrap());
        text.unwrap_or_else(|error| error.to_string())
    }

    /// Bazı depolar aynı listeyi `.txt` uzantısıyla yayımlar.
    #[test]
    fn the_list_may_end_with_txt() {
        let shelf = vec![("SHA256SUMS.txt", SUMS_OF_ABC), ("deneme.deb", "abc")];
        assert_eq!(fetched("txt", false, shelf), "abc");
    }

    /// Önizlemenin sayfası "son sürüm" sayılmaz; asıl sürüm çıkınca o kurulur.
    #[test]
    fn a_preview_is_used_until_there_is_a_version() {
        let preview = ("onizleme/SHA256SUMS", SUMS_OF_ABC);
        let shelf = vec![preview, ("onizleme/deneme.deb", "abc")];
        assert_eq!(fetched("onizleme", true, shelf.clone()), "abc");
        let missing = fetched("onizlemesiz", false, shelf);
        assert!(missing.contains("status: 404"), "{missing}");
        let both = vec![
            preview,
            ("onizleme/deneme.deb", "eski"),
            ("SHA256SUMS", SUMS_OF_ABC),
            ("deneme.deb", "abc"),
        ];
        assert_eq!(fetched("surum", true, both), "abc");
    }

    /// Bağlantı koptuysa eski önizleme kurulmaz, hata söylenir.
    #[test]
    fn a_lost_connection_does_not_lead_to_the_preview() {
        let shelf = vec![
            ("SHA256SUMS", "kopuk"),
            ("onizleme/SHA256SUMS", SUMS_OF_ABC),
            ("onizleme/deneme.deb", "abc"),
        ];
        assert_eq!(fetched("kopuk", true, shelf), "ağ hatası: bağlantı koptu");
    }

    #[test]
    fn the_file_of_the_latest_version_is_fetched_and_checked() {
        let sums = concat!(
            "0000000000000000000000000000000000000000000000000000000000000000  ./deneme-1.2.rpm\n",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  ./deneme_1.2-1_amd64.deb\n",
        );
        let shelf = Shelf(vec![
            ("SHA256SUMS", sums),
            ("deneme_1.2-1_amd64.deb", "abc"),
        ]);
        let wanted = download("tutan", "deneme_*_amd64.deb");
        wanted.fetch(&shelf).unwrap();
        assert_eq!(std::fs::read_to_string(&wanted.to).unwrap(), "abc");
        let folder = wanted.to.parent().unwrap();
        assert_eq!(
            std::fs::read_dir(folder).unwrap().count(),
            1,
            "özet dosyası kalmış"
        );
        std::fs::remove_dir_all(folder).unwrap();
        assert_eq!(ABC.len(), 64);
    }

    #[test]
    fn a_file_that_does_not_match_is_thrown_away() {
        let sums = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad *deneme.deb\n";
        let shelf = Shelf(vec![("SHA256SUMS", sums), ("deneme.deb", "başka")]);
        let wanted = download("tutmayan", "deneme.deb");
        assert!(wanted.fetch(&shelf).is_err());
        assert!(!wanted.to.exists());
        std::fs::remove_dir_all(wanted.to.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_file_without_a_sum_is_not_fetched() {
        let bad = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  ../deneme_x_amd64.deb\n";
        let shelf = Shelf(vec![("SHA256SUMS", bad)]);
        let wanted = download("yok", "deneme_*_amd64.deb");
        let error = wanted.fetch(&shelf).unwrap_err().to_string();
        assert!(error.contains("SHA256SUMS"), "{error}");
        assert!(!wanted.to.exists());
        let _ = std::fs::remove_dir_all(wanted.to.parent().unwrap());
    }
}
