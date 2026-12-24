use std::{fmt, path::Path, sync::LazyLock};

use syntect::parsing::{SyntaxReference, SyntaxSet};

static SET: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

pub(super) fn set() -> &'static SyntaxSet {
    &SET
}

/// Unpacks the languages. Takes some tens of milliseconds, so it is done early and on another thread.
pub fn warm_up() {
    LazyLock::force(&SET);
}

/// A language Letterpin knows the colours of.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Language(usize);

/// Extensions and names the set itself does not know, and the nearest language it does.
const MORE: &[(&str, &str)] = &[
    ("jsonc json5 jsonl ndjson geojson webmanifest map har code-workspace ipynb avsc topojson gltf mcmeta", "JSON"),
    ("mdx mkd mkdn mdwn mdown markdown rmd qmd mdc", "Markdown"),
    (
        "cfg conf cnf properties prefs editorconfig desktop service timer socket mount target npmrc gitconfig url inf rc theme wslconfig lng",
        "INI",
    ),
    (
        "xaml csproj vbproj vcxproj fsproj props targets resx config nuspec plist rss atom kml gpx xsd xsl xslt wsdl dae fxml storyboard xib xmp ui qrc manifest",
        "XML",
    ),
    ("mjs cjs es6 jsm", "JavaScript"),
    ("mts cts", "TypeScript"),
    ("pyw pyi pyx gyp wsgi", "Python"),
    ("bash zsh ksh fish command ebuild", "Bourne Again Shell (bash)"),
    ("psm1 psd1 ps1xml", "PowerShell"),
    ("cmd", "Batch File"),
    ("h hh hpp hxx cc cxx cu ino inl ipp tpp mpp cppm ixx", "C++"),
    ("glsl vert frag geom comp tesc tese vsh fsh", "GLSL"),
    ("hlsl fx wgsl metal cg shader compute", "GLSL"),
    ("htm xhtml shtml hta", "HTML"),
    ("less pcss postcss", "CSS"),
    ("yml clang-format cff", "YAML"),
    ("lock", "TOML"),
    ("gradle groovy jenkinsfile", "Groovy"),
    ("kts ktm", "Kotlin"),
    ("patch rej", "Diff"),
    ("ddl dml pgsql mysql psql plsql tsql", "SQL"),
    ("tfvars hcl", "Terraform"),
    ("cls sty ltx", "LaTeX"),
    ("jsx sln", "JavaScript"),
    ("jsonnet libsonnet", "Jsonnet"),
];

/// Names of whole files.
const NAMES: &[(&str, &str)] = &[
    ("cargo.lock", "TOML"),
    ("poetry.lock", "TOML"),
    ("uv.lock", "TOML"),
    ("package-lock.json", "JSON"),
    ("composer.lock", "JSON"),
    ("flake.lock", "JSON"),
    ("yarn.lock", "YAML"),
    (".prettierrc", "JSON"),
    (".babelrc", "JSON"),
    (".eslintrc", "JSON"),
    ("containerfile", "Dockerfile"),
    ("justfile", "Makefile"),
    ("jenkinsfile", "Groovy"),
    ("codeowners", "Git Ignore"),
    (".dockerignore", "Git Ignore"),
    (".npmignore", "Git Ignore"),
    (".prettierignore", "Git Ignore"),
    (".bashrc", "Bourne Again Shell (bash)"),
    (".zshrc", "Bourne Again Shell (bash)"),
    (".profile", "Bourne Again Shell (bash)"),
];

impl Language {
    pub fn plain() -> Self {
        Self::named("Plain Text").unwrap_or(Self(0))
    }

    fn named(name: &str) -> Option<Self> {
        set().syntaxes().iter().position(|s| s.name.eq_ignore_ascii_case(name)).map(Self)
    }

    fn of(reference: &SyntaxReference) -> Option<Self> {
        set().syntaxes().iter().position(|s| std::ptr::eq(s, reference)).map(Self)
    }

