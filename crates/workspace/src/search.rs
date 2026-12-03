//! Finding text in the files of a project.
//!
//! The search walks the project itself: it does not ask the language server,
//! because the server only knows the files that are open, and the editor has
//! to find text in every file of the project.
//!
//! Two rules decide what is searched:
//!
//! * The directories that hold build products are not walked into: `target`,
//!   `node_modules`, `dist` and the like. They hold thousands of files that
//!   nobody is looking for.
//! * The files that are not text are not read: a picture, an archive or a
//!   database holds bytes, and the text in them is not the text of the
//!   project.
//!
//! The hidden files *are* searched: the workflows of `.github` are part of
//! the project, and a search that missed them would miss a lot.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use crate::{
    ignore::{self, IgnoreRules},
    tree,
};

/// The biggest file that is read, in bytes.
///
/// A file that is bigger than this is nearly always a picture, an archive or
/// a database. None of those hold the text a person is looking for.
pub const MAX_FILE_SIZE: u64 = 2 * 1024 * 1024;

/// The most places that are collected.
///
/// A search that finds a million places is not a result a person can use,
/// and the list of them would cost more memory than the search itself.
pub const MAX_HITS: usize = 1000;

/// How much of a file is looked at to tell whether it holds text.
const BINARY_SNIFF_BYTES: usize = 8000;

/// One place where the text was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    /// The file the place is in.
    pub path: PathBuf,
    /// The line the place is on, counted from one.
    pub line: usize,
    /// The text of the line, without its line break.
    pub text: String,
}

/// How a search is done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchOptions {
    pub regex: bool,
    pub path_filter: String,
    /// Whether the case of the letters counts.
    pub case_sensitive: bool,
    /// Whether the text has to be a whole word.
    ///
    /// The text is a whole word when the letters around it are not part of
    /// a word: `cat` is a word in `the cat sat` and in `cat`, but not in
    /// `catalog`.
    pub whole_word: bool,
    /// The most places that are collected.
    pub max_hits: usize,
}

impl Default for SearchOptions {
    fn default() -> Self {
        SearchOptions {
            regex: false,
            path_filter: String::new(),
            case_sensitive: false,
            whole_word: false,
            max_hits: MAX_HITS,
        }
    }
}

/// What a search found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResults {
    pub error: Option<String>,
    /// The places the text was found.
    pub hits: Vec<SearchHit>,
    /// How many files were read.
    pub files: usize,
    /// Whether the search stopped because there were too many places.
    pub truncated: bool,
}

/// Searches for `needle` in the files of the project rooted at `root`.
///
/// The places are in the order of the files, and the lines are in the order
/// they are in the file. A directory that cannot be read is skipped: one
/// unreadable folder does not stop the whole search.
pub fn search(root: &Path, needle: &str, options: SearchOptions) -> SearchResults {
    search_in(&[root.to_path_buf()], needle, options)
}

/// Searches for `needle` in the files of several roots.
///
/// A workspace can name more than one folder, and a search in it has to look
/// in all of them. The places of every root are put together, a file that is
/// in two roots is counted once, and the most places are collected in all.
pub fn search_in(roots: &[PathBuf], needle: &str, options: SearchOptions) -> SearchResults {
    search_worktree(&Default::default(), roots, needle, options)
}

