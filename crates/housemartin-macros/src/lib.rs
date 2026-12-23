//! The macro behind `housemartin::source!`: it reads a source from its folder when a program is
//! compiled. A program uses it through the crate `housemartin`.

#![forbid(unsafe_code)]

mod expansion;
mod folder;

/// The procedural macro behind `housemartin::source!`. A program uses `housemartin::source!`, and
/// not this macro.
///
/// The library's macro hands over its own path and then the literal. This example stands in for the
/// library with a module of its own.
///
/// ```
/// mod __private {
///     pub fn built_in_source(files: &[(&str, &[u8])]) -> usize {
///         files.len()
///     }
/// }
///
/// fn main() {
///     assert_eq!(housemartin_macros::source!(self "../../conformance/read/ignored-files/source"), 7);
/// }
/// ```
// The example above is the one test of this crate that runs this function, because an inline test
// cannot make the compiler's tokens (checked with Rust 1.99.1 on 23 December 2026).
#[proc_macro]
pub fn source(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let manifest_folder = std::env::var("CARGO_MANIFEST_DIR").ok();
    expansion::expand(manifest_folder.as_deref(), input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
