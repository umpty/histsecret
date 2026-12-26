use super::*;
use crate::program::Language::{Fish, PowerShell, Shell};

fn words(text: &str, language: Language) -> Vec<Vec<String>> {
    let line = split(text.as_bytes(), language);
    let text = |word: &Word| String::from_utf8(word.bytes.clone()).unwrap();
    line.commands
        .iter()
        .map(|command| command.words.iter().map(text).collect())
        .collect()
}

#[test]
fn splits_like_a_shell() {
    for (text, language, expected) in [
        ("a b  c", Shell, vec![vec!["a", "b", "c"]]),
        (
            "a|b&&c;d&e",
            Shell,
            vec![vec!["a"], vec!["b"], vec!["c"], vec!["d"], vec!["e"]],
        ),
        (
            r#"a'b "c'"d \"e\n"f\ g"#,
            Shell,
            vec![vec!["ab \"cd \"e\\nf g"]],
        ),
        ("a 'it'\"'\"'s'", Shell, vec![vec!["a", "it's"]]),
        (r"a $'b\'c'", Shell, vec![vec!["a", "b'c"]]),
        ("a > b 2>&1 < c d", Shell, vec![vec!["a", "2", "d"]]),
        ("a \\\nb", Shell, vec![vec!["a", "b"]]),
        ("it's one", Shell, vec![vec!["it's", "one"]]),
        ("a \"b c", Shell, vec![vec!["a", "\"b", "c"]]),
        ("a $'b c", Shell, vec![vec!["a", "'b", "c"]]),
        ("a # it's", Shell, vec![vec!["a"]]),
        ("a b#c", Shell, vec![vec!["a", "b#c"]]),
        ("a\\", Shell, vec![vec!["a\\"]]),
        (r"a 'b\'c\\d\e'", Fish, vec![vec!["a", r"b'c\d\e"]]),
        (
            "a 'b''c' \"d\"\"e\" C:\\x `$f",
            PowerShell,
            vec![vec!["a", "b'c", "d\"e", "C:\\x", "$f"]],
        ),
    ] {
        assert_eq!(words(text, language), expected, "{text}");
    }
}

#[test]
fn knows_what_the_shell_replaces_and_where_a_word_was_typed() {
    let text = "x a$B'$c'${d}$(e \"f)\")`g`$1\"h$i\"$";
    let line = split(text.as_bytes(), Shell);
    let word = &line.commands[0].words[1];
    let all = 0..word.bytes.len();
    assert_eq!(word.literal(&all), "a$ch$".len());
    assert_eq!(word.typed(&all), 2..text.len());
    let inner: Vec<&str> = line.inner.iter().map(|part| &text[part.clone()]).collect();
    assert_eq!(inner, ["e \"f)\"", "g"]);
}

#[test]
fn an_open_quote_or_document_goes_on() {
    for (text, expected) in [
        ("a 'b", true),
        ("a \"b\nc", true),
        ("a <<E\nb", true),
        ("a <<E\nb\nE", false),
        ("a <<-E\nb\n\tE\nc", false),
        ("a # don't", false),
        ("a 'b'", false),
        ("a <<< b", false),
    ] {
        assert_eq!(is_open(text.as_bytes()), expected, "{text}");
    }
}

#[test]
fn keeps_what_goes_into_a_command() {
    let line = split(b"a <<< 'b c' | d <<E\ne\nE\nf", Shell);
    assert_eq!(line.commands[0].input.as_ref().unwrap().bytes, b"b c");
    assert!(line.commands[0].is_piped);
    assert_eq!(line.commands[2].words[0].bytes, b"f");
    assert_eq!(line.prose.len(), 1);
    assert_eq!(line.prose[0], 20..24);
}
