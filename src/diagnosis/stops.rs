//! Makine en son nasıl kapandı? Kayıtta ne yazıyorsa o söylenir.

/// Kapanışın biçimi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum How {
    /// Önceki kapanışın kaydı yok.
    #[default]
    Unknown,
    /// Birinin ya da bir programın isteğiyle, düzgün. Yeniden mi başladı?
    /// Kayıtta yazmıyorsa yoktur.
    Asked(Option<bool>),
    /// Kayıt birden kesilmiş: elektrik, fiş, düğme ya da donma.
    Cut,
    /// Önce bellek bitmiş, sonra kayıt kesilmiş.
    Memory,
    /// Çekirdek ya da Windows çökmüş; kodu varsa yanında.
    Crash(Option<String>),
    Heat,
    /// Uykuya geçmiş, uyanmamış.
    Asleep,
    /// Kapatma düğmesine basılı tutulmuş.
    Held,
    /// Elektriği kesilmiş.
    NoPower,
    /// macOS'un anlamı açıklanmamış kodu.
    Code(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// Kapatma düğmesine basılmış.
    Button,
    /// Kendiliğinden güncelleme.
    Updates,
    /// Bu hesap ya da program.
    Named(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stop {
    pub how: How,
    pub who: Option<Who>,
    /// Kapanmadan önceki son kayıt: "2026-12-30 23:11".
    pub last: Option<String>,
    /// Yeniden açıldığı an.
    pub back: Option<String>,
    /// Bellek bitince kapatılan program.
    pub killed: Option<String>,
}

/// Kapanırken yazılanlardan sonra kayıt bu kadar satır daha sürebilir.
const NEAR_THE_END: usize = 60;

/// `journalctl -o short-iso` satırı: zaman, yazan program, yazdığı.
struct Entry<'a> {
    at: String,
    by: &'a str,
    text: &'a str,
}

fn entry(line: &str) -> Option<Entry<'_>> {
    let mut words = line.splitn(4, ' ');
    let at = moment(words.next()?)?;
    let _host = words.next()?;
    let by = words.next()?;
    let by = by.split(['[', ':']).next().unwrap_or(by);
    Some(Entry {
        at,
        by,
        text: words.next().unwrap_or_default(),
    })
}

/// `2026-12-30T23:11:05+0300` → `2026-12-30 23:11`.
fn moment(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes
            .get(range)
            .is_some_and(|part| part.iter().all(u8::is_ascii_digit))
    };
    let is_date = digits(0..4) && digits(5..7) && digits(8..10) && digits(11..13) && digits(14..16);
    let is_date = is_date && bytes[4] == b'-' && bytes[13] == b':';
    is_date.then(|| format!("{} {}", &text[..10], &text[11..16]))
}

/// `sudo` ile verilen kapatma komutunun sahibi.
fn ordered_by(entry: &Entry) -> Option<Who> {
    if entry.by != "sudo" {
        return None;
    }
    let command = entry.text.split_once("COMMAND=")?.1;
    let mut words = command.split_whitespace();
    let program = words.next()?.rsplit('/').next()?;
    let asks = match program {
        "reboot" | "poweroff" | "shutdown" | "halt" | "init" => true,
        "systemctl" => words.any(|word| ["reboot", "poweroff", "halt", "kexec"].contains(&word)),
        _ => false,
    };
    let name = entry.text.split(':').next()?.trim();
    asks.then(|| Who::Named(name.into()))
}

