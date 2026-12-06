use crate::ast::{
    BinaryOp, Expr, ExprKind, FStringPart, KumoBlock, Program, Stmt, StmtKind, UnaryOp,
};
use crate::error::{ErrorStage, KumoError};
use crate::lexer::lex_expression_fragment;
use crate::token::{Token, TokenKind};

pub fn parse(tokens: &[Token]) -> Result<Program, KumoError> {
    let mut parser = Parser {
        tokens,
        pos: 0,
        block_index: None,
    };
    parser.parse_program()
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    block_index: Option<usize>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or_else(|| {
            self.tokens
                .last()
                .expect("Token stream always ends with Eof")
        })
    }

    fn advance(&mut self) -> &Token {
        let idx = self.pos.min(self.tokens.len().saturating_sub(1));
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        &self.tokens[idx]
    }

    fn error_at(&self, tok: &Token, code: &'static str, msg: impl Into<String>) -> KumoError {
        KumoError::new(
            code,
            ErrorStage::Parser,
            self.block_index,
            tok.line,
            tok.column,
            msg,
        )
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn consume_newline_or_block_end(&mut self) -> Result<(), KumoError> {
        match self.peek().kind {
            TokenKind::Newline => {
                self.advance();
                Ok(())
            }
            TokenKind::BlockEnd | TokenKind::Dedent | TokenKind::Eof => Ok(()),
            _ => {
                let tok = self.peek().clone();
                Err(self.error_at(&tok, "KM202", "Expected end of line after statement."))
            }
        }
    }

    fn parse_program(&mut self) -> Result<Program, KumoError> {
        let mut blocks = Vec::new();
        self.skip_newlines();

        while !matches!(self.peek().kind, TokenKind::Eof) {
            let block_idx = blocks.len();
            self.block_index = Some(block_idx);

            let tok = self.peek().clone();
            let version = match &tok.kind {
                TokenKind::BlockStart(v) => {
                    let ver = v.clone();
                    self.advance();
                    ver
                }
                _ => {
                    return Err(self
                        .error_at(
                            &tok,
                            "KM201",
                            "Expected '[kumo v001]' block header at top level.",
                        )
                        .with_hint("Every runnable section must start with '[kumo v001]'."));
                }
            };

            if version != "v001" {
                return Err(self
                    .error_at(
                        &tok,
                        "KM201",
                        format!(
                            "Unsupported Kumo language version '{}'; supported version: v001.",
                            version
                        ),
                    )
                    .with_hint("Use '[kumo v001]' for this engine release."));
            }

            let mut body = Vec::new();
            self.skip_newlines();
            while !matches!(self.peek().kind, TokenKind::BlockEnd | TokenKind::Eof) {
                body.push(self.parse_stmt()?);
                self.skip_newlines();
            }

            match self.peek().kind {
                TokenKind::BlockEnd => {
                    self.advance();
                }
                _ => {
                    let end_tok = self.peek().clone();
                    return Err(self.error_at(&end_tok, "KM203", "Expected closing '[kumo]' tag."));
                }
            }

            blocks.push(KumoBlock {
                version,
                start_line: tok.line,
                body,
            });
            self.skip_newlines();
        }

        if blocks.is_empty() {
            let eof = self.peek().clone();
            return Err(self
                .error_at(
                    &eof,
                    "KM201",
                    "No '[kumo v001] ... [kumo]' block found in script.",
                )
                .with_hint("Add at least one '[kumo v001] ... [kumo]' block."));
        }

        Ok(Program { blocks })
    }

    fn parse_suite(&mut self) -> Result<Vec<Stmt>, KumoError> {
        let colon = self.peek().clone();
        if !matches!(colon.kind, TokenKind::Colon) {
            return Err(self.error_at(&colon, "KM204", "Expected ':' before indented block."));
        }
        self.advance();

        if !matches!(self.peek().kind, TokenKind::Newline) {
            let tok = self.peek().clone();
            return Err(self.error_at(&tok, "KM204", "Expected newline after ':'."));
        }
        self.skip_newlines();

        let indent_tok = self.peek().clone();
        if !matches!(indent_tok.kind, TokenKind::Indent) {
            return Err(self.error_at(
                &indent_tok,
                "KM205",
                "Expected an indented block after ':'.",
            ));
        }
        self.advance();

        let mut stmts = Vec::new();
        self.skip_newlines();
        while !matches!(
            self.peek().kind,
            TokenKind::Dedent | TokenKind::BlockEnd | TokenKind::Eof
        ) {
            stmts.push(self.parse_stmt()?);
            self.skip_newlines();
        }

        if matches!(self.peek().kind, TokenKind::Dedent) {
            self.advance();
        }

        if stmts.is_empty() {
            return Err(self.error_at(&indent_tok, "KM205", "Indented block cannot be empty."));
        }

        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, KumoError> {
        let tok = self.peek().clone();
        match &tok.kind {
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::For => self.parse_for(),
            TokenKind::Fn => self.parse_fn(),
            TokenKind::Break => {
                self.advance();
                self.consume_newline_or_block_end()?;
                Ok(Stmt {
                    kind: StmtKind::Break,
                    line: tok.line,
                    column: tok.column,
                })
            }
            TokenKind::Continue => {
                self.advance();
                self.consume_newline_or_block_end()?;
                Ok(Stmt {
                    kind: StmtKind::Continue,
                    line: tok.line,
                    column: tok.column,
                })
            }
            TokenKind::Return => {
                self.advance();
                let value = if matches!(
                    self.peek().kind,
                    TokenKind::Newline | TokenKind::Dedent | TokenKind::BlockEnd | TokenKind::Eof
                ) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.consume_newline_or_block_end()?;
                Ok(Stmt {
                    kind: StmtKind::Return(value),
                    line: tok.line,
                    column: tok.column,
                })
            }
            _ => self.parse_assign_or_expr_stmt(),
        }
    }

    fn parse_if(&mut self) -> Result<Stmt, KumoError> {
        let if_tok = self.advance().clone();
        let first_cond = self.parse_expr()?;
        let first_body = self.parse_suite()?;
        let mut branches = vec![(first_cond, first_body)];

        self.skip_newlines();
        while matches!(self.peek().kind, TokenKind::Elif) {
            self.advance();
            let cond = self.parse_expr()?;
            let body = self.parse_suite()?;
            branches.push((cond, body));
            self.skip_newlines();
        }

        let else_body = if matches!(self.peek().kind, TokenKind::Else) {
            self.advance();
            Some(self.parse_suite()?)
        } else {
            None
        };

        Ok(Stmt {
            kind: StmtKind::If {
                branches,
                else_body,
            },
            line: if_tok.line,
            column: if_tok.column,
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, KumoError> {
        let tok = self.advance().clone();
        let cond = self.parse_expr()?;
        let body = self.parse_suite()?;
        Ok(Stmt {
            kind: StmtKind::While { cond, body },
            line: tok.line,
            column: tok.column,
        })
    }

    fn parse_for(&mut self) -> Result<Stmt, KumoError> {
        let tok = self.advance().clone();
        let var_tok = self.peek().clone();
        let var = match &var_tok.kind {
            TokenKind::Ident(name) => {
                let s = name.clone();
                self.advance();
                s
            }
            _ => {
                return Err(self.error_at(
                    &var_tok,
                    "KM206",
                    "Expected loop variable name after 'for'.",
                ));
            }
        };

        let in_tok = self.peek().clone();
        if !matches!(in_tok.kind, TokenKind::In) {
            return Err(self.error_at(&in_tok, "KM206", "Expected 'in' after loop variable."));
        }
        self.advance();

        let iter = self.parse_expr()?;
        let body = self.parse_suite()?;
        Ok(Stmt {
            kind: StmtKind::For { var, iter, body },
            line: tok.line,
            column: tok.column,
        })
    }

    fn parse_fn(&mut self) -> Result<Stmt, KumoError> {
        let tok = self.advance().clone();
        let name_tok = self.peek().clone();
        let name = match &name_tok.kind {
            TokenKind::Ident(n) => {
                let s = n.clone();
                self.advance();
                s
            }
            _ => {
                return Err(self.error_at(
                    &name_tok,
                    "KM207",
                    "Expected function name after 'fn'.",
                ));
            }
        };

        let lparen = self.peek().clone();
        if !matches!(lparen.kind, TokenKind::LParen) {
            return Err(self.error_at(&lparen, "KM207", "Expected '(' after function name."));
        }
        self.advance();

        let mut params = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
            let p_tok = self.peek().clone();
            match &p_tok.kind {
                TokenKind::Ident(p) => {
                    params.push(p.clone());
                    self.advance();
                }
                _ => {
                    return Err(self.error_at(&p_tok, "KM207", "Expected parameter name."));
                }
            }
            if matches!(self.peek().kind, TokenKind::Comma) {
                self.advance();
            } else {
                break;
            }
        }

        let rparen = self.peek().clone();
        if !matches!(rparen.kind, TokenKind::RParen) {
            return Err(self.error_at(&rparen, "KM207", "Expected ')' after parameter list."));
        }
        self.advance();

        let body = self.parse_suite()?;
        Ok(Stmt {
            kind: StmtKind::FnDef { name, params, body },
            line: tok.line,
            column: tok.column,
        })
    }

    fn parse_assign_or_expr_stmt(&mut self) -> Result<Stmt, KumoError> {
        let lhs = self.parse_expr()?;
        let line = lhs.line;
        let column = lhs.column;

        match self.peek().kind {
            TokenKind::Assign => {
                self.advance();
                let value = self.parse_expr()?;
                self.consume_newline_or_block_end()?;
                match lhs.kind {
                    ExprKind::Var(name) => Ok(Stmt {
                        kind: StmtKind::Assign { name, value },
                        line,
                        column,
                    }),
                    ExprKind::Index { target, index } => Ok(Stmt {
                        kind: StmtKind::IndexAssign {
                            target: *target,
                            index: *index,
                            value,
                        },
                        line,
                        column,
                    }),
                    _ => Err(KumoError::new(
                        "KM208",
                        ErrorStage::Parser,
                        self.block_index,
                        line,
                        column,
                        "Invalid assignment target.",
                    )),
                }
            }
            TokenKind::PlusAssign
            | TokenKind::MinusAssign
            | TokenKind::StarAssign
            | TokenKind::SlashAssign => {
                let op = match self.advance().kind {
                    TokenKind::PlusAssign => BinaryOp::Add,
                    TokenKind::MinusAssign => BinaryOp::Sub,
                    TokenKind::StarAssign => BinaryOp::Mul,
                    TokenKind::SlashAssign => BinaryOp::Div,
                    _ => unreachable!(),
                };
                let value = self.parse_expr()?;
                self.consume_newline_or_block_end()?;
                match lhs.kind {
                    ExprKind::Var(name) => Ok(Stmt {
                        kind: StmtKind::CompoundAssign { name, op, value },
                        line,
                        column,
                    }),
                    _ => Err(KumoError::new(
                        "KM208",
                        ErrorStage::Parser,
                        self.block_index,
                        line,
                        column,
                        "Compound assignment currently requires a variable name on the left.",
                    )),
                }
            }
            _ => {
                self.consume_newline_or_block_end()?;
                Ok(Stmt {
                    kind: StmtKind::Expr(lhs),
                    line,
                    column,
                })
            }
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, KumoError> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, KumoError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek().kind, TokenKind::Or) {
            self.advance();
            let right = self.parse_and()?;
            let line = left.line;
            let column = left.column;
            left = Expr {
                kind: ExprKind::Binary {
                    op: BinaryOp::Or,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                line,
                column,
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, KumoError> {
        let mut left = self.parse_not()?;
        while matches!(self.peek().kind, TokenKind::And) {
            self.advance();
            let right = self.parse_not()?;
            let line = left.line;
            let column = left.column;
            left = Expr {
                kind: ExprKind::Binary {
                    op: BinaryOp::And,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                line,
                column,
            };
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<Expr, KumoError> {
        if matches!(self.peek().kind, TokenKind::Not) {
            let tok = self.advance().clone();
            let inner = self.parse_not()?;
            return Ok(Expr {
                kind: ExprKind::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(inner),
                },
                line: tok.line,
                column: tok.column,
            });
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr, KumoError> {
        let mut left = self.parse_term()?;
        while let Some(op) = match self.peek().kind {
            TokenKind::EqEq => Some(BinaryOp::Eq),
            TokenKind::NotEq => Some(BinaryOp::Ne),
            TokenKind::Lt => Some(BinaryOp::Lt),
            TokenKind::LtEq => Some(BinaryOp::Le),
            TokenKind::Gt => Some(BinaryOp::Gt),
            TokenKind::GtEq => Some(BinaryOp::Ge),
            _ => None,
        } {
            self.advance();
            let right = self.parse_term()?;
            let line = left.line;
            let column = left.column;
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                line,
                column,
            };
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, KumoError> {
        let mut left = self.parse_factor()?;
        while let Some(op) = match self.peek().kind {
            TokenKind::Plus => Some(BinaryOp::Add),
            TokenKind::Minus => Some(BinaryOp::Sub),
            _ => None,
        } {
            self.advance();
            let right = self.parse_factor()?;
            let line = left.line;
            let column = left.column;
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                line,
                column,
            };
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expr, KumoError> {
        let mut left = self.parse_unary()?;
        while let Some(op) = match self.peek().kind {
            TokenKind::Star => Some(BinaryOp::Mul),
            TokenKind::Slash => Some(BinaryOp::Div),
            TokenKind::DoubleSlash => Some(BinaryOp::FloorDiv),
            TokenKind::Percent => Some(BinaryOp::Mod),
            _ => None,
        } {
            self.advance();
            let right = self.parse_unary()?;
            let line = left.line;
            let column = left.column;
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                line,
                column,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, KumoError> {
        match self.peek().kind {
            TokenKind::Minus => {
                let tok = self.advance().clone();
                let inner = self.parse_unary()?;
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(inner),
                    },
                    line: tok.line,
                    column: tok.column,
                })
            }
            TokenKind::Plus => {
                self.advance();
                self.parse_unary()
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, KumoError> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek().kind {
                TokenKind::LParen => {
                    self.advance();
                    let mut args = Vec::new();
                    while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
                        args.push(self.parse_expr()?);
                        if matches!(self.peek().kind, TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    let rparen = self.peek().clone();
                    if !matches!(rparen.kind, TokenKind::RParen) {
                        return Err(self.error_at(
                            &rparen,
                            "KM209",
                            "Expected ')' after call arguments.",
                        ));
                    }
                    self.advance();
                    let line = expr.line;
                    let column = expr.column;
                    expr = Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(expr),
                            args,
                        },
                        line,
                        column,
                    };
                }
                TokenKind::LBracket => {
                    self.advance();
                    let index = self.parse_expr()?;
                    let rbracket = self.peek().clone();
                    if !matches!(rbracket.kind, TokenKind::RBracket) {
                        return Err(self.error_at(
                            &rbracket,
                            "KM209",
                            "Expected ']' after index expression.",
                        ));
                    }
                    self.advance();
                    let line = expr.line;
                    let column = expr.column;
                    expr = Expr {
                        kind: ExprKind::Index {
                            target: Box::new(expr),
                            index: Box::new(index),
                        },
                        line,
                        column,
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, KumoError> {
        let tok = self.peek().clone();
        let kind = match &tok.kind {
            TokenKind::Int(n) => {
                self.advance();
                ExprKind::Int(*n)
            }
            TokenKind::Float(f) => {
                self.advance();
                ExprKind::Float(*f)
            }
            TokenKind::Str(s) => {
                let val = s.clone();
                self.advance();
                ExprKind::Str(val)
            }
            TokenKind::FStr(raw) => {
                let raw_copy = raw.clone();
                self.advance();
                let parts = self.parse_fstring_parts(&raw_copy, &tok)?;
                ExprKind::FString(parts)
            }
            TokenKind::True => {
                self.advance();
                ExprKind::Bool(true)
            }
            TokenKind::False => {
                self.advance();
                ExprKind::Bool(false)
            }
            TokenKind::None => {
                self.advance();
                ExprKind::None
            }
            TokenKind::Ident(name) => {
                let s = name.clone();
                self.advance();
                ExprKind::Var(s)
            }
            TokenKind::LParen => {
                self.advance();
                let inner = self.parse_expr()?;
                let rparen = self.peek().clone();
                if !matches!(rparen.kind, TokenKind::RParen) {
                    return Err(self.error_at(&rparen, "KM209", "Expected closing ')'."));
                }
                self.advance();
                return Ok(inner);
            }
            TokenKind::LBracket => {
                self.advance();
                let mut items = Vec::new();
                while !matches!(self.peek().kind, TokenKind::RBracket | TokenKind::Eof) {
                    items.push(self.parse_expr()?);
                    if matches!(self.peek().kind, TokenKind::Comma) {
                        self.advance();
                    } else {
                        break;
                    }
                }
                let rbracket = self.peek().clone();
                if !matches!(rbracket.kind, TokenKind::RBracket) {
                    return Err(self.error_at(&rbracket, "KM209", "Expected closing ']'."));
                }
                self.advance();
                ExprKind::List(items)
            }
            TokenKind::LBrace => {
                self.advance();
                let mut entries = Vec::new();
                while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
                    let key = self.parse_expr()?;
                    let colon = self.peek().clone();
                    if !matches!(colon.kind, TokenKind::Colon) {
                        return Err(self.error_at(&colon, "KM209", "Expected ':' after map key."));
                    }
                    self.advance();
                    let val = self.parse_expr()?;
                    entries.push((key, val));
                    if matches!(self.peek().kind, TokenKind::Comma) {
                        self.advance();
                    } else {
                        break;
                    }
                }
                let rbrace = self.peek().clone();
                if !matches!(rbrace.kind, TokenKind::RBrace) {
                    return Err(self.error_at(&rbrace, "KM209", "Expected closing '}'."));
                }
                self.advance();
                ExprKind::Map(entries)
            }
            _ => {
                return Err(self.error_at(
                    &tok,
                    "KM210",
                    format!("Unexpected token '{:?}' in expression.", tok.kind),
                ));
            }
        };
        Ok(Expr {
            kind,
            line: tok.line,
            column: tok.column,
        })
    }

    fn parse_fstring_parts(&self, raw: &str, tok: &Token) -> Result<Vec<FStringPart>, KumoError> {
        let chars: Vec<(usize, char)> = raw.char_indices().collect();
        let mut parts = Vec::new();
        let mut lit = String::new();
        let mut i = 0usize;

        while i < chars.len() {
            let (_, ch) = chars[i];
            if ch == '{' {
                if chars.get(i + 1).map(|&(_, c)| c) == Some('{') {
                    lit.push('{');
                    i += 2;
                    continue;
                }
                if !lit.is_empty() {
                    parts.push(FStringPart::Literal(std::mem::take(&mut lit)));
                }
                i += 1;
                let expr_char_offset = i;
                let start_byte = chars.get(i).map(|&(b, _)| b).unwrap_or(raw.len());
                let mut depth = 1usize;
                let mut inner_quote: Option<char> = None;

                while i < chars.len() && depth > 0 {
                    let (_, c) = chars[i];
                    if let Some(q) = inner_quote {
                        if c == '\\' {
                            i += 2.min(chars.len() - i);
                            continue;
                        }
                        if c == q {
                            inner_quote = None;
                        }
                        i += 1;
                        continue;
                    }
                    if c == '\'' || c == '"' {
                        inner_quote = Some(c);
                    } else if c == '{' {
                        depth += 1;
                    } else if c == '}' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    i += 1;
                }

                if depth != 0 {
                    return Err(self.error_at(
                        tok,
                        "KM211",
                        "Unclosed '{' inside f-string interpolation.",
                    ));
                }
                let end_byte = chars[i].0;
                i += 1; // consume '}'

                let expr_src = &raw[start_byte..end_byte];
                if expr_src.trim().is_empty() {
                    return Err(self.error_at(
                        tok,
                        "KM211",
                        "Empty '{}' expression is not allowed inside f-string.",
                    ));
                }
                let frag_tokens = lex_expression_fragment(
                    expr_src,
                    tok.line,
                    tok.column + 2 + expr_char_offset,
                    self.block_index,
                )?;
                let mut sub = Parser {
                    tokens: &frag_tokens,
                    pos: 0,
                    block_index: self.block_index,
                };
                let expr = sub.parse_expr()?;
                if !matches!(sub.peek().kind, TokenKind::Eof) {
                    let extra = sub.peek().clone();
                    return Err(sub.error_at(
                        &extra,
                        "KM211",
                        "Unexpected trailing tokens inside f-string expression.",
                    ));
                }
                parts.push(FStringPart::Expr(expr));
            } else if ch == '}' {
                if chars.get(i + 1).map(|&(_, c)| c) == Some('}') {
                    lit.push('}');
                    i += 2;
                    continue;
                }
                return Err(self.error_at(
                    tok,
                    "KM211",
                    "Unmatched '}' in f-string; use '}}' for a literal brace.",
                ));
            } else {
                lit.push(ch);
                i += 1;
            }
        }

        if !lit.is_empty() {
            parts.push(FStringPart::Literal(lit));
        }
        Ok(parts)
    }
}
