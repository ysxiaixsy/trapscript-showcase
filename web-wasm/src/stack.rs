// the size of the module's stack, in bytes, which build.rs passes to the linker. the default
// is 1 MB. the interpreter's own limits (LIMITS in lib.rs) keep a program to well under 1 MB of
// it, but code without a limit of its own, like printing a stash nested very deep, can still
// recurse until something runs out. every frame here also takes one on the JavaScript engine's
// native stack, which is about 1 MB, so with 32 MB here the engine's stack always runs out
// first, as a RangeError the site can report, instead of the module's stack running into its
// own memory
pub const STACK_BYTES: usize = 32 * 1024 * 1024;
