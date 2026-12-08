//! Offline microbenchmark of the actual scheduler module; never dispatches messages.

use anyhow::Result;
use std::time::Instant;
use zalite_scheduler_probe::{
    claim_due_scheduled_messages, init_scheduler_schema, list_pending_scheduled,
};

fn main() -> Result<()> {
    let dir = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("Expected a disposable directory"))?;
    std::fs::create_dir(&dir)?;
    let result = run(&dir);
    std::fs::remove_dir_all(&dir)?;
    result
}

fn run(dir: &str) -> Result<()> {
    let iterations = 2000;
    for operation in ["poll", "list"] {
        for scenario in ["unused", "history_only", "empty_queue", "future_queue"] {
            let path = std::path::Path::new(dir).join(format!("{operation}-{scenario}.db"));
            if scenario != "unused" {
                let conn = rusqlite::Connection::open(&path)?;
                conn.execute_batch("CREATE TABLE history(id INTEGER)")?;
                if scenario != "history_only" {
                    init_scheduler_schema(&conn)?;
                }
                if scenario == "future_queue" {
                    conn.execute_batch("INSERT INTO scheduled_messages(thread_id, text, deliver_at, created_at) VALUES('thread-fixture','synthetic',200,1)")?;
                }
            }
            let db = path
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Non-UTF8 probe path"))?;
            // Warm each scenario so one-time setup does not dominate steady-state timings.
            let task = || -> Result<()> {
                if operation == "poll" {
                    assert!(claim_due_scheduled_messages(db, 100)?.is_empty());
                } else {
                    let listed = list_pending_scheduled(db, None)?;
                    assert_eq!(listed.len(), usize::from(scenario == "future_queue"));
                }
                Ok(())
            };
            task()?;
            let mut samples = Vec::with_capacity(iterations);
            for _ in 0..iterations {
                let start = Instant::now();
                task()?;
                samples.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{}",
                serde_json::json!({
                "source_sha256": option_env!("ZALITE_SCHEDULER_SHA256"),
                    "task": format!("{operation}-{scenario}"), "iterations": iterations,
                    "min_ms": samples[0], "avg_ms": samples.iter().sum::<f64>() / iterations as f64,
                    "p50_ms": samples[iterations / 2], "p95_ms": samples[iterations * 95 / 100],
                    "p99_ms": samples[iterations * 99 / 100], "db_created": path.exists(),
                    "db_bytes": std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
                })
            );
        }
    }
    Ok(())
}
