//! A mark is one row of the ledger that says whether the data of the target may be destroyed.

use housemartin_core::RowKind;

use crate::run::Runner;
use crate::run::error::RunError;
use crate::run::ledger_writer::{LedgerWriter, row_not_written};

/// Whether the data of a target may be destroyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mark {
    /// The data may be destroyed: the command `down` asks no question, and a rebuild is allowed.
    Disposable,
    /// The data may not be destroyed. A target with no mark is protected too.
    Protected,
}

impl Runner {
    /// Marks the target, under the lock, and returns whether that wrote a row. A target that
    /// already has the mark gets none. The first run on a target creates the ledger.
    ///
    /// # Errors
    ///
    /// The first thing that ended the run. [`RunError::kind`] names it.
    pub async fn mark(&self, mark: Mark) -> Result<bool, RunError> {
        let kind = match mark {
            Mark::Disposable => RowKind::Disposable,
            Mark::Protected => RowKind::Protected,
        };
        self.under_lock(None, async |run| {
            let (mut writer, state) = LedgerWriter::open(run).await?;
            let is_new = state.is_disposable() != (mark == Mark::Disposable);
            if is_new {
                let written = writer.write(writer.row(kind, 0, "")).await;
                written.map_err(row_not_written("write the row of the mark"))?;
            }
            Ok(is_new)
        })
        .await
    }
}