/// Linux: önceki açılışın son satırları, çekirdeğin o açılıştaki uyarıları ve
/// `journalctl --list-boots`.
pub fn from_journal(boots: &str, end: &str, kernel: &str) -> Stop {
    let entries: Vec<Entry> = end.lines().filter_map(entry).collect();
    let Some(last) = entries.last() else {
        return Stop::default();
    };
    let near = &entries[entries.len().saturating_sub(NEAR_THE_END)..];
    let says = |by: &[&str], texts: &[&str]| {
        near.iter().any(|entry| {
            by.contains(&entry.by) && texts.iter().any(|text| entry.text.contains(text))
        })
    };
    let restarts = says(
        &["systemd-logind", "systemd"],
        &["rebooting", "will reboot", "System Reboot", "reboot.target"],
    );
    let goes_off = says(
        &["systemd-logind", "systemd"],
        &[
            "powering down",
            "will power off",
            "powered off",
            "Power-Off",
            "Power Off",
            "poweroff.target",
            "System is halting",
        ],
    );
    let ends = says(
        &["systemd-journald", "systemd-shutdown"],
        &["Journal stopped", "Syncing"],
    ) || says(&["systemd"], &["System Shutdown", "Shutting down."]);
    // Eskiden yeniye bakılır; çekirdeğin satırları önceki açılışındır.
    let kernel: Vec<Entry> = kernel.lines().filter_map(entry).collect();
    let warned = |texts: &[&str]| {
        kernel.iter().chain(near).any(|entry| {
            let text = entry.text.to_lowercase();
            entry.by == "kernel" && texts.iter().any(|known| text.contains(known))
        })
    };
    // Tek bir konteynerin sınırının dolması makinenin belleği bitti demek değildir.
    let killed = kernel.iter().rev().find_map(|entry| {
        let text = entry.text.strip_prefix("Out of memory: Kill")?;
        let name = text.split_once('(')?.1.split_once(')')?.0;
        Some(name.to_string())
    });
    let slept = near
        .iter()
        .rposition(|entry| entry.text.contains("PM: suspend entry"));
    let woke = near
        .iter()
        .rposition(|entry| entry.text.contains("PM: suspend exit"));
    let how = if warned(&["kernel panic"]) {
        How::Crash(None)
    } else if warned(&[
        "critical temperature reached",
        "reached critical temperature",
        "thermal shutdown",
        "temperature too high",
    ]) {
        How::Heat
    } else if restarts || goes_off {
        How::Asked(Some(restarts))
    } else if ends {
        How::Asked(None)
    } else if slept > woke {
        How::Asleep
    } else if killed.is_some() {
        How::Memory
    } else {
        How::Cut
    };
    let who = || {
        let button = says(&["systemd-logind"], &["Power key pressed"]);
        let updates = near.iter().any(|entry| {
            ["unattended-upgr", "dnf-automatic", "unattended-upgrade"].contains(&entry.by)
                && entry.text.to_lowercase().contains("reboot")
        });
        match () {
            () if button => Some(Who::Button),
            () if updates => Some(Who::Updates),
            () => near.iter().rev().find_map(ordered_by),
        }
    };
    Stop {
        who: matches!(how, How::Asked(_)).then(who).flatten(),
        how,
        last: Some(last.at.clone()),
        back: this_boot(boots),
        killed,
    }
}

/// `--list-boots` listesinde şimdiki açılışın başladığı an.
fn this_boot(boots: &str) -> Option<String> {
    let line = boots
        .lines()
        .find(|line| line.split_whitespace().next() == Some("0"))?;
    let mut words = line.split_whitespace();
    let day = words.find(|word| moment(&format!("{word}T00:00")).is_some())?;
    moment(&format!("{day}T{}", words.next()?))
}

/// Windows: Nova'nın PowerShell satırı "olay zaman değer|değer|…" yazar, en
/// yenisi üstte.
pub fn from_windows(text: &str) -> Stop {
    let mut stop = Stop::default();
    for line in text.lines() {
        let mut words = line.trim().splitn(3, ' ');
        let (Some(id), Some(at)) = (words.next(), words.next().and_then(moment)) else {
            continue;
        };
        let values: Vec<&str> = words.next().unwrap_or_default().split('|').collect();
        let value = |n: usize| values.get(n).map(|text| text.trim()).unwrap_or_default();
        let known = stop.how != How::Unknown;
        match id {
            // Açılınca yazılır: bir önceki kapanış düzgün değildi.
            "41" if !known => {
                stop.back = Some(at);
                stop.how = match (value(0), value(5), value(6)) {
                    (code, _, _) if !["", "0"].contains(&code) => {
                        let code = code.parse::<u32>().map(|code| format!("0x{code:X}"));
                        How::Crash(code.ok())
                    }
                    (_, _, held) if !["", "0"].contains(&held) => How::Held,
                    (_, asleep, _) if !["", "0", "False"].contains(&asleep) => How::Asleep,
                    _ => How::Cut,
                };
            }
            // Kapanmadan önce yazılır: kim, neden istedi?
            "1074" if !known => {
                stop.how = How::Asked(None);
                stop.last = Some(at);
                let program = value(0).rsplit('\\').next().unwrap_or_default();
                let program = program.split(" (").next().unwrap_or_default();
                let updates = [
                    "TrustedInstaller.exe",
                    "MoUsoCoreWorker.exe",
                    "UsoClient.exe",
                ];
                let user = value(6).rsplit('\\').next();
                stop.who = match user.filter(|user| !user.is_empty()) {
                    _ if updates
                        .iter()
                        .any(|name| name.eq_ignore_ascii_case(program)) =>
                    {
                        Some(Who::Updates)
                    }
                    Some(user) => Some(Who::Named(user.into())),
                    None => None,
                };
            }
            // Bellek, bulunan kapanıştan önceki son olaysa onunla ilgilidir.
            "2004" if known => {
                if stop.how == How::Cut {
                    stop.how = How::Memory;
                }
                break;
            }
            "41" | "1074" => break,
            _ => {}
        }
    }
    stop
}

