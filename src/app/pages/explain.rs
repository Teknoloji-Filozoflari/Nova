//! Bakan işin yazdıklarından anlaşılan: makine neden kapandı, kapıları kim
//! açtı, disk sağlam mı? Komutların kendi yazısı bunun altında durur.

use super::{App, Block, Mark, Parts, Tone};
use crate::app::work::{Goal, State, WorkItem};
use crate::content::settings::Explain;
use crate::diagnosis::disks::{self, Disk, Health};
use crate::diagnosis::doors::{self, Door, Owner};
use crate::diagnosis::images::{self, Container, News};
use crate::diagnosis::stops::{self, How, Stop, Who};
use crate::i18n::Msg;
use crate::machine::Family;
use crate::store::registry::Fresh;
use crate::store::step::Step;

/// Komutların yazdıklarından çıkan sonuç.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Stop(Stop),
    Doors(Vec<Door>),
    Disks(Vec<Disk>),
    Images(Vec<Container>),
}

impl App {
    /// Biten bakışın sonucu. Bir komut hiç çalışamadıysa sonuç çıkarılmaz;
    /// sayfa neden çalışamadığını söyler.
    pub(in crate::app) fn find_out(&self) -> Option<Found> {
        let work = self.work.as_ref().filter(|work| work.goal == Goal::Look)?;
        let explain = work.about.as_ref()?.task.explain?;
        let wrote = |item: Option<&WorkItem>| item.map(|item| item.log.join("\n"));
        // sudo izin vermediyse yazdığı kendi sözüdür, komutun değil.
        let refused = |item: &&WorkItem| item.log.iter().any(|line| line.starts_with("sudo: "));
        let done = |item: &&WorkItem| item.state == State::Done && !refused(item);
        let family = self.machine.system.family();
        let mut items = work.items.iter();
        if explain == Explain::Disks {
            let disks = match family {
                Family::Windows => disks::from_windows(&wrote(items.find(done))?),
                Family::Mac => disks::from_mac(&wrote(items.find(done))?),
                _ => {
                    let disk = |item: &WorkItem| match &item.steps.first()?.0 {
                        Step::Order(order) => {
                            let name = order.argv.last()?;
                            Some(disks::from_smartctl(name, &item.log.join("\n")))
                        }
                        _ => None,
                    };
                    // Biri okunduysa okunamayan disk sağlığını söylemiyordur.
                    let any = work.items.iter().any(|item| done(&item));
                    items.filter(|_| any).filter_map(disk).collect()
                }
            };
            return (!disks.is_empty()).then_some(Found::Disks(disks));
        }
        let mut next = || wrote(items.next().filter(done));
        if explain == Explain::Stops {
            let stop = match family {
                Family::Windows => stops::from_windows(&next()?),
                Family::Mac => stops::from_mac(&next()?),
                _ => {
                    let (boots, kernel, end) = (next(), next(), next()?);
                    let kernel = kernel.unwrap_or_default();
                    stops::from_journal(&boots.unwrap_or_default(), &end, &kernel)
                }
            };
            return Some(Found::Stop(stop));
        }
        if explain == Explain::Images {
            let (containers, images) = (next()?, next()?);
            let found = images::read(&containers, &images);
            return (!found.is_empty()).then_some(Found::Images(found));
        }
        let doors = match family {
            Family::Windows => doors::from_windows(&next()?),
            Family::Mac => doors::from_lsof(&next()?),
            _ => {
                let mut doors = doors::from_ss(&next()?);
                let docker = next().unwrap_or_default();
                doors::name_containers(&mut doors, &docker, &self.world.unit);
                doors
            }
        };
        Some(Found::Doors(doors))
    }

    pub(super) fn found_text(&self, found: &Found) -> Vec<Block> {
        let mut text = vec![Block::Gap];
        text.extend(match found {
            Found::Stop(stop) => self.stop_text(stop),
            Found::Doors(doors) => self.doors_text(doors),
            Found::Disks(disks) => self.disks_text(disks),
            Found::Images(images) => self.images_text(images),
        });
        text
    }

    // ---------------------------------------------------- Makine neden kapandı?

