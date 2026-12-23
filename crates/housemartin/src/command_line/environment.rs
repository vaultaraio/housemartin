//! The one place that reads a variable of the environment, so that a test can give variables of
//! its own and set none in its process.

use std::collections::BTreeMap;
use std::ffi::OsString;

use super::error::CommandLineError;

/// Where the command line reads the variables of the environment.
#[derive(Debug, Clone)]
pub enum Environment {
    /// The environment of this process.
    OfProcess,
    /// These variables and no others.
    Given(BTreeMap<String, OsString>),
}

impl Environment {
    /// The value of a variable, or `None` when it is not set.
    pub(super) fn variable(&self, name: &'static str) -> Result<Option<String>, CommandLineError> {
        let value = match self {
            Self::OfProcess => std::env::var_os(name),
            Self::Given(variables) => variables.get(name).cloned(),
        };
        value
            .map(OsString::into_string)
            .transpose()
            .map_err(|_| CommandLineError::VariableNotUtf8 { name })
    }
}
