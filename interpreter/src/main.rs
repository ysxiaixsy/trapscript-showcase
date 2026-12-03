use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
    thread,
};
use trapscript::{EXIT_BAD_INPUT, EXIT_RUNTIME_ERROR, Input, Mode, STACK_BYTES, Session, Sink};

// The command forms, each shown after the name the interpreter was started under.
const USAGE_FORMS: [&str; 10] = [
    "",
    " --tokenize",
    " --parse",
    " <source-file>",
    " --tokenize <source-file>",
    " --parse <source-file>",
    " --eval <source-file>",
    " --eval",
    " --version",
    " --help",
];

// Usage names the command the way it was typed. The run script says it was used by setting
// TRAPSCRIPT_COMMAND to ./run. Started any other way, the name is the binary's own file name,
// such as trapscript once installed, or cmsc-124-rust after cargo install. Windows runs a
// program without its .exe being typed, so there a trailing .exe, in any case, is left off.
fn command_name() -> String {
    if let Ok(name) = env::var("TRAPSCRIPT_COMMAND")
        && !name.is_empty()
    {
        return name;
    }
    let started_as = env::args_os().next();
    let Some(file_name) = started_as
        .as_deref()
        .map(Path::new)
        .and_then(Path::file_name)
    else {
        return env!("CARGO_PKG_NAME").to_string();
    };
    let mut name = file_name.to_string_lossy().into_owned();
    if cfg!(windows) && name.len() > 4 {
        let extension_at = name.len() - 4;
        if name.is_char_boundary(extension_at) && name[extension_at..].eq_ignore_ascii_case(".exe")
        {
            name.truncate(extension_at);
        }
    }
    name
}

fn usage() -> String {
    let name = command_name();
    let mut text = String::from("Usage:");
    for form in USAGE_FORMS {
        text.push_str(&format!("\n  {name}{form}"));
    }
    text
}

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
            println!("{}", usage());
            return ExitCode::SUCCESS;
        }
        Some("--version") => {
            if args.next().is_some() {
                return usage_error("--version does not take a source file");
            }
            println!("TrapScript {}", env!("CARGO_PKG_VERSION"));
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
                // spill reads standard input a line at a time, as the program asks for it
                let mut input = Input::new(io::stdin().lock());
                let ending =
                    Session::new(STACK_BYTES).run(&source, mode, &mut Terminal, &mut input);
                ExitCode::from(ending.exit_code)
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
    eprintln!("Error: {message}\n{}", usage());
    ExitCode::from(EXIT_BAD_INPUT)
}

fn repl(mode: Mode) {
    // One session for the whole REPL: a runtime error ends a line, not its variables.
    let session = Session::new(STACK_BYTES);
    // The REPL's lines and spill's come from the same standard input, read through one Input.
    let mut input = Input::new(io::stdin().lock());
    loop {
        print!("> ");
        if let Err(error) = io::stdout().flush() {
            eprintln!("Error: Failed to write prompt: {error}");
            break;
        }

        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                // Trim only the line ending; spaces may belong to a string.
                let line = line.trim_end_matches(['\r', '\n']);
                session.run(line, mode, &mut Terminal, &mut input);
            }
            Err(error) => {
                eprintln!("Error: Failed to read input: {error}");
                break;
            }
        }
    }
    println!();
}
