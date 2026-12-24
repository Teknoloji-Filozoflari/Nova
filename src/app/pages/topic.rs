//! Bankadaki konu metinlerini sayfaya çevirir.
//!
//! Metinler markdown'dır ve yer yer bankayı hazırlayanlara notlar taşır
//! ("bu kayıt draft", "bankada yok"). Okuyana bir şey söylemeyen bu notlar
//! sayfada yer almaz.

use super::{Block, Tone};

/// Renkli yazı parçaları.
pub type Parts = Vec<(String, Tone)>;

/// Hazırlayanlara yazılmış notlarda geçen sözcükler.
const NOTE_WORDS: [&str; 15] = [
    "banka", "bank", "nova", "draft", "drafts", "verified", "reviewed", "kürate", "curated", "ci",
    "yaml", "md", "faz", "phase", "omit",
];
/// Aynı notlarda geçen sözcüklerin başı.
const NOTE_STEMS: [&str; 5] = ["bankada", "bankas", "bankan", "uydur", "invent"];

enum Chunk {
    Heading(String),
    Text(String),
    Item { lead: String, text: String },
    Table(Vec<String>),
}

/// Konu metnini sayfa bloklarına çevirir.
pub(super) fn blocks_of(markdown: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut heading: Option<String> = None;
    let mut spaced = false;
    for (blank, chunk) in chunks_of(markdown) {
        spaced |= blank;
        let content = match chunk {
            Chunk::Heading(text) => {
                heading = without_notes(&text).map(|text| text.replace(['`', '*'], ""));
                spaced = true;
                continue;
            }
            Chunk::Text(text) => without_notes(&text).map(|text| Block::Rich {
                lead: String::new(),
                parts: parts_of(&text),
            }),
            Chunk::Item { lead, text } => without_notes(&text).map(|text| Block::Rich {
                lead,
                parts: parts_of(&text),
            }),
            Chunk::Table(rows) => table_of(&rows),
        };
        let Some(content) = content else {
            continue;
        };
        if spaced && !blocks.is_empty() {
            blocks.push(Block::Gap);
        }
        // Altında bir şey kalmayan başlık yazılmaz.
        blocks.extend(heading.take().map(Block::Title));
        blocks.push(content);
        spaced = false;
    }
    blocks
}

/// Satırları paragraf, madde, başlık ve tablo olarak toplar. Yanındaki
/// değer, öncesinde boş satır olup olmadığıdır.
fn chunks_of(markdown: &str) -> Vec<(bool, Chunk)> {
    let mut chunks: Vec<(bool, Chunk)> = Vec::new();
    let mut blank = false;
    for line in markdown.lines().map(str::trim) {
        if line.is_empty() {
            blank = true;
            continue;
        }
        let chunk = if line.starts_with('#') {
            Chunk::Heading(line.trim_start_matches('#').trim().into())
        } else if line.starts_with('|') {
            match chunks.last_mut() {
                Some((_, Chunk::Table(rows))) if !blank => {
                    rows.push(line.into());
                    continue;
                }
                _ => Chunk::Table(vec![line.into()]),
            }
        } else if let Some((lead, text)) = item_of(line) {
            Chunk::Item {
                lead,
                text: text.into(),
            }
        } else {
            match chunks.last_mut() {
                // Elle bölünmüş satır öncekinin devamıdır.
                Some((_, Chunk::Text(text) | Chunk::Item { text, .. })) if !blank => {
                    text.push(' ');
                    text.push_str(line);
                    continue;
                }
                _ => Chunk::Text(line.into()),
            }
        };
        chunks.push((blank, chunk));
        blank = false;
    }
    chunks
}

/// "- madde" ya da "1. madde".
fn item_of(line: &str) -> Option<(String, &str)> {
    if let Some(text) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some(("• ".into(), text.trim()));
    }
    let (number, text) = line.split_once(". ")?;
    let is_number = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
    is_number.then(|| (format!("{number}. "), text.trim()))
}

fn table_of(rows: &[String]) -> Option<Block> {
    let mut rows = rows.iter().filter(|row| {
        // Hizalama satırı: |---|:--:|
        !row.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
    });
    let head = cells_of(rows.next()?);
    let head = head.iter().map(|cell| words_of(&parts_of(cell))).collect();
    let rows = rows.map(|row| cells_of(row).iter().map(|cell| parts_of(cell)).collect());
    Some(Block::Table {
        head,
        rows: rows.collect(),
    })
}

