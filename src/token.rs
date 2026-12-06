#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    BlockStart(String), // e.g. [kumo v001] -> "v001"
    BlockEnd,           // [kumo]

    Newline,
    Indent,
    Dedent,

    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
    FStr(String),

    // Keywords
    If,
    Elif,
    Else,
    While,
    For,
    In,
    Break,
    Continue,
    Fn,
    Return,
    And,
    Or,
    Not,
    True,
    False,
    None,

    // Operators & delimiters
    Plus,
    Minus,
    Star,
    Slash,
    DoubleSlash,
    Percent,
    Assign,
    PlusAssign,
    MinusAssign,
    StarAssign,
    SlashAssign,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,

    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
    pub column: usize,
}

impl Token {
    pub fn new(kind: TokenKind, line: usize, column: usize) -> Self {
        Self { kind, line, column }
    }
}
