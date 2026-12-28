#[derive(Clone, Debug, PartialEq)]
pub struct Language {
    pub id: String,
    pub name: String,
    pub ext: String,
    /// Команда сборки; пустая строка, если сборка не нужна.
    pub build: String,
    pub run: String,
    /// Запускается каталог проекта, а не один файл.
    pub project: bool,
}

const PYTHON: &str = if cfg!(windows) {
    "python {file}"
} else {
    "python3 {file}"
};

const BUILTIN: &[(&str, &str, &str, &str, &str, bool)] = &[
    ("python", "Python", "py", "", PYTHON, false),
    ("java", "Java", "java", "", "java {file}", false),
    ("javascript", "JavaScript", "js", "", "node {file}", false),
    ("typescript", "TypeScript", "ts", "", "tsx {file}", false),
    ("c", "C", "c", "gcc {file} -o {out} -lm", "{out}", false),
    ("csharp", "C#", "cs", "", "dotnet run {file}", false),
    (
        "cpp",
        "C++",
        "cpp",
        "g++ -std=c++20 {file} -o {out}",
        "{out}",
        false,
    ),
    ("go", "Go", "go", "", "go run {file}", false),
    ("bash", "Bash", "sh", "", "bash {name}", false),
    (
        "rust",
        "Rust",
        "rs",
        "rustc --edition 2021 {file} -o {out}",
        "{out}",
        false,
    ),
    (
        "dotnet",
        "Проект .NET",
        "csproj",
        "",
        "dotnet run --project {dir}",
        true,
    ),
    ("zig", "Zig", "zig", "", "zig run {file}", false),
    ("swift", "Swift", "swift", "", "swift {file}", false),
    (
        "kotlin",
        "Kotlin",
        "kt",
        "kotlinc {file} -include-runtime -d {out}.jar",
        "java -jar {out}.jar",
        false,
    ),
    ("dart", "Dart", "dart", "", "dart run {file}", false),
    ("flutter", "Проект Flutter", "yaml", "", "flutter run", true),
    ("elixir", "Elixir", "exs", "", "elixir {file}", false),
];

pub fn builtin() -> Vec<Language> {
    BUILTIN
        .iter()
        .map(|&(id, name, ext, build, run, project)| Language {
            id: id.into(),
            name: name.into(),
            ext: ext.into(),
            build: build.into(),
            run: run.into(),
            project,
        })
        .collect()
}

/// Строка своего языка: `id|название|расширение|сборка|запуск`.
pub fn parse_custom(line: &str) -> Option<Language> {
    let p: Vec<&str> = line.split('|').map(str::trim).collect();
    let [id, name, ext, build, run] = p[..] else {
        return None;
    };
    let safe = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    if !safe(id) || !safe(ext) || name.is_empty() || run.is_empty() {
        return None;
    }
    Some(Language {
        id: id.into(),
        name: name.into(),
        ext: ext.into(),
        build: build.into(),
        run: run.into(),
        project: false,
    })
}

/// Встроенные языки и свои; свой язык с тем же id заменяет встроенный.
pub fn all(custom: &str) -> Vec<Language> {
    let mut list = builtin();
    for lang in custom.lines().filter_map(parse_custom) {
        match list.iter_mut().find(|l| l.id == lang.id) {
            Some(old) => *old = lang,
            None => list.push(lang),
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_required_languages() {
        let ids: Vec<String> = builtin().into_iter().map(|l| l.id).collect();
        for id in [
            "python",
            "java",
            "javascript",
            "typescript",
            "c",
            "csharp",
            "cpp",
            "go",
            "bash",
            "rust",
            "dotnet",
            "zig",
            "swift",
            "kotlin",
            "dart",
            "flutter",
            "elixir",
        ] {
            assert!(ids.iter().any(|i| i == id), "{id}");
        }
    }

    #[test]
    fn custom_language_is_added_and_bad_line_skipped() {
        let list = all("lua|Lua|lua||lua {file}\nbroken|line");
        assert_eq!(list.len(), builtin().len() + 1);
    }
}
