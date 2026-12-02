use crate::tokens::{LiteralValue, Token, Tokentypes};

pub struct ScanResult {
    pub tokens: Vec<Token>,
    pub errors: Vec<String>,
    // how many tokens were scanned before the first error; None when there were no errors
    pub first_error_at: Option<usize>,
}

impl ScanResult {
    fn push(&mut self, token_type: Tokentypes, lexeme: String, line: usize) {
        self.push_literal(token_type, lexeme, None, line);
    }

    fn push_literal(
        &mut self,
        token_type: Tokentypes,
        lexeme: String,
        literal: Option<LiteralValue>,
        line: usize,
    ) {
        self.tokens.push(Token {
            token_type,
            lexeme,
            literal,
            line,
        });
    }

    fn error(&mut self, message: String) {
        // get_or_insert only sets it the first time, so later errors don't move it
        self.first_error_at.get_or_insert(self.tokens.len());
        self.errors.push(message);
    }
}

// the characters that are a whole token on their own and never start a longer one
fn single_character(c: char) -> Option<Tokentypes> {
    Some(match c {
        ';' => Tokentypes::Semicolon,
        ',' => Tokentypes::Comma,
        '+' => Tokentypes::Plus,
        '-' => Tokentypes::Minus,
        '*' => Tokentypes::Star,
        '{' => Tokentypes::LeftBrace,
        '}' => Tokentypes::RightBrace,
        '(' => Tokentypes::LeftParen,
        ')' => Tokentypes::RightParen,
        _ => return None,
    })
}

fn keyword(word: &str) -> Option<Tokentypes> {
    Some(match word {
        "ong" => Tokentypes::Ong,
        "wait" => Tokentypes::Wait,
        "nah" => Tokentypes::Nah,
        "spin" => Tokentypes::Spin,
        "hold" => Tokentypes::Hold,
        "locked" => Tokentypes::Locked,
        "spittin" => Tokentypes::Spittin,
        "motion" => Tokentypes::Motion,
        "pause" => Tokentypes::Pause,
        "typeshi" => Tokentypes::Typeshi,
        "deal" => Tokentypes::Deal,
        "true" | "nocap" => Tokentypes::True,
        "false" | "cap" => Tokentypes::False,
        "nil" => Tokentypes::Nil,
        _ => return None,
    })
}

pub fn tokenizer(input: &str) -> ScanResult {
    let mut scan = ScanResult {
        tokens: Vec::new(),
        errors: Vec::new(),
        first_error_at: None,
    };
    let chars: Vec<char> = input.chars().collect();
    let text = |from: usize, to: usize| -> String { chars[from..to].iter().collect() };
    let mut i = 0;
    let mut line = 1;

    while i < chars.len() {
        let c = chars[i];

        if let Some(token_type) = single_character(c) {
            scan.push(token_type, c.to_string(), line);
            i += 1;
            continue;
        }

        match c {
            // whitespace
            ' ' | '\t' | '\r' => i += 1,
            '\n' => {
                line += 1;
                i += 1;
            }

            // single-char tokens with possible '=' lookahead
            '=' | '!' | '<' | '>' => {
                let doubled = chars.get(i + 1) == Some(&'=');
                let token_type = match (c, doubled) {
                    ('=', true) => Tokentypes::EqualEqual,
                    ('=', false) => Tokentypes::Equal,
                    ('!', true) => Tokentypes::NotEqual,
                    ('!', false) => Tokentypes::Not,
                    ('<', true) => Tokentypes::LessThanEqual,
                    ('<', false) => Tokentypes::LessThan,
                    ('>', true) => Tokentypes::GreaterThanEqual,
                    _ => Tokentypes::GreaterThan,
                };
                let len = if doubled { 2 } else { 1 };
                scan.push(token_type, text(i, i + len), line);
                i += len;
            }

            // the logical operators only exist doubled. a lone & or | means nothing here, so it
            // falls through to the unexpected-character arm at the bottom
            '&' if chars.get(i + 1) == Some(&'&') => {
                scan.push(Tokentypes::And, "&&".into(), line);
                i += 2;
            }
            '|' if chars.get(i + 1) == Some(&'|') => {
                scan.push(Tokentypes::Or, "||".into(), line);
                i += 2;
            }

            // a comment runs to the end of the line; the newline itself is left to count
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' => {
                scan.push(Tokentypes::Slash, "/".into(), line);
                i += 1;
            }

            // string literal
            '"' => {
                let start = i;
                let start_line = line;
                i += 1; // skip opening quote
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
                if i >= chars.len() {
                    scan.error(format!("Unterminated string starting on line {start_line}"));
                    continue;
                }
                let value = text(start + 1, i);
                i += 1; // skip closing quote
                scan.push_literal(
                    Tokentypes::String,
                    text(start, i),
                    Some(LiteralValue::String(value)),
                    start_line,
                );
            }

            // numbers (int or decimal)
            _ if c.is_ascii_digit() => {
                let start = i;
                let mut is_decimal = false;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    if chars[i] == '.' {
                        if is_decimal {
                            break;
                        }
                        is_decimal = true;
                    }
                    i += 1;
                }
                let lexeme = text(start, i);
                let token_type = if is_decimal {
                    Tokentypes::Dec
                } else {
                    Tokentypes::Num
                };
                match lexeme.parse::<f64>() {
                    Ok(value) if value.is_finite() => scan.push_literal(
                        token_type,
                        lexeme,
                        Some(LiteralValue::Number(value)),
                        line,
                    ),
                    _ => scan.error(format!("Invalid number '{lexeme}' on line {line}")),
                }
            }

            // identifiers / keywords
            _ if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let lexeme = text(start, i);
                let token_type = keyword(&lexeme).unwrap_or(Tokentypes::Identifier);
                let literal = match token_type {
                    Tokentypes::True => Some(LiteralValue::Boolean(true)),
                    Tokentypes::False => Some(LiteralValue::Boolean(false)),
                    _ => None,
                };
                scan.push_literal(token_type, lexeme, literal, line);
            }

            _ => {
                scan.error(format!("Unexpected character '{c}' on line {line}"));
                i += 1;
            }
        }
    }

    scan.push(Tokentypes::Eof, String::new(), line);
    scan
}
