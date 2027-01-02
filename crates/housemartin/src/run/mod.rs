//! The runner takes a lock before writing to the ledger. A status, a history or a dry run only
//! reads.

mod command;
mod error;
mod ledger;
mod ledger_writer;
mod lock;
mod parse_check;
mod request_error;
mod revision;
mod statement;

use clickhouse::Client;
use clickhouse::query::Query;
use clickhouse::sql::Identifier;
use housemartin_core::{Settings, Source};

use error::request_failed;

pub use command::{History, HistoryRow, Mark, PreparedDown, Resolution, Status};
pub use error::{LockHolder, RunError, StatementWithNoOutcome};
pub use request_error::RequestError;
pub use revision::{InvalidLedgerRevision, LedgerRevision};

/// Carries out an `up`, a `down`, an adopt or a rebuild on one target, records a person's
/// `resolve`, clears a stale lock with `unlock`, sets a `mark` and looks with `status` and
/// `history`. A dry run shows what an `up`, a `down` or an adopt would do.
///
/// Each command asks the server for its current database and uses that name for every subsequent
/// request. The first run records it on the ledger. A different name gives
/// [`RunError::DatabaseDiffers`], even when all table names in the migrations are qualified.
/// A ledger without a recognized binding gives [`RunError::LedgerNotBound`]. Verify the original
/// database before following the recovery steps in the README.
///
/// A cached ledger can make an applied migration look pending, so the runner sends
/// `use_query_cache=0` with every request. It leaves the caller's client and any
/// `SETTINGS` clause in a migration unchanged.
///
/// Before it changes anything, a command can end with [`RunError::ClusterNotNamed`] on a server
/// of a cluster when no cluster is named, or with [`RunError::ClusterDiffers`] when the ledger was
/// made with a cluster named and now none is, or the other way round. With
/// [`Runner::with_cluster`], a run can also end with [`RunError::ClusterNotWhole`].
#[derive(Debug, Clone)]
pub struct Runner {
    client: Client,
    source: Source,
    build: String,
    label: String,
    ledger_database: String,
    cluster: Option<String>,
}

/// A command uses the same current database even if the user's default changes between requests.
struct Target<'a> {
    client: Client,
    /// Reads and writes the rows of the ledger. With a cluster named, its settings make a read
    /// through any server give each row that the servers of the cluster confirmed.
    ledger_client: Client,
    cluster: Option<&'a str>,
    current_database: String,
    ledger_database: &'a str,
    build: &'a str,
    label: &'a str,
    format: u16,
}

/// Every row of this run is written under this lock.
#[derive(Clone, Copy)]
struct LockedRun<'a> {
    target: &'a Target<'a>,
    holder: &'a LockHolder,
}

impl Runner {
    /// Makes a runner that works through `client`, which keeps its address, credentials and
    /// database. The source also names the database of the ledger, unless
    /// [`Runner::with_ledger_database`] gives another.
    /// Use [`Client::with_database`] to select the current database explicitly. Otherwise a change
    /// to a user's default can select a different database on the next command.
    ///
    /// `build` is the text that names the calling program on every row of the ledger. The macro
    /// [`runner!`](crate::runner) fills it in from the calling package.
    #[must_use]
    pub fn new(client: Client, source: Source, build: impl Into<String>) -> Self {
        let ledger_database = source.settings().ledger_database().to_string();
        Self {
            client,
            source,
            build: build.into(),
            label: String::new(),
            ledger_database,
            cluster: None,
        }
    }

    /// Keeps one ledger and one lock for all servers of a cluster. `name` is its name in the
    /// configuration of the servers. Each server needs the cluster there, and a keeper.
    /// `up`, `down`, `adopt`, `rebuild`, `resolve`, `unlock` and `mark` need every server alive.
    /// Migrations are sent as they are written, so a statement that must run on every server
    /// says `ON CLUSTER` itself. An empty name names no cluster.
    #[must_use]
    pub fn with_cluster(mut self, name: impl Into<String>) -> Self {
        self.cluster = Some(name.into()).filter(|name| !name.is_empty());
        self
    }

