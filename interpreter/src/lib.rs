// the interpreter as a library: the pipeline from source text to output, with the reading
// and writing left to whoever runs it. the command line in main.rs prints as it goes; a
// browser collects everything into strings with Session::collect
mod ast;
mod environment;
mod error;
mod evaluator;
mod gas;
mod natives;
mod parser;
mod printer;
mod receipt;
mod runtime;
mod tokenizer;
mod tokens;
mod value;

use std::io;

use environment::Environment;
use parser::Parser;
use tokenizer::tokenizer;

pub use runtime::Input;

// the parser and evaluator recurse once per level of nesting, and the default main-thread
// stack is only 1 MB on Windows, so the command line runs the interpreter on a thread with a
// stack this big. parser::MAX_NESTING is sized to fit inside it
pub const STACK_BYTES: usize = 256 * 1024 * 1024;

// exit codes, following sysexits: 65 (EX_DATAERR) for a bad command line, unreadable file, or
// scan or parse error, and 70 (EX_SOFTWARE) for a runtime error or an interpreter failure
pub const EXIT_OK: u8 = 0;
pub const EXIT_BAD_INPUT: u8 = 65;
pub const EXIT_RUNTIME_ERROR: u8 = 70;

// what to do with a source, one per way of running the command line
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    // ./run <file>: run it, and only `spittin` prints
    Run,
    // ./run --eval <file>: run it, and every expression statement shows its value too
    Eval,
    // ./run --tokenize <file>: every token, without running anything
    Tokens,
    // ./run --parse <file>: the tree of every statement, without running anything
    Tree,
}

// where a run writes. each message is one or more lines, given without the final line ending:
// the command line prints it with println! or eprintln!, so the ending is the sink's to add
pub trait Sink {
    // standard output: values, tokens, and trees
    fn out(&mut self, message: &str);
    // standard error: scan, parse, and runtime errors
    fn err(&mut self, message: &str);
}

// how a run ended
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ending {
    // what the command line exits with: EXIT_OK, EXIT_BAD_INPUT, or EXIT_RUNTIME_ERROR
    pub exit_code: u8,
    // the receipt of a runtime error, when the program asked for receipts. it is also part of
    // the error written to standard error
    pub receipt: Option<String>,
    // the steps the program burned since its tank was filled, or None when nothing ran: in
    // token and tree mode, and for a source rejected before it could run
    pub gas_used: Option<u64>,
    // the size of that tank, or None when nothing ran or the program asked for no limit
    pub gas_tank: Option<u64>,
}

// everything a run wrote, gathered into strings exactly as the command line would print it
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: u8,
    pub receipt: Option<String>,
    pub gas_used: Option<u64>,
    pub gas_tank: Option<u64>,
}

// how far a session lets a program go before stopping it with an error of its own. the
// parser and evaluator recurse on the stack the session runs on, and overflowing that stack
// aborts the whole process, so a program is stopped well before it can
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    // how much of the stack calls may fill before the next one is a stack overflow
    pub call_stack_bytes: usize,
    // the deepest a statement's tree may get, counting each enclosing block and each
    // expression level. past it the source is rejected with a syntax error
    pub max_nesting: usize,
    // added after the number in that syntax error, to say whose limit it is: empty on the
    // command line, " in the browser" for the site
    pub nesting_note: &'static str,
}

impl Limits {
    // the command line's limits for a stack of stack_bytes: calls may fill three quarters of
    // it, and the quarter held back is for the last call's own body, which the parser limits
    // to parser::MAX_NESTING levels
    pub const fn for_stack(stack_bytes: usize) -> Self {
        Self {
            call_stack_bytes: stack_bytes / 4 * 3,
            max_nesting: parser::MAX_NESTING,
            nesting_note: "",
        }
    }
}

// one global scope that runs share, so a binding made by one run is there for the next: a
// REPL line, in practice. a file gets a session of its own
pub struct Session {
    environment: Environment,
    limits: Limits,
}

impl Session {
    // stack_bytes is the size of the stack the session runs on: STACK_BYTES for the command
    // line. every call runs on that stack, so a motion that never stops calling itself would
    // otherwise overflow it and abort the process
    pub fn new(stack_bytes: usize) -> Self {
        Self::with_limits(Limits::for_stack(stack_bytes))
    }

