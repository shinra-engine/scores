//! ABC notation <https://abcnotation.com/wiki/abc:standard:v2.1>.

mod emit;
mod parse;

pub(crate) use emit::clef;
pub use emit::emit;
pub use parse::parse;
