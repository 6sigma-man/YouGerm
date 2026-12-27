//! 一次性数据清理：删除 4 张词表（words/verbs/adjectives/special_words）中
//! module = 'a1-start-in-german' 的全部行。
//!
//! 处理两层：
//! - Base 种子库 `resources/base.db`（cwd = src-tauri 时相对路径命中）
//! - 运行时 Overlay 库 `%APPDATA%/com.yougerm.app/yougerm_overlay.db`（存在才处理）
//!
//! 用法：在 src-tauri 目录 `cargo run --example clear_module`
//! ⚠ 重跑 `cargo run --example gen_base_db` 会从 JSON 重新生成并带回这些数据，清空后勿重跑生成器。

use rusqlite::Connection;

const MODULE: &str = "a1-start-in-german";
const TABLES: [&str; 4] = ["words", "verbs", "adjectives", "special_words"];

fn clear_db(path: &std::path::Path) -> Result<(), String> {
    println!("▶ 清理 {}", path.display());
    let conn = Connection::open(path)
        .map_err(|e| format!("打开 {} 失败: {e}", path.display()))?;
    let mut total = 0i64;
    for t in TABLES {
        let before: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM {t} WHERE module = ?1"),
                rusqlite::params![MODULE],
                |r| r.get(0),
            )
            .map_err(|e| format!("统计 {t} 失败: {e}"))?;
        let n = conn
            .execute(
                &format!("DELETE FROM {t} WHERE module = ?1"),
                rusqlite::params![MODULE],
            )
            .map_err(|e| format!("删除 {t} 失败: {e}"))?;
        let left: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
            .map_err(|e| format!("统计 {t} 剩余失败: {e}"))?;
        println!("  {t:<14} 删除 {n:>4} 行（匹配 {before}），表内剩余 {left}");
        total += n as i64;
    }
    // 回收删除留下的空间
    conn.execute_batch("VACUUM;").map_err(|e| format!("VACUUM 失败: {e}"))?;
    println!("  ✅ 完成，共删除 {total} 行");
    Ok(())
}

fn main() {
    let mut failed = false;

    // 1. Base 种子库（gen_base_db 同套候选路径逻辑）
    let base = std::path::Path::new("resources/base.db");
    if base.exists() {
        if let Err(e) = clear_db(base) {
            eprintln!("❌ {e}");
            failed = true;
        }
    } else {
        eprintln!("❌ 找不到 base.db（请在 src-tauri 目录运行本示例）");
        failed = true;
    }

    // 2. 运行时 Overlay 库（存在同 module 增量词才需要）
    if let Ok(appdata) = std::env::var("APPDATA") {
        let overlay = std::path::Path::new(&appdata)
            .join("com.yougerm.app")
            .join("yougerm_overlay.db");
        if overlay.exists() {
            if let Err(e) = clear_db(&overlay) {
                eprintln!("❌ {e}");
                failed = true;
            }
        } else {
            println!("○ Overlay 库不存在，跳过：{}", overlay.display());
        }
    }

    if failed {
        std::process::exit(1);
    }
}
