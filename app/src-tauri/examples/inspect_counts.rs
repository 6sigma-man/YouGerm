//! 临时排查：对照 base（随包词库底包）与 overlay（运行时导入库）四张词表的行数，定位“安装版数据全 0”断点。
//! 运行：cargo run --example inspect_counts
use rusqlite::{Connection, OpenFlags};

fn counts(path: &str, label: &str) {
    println!("--- {label}: {path}");
    let Ok(conn) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        println!("  (打开失败或文件不存在)");
        return;
    };
    for t in ["words", "verbs", "adjectives", "special_words"] {
        let n: Result<i64, _> = conn.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0));
        println!("  {t} = {}", n.unwrap_or(-1));
    }
}

fn main() {
    let appdata = std::env::var("APPDATA").unwrap();
    counts("E:\\funny_project\\YouGerm\\app\\src-tauri\\resources\\base.db", "仓库 base.db（随包底包）");
    counts("E:\\funny_project\\YouGerm\\app\\release\\resources\\base.db", "release base.db（部署副本）");
    counts(&format!("{appdata}\\com.yougerm.app\\yougerm_overlay.db"), "本机 overlay（运行时导入）");
    counts(&format!("{appdata}\\Programs\\YouGerm\\resources\\base.db"), "安装版 base.db（LOCALAPPDATA 安装目录）");
    counts("C:\\Program Files\\YouGerm\\resources\\base.db", "安装版 base.db（Program Files）");
}
