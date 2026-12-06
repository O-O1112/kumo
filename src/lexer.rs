use crate::error::{ErrorStage, KumoError};
use crate::token::{Token, TokenKind};

pub fn lex(source: &str) -> Result<Vec<Token>, KumoError> {
    let mut tokens = Vec::new();
    let mut in_block = false;
    let mut block_index: usize = 0;
    let mut base_indent: Option<usize> = None;
    let mut indent_stack: Vec<usize> = Vec::new();
    let mut paren_depth: usize = 0;

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim();

        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if !in_block {
            if let Some(version) = parse_block_open_tag(trimmed, line_no)? {
                tokens.push(Token::new(TokenKind::BlockStart(version), line_no, 1));
                in_block = true;
                base_indent = None;
                indent_stack.clear();
                paren_depth = 0;
                continue;
            }
            if trimmed == "[kumo]" {
                return Err(KumoError::new(
                    "KM103",
                    ErrorStage::Lexer,
                    None,
                    line_no,
                    1,
                    "Unexpected closing tag '[kumo]' outside of any active block.",
                )
                .with_hint("Open a block first using '[kumo v001]'."));
            }
            return Err(KumoError::new(
                "KM101",
                ErrorStage::Lexer,
                None,
                line_no,
                1,
                "Code outside a versioned '[kumo vXXX] ... [kumo]' block is not allowed.",
            )
            .with_hint("Wrap your Kumo code between '[kumo v001]' and '[kumo]'."));
        }

        if trimmed == "[kumo]" {
            if paren_depth > 0 {
                return Err(KumoError::new(
                    "KM106",
                    ErrorStage::Lexer,
                    Some(block_index),
                    line_no,
                    1,
                    "Unclosed '(', '[', or '{' before '[kumo]' block end.",
                ));
            }
            while indent_stack.len() > 1 {
                indent_stack.pop();
                tokens.push(Token::new(TokenKind::Dedent, line_no, 1));
            }
            tokens.push(Token::new(TokenKind::BlockEnd, line_no, 1));
            in_block = false;
            block_index += 1;
            continue;
        }

        if parse_block_open_tag(trimmed, line_no)?.is_some() {
            return Err(KumoError::new(
                "KM103",
                ErrorStage::Lexer,
                Some(block_index),
                line_no,
                1,
                "Nested '[kumo ...]' block is not allowed inside an open block.",
            )
            .with_hint("Close the current block with '[kumo]' before starting a new one."));
        }

        let (indent, byte_start) = measure_indent(line);
        if paren_depth == 0 {
            match base_indent {
                None => {
                    base_indent = Some(indent);
                    indent_stack.push(indent);
                }
                Some(base) => {
                    let top = *indent_stack.last().unwrap_or(&base);
                    if indent > top {
                        indent_stack.push(indent);
                        tokens.push(Token::new(TokenKind::Indent, line_no, 1));
                    } else if indent < top {
                        if indent < base {
                            return Err(KumoError::new(
                                "KM104",
                                ErrorStage::Lexer,
                                Some(block_index),
                                line_no,
                                1,
                                format!(
                                    "Indentation ({}) is shallower than the block base indentation ({}).",
                                    indent, base
                                ),
                            ));
                        }
                        while let Some(&cur_top) = indent_stack.last() {
                            if cur_top > indent {
                                indent_stack.pop();
                                tokens.push(Token::new(TokenKind::Dedent, line_no, 1));
                            } else {
                                break;
                            }
                        }
                        if *indent_stack.last().unwrap_or(&base) != indent {
                            return Err(KumoError::new(
                                "KM104",
                                ErrorStage::Lexer,
                                Some(block_index),
                                line_no,
                                1,
                                "Inconsistent dedent level; does not match any outer indentation.",
                            ));
                        }
                    }
                }
            }
        }

        lex_line_tokens(
            &line[byte_start..],
            line_no,
            byte_start + 1,
            Some(block_index),
            &mut paren_depth,
            &mut tokens,
        )?;

        if paren_depth == 0 {
            tokens.push(Token::new(
                TokenKind::Newline,
                line_no,
                line.chars().count() + 1,
            ));
        }
    }

    if in_block {
        return Err(KumoError::new(
            "KM105",
            ErrorStage::Lexer,
            Some(block_index),
            source.lines().count().max(1),
            1,
            "Unclosed '[kumo ...]' block at end of file.",
        )
        .with_hint("Add a closing '[kumo]' line at the end of the block."));
    }

    tokens.push(Token::new(TokenKind::Eof, source.lines().count().max(1), 1));
    Ok(tokens)
}