pub fn search_worktree(
    worktree: &crate::worktree::Worktree,
    roots: &[PathBuf],
    needle: &str,
    options: SearchOptions,
) -> SearchResults {
    let mut results = SearchResults::default();
    if needle.is_empty() {
        return results;
    }
    let mut seen: HashSet<(PathBuf, usize)> = HashSet::new();
    for root in roots {
        // The places of the roots before this one count towards the most that
        // are collected: the limit is for the whole search, not for a root.
        let left = options.max_hits.saturating_sub(results.hits.len());
        if left == 0 {
            results.truncated = true;
            break;
        }
        let one = walk(
            worktree,
            root,
            needle,
            SearchOptions {
                max_hits: left,
                ..options.clone()
            },
        );
        if one.truncated {
            results.truncated = true;
        }
        results.files += one.files;
        if results.error.is_none() {
            results.error = one.error;
        }
        for hit in one.hits {
            // A place that is in two roots is one place: it is found once. The
            // line is part of the place: the same file holds the text on
            // several lines, and each of them is a place of its own.
            if seen.insert((hit.path.clone(), hit.line)) {
                results.hits.push(hit);
            }
        }
    }
    // The places are sorted by the file they are in: a list in the order the
    // disk gave the files is not a list a person can read.
    results
        .hits
        .sort_by(|left, right| left.path.cmp(&right.path).then(left.line.cmp(&right.line)));
    results
}

/// Walks the project and collects the places the text is in.
fn walk(
    worktree: &crate::worktree::Worktree,
    root: &Path,
    needle: &str,
    options: SearchOptions,
) -> SearchResults {
    let mut results = SearchResults::default();
    if needle.is_empty() {
        return results;
    }
    let matcher = Matcher::new(needle, options.case_sensitive, options.whole_word);
    let regex = if options.regex {
        match regex::RegexBuilder::new(needle)
            .case_insensitive(!options.case_sensitive)
            .build()
        {
            Ok(regex) => Some(regex),
            Err(error) => {
                results.error = Some(error.to_string());
                return results;
            }
        }
    } else {
        None
    };
    let paths = options.path_filter.replace('\\', "/");
    let (exclude, include): (Vec<_>, Vec<_>) = paths
        .split(',')
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty())
        .partition(|pattern| pattern.starts_with('!'));
    let include: Vec<_> = include.into_iter().map(path_pattern).collect();
    let exclude: Vec<_> = exclude
        .into_iter()
        .filter_map(|pattern| {
            let pattern = pattern.trim_start_matches('!').trim();
            (!pattern.is_empty()).then(|| path_pattern(pattern))
        })
        .collect();
    let git_ignored = ignore::ignored_by_git(root);
    let ignored = tree::ignored_directories();

    let mut directories = vec![(root.to_path_buf(), IgnoreRules::new())];
    while let Some((directory, mut rules)) = directories.pop() {
        if git_ignored.is_none() {
            rules.read(&directory);
        }
        let Ok(entries) = worktree.entries(&directory) else {
            continue;
        };
        for entry in entries.iter() {
            let path = entry.path.clone();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.is_symlink() {
                continue;
            }
            if git_ignored.is_none() && rules.is_ignored(&path, metadata.is_dir()) {
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if metadata.is_dir() {
                // A directory whose contents are all ignored is written as
                // `name/`: the walk does not go in, rather than learning that
                // every file in it is ignored one at a time.
                let ignored_directory = format!("{relative}/");
                if git_ignored
                    .as_ref()
                    .is_some_and(|set| set.contains(&ignored_directory))
                {
                    continue;
                }
                if !tree::is_ignored_directory(&name, &ignored) {
                    directories.push((path, rules.clone()));
                }
                continue;
            }
            if !metadata.is_file() || metadata.len() > MAX_FILE_SIZE {
                continue;
            }
            if git_ignored
                .as_ref()
                .is_some_and(|set| set.contains(relative.as_str()))
                || (!include.is_empty()
                    && !include.iter().any(|pattern| pattern.is_match(&relative)))
                || exclude.iter().any(|pattern| pattern.is_match(&relative))
            {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            if holds_no_text(&bytes) {
                continue;
            }
            let Ok(text) = String::from_utf8(bytes) else {
                // Not UTF-8: not the text of the project.
                continue;
            };
            results.files += 1;
            for (index, line) in text.lines().enumerate() {
                let found = match &regex {
                    Some(regex) => regex.find_iter(line).any(|hit| {
                        !options.whole_word || is_whole_word(line, hit.start(), hit.end())
                    }),
                    None => matcher.finds(line),
                };
                if !found {
                    continue;
                }
                results.hits.push(SearchHit {
                    path: path.clone(),
                    line: index + 1,
                    text: line.to_owned(),
                });
                if results.hits.len() >= options.max_hits {
                    results.truncated = true;
                    return results;
                }
            }
        }
    }
    results
}

/// The text that is looked for, and the way it is compared.
struct Matcher {
    /// The text as it was written.
    needle: String,
    /// The text in lower case, for the search that does not count the case.
    lower: String,
    /// Whether the case of the letters counts.
    case_sensitive: bool,
    /// Whether the text has to be a whole word.
    whole_word: bool,
}

impl Matcher {
    /// Makes a matcher for the given text.
    fn new(needle: &str, case_sensitive: bool, whole_word: bool) -> Self {
        Matcher {
            needle: needle.to_owned(),
            lower: needle.to_lowercase(),
            case_sensitive,
            whole_word,
        }
    }

    /// Whether the line holds the text.
    fn finds(&self, line: &str) -> bool {
        if self.case_sensitive {
            self.holds_the_text(line, &self.needle)
        } else {
            // The line is folded before it is looked at: the text that is
            // searched for is the folded one, and the whole word is judged
            // in it too.
            let folded = line.to_lowercase();
            self.holds_the_text(&folded, &self.lower)
        }
    }

    /// Whether the text holds the needle as a whole word.
    fn holds_the_text(&self, line: &str, needle: &str) -> bool {
        if !self.whole_word {
            return line.contains(needle);
        }
        let mut from = 0;
        while let Some(index) = line[from..].find(needle) {
            let start = from + index;
            let end = start + needle.len();
            if is_whole_word(line, start, end) {
                return true;
            }
            // The matches do not overlap: the next one starts where this
            // one ended.
            from = end;
        }
        false
    }
}

/// Whether the character is part of a word.
///
/// A word is a run of letters, digits and underscores. Everything else — a
/// space, a dot, a bracket — stands between two words.
fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Whether the text between `start` and `end` is a whole word.
///
/// It is a whole word when the characters around it are not part of a word:
/// `cat` is a word in `the cat sat` and in `cat`, but not in `catalog`.
fn is_whole_word(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].chars().next_back();
    let after = text[end..].chars().next();
    !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
}

