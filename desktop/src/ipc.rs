//! "Yeni sekme aç" isteği: Nova → pencere.
//!
//! Pencere, yalnızca kullanıcının erişebildiği bir dizinde Unix soketi açar ve
//! yolunu sekmelere [`SOCKET_ENV`] ile bildirir. `nova-desktop open-tab …` bu
//! sokete bağlanıp isteği yollar. İstek NUL ile ayrılmış alanlardır (argümanlar
//! NUL içeremez); kabuk araya girmez.

use std::ffi::{OsStr, OsString};
use std::fs::DirBuilder;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SOCKET_ENV: &str = "NOVA_DESKTOP_SOCKET";
/// Nova'nın istemci olarak çalıştıracağı ikili (bu programın kendisi).
pub const BIN_ENV: &str = "NOVA_DESKTOP_BIN";

const MAGIC: &[u8] = b"open-tab";
const MAX_REQUEST: u64 = 1024 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTab {
    pub cwd: PathBuf,
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl OpenTab {
    /// `open-tab` alt komutunun argümanları: `--cwd <dizin> -- <program> [argüman…]`.
    pub fn from_cli(mut args: impl Iterator<Item = OsString>) -> Result<Self, String> {
        const USAGE: &str = "kullanım: nova-desktop open-tab --cwd <dizin> -- <program> [argüman…]";
        let mut next = || args.next().ok_or_else(|| USAGE.to_string());
        if next()? != "--cwd" {
            return Err(USAGE.into());
        }
        let cwd = next()?.into();
        if next()? != "--" {
            return Err(USAGE.into());
        }
        let program = next()?.into();
        let request = Self {
            cwd,
            program,
            args: args.collect(),
        };
        request.check()?;
        Ok(request)
    }

    /// Yollar tam olmalı: göreli yol istemcinin değil pencerenin dizinine göre çözülürdü.
    fn check(&self) -> Result<(), String> {
        for path in [&self.cwd, &self.program] {
            if !path.is_absolute() {
                return Err(format!("tam yol bekleniyordu: '{}'", path.display()));
            }
        }
        Ok(())
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        let fields = [self.cwd.as_os_str(), self.program.as_os_str()];
        for field in fields
            .into_iter()
            .chain(self.args.iter().map(OsString::as_os_str))
        {
            out.push(0);
            out.extend_from_slice(field.as_bytes());
        }
        out
    }

    fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut fields = bytes.split(|b| *b == 0);
        if fields.next() != Some(MAGIC) {
            return Err("bilinmeyen istek".into());
        }
        let mut path = |what: &str| {
            fields
                .next()
                .map(|f| PathBuf::from(OsStr::from_bytes(f)))
                .ok_or_else(|| format!("istekte {what} yok"))
        };
        let (cwd, program) = (path("dizin")?, path("program")?);
        let request = Self {
            cwd,
            program,
            args: fields.map(|f| OsString::from_vec(f.to_vec())).collect(),
        };
        request.check()?;
        Ok(request)
    }
}

/// İsteği çalışan pencereye yollar ve kabul edilmesini bekler.
pub fn send(socket: &Path, request: &OpenTab) -> Result<(), String> {
    let io = |e: io::Error| format!("Nova penceresine ulaşılamadı ({}): {e}", socket.display());
    let mut stream = UnixStream::connect(socket).map_err(io)?;
    stream.set_read_timeout(Some(IO_TIMEOUT)).map_err(io)?;
    stream.set_write_timeout(Some(IO_TIMEOUT)).map_err(io)?;
    stream.write_all(&request.encode()).map_err(io)?;
    stream.shutdown(Shutdown::Write).map_err(io)?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply).map_err(io)?;
    match reply.as_str() {
        "ok" => Ok(()),
        "" => Err("Nova penceresi yanıt vermedi".into()),
        other => Err(other.to_string()),
    }
}

/// Pencerenin dinlediği soket; bırakılınca dosyası ve dizini silinir.
pub struct Server {
    dir: PathBuf,
    socket: PathBuf,
}

