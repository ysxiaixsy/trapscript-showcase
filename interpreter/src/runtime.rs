use std::io::BufRead;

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
    pub input: &'a mut dyn BufRead,
}

impl<'a> Runtime<'a> {
    pub fn new(input: &'a mut dyn BufRead) -> Self {
        Self {
            line: 0,
            gas: Gas::new(),
            receipts: None,
            input,
        }
    }
}
