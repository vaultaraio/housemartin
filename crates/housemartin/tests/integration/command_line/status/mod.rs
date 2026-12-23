//! `status` shows what a target holds, as text or as JSON.

mod failure;
mod listing;
mod reasons;
mod shown;

use std::collections::BTreeMap;

use housemartin::{Source, UpCommand};

use crate::target::Target;

fn irreversible(sql: &str) -> String {
    format!("{sql};\n-- housemartin:irreversible\n")
}

/// Two irreversible migrations.
fn two_files() -> [(&'static str, String); 2] {
    ["0001_first.sql", "0002_second.sql"].map(|file| (file, irreversible("SELECT 1")))
}

/// A source with timestamp numbering whose settings name the ledger database of the target.
fn timestamp_source(target: &Target, files: &[(&str, String)]) -> Source {
    let settings = format!(
        "numbering = \"timestamp\"\nledger_database = \"{}\"\n",
        target.ledger
    );
    let mut all = BTreeMap::from([(String::from("housemartin.toml"), settings.into_bytes())]);
    for (name, text) in files {
        all.insert((*name).to_owned(), text.clone().into_bytes());
    }
    Source::read(all).unwrap_or_else(|error| panic!("the test's source is refused: {error}"))
}

/// Applies every migration of the source, which must succeed.
async fn up(target: &Target, source: Source) {
    housemartin::runner!(target.client.clone(), source)
        .up(UpCommand::All)
        .await
        .unwrap_or_else(|error| panic!("the up fails: {error}"));
}
