//! The languages the editor speaks.
//!
//! The strings a person reads live in two files next to this one:
//! `i18n/zh-CN.json` and `i18n/en-US.json`. The keys are stable names, not
//! the sentences themselves, so that a sentence can change without every
//! place that uses it changing with it.
//!
//! A translation is finished when the string is built: the code that draws
//! the window asks for a key (`menu.file.open_settings`) and gets the
//! sentence of the language the editor is speaking. Nothing that is drawn
//! ever asks for a language of its own.
//!
//! Three rules hold everywhere:
//!
//! - A key that the current language does not have falls back to the same
//!   key in Chinese, and the fall is written down, so that the missing
//!   translations can be found.
//! - A key that no language has falls back to the key itself, so that the
//!   window always has something to show and never says nothing at all.
//! - A text with a variable in it names the variable: `{line}`, `{column}`.
//!   A variable that is not given stays as it is, so that a missing name is
//!   seen rather than swallowed.
//!
//! The two rules of the keys:
//!
//! - A key is a name and not a sentence: `search.no_results`,
//!   `status.cursor_position`. The key of a command is `command.` and the
//!   id of the command, which is the id the code asks for anyway
//!   (`command.editor.format`).
//! - A text that counts things has two forms: `search.match_count.one` and
//!   `search.match_count.other`. Chinese has one form only and always reads
//!   `other`; English reads `one` when there is one thing and `other` when
//!   there are more. `t_plural` is what picks the form.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// The texts of one language, by key.
type Table = BTreeMap<String, String>;

/// The Chinese texts, read once.
///
/// The file is embedded in the binary, so the editor carries its languages
/// with it and reads nothing from the disk at startup.
fn chinese() -> &'static Table {
    static TEXTS: OnceLock<Table> = OnceLock::new();
    TEXTS.get_or_init(|| {
        serde_json::from_str::<Table>(include_str!("i18n/zh-CN.json"))
            .expect("the Chinese texts are written right")
    })
}

/// The English texts, read once.
fn english() -> &'static Table {
    static TEXTS: OnceLock<Table> = OnceLock::new();
    TEXTS.get_or_init(|| {
        serde_json::from_str::<Table>(include_str!("i18n/en-US.json"))
            .expect("the English texts are written right")
    })
}

/// The language of the interface.
///
/// Only two languages are shipped: Chinese (simplified) and English. The
/// language is read once, at startup, and does not change while the editor
/// runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    /// Chinese, simplified: `zh-CN`.
    ZhCn,
    /// English: `en-US`.
    EnUs,
}

impl Locale {
    /// The name of the language as a setting writes it: `zh-CN`.
    pub fn code(self) -> &'static str {
        match self {
            Locale::ZhCn => "zh-CN",
            Locale::EnUs => "en-US",
        }
    }
}

/// Reads the language out of the way it is written.
///
/// The way it is written is the way a setting writes it: `zh-CN`, `en-US`.
/// The smaller writings are read too: `zh-cn`, `zh_CN`, `zh`, `en`. A
/// language of another country is read as the language it belongs to, so
/// that `zh-TW` is Chinese and `en-GB` is English.
///
/// A text that is not a language of the editor is **not** read: `None` is
/// said, and the caller decides what to do about it. The settings say
/// `en-US` when the field is missing, unknown or of the wrong kind.
pub fn parse_locale(text: &str) -> Option<Locale> {
    let normalized = text.trim().replace('_', "-").to_lowercase();
    let language = normalized.split('-').next().unwrap_or_default();
    match language {
        "zh" => Some(Locale::ZhCn),
        "en" => Some(Locale::EnUs),
        _ => None,
    }
}

/// The key of the title of a command.
///
/// The id of a command does not change when the language does, so the key of
/// the title of a command is the id with `command.` in front of it.
pub fn command_key(id: &str) -> String {
    format!("command.{id}")
}

/// The key of the category of the commands.
///
/// The registry knows a category by the name it has in the language of the
/// editor, and the texts know it by a name that does not change when the
/// language does: the key of 「编辑」 is `command.category.edit` in every
/// language.
pub fn category_key(category: &str) -> String {
    let slug = match category {
        "AI" => "ai",
        "编辑" => "edit",
        "导航" => "navigation",
        "调试" => "debug",
        "扩展" => "extension",
        "视图" => "view",
        "搜索" => "search",
        "文件" => "file",
        "源代码管理" => "source_control",
        "终端" => "terminal",
        other => return format!("command.category.{other}"),
    };
    format!("command.category.{slug}")
}

