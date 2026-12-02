// the size of the module's stack, in bytes, which build.rs passes to the linker. the default
// is 1 MB, far too little: 10,000 nested parentheses, the most parser::MAX_NESTING allows,
// need more than 20 MB to parse and run, and 32 MB leaves room to spare. calls may fill three
// quarters of it, which is about 28,000 calls deep, against the 10,000 the tests ask for.
// the JavaScript engine keeps a stack of its own beside this one, and it grows about as fast:
// a host must give it about as much, or a deep program ends in a RangeError instead
pub const STACK_BYTES: usize = 32 * 1024 * 1024;
