use std::path::{Path, PathBuf};

pub(super) fn parse_depfile(dep_path: &Path, root: &Path) -> Option<Vec<PathBuf>> {
    let raw = std::fs::read_to_string(dep_path).ok()?;
    parse(&raw, root)
}

fn parse(raw: &str, root: &Path) -> Option<Vec<PathBuf>> {
    let joined = raw.replace("\\\r\n", " ").replace("\\\n", " ");
    let first = joined.lines().find(|s| !s.trim().is_empty())?;
    let start = first
        .match_indices(':')
        .find(|(i, _)| {
            first
                .as_bytes()
                .get(i + 1)
                .is_some_and(u8::is_ascii_whitespace)
        })?
        .0;
    let mut result = Vec::new();
    let mut name = String::new();
    let mut chars = first[start + 1..].chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && matches!(chars.peek(), Some(' ' | '\t' | '#')) {
            name.push(chars.next()?);
        } else if ch == '$' && chars.peek() == Some(&'$') {
            chars.next();
            name.push('$');
        } else if ch.is_whitespace() {
            if !name.is_empty() {
                result.push(root.join(&name));
                name.clear();
            }
        } else {
            name.push(ch);
        }
    }
    if !name.is_empty() {
        result.push(root.join(name));
    }
    (!result.is_empty()).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_escaped_header_names_and_drops_phony_rules() {
        let base = Path::new("work");
        let deps = parse(
            "C:/output/file.o: src/a.c \\\r\n inc/a\\ b.h inc/a\\#b.h inc/$$x.h\ninc/a\\ b.h:\n",
            base,
        )
        .unwrap();
        assert_eq!(
            deps,
            ["src/a.c", "inc/a b.h", "inc/a#b.h", "inc/$x.h"].map(|s| base.join(s))
        );
        assert!(parse("missing target", base).is_none());
        assert!(parse("foo: \n", base).is_none());
    }
}
