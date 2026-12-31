//! Disk sağlığı: diskin kendisi ne diyor?

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Health {
    /// Disk sağlığını söylemiyor.
    #[default]
    Silent,
    Good,
    /// Çalışıyor ama bozulma belirtisi var.
    Worn,
    /// Disk bozulmak üzere olduğunu söylüyor.
    Failing,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Disk {
    pub name: String,
    pub health: Health,
    /// Okunamayan ya da yeri değiştirilmiş bölümler.
    pub bad: u64,
    /// SSD'nin kullanılan ömrü, yüzde.
    pub used: Option<u8>,
    /// Derece, °C.
    pub heat: Option<u16>,
}

/// Bozuk bölüm sayan özellikler: yeri değiştirilen, bekleyen, düzeltilemeyen.
const BAD: [&str; 3] = ["5", "197", "198"];
/// Isıyı yazan özellikler.
const HEAT: [&str; 2] = ["194", "190"];

fn number(text: &str) -> Option<u64> {
    let text = text.trim().replace([',', '.'], "");
    let end = text.find(|c: char| !c.is_ascii_digit());
    text[..end.unwrap_or(text.len())].parse().ok()
}

/// Linux: `smartctl -H -A /dev/sda`.
pub fn from_smartctl(name: &str, text: &str) -> Disk {
    let mut disk = Disk {
        name: name.trim_start_matches("/dev/").into(),
        ..Disk::default()
    };
    for line in text.lines() {
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim();
            match key.trim() {
                "SMART overall-health self-assessment test result" | "SMART Health Status" => {
                    disk.health = match value.starts_with("PASSED") || value.starts_with("OK") {
                        true => Health::Good,
                        false => Health::Failing,
                    };
                }
                "Critical Warning" if value != "0x00" => disk.health = Health::Failing,
                "Media and Data Integrity Errors" | "Elements in grown defect list" => {
                    disk.bad += number(value).unwrap_or(0);
                }
                "Percentage Used" => {
                    disk.used = number(value).map(|used| used.min(100) as u8);
                }
                "Temperature" | "Current Drive Temperature" => {
                    disk.heat = number(value).and_then(|heat| heat.try_into().ok());
                }
                _ => {}
            }
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let [id, _, _, _, _, _, _, _, _, raw, ..] = words[..] else {
            continue;
        };
        if BAD.contains(&id) {
            disk.bad = disk.bad.max(number(raw).unwrap_or(0));
        } else if HEAT.contains(&id) && disk.heat.is_none() {
            disk.heat = number(raw).and_then(|heat| heat.try_into().ok());
        }
    }
    let worn = disk.bad > 0 || disk.used.is_some_and(|used| used >= 90);
    if disk.health == Health::Good && worn {
        disk.health = Health::Worn;
    }
    disk
}

/// Windows: Nova'nın PowerShell satırı "sağlık|ad" yazar.
pub fn from_windows(text: &str) -> Vec<Disk> {
    let disk = |line: &str| {
        let (health, name) = line.trim().split_once('|')?;
        let health = match health {
            "Healthy" => Health::Good,
            "Warning" => Health::Worn,
            "Unhealthy" => Health::Failing,
            _ => Health::Silent,
        };
        Some(Disk {
            name: name.trim().into(),
            health,
            ..Disk::default()
        })
    };
    text.lines().filter_map(disk).collect()
}

/// macOS: `diskutil info -all`. Diskin bölümleri de listelenir; onlar sayılmaz.
pub fn from_mac(text: &str) -> Vec<Disk> {
    let mut disks = Vec::new();
    let (mut whole, mut real, mut disk) = (false, true, Disk::default());
    let lines = text.lines().filter_map(|line| line.split_once(':'));
    for (key, value) in lines {
        let value = value.trim();
        match key.trim() {
            "Device Identifier" => {
                let last = std::mem::take(&mut disk);
                disks.extend((whole && real).then_some(last));
                (whole, real) = (false, true);
                disk.name = value.into();
            }
            "Whole" => whole = value == "Yes",
            "Device / Media Name" if !value.is_empty() => disk.name = value.into(),
            // Bağlanmış kurulum dosyaları ve APFS'in kendi içindeki diskler.
            "Protocol" if value == "Disk Image" => real = false,
            "Virtual" if value == "Yes" => real = false,
            "SMART Status" => {
                disk.health = match value {
                    "Verified" => Health::Good,
                    "Failing" => Health::Failing,
                    _ => Health::Silent,
                };
            }
            _ => {}
        }
    }
    disks.extend((whole && real).then_some(disk));
    disks
}

#[cfg(test)]
mod tests {
    use super::*;

    const ATA: &str = "\
=== START OF READ SMART DATA SECTION ===
SMART overall-health self-assessment test result: PASSED

ID# ATTRIBUTE_NAME          FLAG     VALUE WORST THRESH TYPE      UPDATED  WHEN_FAILED RAW_VALUE
  5 Reallocated_Sector_Ct   0x0033   100   100   010    Pre-fail  Always       -       0
  9 Power_On_Hours          0x0032   095   095   000    Old_age   Always       -       21034
194 Temperature_Celsius     0x0022   066   052   000    Old_age   Always       -       34 (Min/Max 18/48)
197 Current_Pending_Sector  0x0012   100   100   000    Old_age   Always       -       0
";

    const NVME: &str = "\
SMART overall-health self-assessment test result: PASSED

SMART/Health Information (NVMe Log 0x02)
Critical Warning:                   0x00
Temperature:                        41 Celsius
Available Spare:                    100%
Percentage Used:                    3%
Data Units Written:                 12,345,678 [6.32 TB]
Media and Data Integrity Errors:    0
";

    #[test]
    fn a_healthy_disk_is_good() {
        let disk = from_smartctl("/dev/sda", ATA);
        assert_eq!(disk.name, "sda");
        assert_eq!((disk.health, disk.heat), (Health::Good, Some(34)));
        let disk = from_smartctl("/dev/nvme0n1", NVME);
        assert_eq!((disk.health, disk.heat), (Health::Good, Some(41)));
        assert_eq!(disk.used, Some(3));
    }

    /// Disk "geçti" dese de bozuk bölümler yaklaşan sorunun belirtisidir.
    #[test]
    fn bad_sectors_mean_a_worn_disk() {
        let text = ATA.replace("-       0\n", "-       12\n");
        let disk = from_smartctl("sda", &text);
        assert_eq!((disk.health, disk.bad), (Health::Worn, 12));
        let disk = from_smartctl("nvme0n1", &NVME.replace("3%", "104%"));
        assert_eq!((disk.health, disk.used), (Health::Worn, Some(100)));
    }

    #[test]
    fn a_failing_disk_says_so() {
        let text = ATA.replace("PASSED", "FAILED!");
        assert_eq!(from_smartctl("sda", &text).health, Health::Failing);
        let text = NVME.replace("0x00\n", "0x04\n");
        assert_eq!(from_smartctl("sda", &text).health, Health::Failing);
    }

    #[test]
    fn a_disk_that_says_nothing_is_not_called_good() {
        let text = "/dev/sdb: Unknown USB bridge [0x152d:0x0578 (0x3104)]\n\
            Please specify device type with the -d option.\n";
        assert_eq!(from_smartctl("/dev/sdb", text).health, Health::Silent);
        assert_eq!(from_smartctl("/dev/sdb", "").health, Health::Silent);
    }

    #[test]
    fn windows_and_mac_say_it_themselves() {
        let disks = from_windows("Healthy|Samsung SSD 980\r\nWarning|WDC WD10\r\nUnknown|USB\r\n");
        let health: Vec<Health> = disks.iter().map(|disk| disk.health).collect();
        assert_eq!(health, [Health::Good, Health::Worn, Health::Silent]);
        assert_eq!(disks[0].name, "Samsung SSD 980");

        let text = "\
   Device Identifier:         disk0
   Whole:                     Yes
   Device / Media Name:       APPLE SSD AP0512Z
   Protocol:                  Apple Fabric
   SMART Status:              Verified
   Virtual:                   No
   Device Identifier:         disk0s1
   Whole:                     No
   Device / Media Name:       APPLE SSD AP0512Z
   Protocol:                  Apple Fabric
   SMART Status:              Verified
   Virtual:                   No
   Device Identifier:         disk3
   Whole:                     Yes
   Device / Media Name:       APPLE SSD AP0512Z
   Protocol:                  Apple Fabric
   SMART Status:              Verified
   Virtual:                   Yes
";
        let disks = from_mac(text);
        assert_eq!(disks.len(), 1, "{disks:?}");
        assert_eq!(disks[0].name, "APPLE SSD AP0512Z");
        assert_eq!(disks[0].health, Health::Good);
    }
}