/// The sentences of the editor, in one language.
///
/// The translator holds the language of the interface and the two tables of
/// texts. It is made once, at startup, and handed to the code that draws
/// the window.
pub struct Translator {
    /// The language of the interface.
    locale: Locale,
    /// The texts of the language of the interface.
    current: &'static Table,
    /// The Chinese texts, the fallback of every language.
    fallback: &'static Table,
    /// The keys that had to fall back.
    missing: RefCell<BTreeSet<String>>,
    /// The list of the fallen keys, as it was asked for last.
    ///
    /// A list that was handed out must not become wrong when a new key
    /// falls back later, so the list that is handed out is a list of its
    /// own and is never changed afterwards.
    published: Cell<Option<&'static [String]>>,
    /// Whether more keys have fallen back than the list says.
    dirty: Cell<bool>,
}

impl Translator {
    /// A translator that speaks the given language.
    ///
    /// The texts are embedded in the binary and read once, so making a
    /// translator is cheap.
    pub fn new(locale: Locale) -> Self {
        Translator {
            locale,
            current: match locale {
                Locale::ZhCn => chinese(),
                Locale::EnUs => english(),
            },
            fallback: chinese(),
            missing: RefCell::new(BTreeSet::new()),
            published: Cell::new(None),
            dirty: Cell::new(false),
        }
    }

    /// The language of the interface.
    pub fn locale(&self) -> Locale {
        self.locale
    }

    /// The sentence of the key, in the language of the interface.
    ///
    /// A key the language of the interface does not have falls back to the
    /// same key in Chinese, and a key no language has falls back to the key
    /// itself. Both falls are written down, and the key itself is never
    /// empty: the window always has something to show.
    ///
    /// The sentence lives as long as the translator and the key, because a
    /// key that no language has is the key itself.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        if let Some(text) = self.current.get(key) {
            return text.as_str();
        }
        self.note_missing(key);
        match self.fallback.get(key) {
            Some(text) => text.as_str(),
            None => key,
        }
    }

    /// The sentence of the key, with the variables put in.
    ///
    /// A variable is named in braces: `{line}`. A variable that is given
    /// more than once is put in everywhere it is named. A variable that is
    /// given but not named is left out, and a variable that is named but
    /// not given stays as it is, so that a missing name is seen rather than
    /// swallowed.
    pub fn t_with(&self, key: &str, args: &[(&str, &str)]) -> String {
        let text = self.t(key);
        fill(text, args)
    }

    /// The sentence of the key, for a number of things.
    ///
    /// The key names the message and not the form: `search.match_count` is
    /// asked for, and the form is picked by the number of things: `one` when
    /// there is one, `other` when there are more. Chinese has one form
    /// only and always reads `other`, so the text of `other` is the text
    /// that is shown.
    ///
    /// The number is put in the text as `{count}`, so that the message can
    /// say how many things there are.
    pub fn t_plural(&self, key_base: &str, count: usize) -> String {
        let form = match self.locale {
            Locale::ZhCn => "other",
            Locale::EnUs => {
                if count == 1 {
                    "one"
                } else {
                    "other"
                }
            }
        };
        let key = format!("{key_base}.{form}");
        let text = match self.current.get(&key) {
            Some(text) => text.clone(),
            None => {
                self.note_missing(&key);
                match self.fallback.get(&key) {
                    Some(text) => text.clone(),
                    None => key.clone(),
                }
            }
        };
        let number = count.to_string();
        fill(&text, &[("count", number.as_str())])
    }

    /// Whether the language of the interface has a text for the key.
    ///
    /// A key that only the Chinese texts have is **not** here: that is what
    /// a translation that is missing looks like.
    pub fn has_key(&self, key: &str) -> bool {
        self.current.contains_key(key)
    }

    /// The keys that had to fall back, without repeats, in order.
    ///
    /// A key that fell back to the Chinese text is a translation that is
    /// missing, and a key that fell back to itself is a key that nobody
    /// wrote. Both are said here, so that the places that need a
    /// translation can be found.
    ///
    /// The list is a borrow of the translator: a list that was handed out
    /// keeps saying what it said, even when a new key falls back later.
    pub fn missing_keys(&self) -> &[String] {
        if self.dirty.get() {
            let list: Vec<String> = self.missing.borrow().iter().cloned().collect();
            // The list is let go of on purpose: a list that was handed out
            // has to stay what it was, and there is one list for every
            // change of the fallen keys.
            let published: &'static [String] = Box::leak(list.into_boxed_slice());
            self.published.set(Some(published));
            self.dirty.set(false);
        }
        match self.published.get() {
            Some(list) => list,
            None => &[],
        }
    }

    /// Writes down that a key had to fall back.
    ///
    /// The note is left out rather than refused when somebody is holding
    /// the list: a missing translation is still missing, and the window
    /// must not stop for it.
    fn note_missing(&self, key: &str) {
        let Ok(mut missing) = self.missing.try_borrow_mut() else {
            return;
        };
        if !missing.insert(key.to_owned()) {
            return;
        }
        self.dirty.set(true);
    }
}