    // a session with limits of its own, for a host whose stack is not what the command line
    // assumes: a browser, whose engine keeps a smaller stack beside the module's
    pub fn with_limits(limits: Limits) -> Self {
        Self {
            environment: natives::globals(),
            limits,
        }
    }

    // files and REPL lines share the same scan, parse, and evaluation path. spill reads its
    // lines from input one at a time, as the program asks for them
    pub fn run(&self, source: &str, mode: Mode, sink: &mut dyn Sink, input: &mut Input) -> Ending {
        let ending = |exit_code| Ending {
            exit_code,
            receipt: None,
            gas_used: None,
            gas_tank: None,
        };

        // a byte-order mark at the very start says how the text is encoded, not what it says.
        // Notepad can save one, and Windows PowerShell adds one when it pipes text in, so it is
        // skipped here, for the command line and the browser alike, rather than reported as an
        // unexpected character on line 1
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        let scanned = tokenizer(source);
        if !scanned.errors.is_empty() {
            // token mode also reports the tokens preceding the first scan error
            if let Mode::Tokens = mode
                && let Some(end) = scanned.first_error_at
            {
                for token in &scanned.tokens[..end] {
                    sink.err(&format!("{token:#?}"));
                }
            }
            for error in scanned.errors {
                sink.err(&format!("Error: {error}"));
            }
            return ending(EXIT_BAD_INPUT);
        }
        if let Mode::Tokens = mode {
            for token in scanned.tokens {
                sink.out(&format!("{token:#?}"));
            }
            return ending(EXIT_OK);
        }

        // reject the whole source before printing trees or evaluating expressions
        let mut parser = Parser::new(
            scanned.tokens,
            self.limits.max_nesting,
            self.limits.nesting_note,
        );
        let program = match parser.parse() {
            Ok(program) => program,
            Err(errors) => {
                for error in errors {
                    sink.err(&error.message);
                }
                return ending(EXIT_BAD_INPUT);
            }
        };
        // the two execution modes differ only in what a bare expression statement does
        let output = match mode {
            Mode::Tree => {
                printer::print(&program, |tree| sink.out(&tree));
                return ending(EXIT_OK);
            }
            Mode::Eval => evaluator::Output::EveryValue,
            Mode::Run => evaluator::Output::PrintOnly,
            // token mode has already returned, before parsing
            Mode::Tokens => unreachable!(),
        };
        let (result, gas) = evaluator::evaluate(
            &program,
            &self.environment,
            output,
            input,
            self.limits.call_stack_bytes,
            |value| sink.out(&value.to_string()),
        );
        let (exit_code, receipt) = match result {
            Ok(()) => (EXIT_OK, None),
            Err(error) => {
                sink.err(&error.to_string());
                (EXIT_RUNTIME_ERROR, error.receipt)
            }
        };
        Ending {
            exit_code,
            receipt,
            gas_used: Some(gas.used()),
            gas_tank: gas.size(),
        }
    }

    // runs a source and gathers what it wrote, for a host with no terminal of its own. spill
    // reads the lines of input, and nil once they run out
    pub fn collect(&self, source: &str, input: &str, mode: Mode) -> Outcome {
        let mut written = Collected::default();
        let mut input = Input::new(io::Cursor::new(input.to_owned()));
        let ending = self.run(source, mode, &mut written, &mut input);
        Outcome {
            stdout: written.stdout,
            stderr: written.stderr,
            exit_code: ending.exit_code,
            receipt: ending.receipt,
            gas_used: ending.gas_used,
            gas_tank: ending.gas_tank,
        }
    }
}

// a sink that keeps each message, with the line ending println! would have added
#[derive(Default)]
struct Collected {
    stdout: String,
    stderr: String,
}

impl Sink for Collected {
    fn out(&mut self, message: &str) {
        self.stdout.push_str(message);
        self.stdout.push('\n');
    }

    fn err(&mut self, message: &str) {
        self.stderr.push_str(message);
        self.stderr.push('\n');
    }
}
