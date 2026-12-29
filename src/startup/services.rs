//! Linux servisleri: kullanıcınınkiler ile sistemin parçaları.
//!
//! Kapatılan bir servis yüzünden sunucuya girilemez olmasın diye, tanınmayan
//! servis sistemin sayılır.

use super::{Starter, Startup, State, Switch};
use crate::content;
use crate::settings::Eyes;
use std::collections::BTreeMap;

const LIST: [&str; 7] = [
    "systemctl",
    "list-unit-files",
    "--type=service,socket,path",
    "--state=enabled,disabled",
    "--plain",
    "--no-legend",
    "--no-pager",
];
const SHOW: [&str; 5] = [
    "systemctl",
    "show",
    "--property=Id,Description,FragmentPath,ActiveState,DefaultDependencies,Before",
    "--no-pager",
    "--",
];

/// Elle kurulan servislerin durduğu yerler.
const OWN_FOLDERS: [&str; 2] = ["/etc/systemd/system/", "/usr/local/lib/systemd/system/"];

/// Sunucuya girmenin, ağın, saatin, günlüğün ve bulut sağlayıcının parçaları.
/// Kendi klasörlerine kurulsalar da kullanıcının servisi sayılmazlar.
const PARTS: [&str; 44] = [
    "NetworkManager",
    "acpid",
    "amazon-",
    "anacron",
    "apparmor",
    "auditd",
    "azure",
    "chrony",
    "cloud-",
    "cloudflared",
    "cron",
    "dbus",
    "do-agent",
    "droplet-agent",
    "firewalld",
    "getty",
    "google-",
    "iptables",
    "iwd",
    "keyboard-setup",
    "netbird",
    "netfilter",
    "networking",
    "networkd",
    "nftables",
    "ntp",
    "oracle-cloud",
    "openvpn",
    "polkit",
    "qemu-guest-agent",
    "rsyslog",
    "serial-getty",
    "ssh",
    "strongswan",
    "sysstat",
    "systemd-",
    "tailscale",
    "teleport",
    "ufw",
    "unattended-upgrades",
    "waagent",
    "walinuxagent",
    "wg-quick",
    "zerotier",
];

/// Bunlardan önce başlayan servis açılışın kendisindendir.
const EARLY: [&str; 6] = [
    "sysinit.target",
    "basic.target",
    "local-fs.target",
    "network-pre.target",
    "network.target",
    "network-online.target",
];

/// Birimin gerekenleri.
#[derive(Default)]
struct Unit {
    about: String,
    path: String,
    active: String,
    early: bool,
}

/// Aynı adın servisi, soketi ve izlediği dosya. İçlerinden biri açıksa servis
/// yine başlar.
#[derive(Default)]
struct Group {
    /// Birim ve açık mı?
    units: Vec<(String, bool)>,
}

pub(super) fn startup(eyes: &dyn Eyes, language: &str) -> Startup {
    // systemd kurulu olsa da makineyi o başlatmamış olabilir (Docker, WSL).
    if !eyes.has("systemctl") || eyes.changed("/run/systemd/system").is_none() {
        return Startup::default();
    }
    let Some((_, listed)) = eyes.run(&LIST) else {
        return Startup::default();
    };
    let mut groups: BTreeMap<&str, Group> = BTreeMap::new();
    for line in listed.lines() {
        let mut words = line.split_whitespace();
        let (Some(unit), Some(state)) = (words.next(), words.next()) else {
            continue;
        };
        let Some((name, _)) = unit.rsplit_once('.') else {
            continue;
        };
        let group = groups.entry(name).or_default();
        group.units.push((unit.into(), state == "enabled"));
    }
    let asked: Vec<&str> = groups
        .iter()
        .filter(|(name, _)| !is_part(name))
        .flat_map(|(_, group)| group.units.iter().map(|(unit, _)| unit.as_str()))
        .collect();
    let units = match asked.is_empty() {
        true => BTreeMap::new(),
        false => {
            let answer = eyes.run(&[&SHOW[..], &asked].concat());
            units(&answer.unwrap_or_default().1)
        }
    };

    let mut found = Startup::default();
    for (name, group) in &groups {
        match starter(name, group, &units, language) {
            Some(starter) => found.services.push(starter),
            None if group.units.iter().any(|(_, on)| *on) => {
                found.parts.push(name.trim_end_matches('@').into());
            }
            None => {}
        }
    }
    found
}

/// Adından sistemin parçası olduğu belli mi? Kalıp birimler (`getty@`) tek
/// başına başlamaz.
fn is_part(name: &str) -> bool {
    name.ends_with('@') || PARTS.iter().any(|part| name.starts_with(part))
}

/// Kullanıcının servisi; sistemin parçasıysa yoktur.
fn starter(
    name: &str,
    group: &Group,
    units: &BTreeMap<String, Unit>,
    language: &str,
) -> Option<Starter> {
    let shown: Vec<&Unit> = group
        .units
        .iter()
        .filter_map(|(unit, _)| units.get(unit))
        .collect();
    let first = shown.first().filter(|_| !is_part(name))?;
    let known = content::startup().service(name);
    let own = shown.iter().all(|unit| {
        !unit.early
            && OWN_FOLDERS
                .iter()
                .any(|folder| unit.path.starts_with(folder))
    });
    if known.is_none() && !own {
        return None;
    }
    let is_active = |kind: &str, state: &str| {
        let mut own = group.units.iter().filter(|(unit, _)| unit.ends_with(kind));
        own.any(|(unit, _)| units.get(unit).is_some_and(|unit| unit.active == state))
    };
    let state = if is_active("", "failed") {
        State::Failed
    } else if is_active(".service", "active") {
        State::Running
    } else if is_active("", "active") {
        State::Waiting
    } else {
        State::Stopped
    };
    let all = |kind: &str| {
        let own = group.units.iter().filter(|(unit, _)| unit.ends_with(kind));
        own.map(|(unit, _)| unit.clone()).collect::<Vec<_>>()
    };
    let services = all(".service");
    let enabled = group.units.iter().filter(|(_, on)| *on);
    let off: Vec<String> = enabled.map(|(unit, _)| unit.clone()).collect();
    Some(Starter {
        id: format!("service:{name}"),
        name: name.into(),
        on: !off.is_empty(),
        state: Some(state),
        about: match known {
            Some(text) => text.pick(language).into(),
            None => first.about.clone(),
        },
        switch: Switch::Units {
            // Servis açılınca kendi soketini de açar.
            on: if services.is_empty() {
                all("")
            } else {
                services
            },
            off,
        },
    })
}

/// `systemctl show`un boş satırlarla ayrılmış yanıtı.
fn units(text: &str) -> BTreeMap<String, Unit> {
    let mut units = BTreeMap::new();
    for part in text.split("\n\n") {
        let mut unit = Unit::default();
        let mut id = String::new();
        for (key, value) in part.lines().filter_map(|line| line.split_once('=')) {
            match key {
                "Id" => id = value.into(),
                "Description" => unit.about = value.into(),
                "FragmentPath" => unit.path = value.into(),
                "ActiveState" => unit.active = value.into(),
                "DefaultDependencies" => unit.early |= value == "no",
                "Before" => {
                    unit.early |= value.split(' ').any(|other| EARLY.contains(&other));
                }
                _ => {}
            }
        }
        units.insert(id, unit);
    }
    units
}
