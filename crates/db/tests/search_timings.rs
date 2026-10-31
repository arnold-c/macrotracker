//! Food search latency against a real database. Ignored by default; run it
//! with an optimised SQLite build:
//!
//! ```sh
//! cargo test -p tracker-db --release --test search_timings -- --ignored --nocapture
//! ```
//!
//! Optional environment:
//! - `TRACKER_BENCH_DATABASE`: database path (default `data/dev.sqlite`)
//! - `TRACKER_BENCH_USER`: owner whose history ranks results (default: the
//!   user with the most diary entries)
//! - `TRACKER_BENCH_QUERIES`: comma-separated search text
//! - `TRACKER_BENCH_TIME`: meal clock time as `HH:MM` (default `12:30`)
//! - `TRACKER_BENCH_RUNS`: timed runs after the first (default 3)
//!
//! The database is opened read-only. Each run opens a fresh connection, as
//! every server request does; opening it is timed separately.

use std::path::PathBuf;
use std::time::{Duration, Instant};
use tracker_db::diary;
use tracker_db::foods::{self, SearchQuery};
use tracker_db::rusqlite::{Connection, OpenFlags, params};
use tracker_db::{catalogue_search, personal_search};

/// What `FoodSearch.svelte` sends by default: every source, server limit.
const SOURCES: [&str; 6] = ["custom", "recipe", "import", "usda", "cnf", "off"];
const LIMIT: usize = 20;
const QUERIES: &str = "b,ch,chi,chick,chicken breast,banana,egg,greek yogurt,protein bar,\
                       chiken brest,bananna,yougurt";

#[test]
#[ignore = "benchmark against a real database; see the module docs"]
fn food_search_timings() {
    let bench = Bench::from_env();
    let conn = bench.connect();
    let user = setting("TRACKER_BENCH_USER").unwrap_or_else(|| busiest_user(&conn));
    let time = setting("TRACKER_BENCH_TIME").unwrap_or_else(|| "12:30".into());
    let minute = diary::clock_minute(&time).expect("TRACKER_BENCH_TIME is HH:MM");
    print_context(&bench, &conn, &user);

    let open = Timing::sample(bench.runs, || {
        let start = Instant::now();
        bench.connect();
        start.elapsed()
    });
    let (counts, near) = bench.time(|conn| diary::time_use_counts(conn, &user, minute).unwrap());
    println!("{:<34}{open}", "open connection");
    println!(
        "{:<34}{counts}  [{} foods near {time}; runs once per source]",
        "meal-time counts",
        near.len()
    );

    let queries = setting("TRACKER_BENCH_QUERIES").unwrap_or_else(|| QUERIES.into());
    for query in queries.split(',').map(str::trim).filter(|q| !q.is_empty()) {
        let served = SearchQuery {
            minute: Some(minute),
            complete_macros: true,
            ..SearchQuery::new(&user, query, LIMIT)
        };
        time_query(&bench, &served);
    }
}

fn time_query(bench: &Bench, served: &SearchQuery<'_>) {
    let fts = foods::fts_query(served.input).expect("query has searchable words");
    let (matching, matches) = bench.time(|conn| {
        conn.query_row(
            "SELECT count(*) FROM foods_fts WHERE foods_fts MATCH ?1",
            [&fts],
            |row| row.get::<_, u64>(0),
        )
        .unwrap()
    });
    println!("\n{:?}: {matches} full-text matches", served.input);
    println!("  {:<32}{matching}", "full-text match only");

    let (timing, found) = request(bench, served, &SOURCES);
    let returned = found.custom.len() + found.common.len() + found.branded.len();
    println!(
        "  {:<32}{timing}  [{returned} results]",
        "request, as served"
    );
    let (timing, personal) = bench.time(|conn| personal_search::search(conn, served).unwrap());
    let returned = personal.custom.len() + personal.common.len() + personal.branded.len();
    println!(
        "  {:<32}{timing}  [{returned} results; {}]",
        "personal foods only",
        agreement(&logged(&personal), &logged(&found))
    );
    for (label, search) in [
        ("catalogue foods only", *served),
        (
            "  without complete-macro filter",
            SearchQuery {
                complete_macros: false,
                ..*served
            },
        ),
    ] {
        let (timing, found) = bench.time(|conn| catalogue_search::search(conn, &search).unwrap());
        let returned = found.common.len() + found.branded.len();
        println!("  {label:<32}{timing}  [{returned} results]");
    }
    let (timing, _) = request(
        bench,
        &SearchQuery {
            minute: None,
            ..*served
        },
        &SOURCES,
    );
    println!("  {:<32}{timing}", "  without meal time");
    let unfiltered = SearchQuery {
        complete_macros: false,
        ..*served
    };
    let (timing, _) = request(bench, &unfiltered, &SOURCES);
    println!("  {:<32}{timing}", "  without complete-macro filter");
    println!("  one source (3 group queries + meal-time counts):");
    for source in SOURCES {
        let (timing, _) = request(bench, served, &[source]);
        println!("    {source:<30}{timing}");
    }
}

