#[derive(Debug, Clone, PartialEq)]
pub enum Tokentypes {
    Eof,
    Equal,
    EqualEqual,
    NotEqual,
    LessThan,
    LessThanEqual,
    GreaterThan,
    GreaterThanEqual,
    Plus,
    Minus,
    LeftBrace,
    RightBrace,
    LeftParen,
    RightParen,
    Comma,
    Semicolon,
    Identifier,
    Not,
    And,        // &&
    Or,         // ||
    Slash,
    Star,
    Num,
    Dec,
    String,
    True,
    False,
    Nil,

    // keywords
    Ong,        // if
    Wait,       // else if
    Nah,        // else
    Spin,       // while / for
    Hold,       // let/var
    Locked,     // const
    Spittin,    // print
    Motion,     // function
    Pause,      // break
    Typeshi,    // return
    Deal,       // all or nothing: run it back on failure
}

#[derive(Debug, Clone)]
pub struct Token {
    pub token_type: Tokentypes,
    pub lexeme: String,
    pub literal: Option<LiteralValue>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LiteralValue {
    Number(f64),
    String(String),
    Boolean(bool),
}