impl Server {
    /// `on_request` ayrı bir iş parçacığında çağrılır.
    pub fn start(
        base: &Path,
        on_request: impl Fn(OpenTab) -> Result<(), String> + Send + 'static,
    ) -> io::Result<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = base.join(format!("nova-desktop-{}-{nanos}", std::process::id()));
        // Dizin varsa hata verir; başkasının hazırladığı bir dizin kullanılmaz.
        DirBuilder::new().mode(0o700).create(&dir)?;
        let server = Self {
            socket: dir.join("socket"),
            dir,
        };
        let listener = UnixListener::bind(&server.socket)?;
        std::thread::Builder::new()
            .name("nova-desktop-ipc".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let _ = answer(stream, &on_request);
                }
            })?;
        Ok(server)
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_dir(&self.dir);
    }
}

fn answer(
    mut stream: UnixStream,
    on_request: &impl Fn(OpenTab) -> Result<(), String>,
) -> io::Result<()> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut bytes = Vec::new();
    (&stream).take(MAX_REQUEST + 1).read_to_end(&mut bytes)?;
    let result = if bytes.len() as u64 > MAX_REQUEST {
        Err("istek çok büyük".to_string())
    } else {
        OpenTab::decode(&bytes).and_then(on_request)
    };
    let reply = result.err().unwrap_or_else(|| "ok".into());
    stream.write_all(reply.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc;

    fn request(args: &[&str]) -> OpenTab {
        OpenTab {
            cwd: "/tmp".into(),
            program: "/usr/bin/git".into(),
            args: args.iter().map(OsString::from).collect(),
        }
    }

    #[test]
    fn a_request_survives_encoding_with_odd_arguments() {
        let mut req = request(&["log", "", "a b", "; rm -rf /", "ğüşİ\n"]);
        req.args.push(OsString::from_vec(vec![0xff, 0xfe]));
        assert_eq!(OpenTab::decode(&req.encode()), Ok(req));
        assert_eq!(OpenTab::decode(&request(&[]).encode()), Ok(request(&[])));
    }

    #[test]
    fn malformed_requests_are_refused() {
        assert!(OpenTab::decode(b"").is_err());
        assert!(OpenTab::decode(b"close-all\0/tmp\0/bin/ls").is_err());
        assert!(OpenTab::decode(b"open-tab\0/tmp").is_err());
        assert!(OpenTab::decode(b"open-tab\0/tmp\0ls").is_err());
        assert!(OpenTab::decode(b"open-tab\0tmp\0/bin/ls").is_err());
    }

    #[test]
    fn the_command_line_form_is_parsed() {
        let parse = |args: &[&str]| OpenTab::from_cli(args.iter().map(OsString::from));
        assert_eq!(
            parse(&["--cwd", "/tmp", "--", "/usr/bin/git", "--cwd", "--"]),
            Ok(request(&["--cwd", "--"]))
        );
        assert!(parse(&["--cwd", "/tmp", "/usr/bin/git"]).is_err());
        assert!(parse(&["--cwd", "/tmp", "--"]).is_err());
        assert!(parse(&["--cwd", "/tmp", "--", "git"]).is_err());
    }

    #[test]
    fn a_sent_request_reaches_the_window_and_errors_come_back() {
        let (tx, rx) = mpsc::channel();
        let server = Server::start(&std::env::temp_dir(), move |req| {
            if req.args.is_empty() {
                return Err("boş".into());
            }
            tx.send(req).map_err(|e| e.to_string())
        })
        .unwrap();
        let mode = std::fs::metadata(&server.dir).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "soket dizini yalnızca kullanıcının");

        send(server.socket(), &request(&["status"])).unwrap();
        assert_eq!(rx.recv().unwrap(), request(&["status"]));
        assert_eq!(send(server.socket(), &request(&[])), Err("boş".to_string()));

        let (dir, socket) = (server.dir.clone(), server.socket.clone());
        drop(server);
        assert!(!dir.exists());
        assert!(send(&socket, &request(&["x"])).is_err());
    }
}