pub fn lex_expression_fragment(
    slice: &str,
    line_no: usize,
    start_col: usize,
    block_index: Option<usize>,
) -> Result<Vec<Token>, KumoError> {
    let mut tokens = Vec::new();
    let mut paren_depth = 0;
    lex_line_tokens(
        slice,
        line_no,
        start_col,
        block_index,
        &mut paren_depth,
        &mut tokens,
    )?;
    if paren_depth != 0 {
        return Err(KumoError::new(
            "KM106",
            ErrorStage::Lexer,
            block_index,
            line_no,
            start_col,
            "Unbalanced brackets inside f-string interpolation.",
        ));
    }
    tokens.push(Token::new(
        TokenKind::Eof,
        line_no,
        start_col + slice.chars().count(),
    ));
    Ok(tokens)
}

fn parse_block_open_tag(trimmed: &str, line_no: usize) -> Result<Option<String>, KumoError> {
    if !(trimmed.starts_with('[') && trimmed.ends_with(']')) {
        return Ok(None);
    }
    let inner = trimmed[1..trimmed.len() - 1].trim();
    let parts: Vec<&str> = inner.split_whitespace().collect();
    if parts.is_empty() || !parts[0].eq_ignore_ascii_case("kumo") {
        return Ok(None);
    }
    if parts.len() == 1 {
        return Err(KumoError::new(
            "KM102",
            ErrorStage::Lexer,
            None,
            line_no,
            1,
            "Opening tag '[kumo]' must specify a language version, such as '[kumo v001]'.",
        ));
    }
    if parts.len() != 2 {
        return Err(KumoError::new(
            "KM102",
            ErrorStage::Lexer,
            None,
            line_no,
            1,
            format!(
                "Invalid block header '[{}]'; expected '[kumo v001]'.",
                inner
            ),
        ));
    }
    Ok(Some(parts[1].to_string()))
}

fn measure_indent(line: &str) -> (usize, usize) {
    let mut width = 0usize;
    let mut bytes = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => {
                width += 1;
                bytes += 1;
            }
            '\t' => {
                width += 4;
                bytes += 1;
            }
            _ => break,
        }
    }
    (width, bytes)
}

