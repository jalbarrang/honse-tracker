use std::path::Path;

#[test]
fn repository_sources_are_comment_free() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let violations = comment_lint::check(&root).expect("scan the workspace");
    if violations.is_empty() {
        return;
    }
    let report = violations
        .iter()
        .map(comment_lint::Violation::describe)
        .collect::<Vec<_>>()
        .join("\n");
    panic!("Rust comments found:\n{report}");
}
