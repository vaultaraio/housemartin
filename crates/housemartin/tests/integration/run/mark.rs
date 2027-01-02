//! A mark against a real server: the row that it writes, when it writes none, and what it leaves
//! as it was.

use housemartin::{ListedState, Mark, RunError, UpCommand};

use super::failure::one_table;
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand, macro_build};

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_mark_writes_one_row_and_the_same_mark_again_writes_none() {
    let target = Target::new().await;
    let runner = housemartin::runner!(target.client.clone(), target.source(&[]))
        .with_label("a scratch target");

    let wrote = runner.mark(Mark::Protected).await;

    assert_eq!(wrote, Ok(false));
    assert!(target.has_table(&target.ledger, "ledger").await);
    assert_eq!(target.rows().await, []);

    assert_eq!(runner.mark(Mark::Disposable).await, Ok(true));
    let status = runner.status().await.expect("the status succeeds");
    assert!(status.ledger().is_disposable());
    assert_eq!(runner.mark(Mark::Disposable).await, Ok(false));
    assert_eq!(runner.mark(Mark::Protected).await, Ok(true));

    let status = runner.status().await.expect("the status succeeds");
    assert!(!status.ledger().is_disposable());
    let written = target.written_by(macro_build(), "a scratch target").await;
    assert_eq!(
        target.rows().await,
        [
            written.row(1, "disposable", 0, ""),
            written.row(2, "protected", 0, "")
        ]
    );
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_mark_is_refused_while_another_run_holds_the_lock() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;

    let error = housemartin::runner!(target.client.clone(), target.source(&[]))
        .mark(Mark::Disposable)
        .await
        .expect_err("another run holds the lock");

    assert_eq!(
        error,
        RunError::Locked {
            database: target.ledger.clone(),
            holder: Box::new(holder_by_hand()),
        }
    );
    assert!(!target.has_table(&target.ledger, "ledger").await);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_mark_changes_no_migration_and_the_next_up_sends_only_what_is_pending() {
    let target = Target::new().await;
    let (_, first) = one_table(&target);
    target.up(&first).await;

    housemartin::runner!(target.client.clone(), target.source(&first))
        .mark(Mark::Disposable)
        .await
        .expect("the mark succeeds");

    let second = format!(
        "CREATE TABLE {}.second (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
         -- housemartin:irreversible\n",
        target.data
    );
    let mut files = first.to_vec();
    files.push(("0002_second.sql", second));
    let runner = housemartin::runner!(target.client.clone(), target.source(&files));
    let status = runner.status().await.expect("the status succeeds");
    let states: Vec<ListedState> = status
        .listing()
        .migrations()
        .iter()
        .map(|migration| migration.state())
        .collect();
    assert_eq!(states, [ListedState::Applied, ListedState::Pending]);

    let applied = runner.up(UpCommand::All).await.expect("the up succeeds");

    let versions: Vec<u64> = applied
        .migrations()
        .iter()
        .map(|migration| migration.version().get())
        .collect();
    assert_eq!(versions, [2]);
    assert_eq!(
        target.kinds().await,
        [
            "started",
            "finished",
            "applied",
            "disposable",
            "started",
            "finished",
            "applied"
        ]
    );
}
