//! Filename-based document types. Add a pattern here to support another type.
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FileType {
    #[default]
    Plain,
    Markdown,
    Mdx,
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
            ("main.rs", FileType::Plain),
            ("md", FileType::Plain),
            ("notes.md.bak", FileType::Plain),
            ("/", FileType::Plain),
        ] {
            assert_eq!(FileType::detect(Path::new(name)), expected, "{name}");
        }
    }
}