    fn stop_text(&self, stop: &Stop) -> Vec<Block> {
        let (how, good) = match &stop.how {
            How::Unknown => return vec![Block::Outcome(self.say(Msg::StopUnknown).into(), false)],
            How::Asked(Some(true)) => (Msg::StopRestarted, true),
            How::Asked(_) => (Msg::StopAsked, true),
            How::Cut => (Msg::StopCut, false),
            How::Memory => (Msg::StopMemory, false),
            How::Crash(_) => (Msg::StopCrash, false),
            How::Heat => (Msg::StopHeat, false),
            How::Asleep => (Msg::StopAsleep, false),
            How::Held => (Msg::StopHeld, false),
            How::NoPower => (Msg::StopNoPower, false),
            How::Code(_) => (Msg::StopCode, false),
        };
        let code = match &stop.how {
            How::Code(code) => code.as_str(),
            _ => "",
        };
        let mut text = vec![Block::Outcome(self.say_with(how, &[("n", code)]), good)];
        if stop.how == How::Cut {
            text.push(Block::Para(self.say(Msg::StopCutWhy).into(), Tone::Text));
        }
        let mut facts = Vec::new();
        if matches!(stop.how, How::Asked(_)) && self.machine.system.family() != Family::Mac {
            let who = match &stop.who {
                Some(Who::Button) => self.say(Msg::StopByButton),
                Some(Who::Updates) => self.say(Msg::StopByUpdates),
                Some(Who::Named(name)) => name,
                None => self.say(Msg::StopByUnknown),
            };
            facts.push(self.fact(Msg::StopWho, who, Tone::Text));
        }
        if let How::Crash(Some(code)) = &stop.how {
            facts.push(self.fact(Msg::StopCrashCode, code, Tone::Text));
        }
        for (label, at) in [(Msg::StopLast, &stop.last), (Msg::StopBack, &stop.back)] {
            facts.extend(at.as_ref().map(|at| self.fact(label, at, Tone::Text)));
        }
        if let Some(name) = &stop.killed {
            let killed = self.say_with(Msg::StopKilled, &[("name", name)]);
            facts.push(self.fact(Msg::StopRam, &killed, Tone::Warn));
        }
        if !facts.is_empty() {
            text.push(Block::Gap);
            text.extend(facts);
        }
        text
    }

    // ---------------------------------------------------- Bu kapıyı kim açtı?

    fn doors_text(&self, doors: &[Door]) -> Vec<Block> {
        let (outside, inside): (Vec<&Door>, Vec<&Door>) = doors.iter().partition(|d| d.outside);
        let mut text = Vec::new();
        for (doors, title, none) in [
            (outside, Msg::DoorsOutside, Some(Msg::DoorsNoneOutside)),
            (inside, Msg::DoorsInside, None),
        ] {
            let title = if doors.is_empty() { none } else { Some(title) };
            let Some(title) = title else { continue };
            if !text.is_empty() {
                text.push(Block::Gap);
            }
            text.push(Block::Para(self.say(title).into(), Tone::Bright));
            if !doors.is_empty() {
                let head = [Msg::DoorPort, Msg::DoorProgram, Msg::DoorOwner];
                text.push(Block::Table {
                    head: head.map(|name| self.say(name).into()).to_vec(),
                    rows: doors
                        .into_iter()
                        .map(|door| self.door_cells(door))
                        .collect(),
                });
            }
        }
        // Docker kapıyı duvarın önünde açar; duvar kapalı sanılan kapı açıktır.
        // Ağı makineyle ortak konteynerin kapısını kendi programı açar.
        let docker = |door: &Door| {
            let by_docker = |name: &String| name.starts_with("docker");
            door.outside
                && door.program.as_ref().is_some_and(by_docker)
                && matches!(door.owner, Some(Owner::Container(_)))
        };
        if doors.iter().any(docker) {
            text.push(Block::Gap);
            text.push(Block::Para(self.say(Msg::DoorsDocker).into(), Tone::Warn));
        }
        text
    }

    fn door_cells(&self, door: &Door) -> Vec<Parts> {
        let port = match door.udp {
            true => format!("{}/udp", door.port),
            false => door.port.to_string(),
        };
        let (program, tone) = match &door.program {
            Some(name) => (name.as_str(), Tone::Text),
            None => (self.say(Msg::DoorHidden), Tone::Dim),
        };
        let owner = match &door.owner {
            Some(Owner::Service(name)) => self.say_with(Msg::DoorService, &[("name", name)]),
            Some(Owner::Container(name)) => self.say_with(Msg::DoorContainer, &[("name", name)]),
            None => String::new(),
        };
        vec![
            vec![(port, Tone::Code)],
            vec![(program.into(), tone)],
            vec![(owner, Tone::Text)],
        ]
    }

    // ---------------------------------------------------- Disk sağlam mı?

    fn disks_text(&self, disks: &[Disk]) -> Vec<Block> {
        let worst = disks.iter().map(|disk| disk.health).max();
        let (result, good) = match worst.unwrap_or_default() {
            Health::Failing => (Msg::DisksFailing, false),
            Health::Worn => (Msg::DisksWorn, false),
            Health::Good => (Msg::DisksGood, true),
            Health::Silent => (Msg::DisksSilent, false),
        };
        let mut text = vec![Block::Outcome(self.say(result).into(), good), Block::Gap];
        text.extend(disks.iter().map(|disk| self.disk_fact(disk)));
        text
    }

