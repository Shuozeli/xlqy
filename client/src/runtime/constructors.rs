//! The linker's start-up code, run once.
//!
//! Bevy's type registrations are static constructors, and the linker collects
//! them in `__wasm_call_ctors`. When no code of the module calls that function,
//! the linker takes the module for a program that is entered once, and puts a
//! call to it in front of every exported function. wasm-bindgen enters its
//! small exports for each JavaScript object it takes or gives back, so all of
//! the constructors ran hundreds of times in each frame (1.8 of 20 ms on an
//! ARM desktop). One call from here is enough to stop that; see "WebAssembly
//! and constructors" in the documentation of `inventory`.

extern "C" {
    fn __wasm_call_ctors();
}

/// Call this first in `main`, and nowhere else.
pub(crate) fn run() {
    // SAFETY: the linker makes this function, it takes and returns nothing,
    // and the constructors of `inventory` may run before anything else.
    unsafe { __wasm_call_ctors() }
}
