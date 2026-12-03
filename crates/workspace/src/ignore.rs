//! The rules that keep files out of the project.
//!
//! Two kinds of thing are kept out: the directories that hold build products,
//! which are never what a person is looking for, and the files that the
//! project's `.gitignore` files say are not part of the project. Both the
//! search and the quick open walk the project, so both ask here instead of
//! each keeping a copy of the rules.
//!
//! The rules are read as a person reads them: the patterns of a `.gitignore`
//! are relative to the directory the file is in, a later line beats an earlier
//! one, and a line that starts with `!` puts a thing back.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

/// One line of a `.gitignore`.
#[derive(Clone, Debug)]
struct IgnoreRule {
    /// The directory the `.gitignore` is in: its patterns are relative to it.
    directory: PathBuf,
    pattern: regex::Regex,
    /// Whether the line is `name/`, which only matches directories.
    directory_only: bool,
    /// Whether the line keeps a thing out, or puts it back (`!`).
    ignored: bool,
}

/// The `.gitignore` rules that are in force below one directory.
///
/// A copy of the rules is carried down the walk: a directory's `.gitignore`
/// adds to the ones above it and does not change them for its siblings.
#[derive(Clone, Debug, Default)]
pub struct IgnoreRules {
    rules: Vec<IgnoreRule>,
}

impl IgnoreRules {
    /// Rules with nothing in them.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the rules of the `.gitignore` in `directory`, if it has one.
    pub fn read(&mut self, directory: &Path) {
        let Ok(text) = fs::read_to_string(directory.join(".gitignore")) else {
            return;
        };
        for line in text.lines().map(str::trim_end) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (pattern, ignored) = match line.strip_prefix('!') {
                Some(pattern) => (pattern, false),
                None => (line, true),
            };
            let directory_only = pattern.ends_with('/');
            let pattern = pattern.trim_end_matches('/');
            let anywhere = !pattern.contains('/');
            let pattern = pattern.trim_start_matches('/');
            if pattern.is_empty() {
                continue;
            }
            self.rules.push(IgnoreRule {
                directory: directory.to_path_buf(),
                pattern: glob_pattern(pattern, anywhere),
                directory_only,
                ignored,
            });
        }
    }

    /// Whether that path is kept out.
    ///
    /// The last rule that matches wins, the way git reads a file: a `!` after
    /// a pattern puts the thing back.
    pub fn is_ignored(&self, path: &Path, directory: bool) -> bool {
        self.rules
            .iter()
            .rev()
            .find(|rule| {
                (!rule.directory_only || directory)
                    && path.strip_prefix(&rule.directory).is_ok_and(|relative| {
                        rule.pattern
                            .is_match(&relative.to_string_lossy().replace('\\', "/"))
                    })
            })
            .is_some_and(|rule| rule.ignored)
    }
}

/// The paths that git says are ignored, relative to `root`.
///
/// `git ls-files` knows more than the `.gitignore` files in the project: the
/// person's global ignores and the excludes in `.git/info/exclude` count too.
/// A directory whose contents are all ignored is written as `name/` rather
/// than as every file it holds: listing the files of `target` would take
/// seconds, and the walk only needs to know not to go in.
///
/// The answer is `None` when there is no git repository, or when git cannot be
/// asked: the caller then walks the project with the `.gitignore` files alone.
pub fn ignored_by_git(root: &Path) -> Option<HashSet<String>> {
    if !root.join(".git").exists() {
        return None;
    }
    let mut git = std::process::Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        git.creation_flags(0x0800_0000);
    }
    match git
        .current_dir(root)
        .args([
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
        ])
        .output()
    {
        Ok(output) if output.status.success() => Some(
            String::from_utf8_lossy(&output.stdout)
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(str::to_owned)
                .collect(),
        ),
        _ => None,
    }
}

/// A glob from a `.gitignore`, as a regular expression.
///
/// `anywhere` is for a pattern with no `/` in it: such a pattern matches a
/// name at any depth, the way git reads it.
pub(crate) fn glob_pattern(pattern: &str, anywhere: bool) -> regex::Regex {
    let mut expression = String::from(if anywhere { "^(?:.*/)?" } else { "^" });
    let mut chars = pattern.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(literal) = chars.next() {
                    expression.push_str(&regex::escape(&literal.to_string()));
                }
            }
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                if chars.peek() == Some(&'/') {
                    chars.next();
                    expression.push_str("(?:.*/)?");
                } else {
                    expression.push_str(".*");
                }
            }
            '*' => expression.push_str("[^/]*"),
            '?' => expression.push_str("[^/]"),
            literal => expression.push_str(&regex::escape(&literal.to_string())),
        }
    }
    expression.push('$');
    regex::Regex::new(&expression).expect("escaped glob")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch directory of this test file.
    fn scratch(name: &str) -> PathBuf {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-scratch")
            .join(name);
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).expect("the scratch directory can be created");
        directory
    }

    #[test]
    fn a_pattern_keeps_the_files_it_names_out() {
        let root = scratch("ignore-pattern");
        fs::write(root.join(".gitignore"), "*.log\nbuild/\n").unwrap();
        let mut rules = IgnoreRules::new();
        rules.read(&root);

        assert!(rules.is_ignored(&root.join("app.log"), false));
        assert!(rules.is_ignored(&root.join("build"), true));
        assert!(
            !rules.is_ignored(&root.join("build"), false),
            "the line names directories"
        );
        assert!(!rules.is_ignored(&root.join("main.rs"), false));
    }

    #[test]
    fn a_later_line_puts_a_file_back() {
        let root = scratch("ignore-negation");
        fs::write(root.join(".gitignore"), "*.log\n!keep.log\n").unwrap();
        let mut rules = IgnoreRules::new();
        rules.read(&root);

        assert!(rules.is_ignored(&root.join("app.log"), false));
        assert!(!rules.is_ignored(&root.join("keep.log"), false));
    }

    #[test]
    fn the_rules_of_a_directory_do_not_reach_its_siblings() {
        let root = scratch("ignore-nested");
        let first = root.join("first");
        let second = root.join("second");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        fs::write(first.join(".gitignore"), "notes.txt\n").unwrap();

        let mut rules = IgnoreRules::new();
        rules.read(&first);
        assert!(rules.is_ignored(&first.join("notes.txt"), false));
        assert!(!rules.is_ignored(&second.join("notes.txt"), false));
    }

    #[test]
    fn a_name_pattern_matches_at_any_depth() {
        let root = scratch("ignore-any-depth");
        fs::write(root.join(".gitignore"), "target\n").unwrap();
        let mut rules = IgnoreRules::new();
        rules.read(&root);

        assert!(rules.is_ignored(&root.join("crates/app/target"), true));
        assert!(!rules.is_ignored(&root.join("crates/app/target.rs"), false));
    }
}
