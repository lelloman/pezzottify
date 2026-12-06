//! Search quality evaluation.
//!
//! Runs a JSONL file of cases against an existing search index and reports
//! where the expected item ranks. Result titles and artists are resolved from
//! the catalog, so an expectation matches any copy of the same recording.
//!
//! Case formats (one JSON object per line):
//!   {"group": "...", "query": "...", "type": "track", "expect": {"title": "...", "artist": "..."}}
//!   {"group": "browse", "query": "...", "type": "album"}
//!
//! Browse cases report how many items of that type the search returns, next
//! to how many items in the index contain every query word.

use anyhow::{bail, Context, Result};
use clap::Parser;
use pezzottify_server::search::{Fts5LevenshteinSearchVault, HashedItemType, SearchVault};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Instant;

mod prototype;

#[derive(Debug, Parser)]
#[command(about = "Measure search ranking quality against an existing index")]
struct Args {
    #[arg(long)]
    search_db: PathBuf,

    #[arg(long)]
    catalog_db: PathBuf,

    /// JSONL case files.
    #[arg(long, required = true)]
    cases: Vec<PathBuf>,

    /// Results requested per query. Production streaming search asks for 80.
    #[arg(long, default_value_t = 80)]
    limit: usize,

    /// Results requested for browse cases. The HTTP search API caps at 100.
    #[arg(long, default_value_t = 100)]
    browse_limit: usize,

    /// Write one JSON line per case with its outcome.
    #[arg(long)]
    details: Option<PathBuf>,

    /// Only run the first N cases of each file.
    #[arg(long)]
    max_cases: Option<usize>,

    /// Which ranking to measure.
    #[arg(long, value_enum, default_value_t = Ranker::Current)]
    ranker: Ranker,