fn lex_line_tokens(
    slice: &str,
    line_no: usize,
    start_col: usize,
    block_index: Option<usize>,
    paren_depth: &mut usize,
    tokens: &mut Vec<Token>,
) -> Result<(), KumoError> {
    let chars: Vec<(usize, char)> = slice.char_indices().collect();
    let mut i = 0usize;

    while i < chars.len() {
        let (byte_pos, ch) = chars[i];
        let col = start_col + i;

        if ch == ' ' || ch == '\t' {
            i += 1;
            continue;
        }
        if ch == '#' {
            break;
        }

        // Format string literal: f"..." or f'...'
        if ch == 'f' && matches!(chars.get(i + 1).map(|&(_, c)| c), Some('\'') | Some('"')) {
            let quote = chars[i + 1].1;
            i += 2;
            let raw = scan_fstring_body(&chars, &mut i, quote, line_no, col, block_index)?;
            tokens.push(Token::new(TokenKind::FStr(raw), line_no, col));
            continue;
        }

        // Plain string literal
        if ch == '\'' || ch == '"' {
            let quote = ch;
            i += 1;
            let value = scan_plain_string(&chars, &mut i, quote, line_no, col, block_index)?;
            tokens.push(Token::new(TokenKind::Str(value), line_no, col));
            continue;
        }

        // Numbers (int or float)
        if ch.is_ascii_digit() {
            let mut raw = String::new();
            let mut is_float = false;
            while i < chars.len() {
                let (_, c) = chars[i];
                if c.is_ascii_digit() {
                    raw.push(c);
                    i += 1;
                } else if c == '_' {
                    i += 1;
                } else if c == '.'
                    && !is_float
                    && i + 1 < chars.len()
                    && chars[i + 1].1.is_ascii_digit()
                {
                    is_float = true;
                    raw.push('.');
                    i += 1;
                } else {
                    break;
                }
            }
            if is_float {
                let f = raw.parse::<f64>().map_err(|_| {
                    KumoError::new(
                        "KM108",
                        ErrorStage::Lexer,
                        block_index,
                        line_no,
                        col,
                        format!("Invalid floating-point literal '{}'.", raw),
                    )
                })?;
                tokens.push(Token::new(TokenKind::Float(f), line_no, col));
            } else {
                let n = raw.parse::<i64>().map_err(|_| {
                    KumoError::new(
                        "KM108",
                        ErrorStage::Lexer,
                        block_index,
                        line_no,
                        col,
                        format!("Integer literal '{}' exceeds 64-bit signed range.", raw),
                    )
                })?;
                tokens.push(Token::new(TokenKind::Int(n), line_no, col));
            }
            continue;
        }

        // Identifiers & keywords
        if ch.is_alphabetic() || ch == '_' {
            let start_byte = byte_pos;
            while i < chars.len() {
                let (_, c) = chars[i];
                if c.is_alphanumeric() || c == '_' {
                    i += 1;
                } else {
                    break;
                }
            }
            let end_byte = if i < chars.len() {
                chars[i].0
            } else {
                slice.len()
            };
            let ident = &slice[start_byte..end_byte];
            let kind = match ident {
                "if" => TokenKind::If,
                "elif" => TokenKind::Elif,
                "else" => TokenKind::Else,
                "while" => TokenKind::While,
                "for" => TokenKind::For,
                "in" => TokenKind::In,
                "break" => TokenKind::Break,
                "continue" => TokenKind::Continue,
                "fn" => TokenKind::Fn,
                "return" => TokenKind::Return,
                "and" => TokenKind::And,
                "or" => TokenKind::Or,
                "not" => TokenKind::Not,
                "true" => TokenKind::True,
                "false" => TokenKind::False,
                "none" => TokenKind::None,
                other => TokenKind::Ident(other.to_string()),
            };
            tokens.push(Token::new(kind, line_no, col));
            continue;
        }

        // Two-character operators
        let next = chars.get(i + 1).map(|&(_, c)| c);
        let two_char = match (ch, next) {
            ('/', Some('/')) => Some(TokenKind::DoubleSlash),
            ('=', Some('=')) => Some(TokenKind::EqEq),
            ('!', Some('=')) => Some(TokenKind::NotEq),
            ('<', Some('=')) => Some(TokenKind::LtEq),
            ('>', Some('=')) => Some(TokenKind::GtEq),
            ('+', Some('=')) => Some(TokenKind::PlusAssign),
            ('-', Some('=')) => Some(TokenKind::MinusAssign),
            ('*', Some('=')) => Some(TokenKind::StarAssign),
            ('/', Some('=')) => Some(TokenKind::SlashAssign),
            _ => None,
        };
        if let Some(kind) = two_char {
            tokens.push(Token::new(kind, line_no, col));
            i += 2;
            continue;
        }

        // Single-character operators & delimiters
        let single = match ch {
            '+' => Some(TokenKind::Plus),
            '-' => Some(TokenKind::Minus),
            '*' => Some(TokenKind::Star),
            '/' => Some(TokenKind::Slash),
            '%' => Some(TokenKind::Percent),
            '=' => Some(TokenKind::Assign),
            '<' => Some(TokenKind::Lt),
            '>' => Some(TokenKind::Gt),
            '(' => {
                *paren_depth += 1;
                Some(TokenKind::LParen)
            }
            ')' => {
                *paren_depth = paren_depth.saturating_sub(1);
                Some(TokenKind::RParen)
            }
            '[' => {
                *paren_depth += 1;
                Some(TokenKind::LBracket)
            }
            ']' => {
                *paren_depth = paren_depth.saturating_sub(1);
                Some(TokenKind::RBracket)
            }
            '{' => {
                *paren_depth += 1;
                Some(TokenKind::LBrace)
            }
            '}' => {
                *paren_depth = paren_depth.saturating_sub(1);
                Some(TokenKind::RBrace)
            }
            ',' => Some(TokenKind::Comma),
            ':' => Some(TokenKind::Colon),
            _ => None,
        };
        if let Some(kind) = single {
            tokens.push(Token::new(kind, line_no, col));
            i += 1;
            continue;
        }

        return Err(KumoError::new(
            "KM109",
            ErrorStage::Lexer,
            block_index,
            line_no,
            col,
            format!("Unexpected character '{}'.", ch),
        ));
    }

    Ok(())
}