/// The places of the text in a text, as byte ranges.
///
/// The rules are the ones of the search: the case of the letters does not
/// count unless it is asked for, and the text has to be a whole word when
/// that is asked for.
///
/// A text whose lower case is not the same length as the text itself has no
/// places: the places in the lower case would not be the places in the text,
/// and a change in the wrong place is worse than no change at all. That is
/// what the `None` says.
fn path_pattern(pattern: &str) -> regex::Regex {
    if !pattern.contains(['*', '?']) {
        return regex::Regex::new(&regex::escape(pattern)).expect("escaped path");
    }
    ignore::glob_pattern(pattern, true)
}

pub fn replacement_edits(
    text: &str,
    needle: &str,
    replacement: &str,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
) -> Result<Vec<(std::ops::Range<usize>, String)>, String> {
    if !regex {
        return places_of(text, needle, case_sensitive, whole_word)
            .map(|places| {
                places
                    .into_iter()
                    .map(|(start, end)| (start..end, replacement.to_owned()))
                    .collect()
            })
            .ok_or_else(|| "大小写转换后的位置无法安全映射".to_owned());
    }
    let regex = regex::RegexBuilder::new(needle)
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|error| error.to_string())?;
    let mut edits = Vec::new();
    let mut start = 0;
    for raw_line in text.split_inclusive('\n') {
        let line = raw_line.trim_end_matches(['\r', '\n']);
        for captures in regex.captures_iter(line) {
            let matched = captures.get(0).expect("entire match");
            if whole_word && !is_whole_word(line, matched.start(), matched.end()) {
                continue;
            }
            let mut content = String::new();
            captures.expand(replacement, &mut content);
            edits.push((start + matched.start()..start + matched.end(), content));
            if edits.len() > 20_000 {
                return Err("单个文件的替换超过 20,000 处，请缩小搜索范围".to_owned());
            }
        }
        start += raw_line.len();
    }
    Ok(edits)
}

