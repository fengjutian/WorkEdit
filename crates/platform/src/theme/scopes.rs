//! The scopes of TextMate, and the kinds of text they name.
//!
//! A theme of VS Code does not say "the keywords are this color". It says
//! "the scopes `keyword.control` and `keyword.operator` are this color",
//! and the scopes are the names of TextMate: they are the same names in
//! every theme of the world, and every grammar of every language.
//!
//! The editor does not have TextMate scopes: it has **kinds** of text, the
//! seventeen of them that [`HighlightKind`] names. This module is the bridge
//! between the two: it says what kind of text a scope names, so that a theme
//! written for VS Code can give the text of the editor its colors.

use codeweaver_syntax::HighlightKind;

/// The scopes, and the kind of text each of them names.
///
/// The list is in the order of the specificity: the first scope that matches
/// a name is the one that wins. `entity.name.type.class` is a class, and it
/// says so before `entity.name.type` says that it is a type.
const SCOPES: &[(&str, HighlightKind)] = &[
    ("entity.name.type.class", HighlightKind::Constructor),
    ("entity.name.class", HighlightKind::Constructor),
    ("entity.name.function", HighlightKind::Function),
    ("entity.name.type", HighlightKind::Type),
    ("entity.name.namespace", HighlightKind::Module),
    ("entity.name.scope-resolution", HighlightKind::Module),
    ("entity.name.label", HighlightKind::Label),
    ("entity.name", HighlightKind::Variable),
    ("support.type.property-name", HighlightKind::Property),
    ("support.type", HighlightKind::Type),
    ("support.class", HighlightKind::Type),
    ("support.function", HighlightKind::Function),
    ("support.module", HighlightKind::Module),
    ("support.variable.property", HighlightKind::Property),
    ("support.constant", HighlightKind::Constant),
    ("storage.modifier", HighlightKind::Attribute),
    ("storage.type", HighlightKind::Type),
    ("storage", HighlightKind::Type),
    ("meta.function-call", HighlightKind::Function),
    ("meta.annotation", HighlightKind::Attribute),
    ("meta.preprocessor", HighlightKind::Attribute),
    ("meta.module", HighlightKind::Module),
    ("meta.namespace", HighlightKind::Module),
    ("meta.object-literal.key", HighlightKind::Property),
    ("meta.definition.variable", HighlightKind::Variable),
    ("meta.type", HighlightKind::Type),
    ("variable.other.enummember", HighlightKind::Constant),
    ("variable.other.constant", HighlightKind::Constant),
    ("variable.other.property", HighlightKind::Property),
    ("variable.language", HighlightKind::Keyword),
    ("variable.parameter", HighlightKind::Variable),
    ("variable", HighlightKind::Variable),
    ("keyword.operator", HighlightKind::Operator),
    ("keyword.control", HighlightKind::Keyword),
    ("keyword.other.unit", HighlightKind::Number),
    ("keyword.other", HighlightKind::Keyword),
    ("keyword", HighlightKind::Keyword),
    ("constant.character.escape", HighlightKind::Escape),
    ("constant.numeric", HighlightKind::Number),
    ("constant.language", HighlightKind::Constant),
    ("constant", HighlightKind::Constant),
    ("string", HighlightKind::String),
    ("comment", HighlightKind::Comment),
    ("punctuation", HighlightKind::Punctuation),
    ("entity.other.attribute-name", HighlightKind::Property),
    ("entity.other.attribute", HighlightKind::Attribute),
    ("entity.tag", HighlightKind::Type),
];

/// The kind of text a scope names.
///
/// A scope names a kind when it is the name itself or when it begins with
/// it: `keyword` names the kind of the keywords, and `keyword.control` names
/// it too.
///
/// `None` means the scope names a thing the editor has no kind for, such as
/// the markup of a document of text.
pub fn kind_of(scope: &str) -> Option<HighlightKind> {
    SCOPES
        .iter()
        .find(|(name, _)| scope == *name || scope.starts_with(&format!("{name}.")))
        .map(|(_, kind)| *kind)
}

/// How specific a scope is.
///
/// The longer the scope, the more specific it is: `keyword.control` says
/// more about a text than `keyword` does. A theme that says a color for
/// both of them gives the more specific one the last word, the way VS Code
/// does.
pub fn specificity(scope: &str) -> usize {
    scope.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_names_the_kind_of_the_text_it_stands_for() {
        assert_eq!(kind_of("keyword"), Some(HighlightKind::Keyword));
        assert_eq!(kind_of("keyword.control"), Some(HighlightKind::Keyword));
        assert_eq!(kind_of("entity.name.function"), Some(HighlightKind::Function));
        assert_eq!(kind_of("string.quoted.double"), Some(HighlightKind::String));
        assert_eq!(kind_of("comment.line"), Some(HighlightKind::Comment));
        assert_eq!(kind_of("constant.numeric"), Some(HighlightKind::Number));
    }

    #[test]
    fn the_more_specific_scope_wins() {
        assert_eq!(kind_of("entity.name.type.class"), Some(HighlightKind::Constructor));
        assert_eq!(kind_of("entity.name.class"), Some(HighlightKind::Constructor));
        assert_eq!(kind_of("entity.name.type"), Some(HighlightKind::Type));
    }

    #[test]
    fn a_scope_the_editor_has_no_kind_for_names_nothing() {
        assert_eq!(kind_of("markup.heading"), None);
        assert_eq!(kind_of("invalid"), None);
        assert_eq!(kind_of(""), None);
    }

    #[test]
    fn a_scope_that_only_begins_with_the_same_letters_is_not_a_match() {
        // `keywordish` is not a kind of keyword: the dot is what separates
        // the parts of a scope.
        assert_eq!(kind_of("keywordish"), None);
    }
}
