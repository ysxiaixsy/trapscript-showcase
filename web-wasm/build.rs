include!("src/stack.rs");

// the module's stack is set when it is linked, from the same number the interpreter is told,
// so the two can never disagree
fn main() {
    println!("cargo:rerun-if-changed=src/stack.rs");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo:rustc-link-arg-cdylib=-zstack-size={STACK_BYTES}");
    }
}
