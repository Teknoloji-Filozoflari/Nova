//! Termux'a bakış: dosya izni ve paketler.

use super::{Eyes, Person, Seen, Text, LISTS_KEPT};

impl Seen {
    pub(super) fn see_termux(&mut self, eyes: &dyn Eyes) {
        let home = eyes.env("HOME").unwrap_or_default();
        let me = eyes.text(&["id", "-un"]).unwrap_or_default();
        self.me = me.trim().into();
        if !self.me.is_empty() {
            self.user = Some(self.me.clone());
            self.people = vec![Person {
                name: self.me.clone(),
                home: home.clone(),
                ..Person::default()
            }];
        }
        // İzin verilince telefonun klasörleri burada belirir.
        let files = eyes.changed(&format!("{home}/storage")).is_some();
        self.switch("phone-files", Some(files));
        self.switch("ssh-client", Some(eyes.has("ssh")));
        self.disk = super::disk_from_df(eyes, &home);
    }
}

/// Kaç paketin yenisi var?
pub(super) fn outdated(eyes: &dyn Eyes) -> Option<usize> {
    let text = eyes.text(&["apt", "list", "--upgradable"])?;
    let count = text.matches("[upgradable from: ").count();
    // Hiç indirilmemiş ya da eski listeye göre "güncel" denmez.
    let prefix = eyes.env("PREFIX").unwrap_or_default();
    let lists = eyes.changed(&format!("{prefix}/var/lib/apt/lists"));
    let fresh = lists.is_some_and(|at| at + LISTS_KEPT >= eyes.now());
    (count > 0 || fresh).then_some(count)
}

#[cfg(test)]
mod tests {
    use super::super::super::eyes::fake::{Fake, NOW};
    use super::super::{Seen, DAY};
    use crate::machine::Family;

    const HOME: &str = "/data/data/com.termux/files/home";
    const STORAGE: &str = "/data/data/com.termux/files/home/storage";
    const LISTS: &str = "/data/data/com.termux/files/usr/var/lib/apt/lists";
    const APT: &str = "apt list --upgradable";

    fn new() -> Fake {
        Fake {
            answers: vec![
                ("id -un", 0, "u0_a213\n"),
                ("df -Pk /data/data/com.termux/files/home", 0, "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/block/dm-52 100000000 88000000 10000000 90% /data\n"),
                (APT, 0, "WARNING: apt does not have a stable CLI interface.\nListing...\nbash/stable 5.2.37 aarch64 [upgradable from: 5.2.26]\ncurl/stable 8.12 aarch64 [upgradable from: 8.7]\n"),
            ],
            changed: vec![(LISTS, NOW - 60)],
            programs: &["pkg", "apt"],
            env: vec![("HOME", HOME), ("PREFIX", "/data/data/com.termux/files/usr")],
            uid: 10_213,
            ..Fake::default()
        }
    }

    fn look(eyes: &Fake) -> Seen {
        let mut seen = Seen::glance(eyes, Family::Termux);
        seen.finish(eyes, Family::Termux);
        seen
    }

    #[test]
    fn a_new_termux_is_read() {
        let seen = look(&new());
        assert!(seen.whole && !seen.root && !seen.can_sudo);
        assert_eq!(seen.user.as_deref(), Some("u0_a213"));
        let switches: Vec<(&str, bool)> = seen.switches.iter().map(|(k, v)| (*k, *v)).collect();
        assert_eq!(switches, [("phone-files", false), ("ssh-client", false)]);
        assert_eq!(seen.disk, Some(90));
        assert_eq!(seen.apps, Some(2));
    }

    #[test]
    fn a_cared_for_termux_is_read() {
        let mut eyes = new();
        eyes.programs = &["pkg", "apt", "ssh"];
        eyes.changed.push((STORAGE, NOW));
        eyes.answers.retain(|(asked, ..)| *asked != APT);
        eyes.answers.push((APT, 0, "Listing...\n"));
        let seen = look(&eyes);
        assert!(
            seen.switches.values().all(|done| *done),
            "{:?}",
            seen.switches
        );
        assert_eq!(seen.apps, Some(0));
        // Yeni kurulan Termux'ta liste daha indirilmemiştir.
        eyes.changed = vec![(LISTS, NOW - 8 * DAY)];
        assert_eq!(look(&eyes).apps, None);
        eyes.changed.clear();
        assert_eq!(look(&eyes).apps, None);
    }

    #[test]
    fn what_termux_does_not_answer_stays_unknown() {
        let seen = look(&Fake {
            uid: 10_213,
            ..Fake::default()
        });
        assert_eq!((seen.disk, seen.apps, seen.user), (None, None, None));
    }
}
