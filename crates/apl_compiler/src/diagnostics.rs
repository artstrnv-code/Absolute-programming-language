const TYPES: &[&str] = &[
    "AVInt", "AVFloat", "AVBool", "AVStr", "AVBytes", "AVJson", "ASVInt", "ASVFloat",
    "ASVBool", "ASVStr", "ASVBytes", "ASVJson", "SASVInt", "SASVFloat", "SASVBool",
    "SASVStr", "SASVBytes", "SASVJson",
];

fn one_substitution(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let (mut i, mut j, mut edits) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
        } else {
            edits += 1;
            if edits > 1 {
                return false;
            }
            if a.len() >= b.len() {
                i += 1;
            }
            if b.len() >= a.len() {
                j += 1;
            }
        }
    }
    edits + (a.len() - i).max(b.len() - j) == 1
}

/// Format a located parser/checker message using the original source text.
/// Messages without a reliable location are left intact.
pub fn render_source_diagnostic(source: &str, message: &str) -> String {
    let Some((_, location)) = message.split_once(" error at ") else {
        return message.to_owned();
    };
    let Some((line_text, rest)) = location.split_once(':') else {
        return message.to_owned();
    };
    let Some((column_text, detail)) = rest.split_once(": ") else {
        return message.to_owned();
    };
    let (Ok(line), Ok(column)) = (line_text.parse::<usize>(), column_text.parse::<usize>()) else {
        return message.to_owned();
    };
    if line == 0 || column == 0 {
        return message.to_owned();
    }
    let Some(source_line) = source.lines().nth(line - 1) else {
        return message.to_owned();
    };
    let source_line = source_line.trim_end_matches('\r');
    let mut column = column;
    let mut token: String = source_line
        .chars()
        .skip(column - 1)
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if detail == "expected assignment operator" {
        let prefix: String = source_line.chars().take(column - 1).collect();
        if let Some(previous) = prefix.split_whitespace().last() {
            if TYPES.iter().any(|candidate| one_substitution(previous, candidate)) {
                if let Some(offset) = prefix.rfind(previous) {
                    column = prefix[..offset].chars().count() + 1;
                    token = previous.to_owned();
                }
            }
        }
    }
    let width = token.chars().count().clamp(1, 40);
    let suggestion = TYPES
        .iter()
        .find(|candidate| one_substitution(&token, candidate));
    let explanation = if let Some(candidate) = suggestion {
        format!("unexpected name \"{token}\". maybe you mean \"{candidate}\"?")
    } else {
        detail.to_owned()
    };
    format!(
        "compile error at {line}:{column}\n\n>> {source_line}\n   {}{}\n{explanation}",
        " ".repeat(column - 1),
        "^".repeat(width)
    )
}

/// Recover independent misspelled declaration names after the normal parser
/// reports an unusable image. This runs only on failed compilation.
pub fn misspelled_declarations(source: &str) -> Vec<String> {
    source
        .lines()
        .enumerate()
        .filter_map(|(line_index, line)| {
            let indent = line.chars().take_while(|c| c.is_whitespace()).count();
            let trimmed = line.trim_start();
            let word = trimmed.split_whitespace().next()?;
            let rest = trimmed.get(word.len()..)?.trim_start();
            let second = rest.split_whitespace().next()?;
            if !second.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                || !rest.contains('=')
                || !TYPES.iter().any(|candidate| one_substitution(word, candidate))
            {
                return None;
            }
            Some(render_source_diagnostic(
                source,
                &format!("parse error at {}:{}: unknown statement", line_index + 1, indent + 1),
            ))
        })
        .collect()
}

pub fn syntax_diagnostics(source: &str) -> Vec<String> {
    apl_parser::parse_program_diagnostics(source)
        .into_iter()
        .take(20)
        .map(|error| {
            render_source_diagnostic(
                source,
                &format!("parse error at {}:{}: {}", error.line, error.column, error.message),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{misspelled_declarations, render_source_diagnostic};

    #[test]
    fn points_to_misspelled_type_and_suggests_contract() {
        let source = "AVInt std::main() {\n  AVOnt x = 10\n}";
        let rendered = render_source_diagnostic(source, "parse error at 2:3: unknown statement");
        assert!(rendered.contains("compile error at 2:3\n\n>>   AVOnt x = 10\n     ^^^^^"));
        assert!(rendered.contains("maybe you mean \"AVInt\"?"));
    }

    #[test]
    fn collects_independent_type_typos() {
        let source = "AVInt std::main() {\n  AVOnt x = 10\n  AVFlot y = 20\n}";
        let errors = misspelled_declarations(source);
        assert_eq!(errors.len(), 2);
        assert!(errors[0].contains("AVInt"));
        assert!(errors[1].contains("AVFloat"));
    }
}
