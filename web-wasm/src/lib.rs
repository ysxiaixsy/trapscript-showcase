// the interpreter for a browser: one function that runs a source and hands back everything it
// wrote, exactly as the command line would have printed it
use js_sys::{Object, Reflect};
use trapscript::{Mode, Session};
use wasm_bindgen::prelude::*;

include!("stack.rs");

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
// lines of input, then nil. an unknown mode throws. so does a program too deep for the
// engine's own stack (a RangeError), and that leaves this instance's stack pointer where the
// error found it: load the module again before running anything else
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
    let outcome = Session::new(STACK_BYTES).collect(source, input, mode);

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
