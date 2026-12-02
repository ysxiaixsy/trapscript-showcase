use crate::error::{Failed, RuntimeError, Stop};
use crate::value::{Stash, Value};

// how much of a receipt to show, set by receipts(depth, width). None means no limit
#[derive(Clone, Copy)]
pub struct Limits {
    // how many places of the trail to show, innermost first
    pub depth: Option<usize>,
    // how many characters of each value to show
    pub width: Option<usize>,
}

// the receipt for an error that reached the top of the program: what failed and with which
// values, then every motion and spin it passed through on the way out. whatever is cut short
// says so, so a receipt never hides anything silently
pub fn render(error: &RuntimeError, limits: Limits) -> String {
    let mut lines = Vec::new();
    if let Some(failed) = &error.failed {
        lines.push(failed_line(failed, limits.width));
    }

    let trail = collapse(&error.trail, limits.width);
    let shown = limits.depth.unwrap_or(trail.len()).min(trail.len());
    lines.extend(trail[..shown].iter().cloned());
    if shown < trail.len() {
        lines.push(format!("\u{2026} {} more", trail.len() - shown));
    }

    if lines.is_empty() {
        lines.push("at the top level, outside any motion or spin".to_string());
    }
    let mut text = String::from("  receipt:");
    for line in lines {
        text.push_str("\n    ");
        text.push_str(&line);
    }
    text
}

fn failed_line(failed: &Failed, width: Option<usize>) -> String {
    match failed {
        Failed::Binary {
            left,
            operator,
            right,
        } => format!(
            "{} {operator} {}",
            preview(left, width),
            preview(right, width)
        ),
        Failed::Unary { operator, right } => format!("{operator}{}", preview(right, width)),
        Failed::Call { callee, arguments } => {
            let name = match callee {
                Value::Function(function) => function.declaration.name.lexeme.clone(),
                Value::Native(native) => native.name.to_string(),
                other => preview(other, width),
            };
            let arguments: Vec<String> = arguments.iter().map(|a| preview(a, width)).collect();
            format!("{name}({})", arguments.join(", "))
        }
    }
}

// one line per place in the trail. a run of identical places, as deep recursion makes, becomes
// one line that says how many more times it repeated, the way Python's tracebacks do
fn collapse(trail: &[Stop], width: Option<usize>) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut index = 0;
    while index < trail.len() {
        let mut repeats = 0;
        while index + repeats + 1 < trail.len()
            && same_place(&trail[index], &trail[index + repeats + 1])
        {
            repeats += 1;
        }
        let mut line = stop_line(&trail[index], width);
        if repeats > 0 {
            let times = if repeats == 1 { "time" } else { "times" };
            line.push_str(&format!(" (repeated {repeats} more {times})"));
        }
        lines.push(line);
        index += repeats + 1;
    }
    lines
}

// the same motion called from the same line, or the same spin. the arguments may differ, as
// they do in recursion, and the line shown keeps the innermost call's
fn same_place(a: &Stop, b: &Stop) -> bool {
    match (a, b) {
        (
            Stop::Call {
                name: a, line: x, ..
            },
            Stop::Call {
                name: b, line: y, ..
            },
        ) => a == b && x == y,
        (Stop::Spin { line: x }, Stop::Spin { line: y })
        | (Stop::Deal { line: x }, Stop::Deal { line: y }) => x == y,
        _ => false,
    }
}

fn stop_line(stop: &Stop, width: Option<usize>) -> String {
    match stop {
        Stop::Call {
            name,
            params,
            arguments,
            line,
        } => {
            let given = match arguments {
                Some(arguments) => params
                    .iter()
                    .zip(arguments)
                    .map(|(param, argument)| format!("{param} = {}", preview(argument, width)))
                    .collect::<Vec<_>>()
                    .join(", "),
                // receipts were turned on inside this call, after its arguments were bound
                None if !params.is_empty() => "arguments not kept".to_string(),
                None => String::new(),
            };
            format!("in {name}({given}), called from line {line}")
        }
        Stop::Spin { line } => format!("in spin at line {line}"),
        Stop::Deal { line } => format!("in deal at line {line}, run back"),
    }
}

// a value as the receipt shows it: strings in quotes so "5" and 5 look different, and anything
// longer than the width cut short with a label saying how much was left out
pub fn preview(value: &Value, width: Option<usize>) -> String {
    preview_inner(value, width, &mut Vec::new())
}

fn preview_inner(value: &Value, width: Option<usize>, open: &mut Vec<*const Stash>) -> String {
    match value {
        Value::String(text) => {
            let length = text.chars().count();
            match width {
                Some(width) if length > width => {
                    let kept: String = text.chars().take(width).collect();
                    let quoted = format!("{kept:?}");
                    format!(
                        "{}\u{2026}\" ({length} characters)",
                        &quoted[..quoted.len() - 1]
                    )
                }
                _ => format!("{text:?}"),
            }
        }
        Value::Stash(stash) => {
            let address = std::rc::Rc::as_ptr(stash);
            if open.contains(&address) {
                return "[...]".to_string();
            }
            open.push(address);
            let items = stash.items.borrow();
            let mut text = String::from("[");
            for (index, item) in items.iter().enumerate() {
                if let Some(width) = width
                    && index > 0
                    && text.chars().count() > width
                {
                    text.push_str(&format!(", \u{2026} {} more", items.len() - index));
                    break;
                }
                if index > 0 {
                    text.push_str(", ");
                }
                text.push_str(&preview_inner(item, width, open));
            }
            open.pop();
            text.push(']');
            text
        }
        other => other.to_string(),
    }
}
