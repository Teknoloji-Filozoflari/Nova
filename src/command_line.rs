//! Yazılan bir komutu programına ve argümanlarına ayırır.
//!
//! Nova komutu kabuktan geçirmez: tırnaklar burada çözülür, kabuğun yapacağı
//! işler (`|`, `>`, `*`, `$`) yapılmaz.

/// Kabuğun kendine ayırdığı işaretler.
const SHELL_SIGNS: &str = "|&;<>()$`*";
/// Çift tırnak içinde de anlamını koruyanlar.
const EXPANDED: &str = "$`";

/// Ters bölü Windows'ta yol ayırıcısıdır, kaçış işareti değil.
fn is_escape(letter: char) -> bool {
    cfg!(not(windows)) && letter == '\\'
}

/// Komutun sözcükleri; tırnağa alınmamış bir kabuk işareti varsa o işaret.
/// Kapanmamış tırnak yazının sonunda kapanır.
pub fn split(line: &str) -> Result<Vec<String>, char> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        if quote.is_none() && letter.is_whitespace() {
            words.extend(word.take());
            continue;
        }
        let word = word.get_or_insert_default();
        match quote {
            Some(open) if letter == open => quote = None,
            Some('"') if is_escape(letter) => {
                let kept = letters.next_if(|next| is_escape(*next) || "\"$`".contains(*next));
                word.push(kept.unwrap_or(letter));
            }
            Some('"') if EXPANDED.contains(letter) => return Err(letter),
            Some(_) => word.push(letter),
            None if matches!(letter, '\'' | '"') => quote = Some(letter),
            None if is_escape(letter) => word.extend(letters.next()),
            None if SHELL_SIGNS.contains(letter) => return Err(letter),
            None => word.push(letter),
        }
    }
    words.extend(word);
    Ok(words)
}

/// Sözcüklerin terminale yazılacak hâli; gereken yerde tırnaklı.
pub fn join<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    let special = |letter: char| {
        letter.is_whitespace()
            || is_escape(letter)
            || "'\"".contains(letter)
            || SHELL_SIGNS.contains(letter)
            // Kabukta `[` de eşleşme arar.
            || letter == '['
    };
    let words = words.into_iter().map(|word| {
        if !word.is_empty() && !word.contains(special) {
            word.to_string()
        } else if !word.contains('\'') {
            format!("'{word}'")
        } else {
            let mut quoted = String::from('"');
            for letter in word.chars() {
                if cfg!(not(windows)) && "\"$`\\".contains(letter) {
                    quoted.push('\\');
                }
                quoted.push(letter);
            }
            quoted + "\""
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        split(line).unwrap()
    }

    #[test]
    fn spaces_separate_words_and_quotes_keep_them() {
        assert_eq!(words(""), [""; 0]);
        assert_eq!(words("  htop  "), ["htop"]);
        assert_eq!(words("ssh sunucu 'df -h'"), ["ssh", "sunucu", "df -h"]);
        assert_eq!(
            words(r#"vim "yeni notlar".txt"#),
            ["vim", "yeni notlar.txt"]
        );
        assert_eq!(words("ssh-keygen -N ''"), ["ssh-keygen", "-N", ""]);
        assert_eq!(words("awk '{print $1}'"), ["awk", "{print $1}"]);
        // Yazarken tırnak daha kapanmamıştır.
        assert_eq!(words("ssh sunucu 'df -"), ["ssh", "sunucu", "df -"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_backslash_keeps_the_next_letter() {
        assert_eq!(words(r"vim yeni\ notlar.txt"), ["vim", "yeni notlar.txt"]);
        assert_eq!(words(r#"echo "a \"b\" \n""#), ["echo", r#"a "b" \n"#]);
        assert_eq!(words(r"echo \*"), ["echo", "*"]);
        assert_eq!(words(r"echo \"), ["echo", ""]);
    }

    #[test]
    fn signs_only_a_shell_understands_are_told_apart() {
        for (line, sign) in [
            ("journalctl -f | grep ssh", '|'),
            ("sleep 1 && htop", '&'),
            ("echo merhaba > a.txt", '>'),
            ("cd /srv; ls", ';'),
            ("rm *.tmp", '*'),
            ("ls $HOME", '$'),
            ("echo \"$HOME\"", '$'),
        ] {
            assert_eq!(split(line), Err(sign), "{line}");
        }
        assert_eq!(
            words("find . -name '*.log'"),
            ["find", ".", "-name", "*.log"]
        );
        // Kabuk eşleşme bulamayınca bunları olduğu gibi geçirir.
        assert_eq!(words("curl wttr.in/?0"), ["curl", "wttr.in/?0"]);
    }

    #[test]
    fn a_joined_command_is_the_same_command() {
        let shown = |words: &[&str]| join(words.iter().copied());
        assert_eq!(shown(&["ssh", "ayse@sunucum"]), "ssh ayse@sunucum");
        assert_eq!(shown(&["ssh", "sunucu", "df -h"]), "ssh sunucu 'df -h'");
        assert_eq!(shown(&["vim", "Ayşe'nin notu"]), "vim \"Ayşe'nin notu\"");
        assert_eq!(shown(&["ssh-keygen", "-N", ""]), "ssh-keygen -N ''");
        for line in [
            &["awk", "{print $1}"][..],
            &["find", ".", "-name", "*.log"],
            &["echo", "a|b", "~/x", "100%", "ağaç", "\t"],
            #[cfg(unix)]
            &["echo", r#"o'nun "$1" \ `x`"#, r"a\b"],
        ] {
            assert_eq!(words(&shown(line)), line);
        }
    }
}
