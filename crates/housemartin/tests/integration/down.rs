//! A `down` against a real server. It sends the stored down, so it needs no migration file.

use std::num::NonZeroU64;

use housemartin::{DownCommand, Runner, UpCommand};

use super::target::Target;

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_sends_the_stored_down_and_records_every_row() {
    let target = Target::new().await;
    let data = &target.data;
    let migration = |table: &str| {
        format!(
            "CREATE TABLE {data}.{table} (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
             -- housemartin:down\nDROP TABLE {data}.{table};\n"
        )
    };
    let source = target.source(&[
        ("0001_first.sql", migration("first")),
        ("0002_second.sql", migration("second")),
    ]);
    housemartin::runner!(target.client.clone(), source)
        .up(UpCommand::All)
        .await
        .expect("the up succeeds");
    let runner = Runner::new(
        target.client.clone(),
        target.source(&[]),
        "a build of its own",
    )
    .with_label("why the run was made");

    let plan = runner
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect("the down succeeds");

    assert_eq!(plan.migrations().len(), 1);
    let run = target
        .written_by("a build of its own", "why the run was made")
        .await;
    let drop = format!("DROP TABLE {data}.second");
    let row = |seq, kind| run.row(seq, kind, 2, "second");
    let expected = [
        row(7, "started").statement("down", 1, &drop),
        row(8, "finished").statement("down", 1, ""),
        row(9, "reverted"),
    ];
    assert_eq!(target.rows_without_times().await[6..], expected);
    assert!(target.has_table(data, "first").await);
    assert!(!target.has_table(data, "second").await);
    let state = target.state().await;
    let applied: Vec<bool> = state
        .migrations()
        .values()
        .map(|state| state.applied().is_some())
        .collect();
    assert_eq!(applied, [true, false]);
    assert!(!target.has_lock().await);
}