/// macOS: `log show --last boot` içindeki "Previous shutdown cause: 5".
pub fn from_mac(text: &str) -> Stop {
    let cause = |line: &str| {
        let code = line.split_once("Previous shutdown cause: ")?.1.trim();
        Some((moment(line).or_else(|| spaced(line)), code.to_string()))
    };
    let Some((back, code)) = text.lines().filter_map(cause).next_back() else {
        return Stop::default();
    };
    let how = match code.as_str() {
        "5" => How::Asked(None),
        "3" => How::Held,
        "0" => How::NoPower,
        _ => How::Code(code),
    };
    Stop {
        how,
        back,
        ..Stop::default()
    }
}

/// `2026-12-30 23:11:05.123+0300`.
fn spaced(line: &str) -> Option<String> {
    let mut words = line.split_whitespace();
    moment(&format!("{}T{}", words.next()?, words.next()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOTS: &str = "\
IDX BOOT ID                          FIRST ENTRY                 LAST ENTRY
 -1 5e1b2c Mon 2026-12-28 10:00:01 +03 Wed 2026-12-30 23:11:05 +03
  0 77aa01 Wed 2026-12-30 23:15:40 +03 Thu 2026-12-31 09:00:00 +03
";

    fn journal(lines: &[&str]) -> String {
        let line = |text: &&str| format!("2026-12-30T23:11:05+0300 ev {text}\n");
        lines.iter().map(line).collect()
    }

    const BUSY: &str = "nginx[812]: 10.0.0.3 GET / 200";

    #[test]
    fn someone_restarted_it() {
        let end = journal(&[
            BUSY,
            "sudo[901]:     ayse : TTY=pts/0 ; PWD=/home/ayse ; USER=root ; COMMAND=/usr/sbin/reboot",
            "systemd-logind[500]: System is rebooting.",
            "systemd[1]: Stopped nginx.service - A web server.",
            "systemd[1]: Reached target reboot.target - System Reboot.",
            "systemd-journald[210]: Journal stopped",
        ]);
        let stop = from_journal(BOOTS, &end, "");
        assert_eq!(stop.how, How::Asked(Some(true)));
        assert_eq!(stop.who, Some(Who::Named("ayse".into())));
        assert_eq!(stop.last.as_deref(), Some("2026-12-30 23:11"));
        assert_eq!(stop.back.as_deref(), Some("2026-12-30 23:15"));
    }

    #[test]
    fn the_button_turned_it_off() {
        let end = journal(&[
            "systemd-logind[500]: Power key pressed short.",
            "systemd-logind[500]: System is powering down.",
            "systemd-shutdown[1]: Syncing filesystems and block devices.",
        ]);
        let stop = from_journal(BOOTS, &end, "");
        assert_eq!(
            (stop.how, stop.who),
            (How::Asked(Some(false)), Some(Who::Button))
        );
    }

    /// Kaydın ortasında kapanışı andıran söz, düzgün kapandığını göstermez.
    #[test]
    fn a_log_that_just_stops_is_a_cut() {
        let stop = from_journal(BOOTS, &journal(&[BUSY, BUSY]), "");
        assert_eq!((stop.how, stop.who, stop.killed), (How::Cut, None, None));
        let end = journal(&[BUSY, "app[7]: System is rebooting. Journal stopped"]);
        assert_eq!(from_journal(BOOTS, &end, "").how, How::Cut);
        // Kapanmayı isteyip vazgeçen komut da yetmez.
        let end = journal(&[
            "sudo[1]: ayse : USER=root ; COMMAND=/usr/sbin/shutdown -c",
            BUSY,
        ]);
        let stop = from_journal(BOOTS, &end, "");
        assert_eq!((stop.how, stop.who), (How::Cut, None));
    }

    #[test]
    fn memory_ran_out() {
        let kernel = journal(&[
            "kernel: Out of memory: Killed process 4120 (java) total-vm:9000kB, anon-rss:1kB",
        ]);
        let stop = from_journal(BOOTS, &journal(&[BUSY]), &kernel);
        assert_eq!(
            (stop.how, stop.killed.as_deref()),
            (How::Memory, Some("java"))
        );
        // Düzgün kapandıysa neden bellek değildir; yine de bilinsin.
        let end = journal(&["systemd-logind[5]: System is powering down."]);
        let stop = from_journal(BOOTS, &end, &kernel);
        assert_eq!(stop.how, How::Asked(Some(false)));
        assert_eq!(stop.killed.as_deref(), Some("java"));
        // Bir konteynerin sınırı makinenin belleği değildir.
        let one =
            journal(&["kernel: Memory cgroup out of memory: Killed process 9 (node) total-vm:1kB"]);
        let stop = from_journal(BOOTS, &journal(&[BUSY]), &one);
        assert_eq!((stop.how, stop.killed), (How::Cut, None));
    }

    #[test]
    fn heat_crash_and_sleep_are_told_apart() {
        let kernel = |text: &str| journal(&[&format!("kernel: {text}")]);
        let how = |text: &str| from_journal(BOOTS, &journal(&[BUSY]), &kernel(text)).how;
        assert_eq!(
            how("thermal thermal_zone0: acpitz: critical temperature reached, shutting down"),
            How::Heat
        );
        assert_eq!(
            how("Kernel panic - not syncing: Fatal exception"),
            How::Crash(None)
        );
        let slept = journal(&[BUSY, "kernel: PM: suspend entry (deep)"]);
        assert_eq!(from_journal(BOOTS, &slept, "").how, How::Asleep);
        let woke = format!("{slept}{}", journal(&["kernel: PM: suspend exit", BUSY]));
        assert_eq!(from_journal(BOOTS, &woke, "").how, How::Cut);
    }

    #[test]
    fn without_a_record_nothing_is_guessed() {
        let text =
            "Specifying boot ID or boot offset has no effect, no persistent journal was found.";
        assert_eq!(from_journal("", text, "-- No entries --"), Stop::default());
        assert_eq!(from_journal("", "", "").how, How::Unknown);
        assert_eq!(from_windows("").how, How::Unknown);
        assert_eq!(from_mac("Timestamp  Thread Type\n").how, How::Unknown);
    }

    #[test]
    fn windows_tells_how_it_went_off() {
        let cut = "41 2026-12-30T23:15:40 0|0|0|0|0|0|0|1\r\n1074 2026-12-29T10:00:00 C:\\x.exe (PC)|PC|a|0x0|restart||PC\\ayse";
        let stop = from_windows(cut);
        assert_eq!((stop.how, stop.who), (How::Cut, None));
        assert_eq!(stop.back.as_deref(), Some("2026-12-30 23:15"));
        let how = |text: &str| from_windows(text).how;
        assert_eq!(
            how("41 2026-12-30T23:15:40 278|1|2|3|4|0|0|1"),
            How::Crash(Some("0x116".into()))
        );
        assert_eq!(
            how("41 2026-12-30T23:15:40 0|0|0|0|0|0|133800000000|1"),
            How::Held
        );
        assert_eq!(how("41 2026-12-30T23:15:40 0|0|0|0|0|4|0|1"), How::Asleep);
        assert_eq!(
            how("41 2026-12-30T23:15:40 0|0|0|0|0|0|0|1\n2004 2026-12-30T23:10:00 x"),
            How::Memory
        );
        // Şimdi biten bellek önceki kapanışın nedeni değildir.
        assert_eq!(
            how("2004 2026-12-31T08:00:00 x\n41 2026-12-30T23:15:40 0|0|0|0|0|0|0|1"),
            How::Cut
        );
        let asked = "1074 2026-12-30T18:00:00 C:\\Windows\\System32\\RuntimeBroker.exe (PC)|PC|Other|0x0|power off||PC\\ayse";
        let stop = from_windows(asked);
        assert_eq!(
            (stop.how, stop.who),
            (How::Asked(None), Some(Who::Named("ayse".into())))
        );
        assert_eq!(stop.last.as_deref(), Some("2026-12-30 18:00"));
        let updates = "1074 2026-12-30T18:00:00 C:\\Windows\\servicing\\TrustedInstaller.exe (PC)|PC|OS|0x8|restart||NT AUTHORITY\\SYSTEM";
        assert_eq!(from_windows(updates).who, Some(Who::Updates));
    }

    #[test]
    fn a_mac_writes_a_code() {
        let text = |code: &str| {
            format!("Timestamp Type\n2026-12-30 23:15:40.123456+0300 0x0 Default 0x0 0 0 kernel: (AppleSMC) Previous shutdown cause: {code}\n")
        };
        assert_eq!(from_mac(&text("5")).how, How::Asked(None));
        assert_eq!(from_mac(&text("3")).how, How::Held);
        assert_eq!(from_mac(&text("0")).how, How::NoPower);
        let stop = from_mac(&text("-128"));
        assert_eq!(stop.how, How::Code("-128".into()));
        assert_eq!(stop.back.as_deref(), Some("2026-12-30 23:15"));
    }
}
