//! Splits a line into words. The only reader of quotes and comments, so that they
//! cannot be understood in two ways.

/// One word of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Token {
    /// With quotes and escapes resolved.
    pub text: String,
    /// The whole word was quoted.
    pub quoted: bool,
    /// In characters, counting from 1.
    pub column: usize,
}

impl Token {
    /// The word as `key=value`, the key in lower case.
    pub fn pair(&self) -> Option<(String, String)> {
        let (key, value) = self.text.split_once('=')?;
        (!key.is_empty()).then(|| (key.to_lowercase(), value.to_owned()))
    }
}

type Failure = (usize, String);

/// Reads a line up to its comment: a `#` at the start or after a space.
pub(super) fn scan(line: &str) -> Result<Vec<Token>, Failure> {
    let chars: Vec<char> = line.chars().collect();
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        if c.is_whitespace() {
            at += 1;
            continue;
        }
        if c == '#' {
            break;
        }
        let start = at;
        let quoted = c == '"';
        let mut text = String::new();
        if !quoted {
            while let Some(&c) = chars.get(at).filter(|c| !c.is_whitespace() && !matches!(c, '"' | '\\')) {
                text.push(c);
                at += 1;
            }
            if chars.get(at) == Some(&'\\') {
                return Err((at + 1, "A backslash only works inside quotes.".into()));
            }
        }
        if chars.get(at) == Some(&'"') {
            // A quote opens a whole word, or a value right after its key.
            if !quoted && (text.find('=') != Some(text.len() - 1) || text.len() == 1) {
                return Err((at + 1, "Put quotes around the whole value: \"a b\" or key=\"a b\".".into()));
            }
            at = quoted_text(&chars, at, &mut text)?;
            if chars.get(at).is_some_and(|c| !c.is_whitespace()) {
                return Err((at + 1, "Add a space after the closing quote.".into()));
            }
        }
        tokens.push(Token { text, quoted, column: start + 1 });
    }
    Ok(tokens)
}

/// Reads from an opening quote into `out` and returns where the text goes on.
fn quoted_text(chars: &[char], open: usize, out: &mut String) -> Result<usize, Failure> {
    let mut at = open + 1;
    while let Some(&c) = chars.get(at) {
        match c {
            '"' => return Ok(at + 1),
            '\\' => {
                out.push(match chars.get(at + 1) {
                    Some(c @ ('"' | '\\')) => *c,
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('r') => '\r',
                    Some(c) => {
                        return Err((
                            at + 1,
                            format!("\\{c} means nothing here. Use \\\" \\\\ \\n \\t or \\r."),
                        ));
                    }
                    None => break,
                });
                at += 2;
            }
            c => {
                out.push(c);
                at += 1;
            }
        }
    }
    Err((open + 1, "This quote is never closed. Add a \" at the end.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(line: &str) -> usize {
        scan(line).unwrap_err().0
    }

    #[test]
    fn hashes_and_single_quotes_inside_words_are_ordinary() {
        let words: Vec<String> =
            scan("O'Brien a#b k='hi \"#12\" #rest").unwrap().into_iter().map(|t| t.text).collect();
        assert_eq!(words, ["O'Brien", "a#b", "k='hi", "#12"]);
        assert_eq!(scan("  # only a comment").unwrap(), []);
    }

    #[test]
    fn broken_quoting_points_at_the_character() {
        assert_eq!(column("router R1 notes=\"abc"), 17);
        assert_eq!(column("router \"a\\qb\""), 10);
        assert_eq!(column("router HQ\"Primary\""), 10);
        assert_eq!(column("router \"HQ\"x"), 12);
        assert_eq!(column("router a\\b"), 9);
        assert_eq!(column("router =\"x\""), 9);
        assert_eq!(column("x \"end\\"), 3);
    }
}
