//! Öğrenme sayfaları: dersler, konular, alıştırma ve kopya kâğıdı.

use super::topic::{blocks_of, parts_of, plain, rich};
use super::{Action, App, Block, Mark, Page, PageId, Row, Tone};
use crate::commands::{CommandEntry, ConceptEntry};
use crate::content::lessons::{Lesson, Part};
use crate::content::{self, Text};
use crate::i18n::Msg;
use crate::machine::System;

impl App {
    // -------------------------------------------------------------- Dersler

    pub(super) fn lessons_page(&self) -> Page {
        let mut page = Page::new(
            self.path_of(&PageId::Lessons),
            self.say(Msg::CmdLessonsTitle),
        )
        .subtitle(self.say(Msg::CmdLessonsText));
        page.numbered = true;
        let language = self.ui_lang().id();
        for (i, lesson) in content::lessons().on(self.system()).enumerate() {
            let mut intro = self.lesson_text(lesson);
            intro.truncate(1);
            page.row(
                Row::new(
                    self.lesson_name(lesson),
                    Action::Open(PageId::Lesson(lesson.topic.clone())),
                )
                .mark(Some(Mark::Number(i + 1)))
                .note(lesson.question.pick(language))
                .blocks(intro)
                .verb(Msg::PageKeyRead),
            );
        }
        self.drill_rows(&mut page);
        page
    }

    pub(super) fn lesson_page(&self, topic: &str) -> Page {
        let lessons: Vec<&Lesson> = content::lessons().on(self.system()).collect();
        let Some(at) = lessons.iter().position(|lesson| lesson.topic == topic) else {
            return Page::default();
        };
        let lesson = lessons[at];
        let mut page = Page::new(self.path_of(&PageId::Lessons), "");
        page.reading = true;
        page.progress = Some((at + 1, lessons.len()));
        let question = lesson.question.pick(self.ui_lang().id());
        page.text = vec![Block::Title(question.into())];
        page.text.extend(self.lesson_text(lesson));

        if let Some(next) = lessons.get(at + 1) {
            let name = self.lesson_name(next);
            page.row(
                Row::new(
                    self.say_with(Msg::CmdNextLesson, &[("name", &name)]),
                    Action::Open(PageId::Lesson(next.topic.clone())),
                )
                .note(next.question.pick(self.ui_lang().id()))
                .verb(Msg::PageKeyRead),
            );
        }
        let practice = lesson.practice.as_deref().and_then(|id| self.command(id));
        if let Some(command) = practice.filter(|command| self.can_practice(command)) {
            page.row(self.practice_row(command, self.say(Msg::CmdPractice)));
        }
        if self.commands_bank.concepts.iter().any(|c| c.id == topic) {
            page.row(
                Row::new(
                    self.say(Msg::CmdLessonMore),
                    Action::Open(PageId::Topic(topic.into())),
                )
                .note(self.topic_name(topic))
                .verb(Msg::PageKeyRead),
            );
        }
        page
    }

    fn lesson_name(&self, lesson: &Lesson) -> String {
        match &lesson.name {
            Some(name) => name.pick(self.ui_lang().id()).into(),
            None => self.topic_name(&lesson.topic),
        }
    }

    fn lesson_text(&self, lesson: &Lesson) -> Vec<Block> {
        let language = self.ui_lang().id();
        let pick = |text: &Option<Text>| text.as_ref().map(|t| t.pick(language).to_string());
        let mut blocks: Vec<Block> = Vec::new();
        // Yan yana gelen adlar tek tabloda hizalanır.
        let mut names: Vec<Vec<super::Parts>> = Vec::new();
        let close = |blocks: &mut Vec<Block>, names: &mut Vec<Vec<super::Parts>>| {
            if !names.is_empty() {
                blocks.push(Block::Table {
                    head: Vec::new(),
                    rows: std::mem::take(names),
                });
            }
        };
        for part in lesson.parts(self.system()) {
            let text = pick(&part.text).unwrap_or_default();
            if let Some(name) = &part.name {
                if names.is_empty() && !blocks.is_empty() && !after_title(&blocks) {
                    blocks.push(Block::Gap);
                }
                names.push(vec![vec![(name.clone(), Tone::Code)], parts_of(&text)]);
                continue;
            }
            close(&mut blocks, &mut names);
            if !blocks.is_empty() && !after_title(&blocks) {
                blocks.push(Block::Gap);
            }
            if let Some(title) = pick(&part.title) {
                blocks.push(Block::Title(title));
                continue;
            }
            blocks.extend(lesson_part(part, &text));
        }
        close(&mut blocks, &mut names);
        blocks
    }