/// Tablo satırının hücreleri. Kodun içindeki `|` ayraç değildir.
fn cells_of(row: &str) -> Vec<String> {
    let row = row.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let row = row.strip_suffix('|').unwrap_or(row);
    let mut cells = vec![String::new()];
    let mut code = false;
    for c in row.chars() {
        code ^= c == '`';
        match cells.last_mut() {
            Some(cell) if c != '|' || code => cell.push(c),
            _ => cells.push(String::new()),
        }
    }
    cells.iter().map(|cell| cell.trim().into()).collect()
}

/// Tek paragraf.
pub(super) fn rich(text: &str) -> Block {
    Block::Rich {
        lead: String::new(),
        parts: parts_of(text),
    }
}

/// İşaretleri olmayan düz yazı.
pub(super) fn plain(text: &str) -> String {
    words_of(&parts_of(text.trim()))
}

fn words_of(parts: &Parts) -> String {
    parts.iter().map(|(text, _)| text.as_str()).collect()
}

/// `kod` ve **kalın** yazımını renkli parçalara çevirir.
pub(super) fn parts_of(text: &str) -> Parts {
    let mut parts = Parts::new();
    let (mut code, mut bold) = (false, false);
    let mut letters = text.chars().peekable();
    let mut before = ' ';
    while let Some(c) = letters.next() {
        let next = letters.peek().copied().unwrap_or(' ');
        match c {
            '`' => code = !code,
            '*' if !code && next == '*' => {
                letters.next();
                bold = !bold;
            }
            // *vurgu*: yıldızı yazılmaz, tek başına duran yıldız yazılır.
            '*' if !code && !(before.is_whitespace() && next.is_whitespace()) => {}
            _ => {
                let tone = match (code, bold) {
                    (true, _) => Tone::Code,
                    (false, true) => Tone::Bright,
                    (false, false) => Tone::Text,
                };
                match parts.last_mut() {
                    Some((text, last)) if *last == tone => text.push(c),
                    _ => parts.push((c.into(), tone)),
                }
            }
        }
        before = c;
    }
    parts
}

/// Hazırlayanlara yazılmış cümlecikleri atar; geriye bir şey kalmazsa `None`.
fn without_notes(text: &str) -> Option<String> {
    let text = without_note_brackets(text);
    let clauses = clauses_of(&text);
    let mut kept = String::new();
    let mut end = "";
    for (clause, separator) in &clauses {
        if is_note(clause) {
            // Atılan cümlecik cümleyi bitiriyorsa öncesi de orada biter.
            end = if separator.is_empty() { "." } else { separator };
            continue;
        }
        if !kept.is_empty() {
            kept.push_str(end);
        }
        kept.push_str(clause);
        end = separator;
    }
    if kept.trim().is_empty() {
        return None;
    }
    if end == "." && !kept.ends_with(['.', ':', '!', '?']) {
        kept.push('.');
    }
    Some(kept)
}

/// "(Faz 4, çoğu draft)" gibi parantezleri önündeki boşlukla siler.
fn without_note_brackets(text: &str) -> String {
    let mut kept = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('(') {
        let Some(end) = rest[start..].find(')').map(|len| start + len + 1) else {
            break;
        };
        if is_note(&rest[start..end]) {
            kept.push_str(rest[..start].trim_end());
        } else {
            kept.push_str(&rest[..end]);
        }
        rest = &rest[end..];
    }
    kept.push_str(rest);
    kept
}

/// Cümlecikler ve arkalarındaki ayraç; sonuncununki boştur.
fn clauses_of(text: &str) -> Vec<(&str, &str)> {
    const SEPARATORS: [&str; 3] = [". ", "; ", " — "];
    let mut clauses = Vec::new();
    let mut rest = text;
    loop {
        let next = SEPARATORS
            .iter()
            .filter_map(|separator| rest.find(separator).map(|at| (at, separator.len())))
            .min();
        let Some((at, len)) = next else {
            clauses.push((rest, ""));
            return clauses;
        };
        clauses.push((&rest[..at], &rest[at..at + len]));
        rest = &rest[at + len..];
    }
}

