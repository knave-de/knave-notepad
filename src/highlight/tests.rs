use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn span(range: Range<usize>, role: Role) -> Span {
    Span { range, role }
}

fn job(id: &str, name: &str, text: &str) -> Message {
    Message::Color(Job {
        id: id.into(),
        version: 1,
        text: text.into(),
        blocks: vec![Block {
            grammar: grammar(name).unwrap(),
            ranges: std::iter::once(0..text.len()).collect(),
        }],
    })
}

fn next(worker: &Highlighter) -> Reply {
    worker
        .replies
        .recv_timeout(Duration::from_secs(60))
        .unwrap()
}

#[test]
fn languages_are_found_by_name_and_alias() {
    for (name, expected) in [
        ("rust", "rust"),
        ("RS", "rust"),
        ("js", "javascript"),
        ("sh", "bash"),
        ("C#", "c_sharp"),
        ("yml", "yaml"),
    ] {
        assert_eq!(grammar(name).unwrap().name, expected);
    }
    assert!(grammar("").is_none());
    assert!(grammar("nonsense").is_none());
    let mut names = HashSet::new();
    for grammar in grammars::GRAMMARS {
        for name in std::iter::once(&grammar.name).chain(grammar.aliases) {
            assert!(names.insert(*name), "{name} names two grammars");
        }
    }
}

#[test]
fn colors_move_with_edits_until_new_ones_arrive() {
    let mut colors = Colors::default();
    colors.follow("let é = \"text\";");
    colors.spans = vec![span(0..3, Role::Keyword), span(9..15, Role::String)];
    // Before, inside, and across colored text.
    colors.follow("  let é = \"text\";");
    assert_eq!(
        colors.spans,
        [span(2..5, Role::Keyword), span(11..17, Role::String)]
    );
    colors.follow("  let é = \"te-xt\";");
    assert_eq!(colors.spans[1], span(11..18, Role::String));
    colors.follow("  xt\";");
    assert_eq!(colors.spans.len(), 1);
    assert_eq!(colors.spans[0].role, Role::String);
    // Replacing one character with another that shares its first byte.
    colors.follow("é");
    colors.spans = vec![span(0..2, Role::Type)];
    colors.follow("è");
    for span in &colors.spans {
        assert!("è".get(span.range.clone()).is_some());
    }
    colors.follow("");
    assert!(colors.spans.is_empty());
}

#[test]
fn late_colors_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Highlighter::with_fetch(
        dir.path().into(),
        false,
        Arc::new(|_| Err("offline".into())),
        || {},
    );
    let blocks = || {
        vec![Block {
            grammar: grammar("rust").unwrap(),
            ranges: std::iter::once(0..2).collect(),
        }]
    };
    let mut colors = Colors::default();
    colors.follow("fn");
    colors.request("a", blocks, &worker);
    colors.request("a", || panic!("already requested"), &worker);
    let found = vec![span(0..2, Role::Keyword)];
    colors.follow("fn ");
    assert!(!colors.receive(1, found.clone()));
    colors.request("a", blocks, &worker);
    assert!(!colors.receive(1, found.clone()));
    assert!(colors.receive(2, found));
}

#[test]
fn joined_code_maps_back_around_quote_markers() {
    // "> /* a\n> b */ x" joins to "/* a\nb */ x".
    let mut placed = Vec::new();
    let spans = [span(0..9, Role::Comment), span(10..11, Role::Keyword)];
    place(&spans, &[2..7, 9..15], &mut placed);
    assert_eq!(
        placed,
        [
            span(2..7, Role::Comment),
            span(9..13, Role::Comment),
            span(14..15, Role::Keyword)
        ]
    );
}

