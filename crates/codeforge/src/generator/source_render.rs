use super::{text, write};
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn header_spacing(source: &str) -> String {
    let mut lines: Vec<_> = source.lines().collect();
    let Some(open) = lines.iter().position(|line| line.trim().starts_with("#ifndef ")) else {
        return source.to_owned();
    };
    let guard = lines[open].trim().trim_start_matches("#ifndef ").trim();
    let Some(define) = lines.iter().enumerate().skip(open + 1)
        .find_map(|(i, line)| (!line.trim().is_empty()).then_some(i)) else {
        return source.to_owned();
    };
    if lines[define].trim() != format!("#define {guard}") {
        return source.to_owned();
    }
    if lines.get(define + 1).is_some_and(|line| !line.trim().is_empty()) {
        lines.insert(define + 1, "");
    }
    if let Some(close) = lines.iter().rposition(|line| !line.trim().is_empty())
        && lines[close].trim().starts_with("#endif")
        && close > 0 && !lines[close - 1].trim().is_empty() {
        lines.insert(close, "");
    }
    let mut result = lines.join("\n");
    result.push('\n');
    result
}

fn render(source: &str) -> Result<String, String> {
    let (source, _) = without_comments(source)?;
    if source.contains("ABD_ENABLE_") || source.contains("ABD_ETHERCAT_REMOTE") {
        return Err("Module switches must be resolved by source composition".into());
    }
    Ok(spacing(&source))
}

fn spacing(source: &str) -> String {
    let mut result = String::new();
    let mut blank = false;
    for line in source.lines() {
        let line = line.trim_end();
        if line.is_empty() && (blank || result.is_empty()) {
            continue;
        }
        blank = line.is_empty();
        result.push_str(line);
        result.push('\n');
    }
    result.truncate(result.trim_end_matches('\n').len());
    if !result.is_empty() {
        result.push('\n');
    }
    result
}

fn without_comments(source: &str) -> Result<(String, Vec<String>), String> {
    let source = source.replace("\r\n", "\n");
    let bytes = source.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut notices = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let start = index;
        if matches!(bytes[index], b'\'' | b'"') {
            let quote = bytes[index];
            output.push(quote);
            index += 1;
            loop {
                let byte = *bytes.get(index).ok_or("源码字符串或字符没有闭合")?;
                output.push(byte);
                index += 1;
                if byte == b'\\' {
                    output.push(*bytes.get(index).ok_or("源码转义字符不完整")?);
                    index += 1;
                } else if byte == quote {
                    break;
                }
            }
        } else if bytes[index..].starts_with(b"/*") {
            index += 2;
            output.push(b' ');
            while !bytes[index..].starts_with(b"*/") {
                let byte = *bytes.get(index).ok_or("源码块注释没有闭合")?;
                if byte == b'\n' {
                    output.push(b'\n');
                }
                index += 1;
            }
            index += 2;
            let comment = &source[start..index];
            if comment.contains("Copyright") || comment.contains("SPDX-License-Identifier") {
                notices.push(comment.to_owned());
            }
        } else if bytes[index..].starts_with(b"//") {
            index += 2;
            output.push(b' ');
            while index < bytes.len() {
                if bytes[index..].starts_with(b"\\\n") {
                    index += 2;
                } else if bytes[index] == b'\n' {
                    break;
                } else {
                    index += 1;
                }
            }
            let comment = &source[start..index];
            if comment.contains("Copyright") || comment.contains("SPDX-License-Identifier") {
                notices.push(comment.to_owned());
            }
        } else {
            output.push(bytes[index]);
            index += 1;
        }
    }
    Ok((
        String::from_utf8(output).map_err(|e| e.to_string())?,
        notices,
    ))
}

pub(super) fn finish(
    root: &Path,
    files: &mut Vec<Value>,
    initial_notices: &str,
) -> Result<(), String> {
    let mut notices = initial_notices.to_owned();
    for file in files
        .iter()
        .filter(|file| matches!(text(&file["kind"]), "c" | "h" | "inc" | "ld" | "sct"))
    {
        let path = Path::new(text(&file["path"]));
        let source = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let rendered = render(&source).map_err(|e| format!("{}：{e}", path.display()))?;
        let (_, declarations) = without_comments(&source)?;
        if !declarations.is_empty() {
            let relative = path.strip_prefix(root).map_err(|e| e.to_string())?;
            notices.push_str(&format!(
                "{}\n\n{}\n\n",
                relative.display(),
                declarations.join("\n\n")
            ));
        }
        write(path, rendered)?;
    }
    if !notices.is_empty() {
        let path = root.join("LICENSE.txt");
        write(&path, notices)?;
        files.push(json!({"moduleId":"documentation","title":"源码许可声明","kind":"txt","path":path,"primary":false}));
    }
    Ok(())
}


