use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
    thread,
};
use trapscript::{EXIT_BAD_INPUT, EXIT_RUNTIME_ERROR, Mode, STACK_BYTES, Session, Sink};

const USAGE: &str = "Usage:\n  ./run\n  ./run --tokenize\n  ./run --parse\n  ./run <source-file>\n  ./run --tokenize <source-file>\n  ./run --parse <source-file>\n  ./run --eval <source-file>\n  ./run --eval\n  ./run --help";

// The terminal: every message is printed the moment it is written.
struct Terminal;

impl Sink for Terminal {
    fn out(&mut self, message: &str) {
        println!("{message}");
    }

    fn err(&mut self, message: &str) {
        eprintln!("{message}");
    }
}

fn main() -> ExitCode {
    let interpreter = match thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(run_cli)
    {
        Ok(interpreter) => interpreter,
        Err(error) => {
            eprintln!("Error: Failed to start the interpreter: {error}");
            return ExitCode::from(EXIT_RUNTIME_ERROR);
        }
    };
    // Joining only fails after a panic, which has already printed its own message.
    interpreter
        .join()
        .unwrap_or(ExitCode::from(EXIT_RUNTIME_ERROR))
}

fn run_cli() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(first) = args.next() else {
        repl(Mode::Eval);
        return ExitCode::SUCCESS;
    };

    let (mode, path) = match first.to_str() {
        Some("--help") => {
            if args.next().is_some() {
                return usage_error("--help does not take a source file");
            }
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some("--tokenize") => (Mode::Tokens, args.next()),
        Some("--parse") => (Mode::Tree, args.next()),
        Some("--eval") => (Mode::Eval, args.next()),
        _ if first.to_string_lossy().starts_with('-') => {
            return usage_error(&format!("Unknown flag: {}", first.to_string_lossy()));
        }
        _ => (Mode::Run, Some(first)),
    };
    if args.next().is_some() {
        return usage_error("Too many arguments: expected one source file");
    }

    if let Some(path) = path {
        match fs::read_to_string(&path) {
            Ok(source) => {
                ExitCode::from(Session::new().run(&source, mode, &mut Terminal).exit_code)
            }
            Err(error) => {
                eprintln!(
                    "Error: Failed to read '{}': {error}",
                    Path::new(&path).display()
                );
                ExitCode::from(EXIT_BAD_INPUT)
            }
        }
    } else {
        repl(mode);
        ExitCode::SUCCESS
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("Error: {message}\n{USAGE}");
    ExitCode::from(EXIT_BAD_INPUT)
}

fn repl(mode: Mode) {
    // One session for the whole REPL: a runtime error ends a line, not its variables.
    let session = Session::new();
    loop {
        print!("> ");
        if let Err(error) = io::stdout().flush() {
            eprintln!("Error: Failed to write prompt: {error}");
            break;
        }

        let mut line = String::new();
        match io::stdin().read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                // Trim only the line ending; spaces may belong to a string.
                session.run(line.trim_end_matches(['\r', '\n']), mode, &mut Terminal);
            }
            Err(error) => {
                eprintln!("Error: Failed to read input: {error}");
                break;
            }
        }
    }
    println!();
}