#[test]
fn downloads_can_be_off_fail_or_be_tampered_with() {
    let dir = tempfile::tempdir().unwrap();
    let requests = Arc::new(AtomicUsize::new(0));
    let counted = requests.clone();
    let worker = Highlighter::with_fetch(
        dir.path().into(),
        false,
        Arc::new(move |url| {
            assert!(url.starts_with("https://"));
            match counted.fetch_add(1, Ordering::SeqCst) {
                0 => Err("offline".into()),
                _ => Ok(b"something else".to_vec()),
            }
        }),
        || {},
    );
    worker.send(job("a", "rust", "fn main() {}"));
    assert!(matches!(next(&worker), Reply::Colored { spans, .. } if spans.is_empty()));
    assert_eq!(requests.load(Ordering::SeqCst), 0);

    // Turning downloads on picks up the document that was waiting.
    for expected in ["offline", "checksum"] {
        worker.set_download(true);
        assert!(matches!(next(&worker), Reply::Downloading("Rust")));
        assert!(matches!(next(&worker), Reply::Colored { .. }));
        match next(&worker) {
            Reply::Failed("Rust", error) => assert!(error.contains(expected), "{error}"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(next(&worker), Reply::Colored { .. }));
    }
    // A failure is not retried at once.
    worker.send(job("a", "rust", "fn main() { }"));
    assert!(matches!(next(&worker), Reply::Colored { .. }));
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
#[ignore = "downloads every grammar"]
fn every_grammar_downloads_and_colors_its_language() {
    use Role::*;
    type Sample = (&'static str, &'static str, &'static [(&'static str, Role)]);
    let samples: &[Sample] = &[
        (
            "rust",
            "/// d\nfn main() { let x: u8 = \"s\"; LIMIT; }",
            &[
                ("fn", Keyword),
                ("main", Function),
                ("u8", Type),
                ("LIMIT", Constant),
                ("\"s\"", String),
            ],
        ),
        (
            "python",
            "def f(a):\n    # c\n    return \"s\" + 1",
            &[
                ("def", Keyword),
                ("f", Function),
                ("# c", Comment),
                ("\"s\"", String),
                ("1", Constant),
            ],
        ),
        (
            "javascript",
            "const a = `x ${b} y`; f(1) // c",
            &[
                ("const", Keyword),
                ("`x", String),
                ("y`", String),
                ("f", Function),
                ("// c", Comment),
            ],
        ),
        (
            "typescript",
            "interface A { b: string }\nfunction f(): A { return 1 }",
            &[
                ("interface", Keyword),
                ("A", Type),
                ("function", Keyword),
                ("f", Function),
                ("1", Constant),
            ],
        ),
        (
            "tsx",
            "const a: B = <p id=\"x\">t</p>",
            &[
                ("const", Keyword),
                ("B", Type),
                ("p", Keyword),
                ("\"x\"", String),
            ],
        ),
        (
            "json",
            "{\"k\": \"v\", \"n\": 1}",
            &[("\"k\"", Function), ("\"v\"", String), ("1", Constant)],
        ),
        (
            "bash",
            "# c\nif true; then echo \"s\"; fi",
            &[
                ("# c", Comment),
                ("if", Keyword),
                ("echo", Function),
                ("\"s\"", String),
            ],
        ),
        (
            "c",
            "int main(void) { return 0; } // c",
            &[
                ("int", Type),
                ("main", Function),
                ("return", Keyword),
                ("0", Constant),
                ("// c", Comment),
            ],
        ),
        (
            "cpp",
            "class A { public: int f() { return 1; } };",
            &[("class", Keyword), ("A", Type), ("1", Constant)],
        ),
        (
            "go",
            "package a\nfunc main() { f(\"s\") }",
            &[
                ("package", Keyword),
                ("func", Keyword),
                ("main", Function),
                ("f", Function),
                ("\"s\"", String),
            ],
        ),
        (
            "html",
            "<p id=\"a\">t</p><!-- c -->",
            &[("p", Keyword), ("id", Type), ("<!-- c -->", Comment)],
        ),
        (
            "css",
            "a { color: red; } /* c */",
            &[("a", Keyword), ("color", Function), ("/* c */", Comment)],
        ),
        (
            "java",
            "class A { int f() { return 1; } }",
            &[
                ("class", Keyword),
                ("A", Type),
                ("f", Function),
                ("1", Constant),
            ],
        ),
        (
            "ruby",
            "def f\n  \"s\" # c\nend",
            &[
                ("def", Keyword),
                ("f", Function),
                ("\"s\"", String),
                ("# c", Comment),
            ],
        ),
        (
            "php",
            "<?php function f() { return 1; } // c",
            &[("function", Keyword), ("f", Function), ("// c", Comment)],
        ),
        (
            "php_only",
            "function f() { return 1; } // c",
            &[("function", Keyword), ("f", Function), ("// c", Comment)],
        ),
        (
            "c_sharp",
            "class A { int F() { return 1; } }",
            &[
                ("class", Keyword),
                ("A", Type),
                ("F", Function),
                ("1", Constant),
            ],
        ),
        (
            "toml",
            "[a]\nb = \"s\" # c",
            &[("b", Function), ("\"s\"", String), ("# c", Comment)],
        ),
        (
            "yaml",
            "a: \"s\" # c\nb: 1",
            &[
                ("a", Function),
                ("\"s\"", String),
                ("# c", Comment),
                ("1", Constant),
            ],
        ),
        (
            "lua",
            "local function f() return 1 end -- c",
            &[
                ("local", Keyword),
                ("f", Function),
                ("1", Constant),
                ("-- c", Comment),
            ],
        ),
        (
            "zig",
            "const a = 1; // c\nfn f() void {}",
            &[
                ("const", Keyword),
                ("1", Constant),
                ("// c", Comment),
                ("f", Function),
            ],
        ),
        (
            "xml",
            "<a b=\"c\">t</a><!-- c -->",
            &[("a", Keyword), ("<!-- c -->", Comment)],
        ),
        (
            "diff",
            "--- a\n+++ b\n@@ -1 +1 @@\n-x\n+y\n",
            &[("-x", Removed), ("+y", String)],
        ),
        ("make", "# c\na: b\n\techo $(X)\n", &[("# c", Comment)]),
    ];
    let dir = tempfile::tempdir().unwrap();
    let worker = Highlighter::new(dir.path().into(), true, || {});
    for (name, text, _) in samples {
        worker.send(job(name, name, text));
    }
    let mut waiting: HashSet<&str> = samples.iter().map(|sample| sample.0).collect();
    assert_eq!(waiting.len(), grammars::GRAMMARS.len());
    let mut wrong = Vec::new();
    while !waiting.is_empty() {
        let Reply::Colored { id, spans, .. } = (match next(&worker) {
            Reply::Failed(title, error) => panic!("{title}: {error}"),
            reply => reply,
        }) else {
            continue;
        };
        if spans.is_empty() {
            continue;
        }
        let Some((name, text, expected)) = samples.iter().find(|sample| sample.0 == id) else {
            continue;
        };
        if !waiting.remove(name) {
            continue;
        }
        let found: Vec<_> = spans
            .iter()
            .map(|span| (text[span.range.clone()].trim(), span.role))
            .collect();
        if !expected.iter().all(|entry| found.contains(entry)) {
            wrong.push(format!("{name}: {found:?}"));
        }
        assert!(
            spans
                .windows(2)
                .all(|pair| pair[0].range.end <= pair[1].range.start)
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    // A damaged file is downloaded again.
    let grammar = grammar("json").unwrap();
    fs::write(dir.path().join(grammar.wasm.hash), "damaged").unwrap();
    let worker = Highlighter::new(dir.path().into(), true, || {});
    worker.send(job("json", "json", "[1]"));
    assert!(matches!(next(&worker), Reply::Downloading("JSON")));

    let large = "fn name(argument: u8) -> u8 { argument + 1 } // text\n".repeat(LIMIT / 53);
    let mut engine = Engine::new(dir.path().into());
    for round in ["first", "second"] {
        let start = Instant::now();
        let spans = engine.color(super::grammar("rust").unwrap(), &large);
        println!(
            "{round}: {} KiB of Rust, {} spans in {:?}",
            large.len() / 1024,
            spans.unwrap().unwrap().len(),
            start.elapsed()
        );
    }
}