fn scan_plain_string(
    chars: &[(usize, char)],
    i: &mut usize,
    quote: char,
    line_no: usize,
    col: usize,
    block_index: Option<usize>,
) -> Result<String, KumoError> {
    let mut value = String::new();
    while *i < chars.len() {
        let (_, c) = chars[*i];
        if c == '\\' {
            *i += 1;
            if *i >= chars.len() {
                break;
            }
            let (_, esc) = chars[*i];
            match esc {
                'n' => value.push('\n'),
                't' => value.push('\t'),
                'r' => value.push('\r'),
                '\\' => value.push('\\'),
                '\'' => value.push('\''),
                '"' => value.push('"'),
                other => {
                    value.push('\\');
                    value.push(other);
                }
            }
            *i += 1;
        } else if c == quote {
            *i += 1;
            return Ok(value);
        } else {
            value.push(c);
            *i += 1;
        }
    }
    Err(KumoError::new(
        "KM107",
        ErrorStage::Lexer,
        block_index,
        line_no,
        col,
        "Unterminated string literal.",
    ))
}

fn scan_fstring_body(
    chars: &[(usize, char)],
    i: &mut usize,
    quote: char,
    line_no: usize,
    col: usize,
    block_index: Option<usize>,
) -> Result<String, KumoError> {
    let mut raw = String::new();
    let mut brace_depth = 0usize;
    let mut inner_quote: Option<char> = None;

    while *i < chars.len() {
        let (_, c) = chars[*i];

        if let Some(iq) = inner_quote {
            if c == '\\' {
                raw.push(c);
                *i += 1;
                if *i < chars.len() {
                    raw.push(chars[*i].1);
                    *i += 1;
                }
                continue;
            }
            raw.push(c);
            *i += 1;
            if c == iq {
                inner_quote = None;
            }
            continue;
        }

        if brace_depth == 0 {
            if c == '\\' {
                *i += 1;
                if *i >= chars.len() {
                    break;
                }
                let (_, esc) = chars[*i];
                match esc {
                    'n' => raw.push('\n'),
                    't' => raw.push('\t'),
                    'r' => raw.push('\r'),
                    '\\' => raw.push('\\'),
                    '\'' => raw.push('\''),
                    '"' => raw.push('"'),
                    other => {
                        raw.push('\\');
                        raw.push(other);
                    }
                }
                *i += 1;
                continue;
            }
            if c == quote {
                *i += 1;
                return Ok(raw);
            }
            if c == '{' {
                if chars.get(*i + 1).map(|&(_, next_c)| next_c) == Some('{') {
                    raw.push_str("{{");
                    *i += 2;
                    continue;
                }
                brace_depth += 1;
                raw.push('{');
                *i += 1;
                continue;
            }
            if c == '}' && chars.get(*i + 1).map(|&(_, next_c)| next_c) == Some('}') {
                raw.push_str("}}");
                *i += 2;
                continue;
            }
            raw.push(c);
            *i += 1;
        } else {
            if c == '\'' || c == '"' {
                inner_quote = Some(c);
            } else if c == '{' {
                brace_depth += 1;
            } else if c == '}' {
                brace_depth -= 1;
            }
            raw.push(c);
            *i += 1;
        }
    }

    Err(KumoError::new(
        "KM107",
        ErrorStage::Lexer,
        block_index,
        line_no,
        col,
        "Unterminated f-string literal.",
    ))
}
