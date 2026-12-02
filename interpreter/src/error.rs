use std::fmt;

use crate::tokens::Token;
use crate::value::Value;

// a failure while the program runs. the environment and the evaluator both raise it, so it
// lives here rather than inside either of them
#[derive(Debug, Clone)]
pub struct RuntimeError {
    pub line: usize,
    pub message: String,
    // the operation that failed, with the values it was given. kept as values rather than text
    // so a receipt can decide later how much of each to show. boxed, because every Result the
    // evaluator returns carries an error's size, and this is the biggest part of one
    pub failed: Option<Box<Failed>>,
    // every motion and spin the error passed through on its way out, innermost first. only
    // gathered when the program has asked for receipts, since it costs a copy of each call's
    // arguments
    pub trail: Vec<Stop>,
    // the receipt in words, written once the error reaches the top of the program, and only
    // when the program asked for one
    pub receipt: Option<String>,
    // an error no deal may catch. running out of gas is final: if a deal could catch it, an
    // empty fallback would let a program that ran dry end as if it had finished
    pub fatal: bool,
}

// what was being done when the error happened
#[derive(Debug, Clone)]
pub enum Failed {
    // `left operator right`, such as 90 / 0
    Binary {
        left: Value,
        operator: String,
        right: Value,
    },
    // `operator right`, such as -"text"
    Unary {
        operator: String,
        right: Value,
    },
    // a call, with the arguments it was given: grab([1, 2], 5)
    Call {
        callee: Value,
        arguments: Vec<Value>,
    },
}

// one place the error passed through on its way out
#[derive(Debug, Clone)]
pub enum Stop {
    // a motion: its name, its parameters and what each was given, and the line it was called
    // from
    Call {
        name: String,
        params: Vec<String>,
        // None when receipts were turned on inside this call, after its arguments were
        // already bound: the motion is still listed, and the receipt says they weren't kept
        arguments: Option<Vec<Value>>,
        line: usize,
    },
    // a spin the error broke out of
    Spin {
        line: usize,
    },
    // a deal with no fallback: it was run back, then the error carried on
    Deal {
        line: usize,
    },
}

impl RuntimeError {
    pub fn new(token: &Token, message: impl Into<String>) -> Self {
        Self::at_line(token.line, message)
    }

    // for a failure that belongs to a line rather than to one token, such as running out of gas
    pub fn at_line(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
            failed: None,
            trail: Vec::new(),
            receipt: None,
            fatal: false,
        }
    }

    // marks an error no deal may catch, such as running out of gas
    pub fn fatal(mut self) -> Self {
        self.fatal = true;
        self
    }

    // records what failed. the innermost operation wins: an error that already says what
    // failed keeps it on the way out
    pub fn with_failed(mut self, failed: Failed) -> Self {
        if self.failed.is_none() {
            self.failed = Some(Box::new(failed));
        }
        self
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[line {}] Runtime error: {}", self.line, self.message)?;
        if let Some(receipt) = &self.receipt {
            write!(f, "\n{receipt}")?;
        }
        Ok(())
    }
}

impl std::error::Error for RuntimeError {}