    pub(super) fn reference(self) -> &'static SyntaxReference {
        &set().syntaxes()[self.0]
    }

    pub fn is_plain(self) -> bool {
        self.reference().name == "Plain Text"
    }

    pub fn is_markdown(self) -> bool {
        self.reference().name == "Markdown"
    }

    pub fn name(self) -> &'static str {
        match self.reference().name.as_str() {
            "Bourne Again Shell (bash)" => "Shell",
            "Plain Text" => "Plain text",
            "Batch File" => "Batch",
            "VimL" => "Vim script",
            "Rust Enhanced" => "Rust",
            "log" => "Log",
            "Comma Separated Values" => "CSV",
            "Tab Separated Values" => "TSV",
            other => other,
        }
    }

    /// Every language with a name, for the list.
    pub fn all() -> Vec<Self> {
        let mut all: Vec<Self> = (0..set().syntaxes().len()).map(Self).filter(|l| !l.reference().hidden).collect();
        all.sort_by_key(|l| l.name().to_lowercase());
        all.dedup_by_key(|l| l.name());
        all
    }

    /// What is written after ``` for this language: its name, or an extension if the name is no word.
    pub fn word(self) -> String {
        let name = self.name().to_lowercase();
        let usual = match name.as_str() {
            "c++" => Some("cpp"),
            "c#" => Some("csharp"),
            "javascript" => Some("js"),
            "typescript" => Some("ts"),
            "plain text" => Some("text"),
            _ => None,
        };
        if let Some(word) = usual {
            return word.into();
        }
        let extensions = self.reference().file_extensions.iter().map(|e| e.to_lowercase());
        let good = |word: &String| !word.contains(char::is_whitespace) && Self::by_word(word) == self;
        std::iter::once(name.clone()).chain(extensions).find(good).unwrap_or_else(|| name.replace(' ', "-"))
    }

    /// By what stands after ``` in Markdown: a name, an extension.
    pub fn by_word(word: &str) -> Self {
        let word = word.trim().to_lowercase();
        let other = match word.as_str() {
            "" | "text" | "txt" | "plain" | "plaintext" => return Self::plain(),
            "shell" | "sh" | "bash" | "console" | "zsh" => Some("Bourne Again Shell (bash)"),
            "powershell" | "pwsh" | "ps1" => Some("PowerShell"),
            "c#" | "csharp" => Some("C#"),
            "c++" | "cpp" => Some("C++"),
            "golang" => Some("Go"),
            "js" | "node" => Some("JavaScript"),
            "ts" => Some("TypeScript"),
            "docker" => Some("Dockerfile"),
            "make" => Some("Makefile"),
            _ => MORE.iter().find(|(words, _)| words.split(' ').any(|w| w == word)).map(|(_, name)| *name),
        };
        other
            .and_then(Self::named)
            .or_else(|| set().find_syntax_by_token(&word).and_then(Self::of))
            .unwrap_or_else(Self::plain)
    }

    /// By the name of a file, or by its first line when the name says nothing.
    pub fn of_file(path: Option<&Path>, first_line: &str) -> Self {
        let name = path.and_then(Path::file_name).map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let extension = path.and_then(Path::extension).map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let by_list = |list: &[(&str, &str)], word: &str| {
            let found = list.iter().find(|(words, _)| words.split(' ').any(|w| w == word));
            found.and_then(|(_, name)| Self::named(name))
        };
        let extension_of = |word: &str| set().find_syntax_by_extension(word).and_then(Self::of);
        if name.starts_with(".env") {
            return Self::named("DotENV").or_else(|| Self::named("INI")).unwrap_or_else(Self::plain);
        }
        by_list(NAMES, &name)
            .or_else(|| extension_of(&name))
            .or_else(|| by_list(MORE, &extension))
            .or_else(|| (!extension.is_empty()).then(|| extension_of(&extension)).flatten())
            .or_else(|| set().find_syntax_by_first_line(first_line).and_then(Self::of))
            .unwrap_or_else(Self::plain)
    }
}

impl fmt::Debug for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_in_the_lists_is_a_language() {
        for (_, name) in MORE.iter().chain(NAMES) {
            assert!(Language::named(name).is_some(), "{name}");
        }
    }

    #[test]
    fn files_are_known_by_name_extension_and_first_line() {
        let of = |path: &str, line: &str| Language::of_file(Some(Path::new(path)), line).name();
        assert_eq!(of("a/README.md", ""), "Markdown");
        assert_eq!(of("Cargo.lock", ""), "TOML");
        assert_eq!(of("Makefile", ""), "Makefile");
        assert_eq!(of("app.csproj", ""), "XML");
        assert_eq!(of("settings.INI", ""), "INI");
        assert_eq!(of("run", "#!/usr/bin/env python3"), "Python");
        assert_eq!(of("deploy.ps1", ""), "PowerShell");
        assert_eq!(of("notes.txt", ""), "Plain text");
        assert_eq!(of("strange.qqq", ""), "Plain text");
    }

    #[test]
    fn a_language_is_found_by_the_word_it_is_written_with() {
        for name in ["rust", "python", "js", "ts", "cpp", "csharp", "html", "css", "json", "yaml", "sql", "toml"] {
            assert_eq!(Language::by_word(name).word(), name);
        }
        let lost: Vec<_> = Language::all().into_iter().filter(|l| Language::by_word(&l.word()) != *l).collect();
        assert!(lost.len() < 12, "{lost:?}");
    }

    #[test]
    fn there_are_many() {
        assert!(Language::all().len() > 150, "{}", Language::all().len());
    }
}