    // -------------------------------------------------------------- Konular

    /// Bu sistemin konuları, bölümlerine göre. Rehbere sonradan eklenen konu
    /// en sonda durur.
    pub(super) fn topics(&self) -> Vec<Vec<&ConceptEntry>> {
        let groups = content::commands().topic_groups();
        let os = self.system().bank_os();
        let mut topics: Vec<Vec<&ConceptEntry>> = vec![Vec::new(); groups.len() + 1];
        let place = |id: &String| {
            let mut groups = groups.iter().enumerate();
            groups.find_map(|(i, group)| {
                let at = group.topics.iter().position(|topic| topic == id)?;
                Some((i, at))
            })
        };
        let concepts = self.commands_bank.concepts.iter();
        for concept in concepts.filter(|c| c.platforms.iter().any(|p| p == os)) {
            let (group, _) = place(&concept.id).unwrap_or((groups.len(), 0));
            topics[group].push(concept);
        }
        for group in &mut topics {
            group.sort_by_key(|concept| place(&concept.id));
        }
        topics
    }

    fn topic_name(&self, id: &str) -> String {
        let language = self.ui_lang().id();
        if let Some(text) = content::commands().topic(id) {
            return text.name.pick(language).into();
        }
        let mut concepts = self.commands_bank.concepts.iter();
        let concept = concepts.find(|concept| concept.id == id);
        concept.map_or_else(|| id.into(), |c| plain(c.title.pick(language)))
    }

    pub(super) fn topics_page(&self) -> Page {
        let language = self.ui_lang().id();
        let mut page = Page::new(self.path_of(&PageId::Topics), self.say(Msg::CmdTopics))
            .subtitle(self.say(Msg::CmdTopicsText));
        let groups = content::commands().topic_groups();
        for (i, topics) in self.topics().into_iter().enumerate() {
            if let Some(group) = groups.get(i).filter(|_| !topics.is_empty()) {
                page.heading(group.title.pick(language));
            }
            for topic in topics {
                let note = match content::commands().topic(&topic.id) {
                    Some(text) => text.note.pick(language).into(),
                    None => plain(topic.summary.pick(language)),
                };
                let intro = topic_intro(topic, language);
                page.row(
                    Row::new(
                        self.topic_name(&topic.id),
                        Action::Open(PageId::Topic(topic.id.clone())),
                    )
                    .note(note)
                    .blocks(intro)
                    .verb(Msg::PageKeyRead),
                );
            }
        }
        page
    }

    pub(super) fn topic(&self, id: &str) -> Option<&ConceptEntry> {
        self.commands_bank.concepts.iter().find(|c| c.id == id)
    }

    pub(super) fn topic_page(&self, id: &str) -> Page {
        let Some(topic) = self.topic(id) else {
            return Page::default();
        };
        let language = self.ui_lang().id();
        let mut page = Page::new(self.path_of(&PageId::Topics), "");
        page.reading = true;
        page.text = vec![Block::Title(self.topic_name(id))];
        page.text.extend(topic_intro(topic, language));
        let body = blocks_of(topic.body.pick(language));
        if !body.is_empty() {
            page.text.push(Block::Gap);
            page.text.extend(body);
        }
        let notes: Vec<Block> = topic
            .callouts
            .iter()
            .filter_map(|note| {
                let warns = matches!(note.kind.as_str(), "warning" | "caution");
                let lead = if warns { "! " } else { "• " };
                match blocks_of(note.text.pick(language)).into_iter().next()? {
                    Block::Rich { parts, .. } => Some(Block::Rich {
                        lead: lead.into(),
                        parts,
                    }),
                    _ => None,
                }
            })
            .collect();
        if !notes.is_empty() {
            page.text.push(Block::Gap);
            page.text
                .push(Block::Title(self.say(Msg::CmdKeepInMind).into()));
            page.text.extend(notes);
        }

        let more = PageId::TopicExamples(id.into());
        if !self.topic_examples_page(id).items.is_empty() {
            page.row(Row::new(self.say(Msg::CmdTopicMore), Action::Open(more)));
        }
        let lesson = content::lessons().get(id, self.system());
        if lesson.is_some() && self.nav.previous() != Some(&PageId::Lesson(id.into())) {
            page.row(
                Row::new(
                    self.say(Msg::CmdTopicLesson),
                    Action::Open(PageId::Lesson(id.into())),
                )
                .verb(Msg::PageKeyRead),
            );
        }
        page
    }

