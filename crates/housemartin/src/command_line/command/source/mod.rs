//! The two commands that work on the source alone and send no request: `check` and `new`.

mod check;
mod new;

pub(super) use self::check::check;
pub(crate) use self::new::new_migration;
