use comment_lint::{scan, strip, CommentKind};

#[test]
fn finds_line_and_block_comments() {
    let source = "let a = 1; // why\n/* because\n   it is */ let b = 2;\n";
    let found = scan(source);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].kind, CommentKind::Line);
    assert_eq!(found[0].line, 1);
    assert_eq!(found[0].text(source), "// why");
    assert_eq!(found[1].kind, CommentKind::Block);
    assert_eq!(found[1].line, 2);
    assert_eq!(found[1].text(source), "/* because\n   it is */");
}

#[test]
fn finds_doc_comments() {
    let source = "//! inner\n/// outer\nlet a = 1;\n";
    let found = scan(source);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].kind, CommentKind::Line);
    assert_eq!(found[1].line, 2);
}

#[test]
fn nested_block_comment_is_one_comment() {
    let source = "/* a /* b */ c */ let a = 1;\n";
    let found = scan(source);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text(source), "/* a /* b */ c */");
}

#[test]
fn comment_markers_in_strings_are_not_comments() {
    let cases = [
        "let url = \"https://example.com//path\";\n",
        "let block = \"/* not a comment */\";\n",
        "let quote = \"'\";\n",
        "let bytes = b\"//\";\n",
        "let raw = r#\"a // b /* c */\"#;\n",
        "let raw_byte = br#\"//\"#;\n",
        "let raw_c = cr#\"//\"#;\n",
        "let c = c\"//\";\n",
        "let hash = r##\"a \"# b\"##;\n",
    ];
    for source in cases {
        assert!(scan(source).is_empty(), "false positive in {source:?}");
    }
}

#[test]
fn char_literals_and_lifetimes_are_not_comments() {
    let cases = [
        "let slash = '/'; let a = 1;\n",
        "let quote = '\\''; let a = 1;\n",
        "let backslash = '\\\\'; let a = 1;\n",
        "let smile = '\\u{1F600}'; let a = 1;\n",
        "let hex = '\\x41'; let a = 1;\n",
        "fn f(value: &'static str) -> &'static str { value }\n",
        "let list = &['/', '*'];\n",
    ];
    for source in cases {
        assert!(scan(source).is_empty(), "false positive in {source:?}");
    }
}

#[test]
fn a_comment_after_a_string_is_still_found() {
    let source = "let url = \"https://example.com//path\"; // trailing\n";
    let found = scan(source);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text(source), "// trailing");
}

#[test]
fn strip_keeps_code_and_drops_comments() {
    let source = "/// doc\nlet url = \"https://example.com//path\"; // declining\n/* block */ let n = 1;\n";
    let stripped = strip(source);
    assert!(stripped.contains("https://example.com//path"));
    assert!(!stripped.contains("doc"));
    assert!(!stripped.contains("declining"));
    assert!(!stripped.contains("block"));
    assert!(scan(&stripped).is_empty());
}

#[test]
fn strip_drops_a_whole_comment_line() {
    let source = "struct S {\n    /// doc\n    field: i32,\n}\n";
    assert_eq!(strip(source), "struct S {\n    field: i32,\n}\n");
}

#[test]
fn strip_keeps_a_line_that_still_has_code() {
    let source = "let a = 1; // why\nlet b = 2;\n";
    assert_eq!(strip(source), "let a = 1;\nlet b = 2;\n");
}

#[test]
fn strip_removes_a_multi_line_block_comment_as_whole_lines() {
    let source = "let a = 1;\n/* one\n   two */\nlet b = 2;\n";
    assert_eq!(strip(source), "let a = 1;\nlet b = 2;\n");
}

#[test]
fn strip_leaves_comment_free_source_untouched() {
    let source = "let a = 1;\n";
    assert_eq!(strip(source), source);
}