    /// Prototype only: most matches read per query expression.
    #[arg(long, default_value_t = 50_000)]
    prototype_match_cap: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum Ranker {
    /// The search the server runs today.
    Current,
    /// Popularity-gathered candidates scored by `quick_rank`. Reads
    /// popularity from the catalog per match, so it is slow; it measures
    /// ranking quality, not speed.
    Prototype,
}

#[derive(Debug, Deserialize)]
struct Expect {
    title: String,
    artist: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Case {
    group: String,
    query: String,
    #[serde(rename = "type")]
    item_type: String,
    expect: Option<Expect>,
}

#[derive(Debug, Serialize)]
struct Outcome<'a> {
    group: &'a str,
    query: &'a str,
    #[serde(rename = "type")]
    item_type: &'a str,
    /// 1-based rank among all results, if found.
    rank: Option<usize>,
    /// 1-based rank among results of the expected type, if found.
    type_rank: Option<usize>,
    latency_ms: f64,
    browse_returned: Option<usize>,
    browse_total: Option<i64>,
    top: Vec<String>,
}

fn parse_type(value: &str) -> Result<HashedItemType> {
    Ok(match value {
        "track" => HashedItemType::Track,
        "album" => HashedItemType::Album,
        "artist" => HashedItemType::Artist,
        other => bail!("unknown item type {other:?}"),
    })
}

/// Lowercase, keep letters and digits, collapse everything else to spaces.
fn normalize(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// "Your Song - Remastered 2014" and "Your Song (Live)" count as "Your Song".
fn title_matches(candidate: &str, expected: &str) -> bool {
    let candidate = candidate.to_lowercase();
    let expected_lower = expected.to_lowercase();
    if normalize(&candidate) == normalize(expected) {
        return true;
    }
    [" - ", " (", " ["].iter().any(|separator| {
        candidate
            .split_once(separator)
            .is_some_and(|(head, _)| normalize(head) == normalize(&expected_lower))
    })
}

struct CatalogLookup {
    conn: Connection,
}

impl CatalogLookup {
    fn open(path: &PathBuf) -> Result<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .with_context(|| format!("opening catalog {}", path.display()))?;
        Ok(Self { conn })
    }

    /// Returns the item's name and its artists' names.
    fn describe(&self, item_type: HashedItemType, id: &str) -> Result<(String, Vec<String>)> {
        let (name_sql, artists_sql) = match item_type {
            HashedItemType::Track => (
                "SELECT rowid, name FROM tracks WHERE id = ?1",
                "SELECT a.name FROM track_artists ta JOIN artists a ON a.rowid = ta.artist_rowid
                 WHERE ta.track_rowid = ?1",
            ),
            HashedItemType::Album => (
                "SELECT rowid, name FROM albums WHERE id = ?1",
                "SELECT a.name FROM artist_albums aa JOIN artists a ON a.rowid = aa.artist_rowid
                 WHERE aa.album_rowid = ?1 AND aa.is_appears_on = 0",
            ),
            HashedItemType::Artist => ("SELECT rowid, name FROM artists WHERE id = ?1", ""),
        };
        let Some((rowid, name)) = self
            .conn
            .query_row(name_sql, [id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .optional()?
        else {
            return Ok((String::new(), Vec::new()));
        };
        let artists = if artists_sql.is_empty() {
            Vec::new()
        } else {
            let mut stmt = self.conn.prepare_cached(artists_sql)?;
            let names = stmt
                .query_map([rowid], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            names
        };
        Ok((name, artists))
    }
}

/// Number of index rows of this type that contain every word of the query.
fn count_all_word_matches(conn: &Connection, query: &str, item_type: &str) -> Result<i64> {
    let expression = normalize(query)
        .split_whitespace()
        .map(|token| format!("\"{token}\""))
        .collect::<Vec<_>>()
        .join(" AND ");
    Ok(conn.query_row(
        "SELECT count(*) FROM search_index WHERE search_index MATCH ?1 AND item_type = ?2",
        rusqlite::params![expression, item_type],
        |row| row.get(0),
    )?)
}

#[derive(Default)]
struct GroupStats {
    cases: usize,
    at1: usize,
    at3: usize,
    at10: usize,
    found: usize,
    latencies: Vec<f64>,
}

fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((sorted.len() - 1) as f64 * fraction).round() as usize;
    sorted[index]
}

fn main() -> Result<()> {
    let args = Args::parse();
    if !args.search_db.is_file() {
        bail!(
            "search database does not exist: {}",
            args.search_db.display()
        );
    }
    // Read-only: safe to point at a running server's database.
    let vault = Fts5LevenshteinSearchVault::open_read_only(&args.search_db)?;
    let index = Connection::open_with_flags(&args.search_db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let catalog = CatalogLookup::open(&args.catalog_db)?;

    let mut details = match &args.details {
        Some(path) => Some(std::io::BufWriter::new(std::fs::File::create(path)?)),
        None => None,
    };
    let mut stats: BTreeMap<String, GroupStats> = BTreeMap::new();
    let mut browse_lines = Vec::new();

    for path in &args.cases {
        let file =
            std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let lines = std::io::BufReader::new(file).lines();
        for (line_number, line) in lines.enumerate() {
            if args.max_cases.is_some_and(|max| line_number >= max) {
                break;
            }
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let case: Case = serde_json::from_str(&line)
                .with_context(|| format!("{}:{}", path.display(), line_number + 1))?;
            let wanted_type = parse_type(&case.item_type)?;
            let is_browse = case.expect.is_none();
            let limit = if is_browse {
                args.browse_limit
            } else {
                args.limit
            };

            let started = Instant::now();
            let results: Vec<(HashedItemType, String)> = match args.ranker {
                Ranker::Current => vault
                    .search_expanded(&case.query, limit, None)
                    .into_iter()
                    .map(|result| (result.item_type, result.item_id))
                    .collect(),
                Ranker::Prototype => prototype::search(
                    &index,
                    &catalog.conn,
                    &case.query,
                    limit,
                    args.prototype_match_cap,
                )?,
            };
            let latency_ms = started.elapsed().as_secs_f64() * 1000.0;

            let mut rank = None;
            let mut type_rank = None;
            let mut top = Vec::new();
            let mut seen_of_type = 0;
            for (position, (result_type, result_id)) in results.iter().enumerate() {
                let (name, artists) = catalog.describe(*result_type, result_id)?;
                if top.len() < 5 {
                    top.push(format!(
                        "{:?} {} — {}",
                        result_type,
                        name,
                        artists.join(", ")
                    ));
                }
                if *result_type != wanted_type {
                    continue;
                }
                seen_of_type += 1;
                let Some(expect) = &case.expect else { continue };
                let artist_ok = expect.artist.as_ref().is_none_or(|wanted| {
                    artists
                        .iter()
                        .any(|artist| normalize(artist) == normalize(wanted))
                });
                if rank.is_none() && artist_ok && title_matches(&name, &expect.title) {
                    rank = Some(position + 1);
                    type_rank = Some(seen_of_type);
                }
            }

            let (browse_returned, browse_total) = if is_browse {
                let total = count_all_word_matches(&index, &case.query, &case.item_type)?;
                browse_lines.push(format!(
                    "  {:<28} {:<6} returned {:>4} of {:>8} items containing every word",
                    format!("{:?}", case.query),
                    case.item_type,
                    seen_of_type,
                    total
                ));
                (Some(seen_of_type), Some(total))
            } else {
                let group = stats.entry(case.group.clone()).or_default();
                group.cases += 1;
                if let Some(rank) = type_rank {
                    group.found += 1;
                    group.at1 += usize::from(rank <= 1);
                    group.at3 += usize::from(rank <= 3);
                    group.at10 += usize::from(rank <= 10);
                }
                group.latencies.push(latency_ms);
                (None, None)
            };

            if let Some(writer) = details.as_mut() {
                let outcome = Outcome {
                    group: &case.group,
                    query: &case.query,
                    item_type: &case.item_type,
                    rank,
                    type_rank,
                    latency_ms,
                    browse_returned,
                    browse_total,
                    top,
                };
                serde_json::to_writer(&mut *writer, &outcome)?;
                writer.write_all(b"\n")?;
            }
        }
    }

    println!(
        "Rank of the expected item among results of its type (searching {} results):",
        args.limit
    );
    println!(
        "  {:<22} {:>5} {:>7} {:>7} {:>7} {:>7} {:>9} {:>9}",
        "group", "cases", "top1", "top3", "top10", "found", "p50 ms", "p95 ms"
    );
    for (name, group) in &mut stats {
        group.latencies.sort_by(f64::total_cmp);
        let share = |count: usize| 100.0 * count as f64 / group.cases.max(1) as f64;
        println!(
            "  {:<22} {:>5} {:>6.1}% {:>6.1}% {:>6.1}% {:>6.1}% {:>9.0} {:>9.0}",
            name,
            group.cases,
            share(group.at1),
            share(group.at3),
            share(group.at10),
            share(group.found),
            percentile(&group.latencies, 0.5),
            percentile(&group.latencies, 0.95),
        );
    }
    if !browse_lines.is_empty() {
        println!("Browse (requesting {} results):", args.browse_limit);
        for line in browse_lines {
            println!("{line}");
        }
    }
    Ok(())
}
