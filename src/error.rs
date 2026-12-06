use std::fmt;
use std::ops::Deref;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorStage {
    Lexer,
    Parser,
    Compiler,
    Runtime,
}

impl ErrorStage {
    pub fn as_str(&self) -> &'static str {
        match self {
            ErrorStage::Lexer => "Lexer",
            ErrorStage::Parser => "Parser",
            ErrorStage::Compiler => "Compiler",
            ErrorStage::Runtime => "Runtime",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KumoErrorInner {
    pub code: &'static str,
    pub stage: ErrorStage,
    pub block_index: Option<usize>,
    pub line: usize,
    pub column: usize,
    pub message: String,
    pub hint: Option<String>,
    pub source_line: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KumoError {
    inner: Box<KumoErrorInner>,
}

impl Deref for KumoError {
    type Target = KumoErrorInner;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl KumoError {
    pub fn new(
        code: &'static str,
        stage: ErrorStage,
        block_index: Option<usize>,
        line: usize,
        column: usize,
        message: impl Into<String>,
    ) -> Self {
        Self {
            inner: Box::new(KumoErrorInner {
                code,
                stage,
                block_index,
                line,
                column,
                message: message.into(),
                hint: None,
                source_line: None,
            }),
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.inner.hint = Some(hint.into());
        self
    }

    pub fn attach_source(mut self, source: &str) -> Self {
        if self.inner.source_line.is_none() && self.inner.line > 0 {
            if let Some(raw) = source.lines().nth(self.inner.line - 1) {
                self.inner.source_line = Some(raw.strip_suffix('\r').unwrap_or(raw).to_string());
            }
        }
        self
    }
}

impl fmt::Display for KumoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "error[{}] ({} line {}:{}): {}",
            self.code,
            self.stage.as_str(),
            self.line,
            self.column,
            self.message
        )?;
        if let Some(idx) = self.block_index {
            write!(f, " [block #{}]", idx + 1)?;
        }
        if let Some(ref src) = self.source_line {
            let line_str = self.line.to_string();
            let pad = " ".repeat(line_str.len());
            let caret_offset = self.column.saturating_sub(1);
            let mut caret_pad = String::new();
            for (i, ch) in src.chars().enumerate() {
                if i >= caret_offset {
                    break;
                }
                if ch == '\t' {
                    caret_pad.push('\t');
                } else if !ch.is_ascii() {
                    caret_pad.push_str("  ");
                } else {
                    caret_pad.push(' ');
                }
            }
            if src.chars().count() < caret_offset {
                caret_pad.push_str(&" ".repeat(caret_offset - src.chars().count()));
            }
            write!(
                f,
                "\n  {} |\n  {} | {}\n  {} | {}^",
                pad, line_str, src, pad, caret_pad
            )?;
        }
        if let Some(ref hint) = self.hint {
            write!(f, "\n  hint: {}", hint)?;
        }
        Ok(())
    }
}

impl std::error::Error for KumoError {}