/// The places of `needle` in `text`, as byte ranges.
///
/// The case of the letters does not count unless `case_sensitive` says so, and
/// the text has to be a whole word when that is asked for.
///
/// A case insensitive search runs over a folded copy of the text, so every
/// place it finds has to be carried back to the text it came from. The fold is
/// not always the same length as what it folds: `İ` becomes two characters and
/// `ẞ` becomes one, and the two can cancel each other out, which is why the
/// total length is not a safe test. The fold therefore records where every
/// character of the folded text starts, and a match that begins or ends inside
/// a character is dropped: a place that cannot be named in the text is not a
/// place, and a change at the wrong byte is worse than no change.
pub fn places_of(
    text: &str,
    needle: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> Option<Vec<(usize, usize)>> {
    if needle.is_empty() {
        return Some(Vec::new());
    }
    if case_sensitive {
        let places = text
            .match_indices(needle)
            .map(|(index, _)| (index, index + needle.len()))
            .collect();
        return Some(keep_the_whole_words(text, places, whole_word));
    }

    let (folded, origins) = fold_with_origins(text);
    let folded_needle: String = needle.chars().flat_map(char::to_lowercase).collect();
    if folded_needle.is_empty() {
        return Some(Vec::new());
    }
    let mut places = Vec::new();
    for (start, _) in folded.match_indices(&folded_needle) {
        let end = start + folded_needle.len();
        let (Some(start), Some(end)) = (
            origin_of(&origins, text.len(), &folded, start),
            origin_of(&origins, text.len(), &folded, end),
        ) else {
            continue;
        };
        places.push((start, end));
    }
    Some(keep_the_whole_words(text, places, whole_word))
}

/// Folds `text` to lower case and records where each folded character starts.
///
/// The pairs are `(folded byte offset, byte offset in `text`)`, in ascending
/// order of the folded offset.
fn fold_with_origins(text: &str) -> (String, Vec<(usize, usize)>) {
    let mut folded = String::with_capacity(text.len());
    let mut origins = Vec::with_capacity(text.chars().count());
    for (origin, character) in text.char_indices() {
        origins.push((folded.len(), origin));
        folded.extend(character.to_lowercase());
    }
    (folded, origins)
}

/// The byte offset in the original text of a byte offset in the folded one.
///
/// Returns `None` when the offset falls inside a character whose lower case is
/// not the same length as the character: no character of the original text
/// starts there.
fn origin_of(
    origins: &[(usize, usize)],
    original_len: usize,
    folded: &str,
    offset: usize,
) -> Option<usize> {
    if offset == folded.len() {
        return Some(original_len);
    }
    origins
        .binary_search_by_key(&offset, |(folded_at, _)| *folded_at)
        .ok()
        .map(|index| origins[index].1)
}

/// Keeps the places that are whole words.
///
/// The places are judged in the text they were found in: that text is the
/// folded one when the case does not count, and the fold does not change
/// whether a letter is part of a word.
fn keep_the_whole_words(
    text: &str,
    places: Vec<(usize, usize)>,
    whole_word: bool,
) -> Vec<(usize, usize)> {
    if !whole_word {
        return places;
    }
    places
        .into_iter()
        .filter(|(start, end)| is_whole_word(text, *start, *end))
        .collect()
}

/// Whether the bytes are a file of pictures and other things that are not text.
///
/// A zero byte is what tells a text file from a picture: a text file has
/// none in its first few kilobytes.
fn holds_no_text(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(BINARY_SNIFF_BYTES)];
    head.contains(&0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn include_exclude_and_ignore_rules_limit_workspace_results() {
        let root = scratch("include-exclude-ignore");
        write_file(&root.join(".gitignore"), "ignored/\n*.log\n!keep.log\n");
        write_file(&root.join("src").join("main.rs"), "needle");
        write_file(&root.join("src").join("other_test.rs"), "needle");
        write_file(&root.join("ignored").join("hidden.rs"), "needle");
        write_file(&root.join("miss.log"), "needle");
        write_file(&root.join("keep.log"), "needle");
        let results = search(
            &root,
            "needle",
            SearchOptions {
                path_filter: "**/*.rs,**/*.log,!**/*_test.rs".to_owned(),
                ..SearchOptions::default()
            },
        );
        assert_eq!(results.hits.len(), 2);
        assert!(results.hits.iter().any(|hit| hit.path.ends_with("main.rs")));
        assert!(
            results
                .hits
                .iter()
                .any(|hit| hit.path.ends_with("keep.log"))
        );
    }

    /// A directory of scratch files, empty and unique per check.
    fn scratch(name: &str) -> PathBuf {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-scratch")
            .join(name);
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).expect("the scratch directory can be created");
        directory
    }

    /// Writes a file, making the directories above it.
    fn write_file(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("the scratch directory can be created");
        }
        fs::write(path, text).expect("the scratch file can be written");
    }

    #[test]
    fn search_reports_an_invalid_regex_before_reading_files() {
        let root = scratch("search-invalid-regex");
        write_file(&root.join("notes.txt"), "[\n");
        let results = search(
            &root,
            "[",
            SearchOptions {
                regex: true,
                ..SearchOptions::default()
            },
        );
        assert!(results.error.is_some());
        assert!(results.hits.is_empty());
        assert_eq!(results.files, 0);
    }

    #[test]
    fn the_text_is_found_in_the_files_of_the_project() {
        let root = scratch("search-finds-the-text");
        write_file(
            &root.join("notes.txt"),
            "the first line\nthe needle is here\n",
        );
        write_file(&root.join("src").join("main.rs"), "fn main() {}\n");

        let results = search(&root, "needle", SearchOptions::default());

        assert_eq!(results.hits.len(), 1);
        assert_eq!(results.hits[0].path, root.join("notes.txt"));
        assert_eq!(results.hits[0].line, 2);
        assert_eq!(results.hits[0].text, "the needle is here");
        assert_eq!(results.files, 2, "both files are read");
        assert!(!results.truncated);
    }

    #[test]
    fn the_places_are_in_the_order_of_the_files() {
        let root = scratch("search-sorts-the-places");
        write_file(&root.join("b.txt"), "the needle is here\n");
        write_file(&root.join("a.txt"), "the needle is here\n");

        let results = search(&root, "needle", SearchOptions::default());

        assert_eq!(results.hits.len(), 2);
        assert_eq!(results.hits[0].path, root.join("a.txt"));
        assert_eq!(results.hits[1].path, root.join("b.txt"));
    }

    #[test]
    fn the_line_of_a_place_is_counted_from_one() {
        let root = scratch("search-counts-the-lines");
        write_file(&root.join("a.txt"), "one\ntwo\nthree\n");

        let results = search(&root, "three", SearchOptions::default());

        assert_eq!(results.hits.len(), 1);
        assert_eq!(results.hits[0].line, 3);
    }

    #[test]
    fn the_text_is_found_in_every_root() {
        let first = scratch("search-in-first-root");
        let second = scratch("search-in-second-root");
        write_file(&first.join("a.txt"), "the needle is here\n");
        write_file(&second.join("b.txt"), "the needle is there too\n");

        let results = search_in(
            &[first.clone(), second.clone()],
            "needle",
            SearchOptions::default(),
        );

        assert_eq!(results.hits.len(), 2, "both roots are searched");
        assert!(
            results
                .hits
                .iter()
                .any(|hit| hit.path == first.join("a.txt"))
        );
        assert!(
            results
                .hits
                .iter()
                .any(|hit| hit.path == second.join("b.txt"))
        );
        assert_eq!(results.files, 2, "both files are read");
    }

    #[test]
    fn a_file_that_is_in_two_roots_is_found_once() {
        let outer = scratch("search-roots-overlap");
        let inner = outer.join("inner");
        fs::create_dir_all(&inner).unwrap();
        write_file(&inner.join("a.txt"), "the needle is here\n");

        let results = search_in(
            &[outer.clone(), inner.clone()],
            "needle",
            SearchOptions::default(),
        );

        assert_eq!(results.hits.len(), 1, "the file is found once");
        assert_eq!(results.hits[0].path, inner.join("a.txt"));
    }

    #[test]
    fn the_most_places_are_collected_in_all_the_roots() {
        let first = scratch("search-limit-first-root");
        let second = scratch("search-limit-second-root");
        write_file(&first.join("a.txt"), "needle one\nneedle two\n");
        write_file(&second.join("b.txt"), "needle three\nneedle four\n");

        let results = search_in(
            &[first, second],
            "needle",
            SearchOptions {
                max_hits: 3,
                ..SearchOptions::default()
            },
        );

        assert_eq!(results.hits.len(), 3, "the limit is for the whole search");
        assert!(results.truncated, "the search says that it stopped early");
    }

    #[test]
    fn a_root_that_is_not_there_is_skipped() {
        let root = scratch("search-in-missing-root");
        write_file(&root.join("a.txt"), "the needle is here\n");
        let missing = root.join("nowhere");

        let results = search_in(&[missing, root.clone()], "needle", SearchOptions::default());

        assert_eq!(results.hits.len(), 1, "the other root is still searched");
        assert_eq!(results.hits[0].path, root.join("a.txt"));
    }

    #[test]
    fn every_place_in_a_line_is_reported() {
        let root = scratch("search-reports-every-place");
        write_file(&root.join("a.txt"), "needle and needle again\n");

        let results = search(&root, "needle", SearchOptions::default());

        assert_eq!(results.hits.len(), 1, "a line is one place");
        assert_eq!(results.hits[0].text, "needle and needle again");
    }

    #[test]
    fn the_case_of_the_letters_does_not_count_by_default() {
        let root = scratch("search-ignores-the-case");
        write_file(&root.join("a.txt"), "The Needle is here\n");

        let results = search(&root, "needle", SearchOptions::default());

        assert_eq!(results.hits.len(), 1);
    }

    #[test]
    fn the_case_of_the_letters_counts_when_it_is_asked_for() {
        let root = scratch("search-counts-the-case");
        write_file(&root.join("a.txt"), "The Needle is here\n");

        let results = search(
            &root,
            "needle",
            SearchOptions {
                case_sensitive: true,
                ..SearchOptions::default()
            },
        );

        assert!(results.hits.is_empty(), "got {:?}", results.hits);
    }

    #[test]
    fn the_directories_of_build_products_are_not_searched() {
        let root = scratch("search-skips-the-build-products");
        write_file(&root.join("a.txt"), "the needle is here\n");
        write_file(&root.join("target").join("b.txt"), "the needle is here\n");
        write_file(
            &root.join("node_modules").join("c.txt"),
            "the needle is here\n",
        );

        let results = search(&root, "needle", SearchOptions::default());

        assert_eq!(results.hits.len(), 1, "got {:?}", results.hits);
        assert_eq!(results.hits[0].path, root.join("a.txt"));
    }

    #[test]
    fn the_repository_bookkeeping_is_not_searched() {
        let root = scratch("search-skips-the-git-directory");
        write_file(&root.join("a.txt"), "the needle is here\n");
        write_file(&root.join(".git").join("config"), "the needle is here\n");
        write_file(
            &root.join(".git").join("logs").join("HEAD"),
            "the needle is here\n",
        );

        let results = search(&root, "needle", SearchOptions::default());

        assert_eq!(results.hits.len(), 1, "got {:?}", results.hits);
        assert_eq!(results.hits[0].path, root.join("a.txt"));
    }

    #[test]
    fn the_hidden_files_are_searched() {
        let root = scratch("search-searches-the-hidden-files");
        write_file(&root.join(".github").join("ci.yml"), "the needle is here\n");

        let results = search(&root, "needle", SearchOptions::default());

        assert_eq!(results.hits.len(), 1, "got {:?}", results.hits);
    }

    #[test]
    fn a_file_that_is_not_text_is_not_read() {
        let root = scratch("search-skips-the-files-that-are-not-text");
        fs::write(
            root.join("a.bin"),
            [0x6E, 0x65, 0x65, 0x64, 0x6C, 0x65, 0x00],
        )
        .unwrap();
        write_file(&root.join("b.txt"), "the needle is here\n");

        let results = search(&root, "needle", SearchOptions::default());

        assert_eq!(results.hits.len(), 1, "got {:?}", results.hits);
        assert_eq!(results.hits[0].path, root.join("b.txt"));
        assert_eq!(results.files, 1, "only the text file is read");
    }

    #[test]
    fn a_file_that_is_not_utf8_is_not_read() {
        let root = scratch("search-skips-the-files-that-are-not-utf8");
        fs::write(root.join("a.txt"), [0xFF, 0xFE, 0x6E, 0x65, 0x65, 0x64]).unwrap();

        let results = search(&root, "needle", SearchOptions::default());

        assert!(results.hits.is_empty(), "got {:?}", results.hits);
        assert_eq!(results.files, 0);
    }

    #[test]
    fn there_is_nothing_when_the_text_is_not_there() {
        let root = scratch("search-finds-nothing");
        write_file(&root.join("a.txt"), "something else\n");

        let results = search(&root, "needle", SearchOptions::default());

        assert!(results.hits.is_empty());
        assert_eq!(results.files, 1, "the file is still read");
    }

    #[test]
    fn an_empty_text_is_not_looked_for() {
        let root = scratch("search-of-nothing");
        write_file(&root.join("a.txt"), "the needle is here\n");

        let results = search(&root, "", SearchOptions::default());

        assert!(results.hits.is_empty());
        assert_eq!(results.files, 0, "nothing is read");
    }

    #[test]
    fn the_number_of_places_is_capped() {
        let root = scratch("search-caps-the-places");
        let mut text = String::new();
        for _ in 0..10 {
            text.push_str("the needle is here\n");
        }
        write_file(&root.join("a.txt"), &text);

        let results = search(
            &root,
            "needle",
            SearchOptions {
                max_hits: 3,
                ..SearchOptions::default()
            },
        );

        assert_eq!(results.hits.len(), 3);
        assert!(results.truncated, "the search says that it stopped early");
    }

    #[test]
    fn the_places_of_the_text_are_its_own_places() {
        let text = "the needle is here and the needle is there";
        let places = places_of(text, "needle", true, false).expect("the text can be looked at");
        assert_eq!(places.len(), 2);
        assert_eq!(&text[places[0].0..places[0].1], "needle");
        assert_eq!(&text[places[1].0..places[1].1], "needle");
        // The second place is after the first one.
        assert!(places[1].0 > places[0].1);
    }

    #[test]
    fn the_case_of_the_letters_does_not_count_when_it_is_not_asked_for() {
        let text = "Needle and needle";
        let places = places_of(text, "needle", false, false).expect("the text can be looked at");
        assert_eq!(places.len(), 2);
        assert_eq!(&text[places[0].0..places[0].1], "Needle");
    }

    #[test]
    fn a_letter_whose_lower_case_is_longer_keeps_the_places_around_it() {
        // The lower case of this letter is longer than the letter itself, so
        // the offsets of the folded text are not the offsets of the text.
        let text = "\u{0130}needle";
        let places = places_of(text, "needle", false, false).expect("the text can be looked at");
        assert_eq!(places, vec![(2, 8)]);
        assert_eq!(&text[places[0].0..places[0].1], "needle");
        // The exact case never folds, so it is safe as it always was.
        assert!(places_of(text, "needle", true, false).is_some());
    }

    #[test]
    fn a_fold_that_grows_and_shrinks_by_the_same_amount_keeps_the_places() {
        // `İ` makes the folded text one byte longer and `ẞ` one byte shorter:
        // the two lengths are equal although no offset is. Equal lengths used
        // to be taken as proof that the offsets line up, and the place of the
        // word was then read from the wrong bytes.
        let text = "\u{0130}needle\u{1E9E}";
        assert_eq!(
            text.to_lowercase().len(),
            text.len(),
            "the lengths cancel each other out"
        );
        let places = places_of(text, "needle", false, false).expect("the text can be looked at");
        assert_eq!(places.len(), 1);
        assert_eq!(&text[places[0].0..places[0].1], "needle");
    }

    #[test]
    fn a_match_that_begins_inside_a_folded_character_is_dropped() {
        // `İ` folds to `i` and a combining dot. A search for `i` finds the
        // first half of a character that is not `i` at all, and there is no
        // byte of the text where that place begins.
        let text = "\u{0130}";
        let places = places_of(text, "i", false, false).expect("the text can be looked at");
        assert!(places.is_empty());
    }

    #[test]
    fn there_are_no_places_in_an_empty_text() {
        let places = places_of("anything", "", true, false).expect("the text can be looked at");
        assert!(places.is_empty());
    }

    #[test]
    fn the_text_has_to_be_a_whole_word_when_it_is_asked_for() {
        let text = "cat and catalog and cat.";
        let places = places_of(text, "cat", true, true).expect("the text can be looked at");
        assert_eq!(places.len(), 2);
        assert_eq!(&text[places[0].0..places[0].1], "cat");
        assert_eq!(&text[places[1].0..places[1].1], "cat");
        // The word inside "catalog" is not a whole word.
        assert!(!text[places[0].0..places[0].1].contains("catalog"));
    }

    #[test]
    fn a_letter_next_to_the_text_makes_it_not_a_whole_word() {
        let text = "cats";
        let places = places_of(text, "cat", true, true).expect("the text can be looked at");
        assert!(places.is_empty(), "got {places:?}");
        // Without the whole word rule it is found.
        let places = places_of(text, "cat", true, false).expect("the text can be looked at");
        assert_eq!(places.len(), 1);
    }

    #[test]
    fn the_whole_word_is_judged_in_the_folded_text() {
        let text = "Cat and catalog";
        let places = places_of(text, "cat", false, true).expect("the text can be looked at");
        assert_eq!(places.len(), 1);
        assert_eq!(&text[places[0].0..places[0].1], "Cat");
    }

    #[test]
    fn the_search_finds_the_text_as_a_whole_word_when_it_is_asked_for() {
        let root = scratch("search-finds-the-whole-word");
        write_file(&root.join("a.txt"), "the cat sat\nthe catalog is here\n");

        let results = search(&root, "cat", SearchOptions::default());
        assert_eq!(
            results.hits.len(),
            2,
            "without the rule both lines are found"
        );

        let results = search(
            &root,
            "cat",
            SearchOptions {
                whole_word: true,
                ..SearchOptions::default()
            },
        );
        assert_eq!(results.hits.len(), 1, "only the whole word is found");
        assert_eq!(results.hits[0].text, "the cat sat");
    }

    #[test]
    fn the_search_counts_the_case_when_it_is_asked_for() {
        let root = scratch("search-counts-the-case-in-the-words");
        write_file(&root.join("a.txt"), "the Cat sat\nthe cat sat\n");

        let results = search(
            &root,
            "cat",
            SearchOptions {
                case_sensitive: true,
                ..SearchOptions::default()
            },
        );

        assert_eq!(results.hits.len(), 1);
        assert_eq!(results.hits[0].text, "the cat sat");
    }
}
