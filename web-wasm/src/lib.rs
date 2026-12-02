// the interpreter for a browser: one function that runs a source and hands back everything it
// wrote, exactly as the command line would have printed it
use js_sys::{Object, Reflect};
use trapscript::{Limits, Mode, Session};
use wasm_bindgen::prelude::*;

include!("stack.rs");

// how far a program may go in a browser. the module's own stack (STACK_BYTES) is roomy, but
// every call in the module also takes a frame on the JavaScript engine's native stack, which a
// page can't set: about 1 MB in Chrome, where a simple recursive motion overflowed it at about
// 600 calls deep and nested parentheses at about 280 levels, ending the run in a RangeError
// with its output lost. these limits stop a program well before that, with the interpreter's
// own errors. measured in Chrome, in a module worker, on a fresh instance and on one whose
// code the engine had already optimized:
// - calls: 544 KB of the module's stack is 424 calls of
//   `motion depth(n) { ong (n == 0) { typeshi 0; } typeshi depth(n - 1) + 1; }`. the engine's
//   stack ran out between 590 and 800 KB, depending on the shape of the motion. a body 200
//   blocks deep still runs at the bottom of the deepest recursion; 200 nested ongs there
//   don't, and end in the RangeError, which the site reports as its own failure
// - nesting: 200 levels, against the about 280 at which parsing ran out
const LIMITS: Limits = Limits {
    call_stack_bytes: 544 * 1024,
    max_nesting: 200,
    nesting_note: " in the browser",
};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
export type Mode = "run" | "eval" | "tokens" | "tree";

export interface Outcome {
  stdout: string;
  stderr: string;
  exit: number;
  gasUsed: number | null;
  gasTank: number | null;
  receipt: string | null;
}
"#;

// runs source in a fresh session. mode is what the command line's flag would be: "run" for
// none, "eval" for --eval, "tokens" for --tokenize, and "tree" for --parse. spill reads the
// lines of input, then nil. an unknown mode throws. so can a program too deep for the engine's
// own stack (a RangeError) that LIMITS didn't catch, and that leaves this instance's stack
// pointer where the error found it: load the module again before running anything else
#[wasm_bindgen(unchecked_return_type = "Outcome")]
pub fn run(
    source: &str,
    input: &str,
    #[wasm_bindgen(unchecked_param_type = "Mode")] mode: &str,
) -> Result<JsValue, JsValue> {
    let mode = match mode {
        "run" => Mode::Run,
        "eval" => Mode::Eval,
        "tokens" => Mode::Tokens,
        "tree" => Mode::Tree,
        _ => return Err(JsError::new(&format!("Unknown mode: {mode}")).into()),
    };
    let outcome = Session::with_limits(LIMITS).collect(source, input, mode);

    // a plain object, so it can be logged, spread, and posted from a worker
    let object = Object::new();
    let set = |key: &str, value: JsValue| Reflect::set(&object, &key.into(), &value);
    let number = |value: Option<u64>| value.map_or(JsValue::NULL, |n| (n as f64).into());
    let text = |value: Option<String>| value.map_or(JsValue::NULL, JsValue::from);
    set("stdout", outcome.stdout.into())?;
    set("stderr", outcome.stderr.into())?;
    set("exit", outcome.exit_code.into())?;
    set("gasUsed", number(outcome.gas_used))?;
    set("gasTank", number(outcome.gas_tank))?;
    set("receipt", text(outcome.receipt))?;
    Ok(object.into())
}