    fn disk_fact(&self, disk: &Disk) -> Block {
        let (key, mark, tone) = match disk.health {
            Health::Good => (Msg::DiskGood, Some(Mark::Done), Tone::Good),
            Health::Worn => (Msg::DiskWorn, Some(Mark::Warn), Tone::Warn),
            Health::Failing => (Msg::DiskFailing, Some(Mark::Warn), Tone::Warn),
            Health::Silent => (Msg::DiskSilent, None, Tone::Dim),
        };
        let mut parts = vec![self.say(key).to_string()];
        if disk.bad > 0 {
            parts.push(self.say_with(Msg::DiskBad, &[("n", &disk.bad.to_string())]));
        }
        if let Some(used) = disk.used {
            parts.push(self.say_with(Msg::DiskUsed, &[("n", &used.to_string())]));
        }
        if let Some(heat) = disk.heat {
            parts.push(format!("{heat} °C"));
        }
        Block::Fact {
            label: disk.name.clone(),
            mark,
            value: parts.join(", "),
            tone,
        }
    }

    // ---------------------------------------------------- Yenisi çıktı mı?

    fn images_text(&self, found: &[Container]) -> Vec<Block> {
        let renewed =
            |one: &&Container| matches!(one.news, News::Asked(Fresh::Newer) | News::Waiting);
        let raised = |one: &Container| matches!(one.news, News::Asked(Fresh::Version(_)));
        let unknown = |one: &Container| one.news == News::Asked(Fresh::Unknown);
        let news = found
            .iter()
            .filter(|one| renewed(one) || raised(one))
            .count();
        let (result, good) = match news {
            0 if found.iter().all(unknown) => (self.say(Msg::ImagesUnknown).into(), false),
            0 if found.iter().any(unknown) => (self.say(Msg::ImagesSomeUnknown).into(), true),
            0 => (self.say(Msg::ImagesGood).into(), true),
            n => (
                self.say_with(Msg::ImagesNew, &[("n", &n.to_string())]),
                false,
            ),
        };
        let mut text = vec![Block::Outcome(result, good), Block::Gap];
        text.extend(found.iter().map(|one| self.image_fact(one)));
        // Aynı klasördeki uygulamalar birlikte yenilenir.
        let mut folders: Vec<&str> = found
            .iter()
            .filter(renewed)
            .filter_map(|one| one.folder.as_deref())
            .collect();
        folders.sort_unstable();
        folders.dedup();
        for folder in folders {
            text.push(Block::Gap);
            let how = self.say_with(Msg::ImagesHow, &[("name", folder)]);
            text.push(Block::Para(how, Tone::Text));
            for command in ["docker compose pull", "docker compose up -d"] {
                text.push(Block::Command(command.into()));
            }
        }
        for (any, how) in [
            (found.iter().any(raised), Msg::ImagesVersionHow),
            (
                found.iter().filter(renewed).any(|one| one.folder.is_none()),
                Msg::ImagesAloneHow,
            ),
        ] {
            if any {
                text.push(Block::Gap);
                text.push(Block::Para(self.say(how).into(), Tone::Text));
            }
        }
        text
    }

    fn image_fact(&self, one: &Container) -> Block {
        let (value, mark, tone) = match &one.news {
            News::Asked(Fresh::Same) => (Msg::ImageSame, Some(Mark::Done), Tone::Good),
            News::Asked(Fresh::Newer) => (Msg::ImageNewer, Some(Mark::Warn), Tone::Warn),
            News::Asked(Fresh::Version(_)) => (Msg::ImageVersion, Some(Mark::Warn), Tone::Warn),
            News::Waiting => (Msg::ImageWaiting, Some(Mark::Warn), Tone::Warn),
            News::Asked(Fresh::Unknown) => (Msg::ImageUnknown, None, Tone::Dim),
            News::Asked(Fresh::Local) => (Msg::ImageLocal, None, Tone::Dim),
            News::Fixed => (Msg::ImageFixed, None, Tone::Dim),
        };
        let (_, old) = one.image.rsplit_once(':').unwrap_or_default();
        let new = match &one.news {
            News::Asked(Fresh::Version(tag)) => tag.as_str(),
            _ => "",
        };
        Block::Fact {
            label: one.name.clone(),
            mark,
            value: self.say_with(value, &[("old", old), ("new", new)]),
            tone,
        }
    }
}
