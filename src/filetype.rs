//! Filename-based document types. Add a pattern here to support another type.
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FileType {
    #[default]
    Plain,
    Markdown,
    Mdx,
    /// Source code, by the name of its grammar.
    Code(&'static str),
}

/// Lowercase filename patterns. A leading `*` matches any prefix; the first match wins.
const PATTERNS: &[(&str, FileType)] = &[
    ("*.md", FileType::Markdown),
    ("*.markdown", FileType::Markdown),
    ("*.mdown", FileType::Markdown),
    ("*.mdwn", FileType::Markdown),
    ("*.mkd", FileType::Markdown),
    ("*.mkdn", FileType::Markdown),
    ("*.mdx", FileType::Mdx),
    ("*.rs", FileType::Code("rust")),
    ("*.py", FileType::Code("python")),
    ("*.pyi", FileType::Code("python")),
    ("*.js", FileType::Code("javascript")),
    ("*.mjs", FileType::Code("javascript")),
    ("*.cjs", FileType::Code("javascript")),
    ("*.jsx", FileType::Code("javascript")),
    ("*.ts", FileType::Code("typescript")),
    ("*.mts", FileType::Code("typescript")),
    ("*.cts", FileType::Code("typescript")),
    ("*.tsx", FileType::Code("tsx")),
    ("*.json", FileType::Code("json")),
    ("*.jsonc", FileType::Code("json")),
    ("*.sh", FileType::Code("bash")),
    ("*.bash", FileType::Code("bash")),
    ("*.zsh", FileType::Code("bash")),
    (".bashrc", FileType::Code("bash")),
    (".bash_profile", FileType::Code("bash")),
    (".profile", FileType::Code("bash")),
    (".zshrc", FileType::Code("bash")),
    ("pkgbuild", FileType::Code("bash")),
    ("*.c", FileType::Code("c")),
    ("*.h", FileType::Code("c")),
    ("*.cc", FileType::Code("cpp")),
    ("*.cpp", FileType::Code("cpp")),
    ("*.cxx", FileType::Code("cpp")),
    ("*.hh", FileType::Code("cpp")),
    ("*.hpp", FileType::Code("cpp")),
    ("*.go", FileType::Code("go")),
    ("*.html", FileType::Code("html")),
    ("*.htm", FileType::Code("html")),
    ("*.css", FileType::Code("css")),
    ("*.java", FileType::Code("java")),
    ("*.rb", FileType::Code("ruby")),
    ("rakefile", FileType::Code("ruby")),
    ("gemfile", FileType::Code("ruby")),
    ("*.php", FileType::Code("php")),
    ("*.cs", FileType::Code("c_sharp")),
    ("*.toml", FileType::Code("toml")),
    ("cargo.lock", FileType::Code("toml")),
    ("*.yaml", FileType::Code("yaml")),
    ("*.yml", FileType::Code("yaml")),
    ("*.lua", FileType::Code("lua")),
    ("*.zig", FileType::Code("zig")),
    ("*.xml", FileType::Code("xml")),
    ("*.svg", FileType::Code("xml")),
    ("*.diff", FileType::Code("diff")),
    ("*.patch", FileType::Code("diff")),
    ("makefile", FileType::Code("make")),
    ("gnumakefile", FileType::Code("make")),
    ("*.mk", FileType::Code("make")),
];

impl FileType {
    pub fn detect(path: &Path) -> Self {
        let Some(name) = path.file_name() else {
            return Self::Plain;
        };
        let name = name.to_string_lossy().to_lowercase();
        PATTERNS
            .iter()
            .find(|(pattern, _)| match pattern.strip_prefix('*') {
                Some(suffix) => name.ends_with(suffix),
                None => name == *pattern,
            })
            .map_or(Self::Plain, |(_, kind)| *kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filenames_select_a_document_type() {
        for (name, expected) in [
            ("/a/README.md", FileType::Markdown),
            ("/a/NOTES.MD", FileType::Markdown),
            ("page.markdown", FileType::Markdown),
            ("page.mdx", FileType::Mdx),
            ("main.rs", FileType::Code("rust")),
            ("/a/Makefile", FileType::Code("make")),
            ("notes.txt", FileType::Plain),
            ("md", FileType::Plain),
            ("notes.md.bak", FileType::Plain),
            ("/", FileType::Plain),
        ] {
            assert_eq!(FileType::detect(Path::new(name)), expected, "{name}");
        }
    }

    #[test]
    fn code_patterns_name_existing_grammars() {
        for (pattern, kind) in PATTERNS {
            if let FileType::Code(name) = kind {
                let grammar = crate::highlight::grammar(name).map(|grammar| grammar.name);
                assert_eq!(grammar, Some(*name), "{pattern}");
            }
        }
    }
}