    /// Sets the label that every row of a run holds, and the lock too. It is empty unless set,
    /// and it is stored as given.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Keeps the ledger and lock in the database `name`. Every command uses this
    /// database in place of the one named in the source's settings.
    ///
    /// It is for runs that work on different data: tests that run side by side on one server, and
    /// one source on targets that each keep their ledger under a name of their own.
    ///
    /// The name follows the rule of the setting `ledger_database`: the letters `A` to `Z` and `a`
    /// to `z`, digits and underscores, not empty, and no digit first.
    ///
    /// **A ledger of its own is a lock of its own.** Two runs with different ledger databases do
    /// not see each other's lock or rows. So two such runs that change the same
    /// tables are not kept apart, and neither knows what the other applied. Give every runner that
    /// works on the same data the same name, because a runner with another name finds an empty
    /// ledger, and its `up` would send every migration again.
    ///
    /// In the example each test also has a database of its own for its tables. A migration that
    /// names its tables without a database makes them in the database of the client (checked with
    /// ClickHouse 27.1.1.785 and version 0.15.3 of `clickhouse` on 23 December 2026).
    ///
    /// ```no_run
    /// use housemartin::UpCommand;
    /// use housemartin::clickhouse::Client;
    ///
    /// /// Gives one test a database and a ledger of its own, and applies the migrations there.
    /// async fn migrated(test: &str) -> Result<Client, Box<dyn std::error::Error>> {
    ///     let server = Client::default().with_url("http://localhost:8123");
    ///     server
    ///         .query(&format!("CREATE DATABASE IF NOT EXISTS {test}"))
    ///         .execute()
    ///         .await?;
    ///     // A migration that names its tables without a database makes them in this one.
    ///     let client = server.with_database(test);
    ///     let source = housemartin::read_folder("migrations")?;
    ///     housemartin::runner!(client.clone(), source)
    ///         .with_ledger_database(format!("{test}_ledger"))?
    ///         .up(UpCommand::All)
    ///         .await?;
    ///     Ok(client)
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// [`RunError::BadLedgerDatabase`] when the name breaks the rule. No request is sent.
    pub fn with_ledger_database(mut self, name: impl Into<String>) -> Result<Self, RunError> {
        let name = name.into();
        if !Settings::is_ledger_database_name(&name) {
            return Err(RunError::BadLedgerDatabase { value: name });
        }
        self.ledger_database = name;
        Ok(self)
    }

    /// Only the server knows which database it selected when the client supplied no name.
    async fn target(&self) -> Result<Target<'_>, RunError> {
        let mut client = self.client.clone().with_setting("use_query_cache", "0");
        if self.cluster.is_some() {
            // With -1 a statement that says `ON CLUSTER` is waited for with no limit of time.
            client = client.with_setting("distributed_ddl_task_timeout", "-1");
        }
        let current_database = client
            .query("SELECT currentDatabase()")
            .fetch_one::<String>()
            .await
            .map_err(|error| RunError::ServerNotAnswering {
                error: error.into(),
            })?;
        // The client sends settings after the database. An empty database setting would
        // otherwise select the user's default again on every request.
        let client = if client.get_setting("database").is_some() {
            client.with_setting("database", &current_database)
        } else {
            client.with_database(&current_database)
        };
        let mut ledger_client = client.clone();
        if self.cluster.is_some() {
            ledger_client = ledger_client.with_setting("select_sequential_consistency", "1");
        }
        let target = Target {
            client,
            ledger_client,
            cluster: self.cluster.as_deref(),
            current_database,
            ledger_database: &self.ledger_database,
            build: &self.build,
            label: &self.label,
            format: self.source.settings().format() as u16,
        };
        target.check_how_the_ledger_is_kept().await?;
        Ok(target)
    }

    /// The target for a run. With a cluster named, it checks that every server of the cluster
    /// answers, and each write of a row of the ledger then waits until every server has the row.
    async fn run_target(&self) -> Result<Target<'_>, RunError> {
        let mut target = self.target().await?;
        if let Some(cluster) = target.cluster {
            let servers = target
                .client
                .query("SELECT count() FROM clusterAllReplicas(?, system.one)")
                .bind(cluster)
                // With 1, which a profile can set, a server that does not answer is not counted.
                .with_setting("skip_unavailable_shards", "0")
                .fetch_one::<u64>()
                .await
                .map_err(|error| RunError::ClusterNotWhole {
                    cluster: cluster.to_string(),
                    error: error.into(),
                })?;
            target.ledger_client = target
                .ledger_client
                .with_setting("insert_quorum", servers.to_string())
                .with_setting("insert_quorum_parallel", "0");
        }
        Ok(target)
    }
}

