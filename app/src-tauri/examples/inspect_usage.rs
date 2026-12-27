//! 临时排查：打印 overlay 库 usage_sessions 全部行，核对时长是否被正确累计。
//! 运行：cargo run --example inspect_usage
use rusqlite::{Connection, OpenFlags};

fn main() {
    let dir = std::path::PathBuf::from(std::env::var("APPDATA").unwrap());
    let path = dir.join("com.yougerm.app").join("yougerm_overlay.db");
    println!("overlay: {}", path.display());
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let mut stmt = conn
        .prepare("SELECT id, user_id, started_at, last_tick_at, ended_at, duration_seconds FROM usage_sessions ORDER BY id")
        .unwrap();
    let rows = stmt
        .query_map([], |r| {
            let id: i64 = r.get(0)?;
            let uid: i64 = r.get(1)?;
            let started: i64 = r.get(2)?;
            let last_tick: i64 = r.get(3)?;
            let ended: Option<i64> = r.get(4)?;
            let dur: Option<i64> = r.get(5)?;
            Ok((id, uid, started, last_tick, ended, dur))
        })
        .unwrap();
    let mut count = 0;
    for (id, uid, started, last_tick, ended, dur) in rows.flatten() {
        count += 1;
        println!(
            "row#{} user={} start={} last_tick={} ended={:?} duration={:?} | tick_span={} live={}",
            id, uid, started, last_tick, ended, dur,
            last_tick - started,
            dur.unwrap_or((last_tick - started).max(0))
        );
    }
    println!("total rows: {count}");
}
