use std::path::PathBuf;
use std::process::ExitCode;

use comment_lint::{check, fix, rust_files};

const USAGE: &str = "usage: comment-lint [--fix] [path...]\n\n\
Prints every comment in the Rust sources under each path (default: .).\n\
Exits 1 when any comment is found. --fix rewrites the files instead.";

fn main() -> ExitCode {
    let mut repair = false;
    let mut paths: Vec<PathBuf> = Vec::new();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--fix" => repair = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                eprintln!("comment-lint: unknown flag {other}\n\n{USAGE}");
                return ExitCode::from(2);
            }
            other => paths.push(PathBuf::from(other)),
        }
    }
    if paths.is_empty() {
        paths.push(PathBuf::from("."));
    }

    if repair {
        let mut rewritten = 0;
        for path in &paths {
            match fix(path) {
                Ok(count) => rewritten += count,
                Err(error) => {
                    eprintln!("comment-lint: {}: {error}", path.display());
                    return ExitCode::from(2);
                }
            }
        }
        println!("comment-lint: rewrote {rewritten} file(s)");
        return ExitCode::SUCCESS;
    }

    let mut violations = Vec::new();
    let mut scanned = 0;
    for path in &paths {
        match check(path) {
            Ok(found) => {
                scanned += rust_files(path).len();
                violations.extend(found);
            }
            Err(error) => {
                eprintln!("comment-lint: {}: {error}", path.display());
                return ExitCode::from(2);
            }
        }
    }
    if violations.is_empty() {
        println!("comment-lint: {scanned} file(s) free of comments");
        return ExitCode::SUCCESS;
    }
    for violation in &violations {
        println!("{}", violation.describe());
    }
    eprintln!("comment-lint: {} comment(s) found", violations.len());
    ExitCode::FAILURE
}