/// The clusters that hold this server and at least one more, and the engine of the ledger. The list
/// is empty on a server with no keeper, because the servers cannot share a ledger without one.
const CLUSTERS_AND_ENGINE: &str = "SELECT (SELECT groupArray(cluster) FROM (SELECT cluster \
     FROM system.clusters GROUP BY cluster HAVING max(is_local) AND count() > 1 ORDER BY cluster) \
     WHERE (SELECT count() FROM system.tables WHERE database = 'system' AND name = 'zookeeper') > 0), \
     (SELECT any(engine) FROM system.tables WHERE database = ? AND name = 'ledger')";

impl Target<'_> {
    /// Starts a statement that creates, replaces or drops the ledger's database or a table in it.
    /// `before` ends with the name of that database or table, where the first `?` stands for the
    /// database, and `after` is the rest. With a cluster named, it runs on every server.
    fn own_statement(&self, before: &str, after: &str) -> Query {
        let ledger_database = Identifier(self.ledger_database);
        let Some(cluster) = self.cluster else {
            let sql = format!("{before}{after}");
            return self.client.query(&sql).bind(ledger_database);
        };
        self.client
            .query(&format!("{before} ON CLUSTER ?{after}"))
            .bind(ledger_database)
            .bind(Identifier(cluster))
            // Without this, an error of the server can arrive as a success (2 of 20 sends on
            // ClickHouse 27.1.1.785, 31 December 2026).
            .with_setting("wait_end_of_query", "1")
    }

    /// Refuses a server of a cluster when no cluster is named, and a ledger that was made with a
    /// cluster named when none is named now, or the other way round.
    async fn check_how_the_ledger_is_kept(&self) -> Result<(), RunError> {
        let answer = self
            .client
            .query(CLUSTERS_AND_ENGINE)
            .bind(self.ledger_database)
            .fetch_one::<(Vec<String>, Option<String>)>()
            .await
            .map_err(request_failed("read the clusters of the server"));
        let (clusters, engine) = match answer {
            // An account with no right to read `system.clusters` can still read the engine.
            Err(RunError::RequestFailed { error, .. }) if error.is_access_denied() => {
                (Vec::new(), ledger::read_engine(self).await?)
            }
            answer => answer?,
        };
        if let Some(engine) = engine.filter(|engine| !engine.is_empty())
            && engine.starts_with("Replicated") != self.cluster.is_some()
        {
            return Err(RunError::ClusterDiffers {
                database: self.ledger_database.to_string(),
                cluster: self.cluster.map(String::from),
                engine,
            });
        }
        if self.cluster.is_none() && !clusters.is_empty() {
            return Err(RunError::ClusterNotNamed { clusters });
        }
        Ok(())
    }

    async fn check_ledger_before_takeover(&self) -> Result<(), RunError> {
        ledger::check_before_lock(self).await?;
        ledger::check_read_access(self).await
    }

    /// Release the lock even if the work failed, and keep the first failure.
    async fn then_release<T>(
        &self,
        holder: LockHolder,
        work: impl AsyncFnOnce(LockedRun<'_>) -> Result<T, RunError>,
    ) -> Result<T, RunError> {
        let run = LockedRun {
            target: self,
            holder: &holder,
        };
        let outcome = work(run).await;
        let released = lock::release(self, holder).await;
        outcome.and_then(|value| released.map(|()| value))
    }
}
