// Copyright (c) 2015 - present Microsoft Corporation.
// Licensed under the MIT License. See ../LICENSE-VSCODE.txt.
// Ported from src/vs/editor/contrib/snippet/browser/snippetParser.ts (Scanner).

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Dollar,
    Colon,
    Comma,
    CurlyOpen,
    CurlyClose,
    Backslash,
    ForwardSlash,
    Pipe,
    Plus,
    Dash,
    QuestionMark,
    Int,
    VariableName,
    Format,
    Eof,
}

fn static_kind(ch: u8) -> Option<TokenKind> {
    use TokenKind::*;
    Some(match ch {
        b'$' => Dollar,
        b':' => Colon,
        b',' => Comma,
        b'{' => CurlyOpen,
        b'}' => CurlyClose,
        b'\\' => Backslash,
        b'/' => ForwardSlash,
        b'|' => Pipe,
        b'+' => Plus,
        b'-' => Dash,
        b'?' => QuestionMark,
        _ => return None,
    })
}

fn is_variable_start(ch: u8) -> bool {
    ch == b'_' || ch.is_ascii_alphabetic()
}

pub struct Scanner<'a> {
    source: &'a str,
    position: usize,
}

impl<'a> Scanner<'a> {
    pub fn new(source: &'a str) -> Self {
        Self { source, position: 0 }
    }

    /// Returns the next token and its UTF-8 byte range. EOF repeats at the end.
    pub fn next_token(&mut self) -> (TokenKind, Range<usize>) {
        use TokenKind::*;
        let start = self.position;
        let bytes = &self.source.as_bytes()[start..];
        let Some(&first) = bytes.first() else {
            return (Eof, start..start);
        };

        let (kind, length) = if let Some(kind) = static_kind(first) {
            (kind, 1)
        } else if first.is_ascii_digit() {
            (Int, bytes.iter().take_while(|ch| ch.is_ascii_digit()).count())
        } else if is_variable_start(first) {
            let length = bytes.iter().take_while(|&&ch| {
                is_variable_start(ch) || ch.is_ascii_digit()
            }).count();
            (VariableName, length)
        } else {
            // UTF-8 continuation bytes cannot match any ASCII token boundary.
            let length = bytes.iter().take_while(|&&ch| {
                static_kind(ch).is_none() && !ch.is_ascii_digit() && !is_variable_start(ch)
            }).count();
            (Format, length)
        };
        self.position += length;
        (kind, start..self.position)
    }
}

#[cfg(test)]
mod tests {
    use super::{Scanner, TokenKind::*};

    #[test]
    fn scans_upstream_token_classes_and_utf8_ranges() {
        let source = "${12:_name2,中😀 \\/|+-?}";
        let mut scanner = Scanner::new(source);
        for (expected, lexeme) in [
            (Dollar, "$"), (CurlyOpen, "{"), (Int, "12"), (Colon, ":"),
            (VariableName, "_name2"), (Comma, ","), (Format, "中😀 "),
            (Backslash, "\\"), (ForwardSlash, "/"), (Pipe, "|"), (Plus, "+"),
            (Dash, "-"), (QuestionMark, "?"), (CurlyClose, "}"), (Eof, ""),
        ] {
            let (kind, range) = scanner.next_token();
            assert_eq!(kind, expected);
            assert_eq!(&source[range], lexeme);
        }
        assert_eq!(scanner.next_token(), (Eof, source.len()..source.len()));
    }
}