/// Puts the variables into a text.
///
/// A variable is named in braces: `{line}`. A name that is not given stays
/// as it is, and a brace that is not a name is a brace.
fn fill(text: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let Some(open) = rest.find('{') else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push('{');
            out.push_str(after);
            return out;
        };
        let name = &after[..close];
        if !is_a_name(name) {
            out.push('{');
            rest = after;
            continue;
        }
        match args.iter().find(|(given, _)| *given == name) {
            Some((_, value)) => out.push_str(value),
            None => {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
        }
        rest = &after[close + 1..];
    }
}

/// Whether the text is the name of a variable.
fn is_a_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables of the two languages, as the files say them.
    fn tables() -> (Table, Table) {
        let zh = serde_json::from_str::<Table>(include_str!("i18n/zh-CN.json"))
            .expect("the Chinese texts are read");
        let en = serde_json::from_str::<Table>(include_str!("i18n/en-US.json"))
            .expect("the English texts are read");
        (zh, en)
    }

    #[test]
    fn a_language_is_read_from_the_way_it_is_written() {
        assert_eq!(parse_locale("zh-CN"), Some(Locale::ZhCn));
        assert_eq!(parse_locale("en-US"), Some(Locale::EnUs));
    }

    #[test]
    fn a_language_is_read_from_the_smaller_writings_too() {
        assert_eq!(parse_locale("zh-cn"), Some(Locale::ZhCn));
        assert_eq!(parse_locale("en-us"), Some(Locale::EnUs));
        assert_eq!(parse_locale("zh_CN"), Some(Locale::ZhCn));
        assert_eq!(parse_locale(" zh "), Some(Locale::ZhCn));
        assert_eq!(parse_locale("zh"), Some(Locale::ZhCn));
        assert_eq!(parse_locale("en"), Some(Locale::EnUs));
    }

    #[test]
    fn a_language_of_another_country_is_read_as_the_language_it_belongs_to() {
        assert_eq!(parse_locale("en-GB"), Some(Locale::EnUs));
        assert_eq!(parse_locale("zh-TW"), Some(Locale::ZhCn));
    }

    #[test]
    fn a_text_that_is_not_a_language_is_not_read() {
        assert_eq!(parse_locale("fr"), None);
        assert_eq!(parse_locale(""), None);
        assert_eq!(parse_locale("settings"), None);
    }

    #[test]
    fn the_language_says_the_name_it_is_written_with() {
        assert_eq!(Locale::ZhCn.code(), "zh-CN");
        assert_eq!(Locale::EnUs.code(), "en-US");
    }

    #[test]
    fn a_sentence_is_in_the_language_of_the_interface() {
        let english = Translator::new(Locale::EnUs);
        assert_eq!(english.locale(), Locale::EnUs);
        assert_eq!(
            english.t("status.cursor_position"),
            "Ln {line}, Col {column}"
        );
        let chinese = Translator::new(Locale::ZhCn);
        assert_eq!(chinese.locale(), Locale::ZhCn);
        assert_eq!(
            chinese.t("status.cursor_position"),
            "行 {line}，列 {column}"
        );
    }

    #[test]
    fn a_key_the_language_does_not_have_falls_back_to_chinese() {
        let (zh, en) = tables();
        // The English texts are the ones of the editor with one key taken
        // out: the key must fall back to the Chinese text.
        let mut en = en;
        en.remove("menu.file.open_settings");
        let translator = Translator {
            locale: Locale::EnUs,
            current: Box::leak(Box::new(en)),
            fallback: Box::leak(Box::new(zh)),
            missing: RefCell::new(BTreeSet::new()),
            published: Cell::new(None),
            dirty: Cell::new(false),
        };
        assert_eq!(translator.t("menu.file.open_settings"), "打开设置…");
        assert_eq!(translator.missing_keys(), ["menu.file.open_settings"]);
        assert!(!translator.has_key("menu.file.open_settings"));
    }

    #[test]
    fn a_key_no_language_has_falls_back_to_itself() {
        let translator = Translator::new(Locale::EnUs);
        assert_eq!(
            translator.t("menu.nothing.says.this"),
            "menu.nothing.says.this"
        );
        assert_eq!(translator.missing_keys(), ["menu.nothing.says.this"]);
    }

    #[test]
    fn a_fall_is_written_down_once() {
        let translator = Translator::new(Locale::EnUs);
        assert!(translator.missing_keys().is_empty());
        translator.t("menu.nothing.says.this");
        translator.t("menu.nothing.says.this");
        assert_eq!(translator.missing_keys(), ["menu.nothing.says.this"]);
    }

    #[test]
    fn the_variables_are_put_into_the_sentence() {
        let translator = Translator::new(Locale::EnUs);
        assert_eq!(
            translator.t_with("status.cursor_position", &[("line", "3"), ("column", "7")]),
            "Ln 3, Col 7"
        );
        assert_eq!(
            translator.t_with("status.cursor_position", &[("column", "7"), ("line", "3")]),
            "Ln 3, Col 7"
        );
    }

    #[test]
    fn a_variable_that_is_not_named_is_left_out() {
        let translator = Translator::new(Locale::EnUs);
        assert_eq!(
            translator.t_with(
                "status.cursor_position",
                &[("line", "3"), ("column", "7"), ("other", "x")]
            ),
            "Ln 3, Col 7"
        );
    }

    #[test]
    fn a_variable_that_is_not_given_stays_as_it_is() {
        let translator = Translator::new(Locale::EnUs);
        assert_eq!(
            translator.t_with("status.cursor_position", &[("line", "3")]),
            "Ln 3, Col {column}"
        );
    }

    #[test]
    fn a_number_of_things_picks_the_form_of_the_message() {
        let english = Translator::new(Locale::EnUs);
        assert_eq!(english.t_plural("find.result_count", 1), "Found 1 match");
        assert_eq!(english.t_plural("find.result_count", 2), "Found 2 matches");
        assert_eq!(english.t_plural("find.result_count", 0), "Found 0 matches");
    }

    #[test]
    fn chinese_has_one_form_of_a_message_that_counts() {
        let chinese = Translator::new(Locale::ZhCn);
        assert_eq!(chinese.t_plural("find.result_count", 1), "找到 1 处");
        assert_eq!(chinese.t_plural("find.result_count", 2), "找到 2 处");
    }

    #[test]
    fn the_two_languages_have_the_same_keys() {
        let (zh, en) = tables();
        let mut zh_keys: Vec<&str> = zh.keys().map(|key| key.as_str()).collect();
        let mut en_keys: Vec<&str> = en.keys().map(|key| key.as_str()).collect();
        zh_keys.sort();
        en_keys.sort();
        assert_eq!(zh_keys, en_keys, "the two languages have the same keys");
    }

    #[test]
    fn no_text_is_empty() {
        let (zh, en) = tables();
        for (key, text) in zh.iter().chain(en.iter()) {
            assert!(!text.trim().is_empty(), "the text of {key} is empty");
        }
    }

    #[test]
    fn a_text_names_the_same_variables_in_both_languages() {
        let (zh, en) = tables();
        for (key, zh_text) in zh.iter() {
            let en_text = en.get(key).expect("the key is in both languages");
            assert_eq!(
                variables(zh_text),
                variables(en_text),
                "the variables of {key} are the same in both languages"
            );
        }
    }

    /// The names of the variables a text has.
    fn variables(text: &str) -> Vec<String> {
        let mut names: Vec<String> = text
            .split('{')
            .skip(1)
            .filter_map(|part| part.split('}').next())
            .filter(|name| is_a_name(name))
            .map(|name| name.to_owned())
            .collect();
        names.sort();
        names
    }
}