    /// Konunun örnekleri ve komutları.
    pub(super) fn topic_examples_page(&self, id: &str) -> Page {
        let Some(topic) = self.topic(id) else {
            return Page::default();
        };
        let mut page = Page::new(self.path_of(&PageId::Topics), self.topic_name(id));
        let examples = self.examples_here(&topic.graded_examples);
        if !examples.is_empty() {
            page.heading(self.copied_or_put(Msg::CmdExamples));
        }
        for example in examples {
            page.row(self.example_row(example, self.for_this_user(&example.command)));
        }
        let commands = self.fitting(&topic.related_commands);
        if !commands.is_empty() {
            page.heading(self.say(Msg::CmdTopicCommands));
        }
        for command in commands {
            page.row(self.command_row(command));
        }
        page
    }

    // ------------------------------------------------------------- Alıştırma

    /// Alıştırma bu makinede, bash ile yapılır.
    pub(super) fn can_practice(&self, command: &CommandEntry) -> bool {
        !command.practice.is_empty() && !self.is_foreign() && self.system() != System::Windows
    }

    pub(super) fn practice_commands(&self) -> Vec<&CommandEntry> {
        let kinds = self.command_kinds().into_iter();
        kinds
            .flat_map(|kind| kind.commands)
            .filter(|command| self.can_practice(command))
            .collect()
    }

    fn practice_row(&self, command: &CommandEntry, title: &str) -> Row {
        let task = command.practice.first();
        let task = task.map_or("", |task| task.task.pick(self.ui_lang().id()));
        Row::new(title, Action::Practice(command.id.clone()))
            .note(&command.name)
            .tone(Tone::Code)
            .blocks(vec![rich(task)])
            .verb(Msg::PageKeyTry)
    }

    pub(super) fn practice_page(&self) -> Page {
        let mut page = Page::new(self.path_of(&PageId::Practice), self.say(Msg::CmdPractice))
            .subtitle(self.say(Msg::CmdPracticeText));
        for command in self.practice_commands() {
            let mut row = self.practice_row(command, &command.name);
            row.note = self.command_note(command);
            row.note_tone = Tone::Dim;
            page.row(row);
        }
        page
    }

    // ---------------------------------------------------------- Kopya kâğıdı

    pub(super) fn cheat_sheet_page(&self) -> Page {
        let mut page = Page::new(self.path_of(&PageId::CheatSheet), self.say(Msg::CmdSheet));
        let commands = self.cheat_sheet_commands();
        if commands.is_empty() {
            let text = self.say(Msg::CmdSheetEmpty).into();
            page.text = vec![Block::Para(text, Tone::Text)];
            let kinds = self.command_kinds().len().to_string();
            let count = self.command_count().to_string();
            page.row(
                Row::new(self.say(Msg::CmdAll), Action::Open(PageId::AllCommands))
                    .note(self.say_with(Msg::CmdAllNote, &[("n", &count), ("kinds", &kinds)])),
            );
            return page;
        }
        for (title, note, pdf) in [
            (Msg::CmdSheetPdf, Msg::CmdSheetPdfNote, true),
            (Msg::CmdSheetText, Msg::CmdSheetTextNote, false),
        ] {
            page.row(
                Row::new(self.say(title), Action::SaveSheet { pdf })
                    .note(self.say(note))
                    .verb(Msg::PageKeySave),
            );
        }
        page.heading(self.say(Msg::CmdSheetInside));
        for command in commands {
            page.row(self.command_row(command));
        }
        page
    }
}

/// Komut ve altında ne yaptığı ya da paragraf.
fn lesson_part(part: &Part, text: &str) -> Vec<Block> {
    if let Some(run) = &part.run {
        let meaning = Block::Rich {
            lead: "  ".into(),
            parts: parts_of(text),
        };
        return vec![Block::Command(run.clone()), meaning];
    }
    if part.warn {
        return vec![Block::Rich {
            lead: "! ".into(),
            parts: parts_of(text),
        }];
    }
    vec![rich(text)]
}

fn after_title(blocks: &[Block]) -> bool {
    matches!(blocks.last(), Some(Block::Title(_)))
}

fn topic_intro(topic: &ConceptEntry, language: &str) -> Vec<Block> {
    let intro = topic.intro.pick(language);
    let intro = match intro.trim().is_empty() {
        true => topic.summary.pick(language),
        false => intro,
    };
    blocks_of(intro)
}
