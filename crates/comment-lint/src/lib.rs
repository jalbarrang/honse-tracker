use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const SKIP_DIRS: [&str; 5] = ["target", "target-verify", ".git", "node_modules", ".taskman"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentKind {
    Line,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comment {
    pub kind: CommentKind,
    pub start: usize,
    pub end: usize,
    pub line: usize,
}

impl Comment {
    #[must_use]
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.start..self.end]
    }
}

#[must_use]
pub fn line_of(source: &str, offset: usize) -> usize {
    source
        .as_bytes()
        .iter()
        .take(offset)
        .filter(|byte| **byte == b'\n')
        .count()
        + 1
}

fn char_width(source: &str, at: usize) -> usize {
    source
        .get(at..)
        .and_then(|tail| tail.chars().next())
        .map_or(1, char::len_utf8)
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn raw_string(source: &str, quote: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut hashes = 0;
    let mut at = quote;
    while at > 0 && bytes[at - 1] == b'#' {
        hashes += 1;
        at -= 1;
    }
    if at == 0 || bytes[at - 1] != b'r' {
        return None;
    }
    let prefix_at = at - 1;
    if prefix_at > 0 && is_ident_byte(bytes[prefix_at - 1]) {
        let allowed = bytes[prefix_at - 1] == b'b' || bytes[prefix_at - 1] == b'c';
        if !allowed || (prefix_at >= 2 && is_ident_byte(bytes[prefix_at - 2])) {
            return None;
        }
    }
    let mut scan = quote + 1;
    while scan < bytes.len() {
        if bytes[scan] == b'"' {
            let close = scan + 1 + hashes;
            if close <= bytes.len() && bytes[scan + 1..close].iter().all(|byte| *byte == b'#') {
                return Some(close);
            }
        }
        scan += 1;
    }
    Some(bytes.len())
}

fn string_literal(source: &str, quote: usize) -> usize {
    let bytes = source.as_bytes();
    if let Some(close) = raw_string(source, quote) {
        return close;
    }
    let mut scan = quote + 1;
    while scan < bytes.len() {
        match bytes[scan] {
            b'\\' => scan += 2,
            b'"' => return scan + 1,
            _ => scan += 1,
        }
    }
    bytes.len()
}

fn escaped_char(source: &str, backslash: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let after = backslash + 1;
    let escape = *bytes.get(after)?;
    let body_end = match escape {
        b'x' => after + 3,
        b'u' => {
            let mut scan = after + 1;
            while scan < bytes.len() && bytes[scan] != b'}' {
                scan += 1;
            }
            scan + 1
        }
        _ => after + 1,
    };
    if bytes.get(body_end) == Some(&b'\'') {
        Some(body_end + 1)
    } else {
        None
    }
}

fn quote_literal(source: &str, quote: usize) -> usize {
    let bytes = source.as_bytes();
    let next = quote + 1;
    if next >= bytes.len() {
        return next;
    }
    if bytes[next] == b'\\' {
        if let Some(close) = escaped_char(source, next) {
            return close;
        }
    }
    let width = char_width(source, next);
    if bytes.get(next + width) == Some(&b'\'') {
        return next + width + 1;
    }
    let mut scan = next;
    while scan < bytes.len() && is_ident_byte(bytes[scan]) {
        scan += 1;
    }
    scan
}

#[must_use]
pub fn scan(source: &str) -> Vec<Comment> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                let start = at;
                let mut end = at + 2;
                while end < bytes.len() && bytes[end] != b'\n' {
                    end += 1;
                }
                if end > start && bytes[end - 1] == b'\r' {
                    end -= 1;
                }
                found.push(Comment {
                    kind: CommentKind::Line,
                    start,
                    end,
                    line: line_of(source, start),
                });
                at = end;
            }
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                let start = at;
                let mut end = at + 2;
                let mut depth = 1;
                while end < bytes.len() && depth > 0 {
                    if bytes[end] == b'/' && bytes.get(end + 1) == Some(&b'*') {
                        depth += 1;
                        end += 2;
                    } else if bytes[end] == b'*' && bytes.get(end + 1) == Some(&b'/') {
                        depth -= 1;
                        end += 2;
                    } else {
                        end += 1;
                    }
                }
                found.push(Comment {
                    kind: CommentKind::Block,
                    start,
                    end,
                    line: line_of(source, start),
                });
                at = end;
            }
            b'"' => at = string_literal(source, at),
            b'\'' => at = quote_literal(source, at),
            _ => at += 1,
        }
    }
    found
}

#[must_use]
pub fn strip(source: &str) -> String {
    let comments = scan(source);
    if comments.is_empty() {
        return source.to_owned();
    }
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    for comment in comments {
        let Some((start, end)) = comment_removal(source, &comment, at) else {
            continue;
        };
        out.push_str(&source[at..start]);
        at = end;
    }
    out.push_str(&source[at..]);
    out
}

fn line_start(bytes: &[u8], from: usize) -> usize {
    let mut at = from;
    while at > 0 && bytes[at - 1] != b'\n' {
        at -= 1;
    }
    at
}

fn after_newline(bytes: &[u8], from: usize) -> usize {
    let mut at = from;
    while at < bytes.len() && bytes[at] != b'\n' {
        at += 1;
    }
    if at < bytes.len() {
        at + 1
    } else {
        at
    }
}

fn comment_removal(source: &str, comment: &Comment, floor: usize) -> Option<(usize, usize)> {
    let bytes = source.as_bytes();
    let line = line_start(bytes, comment.start);
    let leading = bytes[line..comment.start]
        .iter()
        .all(|byte| *byte == b' ' || *byte == b'\t');
    let line_end = after_newline(bytes, comment.end);
    let trailing = bytes[comment.end..line_end]
        .iter()
        .all(|byte| *byte == b' ' || *byte == b'\t' || *byte == b'\r' || *byte == b'\n');
    if leading && trailing && line >= floor {
        return Some((line, line_end));
    }
    let mut start = comment.start;
    while start > floor && (bytes[start - 1] == b' ' || bytes[start - 1] == b'\t') {
        start -= 1;
    }
    Some((start, comment.end))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    pub path: PathBuf,
    pub line: usize,
    pub kind: CommentKind,
}

impl Violation {
    #[must_use]
    pub fn describe(&self) -> String {
        let kind = match self.kind {
            CommentKind::Line => "line comment",
            CommentKind::Block => "block comment",
        };
        format!("{}:{}: {kind}", self.path.display(), self.line)
    }
}

#[must_use]
pub fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if path.is_dir() {
                if !SKIP_DIRS.contains(&name.as_ref()) {
                    pending.push(path);
                }
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

pub fn check(root: &Path) -> io::Result<Vec<Violation>> {
    let workspace = root.canonicalize()?;
    let mut violations = Vec::new();
    for file in rust_files(&workspace) {
        let source = fs::read_to_string(&file)?;
        let relative = file.strip_prefix(&workspace).unwrap_or(&file).to_path_buf();
        for comment in scan(&source) {
            violations.push(Violation {
                path: relative.clone(),
                line: comment.line,
                kind: comment.kind,
            });
        }
    }
    violations.sort_by(|a, b| a.path.cmp(&b.path).then(a.line.cmp(&b.line)));
    Ok(violations)
}

pub fn fix(root: &Path) -> io::Result<usize> {
    let workspace = root.canonicalize()?;
    let mut rewritten = 0;
    for file in rust_files(&workspace) {
        let source = fs::read_to_string(&file)?;
        if scan(&source).is_empty() {
            continue;
        }
        fs::write(&file, strip(&source))?;
        rewritten += 1;
    }
    Ok(rewritten)
}