/// Logged foods rank first in both searches, so each should return the
/// same ones under the same per-source and per-group budgets.
fn logged(groups: &foods::SearchGroups) -> Vec<&str> {
    let mut ids: Vec<_> = [&groups.custom, &groups.common, &groups.branded]
        .into_iter()
        .flatten()
        .filter(|food| groups.usage[&food.id].0 > 0)
        .map(|food| food.id.as_str())
        .collect();
    ids.sort();
    ids
}

fn agreement(personal: &[&str], full: &[&str]) -> String {
    if personal == full {
        return format!("{} logged, same as full search", personal.len());
    }
    let only = |a: &[&str], b: &[&str]| a.iter().filter(|id| !b.contains(id)).count();
    if only(full, personal) == 0 {
        // Only the personal search tolerates typos.
        return format!(
            "{} logged as full search, {} more via typos",
            full.len(),
            only(personal, full)
        );
    }
    format!(
        "logged differ: {} only personal, {} only full",
        only(personal, full),
        only(full, personal)
    )
}

/// The server's `/foods/search` work, excluding HTTP and JSON.
fn request(
    bench: &Bench,
    search: &SearchQuery<'_>,
    sources: &[&str],
) -> (Timing, foods::SearchGroups) {
    bench.time(|conn| foods::search_each_source(conn, search, sources).unwrap())
}

/// Median of the timed runs; the first run is reported separately because
/// it may read pages from disk rather than the operating system's cache.
struct Timing {
    first: Duration,
    median: Duration,
    max: Duration,
}

impl Timing {
    fn sample(runs: usize, mut measure: impl FnMut() -> Duration) -> Self {
        let first = measure();
        let mut rest: Vec<_> = (0..runs).map(|_| measure()).collect();
        rest.sort();
        Self {
            first,
            median: rest[rest.len() / 2],
            max: rest[rest.len() - 1],
        }
    }
}

impl std::fmt::Display for Timing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        write!(
            f,
            "{:>9.1} ms  (first {:>9.1}, max {:>9.1})",
            ms(self.median),
            ms(self.first),
            ms(self.max)
        )
    }
}

struct Bench {
    database: PathBuf,
    runs: usize,
}

impl Bench {
    fn from_env() -> Self {
        let database = setting("TRACKER_BENCH_DATABASE").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/dev.sqlite"),
            PathBuf::from,
        );
        let runs = setting("TRACKER_BENCH_RUNS").map_or(3, |runs| {
            runs.parse().expect("TRACKER_BENCH_RUNS is a number")
        });
        assert!(runs > 0, "TRACKER_BENCH_RUNS must be at least 1");
        Self { database, runs }
    }

    fn connect(&self) -> Connection {
        Connection::open_with_flags(&self.database, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap_or_else(|err| panic!("open {}: {err}", self.database.display()))
    }

    /// Times `work` on a fresh connection per run; returns the last output.
    fn time<T>(&self, mut work: impl FnMut(&Connection) -> T) -> (Timing, T) {
        let mut output = None;
        let timing = Timing::sample(self.runs, || {
            let conn = self.connect();
            let start = Instant::now();
            output = Some(work(&conn));
            start.elapsed()
        });
        (timing, output.expect("at least one run"))
    }
}

fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn busiest_user(conn: &Connection) -> String {
    conn.query_row(
        "SELECT user_id FROM log_entries WHERE deleted_at IS NULL
         GROUP BY user_id ORDER BY count(*) DESC LIMIT 1",
        [],
        |row| row.get(0),
    )
    .expect("a user with diary entries, or set TRACKER_BENCH_USER")
}

fn print_context(bench: &Bench, conn: &Connection, user: &str) {
    let mut by_source = conn
        .prepare(
            "SELECT source, count(*) FROM foods WHERE deleted_at IS NULL
             GROUP BY source ORDER BY count(*) DESC",
        )
        .unwrap();
    let sources: Vec<String> = by_source
        .query_map([], |row| {
            Ok(format!(
                "{} {}",
                row.get::<_, String>(0)?,
                row.get::<_, u64>(1)?
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let (entries, distinct): (u64, u64) = conn
        .query_row(
            "SELECT count(*), count(DISTINCT food_id) FROM log_entries
             WHERE user_id=?1 AND deleted_at IS NULL",
            params![user],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    println!("database  {}", bench.database.display());
    println!("foods     {}", sources.join(" · "));
    println!("user      {user}: {entries} diary entries, {distinct} distinct foods");
    println!("runs      first + {} (median, max)\n", bench.runs);
}