fn is_note(text: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric()).any(|word| {
        let word = word.to_lowercase();
        NOTE_WORDS.contains(&word.as_str()) || NOTE_STEMS.iter().any(|stem| word.starts_with(stem))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich(lead: &str, parts: &[(&str, Tone)]) -> Block {
        let own = |(text, tone): &(&str, Tone)| (text.to_string(), *tone);
        Block::Rich {
            lead: lead.into(),
            parts: parts.iter().map(own).collect(),
        }
    }

    fn plain_text(lead: &str, text: &str) -> Block {
        rich(lead, &[(text, Tone::Text)])
    }

    #[test]
    fn code_and_bold_get_their_own_tone() {
        assert_eq!(
            parts_of("`ls` ve **kalın**, `a b`."),
            [
                ("ls".into(), Tone::Code),
                (" ve ".into(), Tone::Text),
                ("kalın".into(), Tone::Bright),
                (", ".into(), Tone::Text),
                ("a b".into(), Tone::Code),
                (".".into(), Tone::Text),
            ]
        );
        // Kalının içindeki kod koddur.
        assert_eq!(
            parts_of("**`nft` aracı**"),
            [("nft".into(), Tone::Code), (" aracı".into(), Tone::Bright),]
        );
        // Kod içindeki yıldızlar yazıldığı gibi kalır.
        assert_eq!(parts_of("`**/*.rs`"), [("**/*.rs".into(), Tone::Code)]);
    }

    #[test]
    fn hand_wrapped_lines_join_and_blocks_are_spaced() {
        let text = "## Görme\n\nİlk satır\nikinci satır.\n\nMaddeler:\n- bir\n  devamı\n- iki\n\n### Sıra\n1. önce\n2. sonra";
        assert_eq!(
            blocks_of(text),
            [
                Block::Title("Görme".into()),
                plain_text("", "İlk satır ikinci satır."),
                Block::Gap,
                plain_text("", "Maddeler:"),
                plain_text("• ", "bir devamı"),
                plain_text("• ", "iki"),
                Block::Gap,
                Block::Title("Sıra".into()),
                plain_text("1. ", "önce"),
                plain_text("2. ", "sonra"),
            ]
        );
    }

    #[test]
    fn tables_keep_their_cells() {
        let text = "Bakın:\n\n| Hak | Boru |\n|-----|:----:|\n| `r` | `a | b` |";
        assert_eq!(
            blocks_of(text),
            [
                plain_text("", "Bakın:"),
                Block::Gap,
                Block::Table {
                    head: vec!["Hak".into(), "Boru".into()],
                    rows: vec![vec![
                        vec![("r".into(), Tone::Code)],
                        vec![("a | b".into(), Tone::Code)],
                    ]],
                },
            ]
        );
    }

    #[test]
    fn notes_about_the_bank_itself_are_left_out() {
        let kept = |text: &str| -> String {
            let blocks = blocks_of(text);
            let texts = blocks.iter().map(|block| match block {
                Block::Title(text) => format!("# {text}"),
                Block::Rich { lead, parts } => {
                    let text: String = parts.iter().map(|(text, _)| text.as_str()).collect();
                    format!("{lead}{text}")
                }
                _ => String::new(),
            });
            texts.collect::<Vec<_>>().join("\n")
        };
        assert_eq!(
            kept("**Genişleyen yöneticiler (Faz 4, çoğu draft):**"),
            "Genişleyen yöneticiler:"
        );
        assert_eq!(
            kept("`nc` dinleyici açabilir — bankada `draft` olabilir. Dikkat ister; kuralları uydurmadan yazın."),
            "nc dinleyici açabilir. Dikkat ister."
        );
        assert_eq!(
            kept("Önce bu.\n\n## Nova ayrımı\n\nKürate banka farklıdır. PATH `verified` demek değildir."),
            "Önce bu."
        );
        assert_eq!(
            kept("- `ss` okur\n- banka notu\n- `ip` yazar"),
            "• ss okur\n• ip yazar"
        );
        // Benzer yazılan sözcükler kalır.
        assert_eq!(
            kept("Bankacılık sitesi açılır."),
            "Bankacılık sitesi açılır."
        );
    }
}
