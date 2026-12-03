use std::io::{self, BufRead};

use crate::gas::Gas;
use crate::receipt::Limits;

// what a running program can ask the interpreter about, beyond its own values. one is made
// for each program run, and each REPL line is a program, so nothing here outlives a line.
// natives receive it, which is how a native can do more than turn arguments into a value
pub struct Runtime<'a> {
    // the line of the call being run, so a native's message can name where it was called from
    pub line: usize,
    // the program's one tank of steps
    pub gas: Gas,
    // how much of a receipt to show under an error, once the program has asked for receipts
    pub receipts: Option<Limits>,
    // where spill reads its lines: standard input on the command line, a string in a browser
    pub input: &'a mut Input,
}

impl<'a> Runtime<'a> {
    pub fn new(input: &'a mut Input) -> Self {
        Self {
            line: 0,
            gas: Gas::new(),
            receipts: None,
            input,
        }
    }
}

// the lines spill reads, as the program asks for them: standard input on the command line, a
// string in a browser. the REPL reads its own lines from the same input, so the two share it.
// a byte-order mark can only come at the very start of the input, where Windows PowerShell
// puts one when it pipes text in, so it is dropped from the first line read and kept anywhere
// later, where it is the input's own text
pub struct Input {
    lines: Box<dyn BufRead>,
    started: bool,
}

impl Input {
    pub fn new(lines: impl BufRead + 'static) -> Self {
        Self {
            lines: Box::new(lines),
            started: false,
        }
    }

    // reads one line onto the end of line, like BufRead::read_line, and answers how many bytes
    // it read: 0 once the input has run out
    pub fn read_line(&mut self, line: &mut String) -> io::Result<usize> {
        let from = line.len();
        let read = self.lines.read_line(line)?;
        if !self.started {
            self.started = true;
            if line[from..].starts_with('\u{feff}') {
                line.drain(from..from + '\u{feff}'.len_utf8());
            }
        }
        Ok(read)
    }
}
