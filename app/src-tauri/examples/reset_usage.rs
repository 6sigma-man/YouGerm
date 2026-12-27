//! 一次性测试辅助：清空某账号的累计使用时长（删除 usage_sessions 行），便于反复实测 30 分钟限制。
//! 用法：cargo run --example reset_usage            （默认清 german666）
//!       cargo run --example reset_usage -- 用户名  （清指定账号；无参=清全部账号）
//! 注意：应用需先关闭（overlay 库被占用时写锁可能失败）。

fn main() {
    let overlay = std::path::Path::new(r"C:\Users\87115\AppData\Roaming\com.yougerm.app\yougerm_overlay.db");
    if !overlay.exists() {
        println!("overlay 库不存在: {}", overlay.display());
        return;
    }
    let conn = rusqlite::Connection::open(overlay).expect("打开 overlay 库失败");
    // 阶段28 新表：应用启动时才会自动补建，没建过就无需清理
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='usage_sessions'",
            [],
            |r| r.get(0),
        )
        .expect("查表失败");
    if exists == 0 {
        println!("usage_sessions 表尚不存在（启动一次应用后自动创建），无时长记录可清。");
        return;
    }
    let user = std::env::args().nth(1);
    let (sql, note) = match user.as_deref() {
        Some(u) => (
            "DELETE FROM usage_sessions WHERE user_id = (SELECT id FROM users WHERE username = ?1)".to_string(),
            format!("账号 {u}"),
        ),
        None => (
            "DELETE FROM usage_sessions".to_string(),
            "全部账号".to_string(),
        ),
    };
    let n = if let Some(u) = user.as_deref() {
        conn.execute(&sql, rusqlite::params![u]).expect("删除失败")
    } else {
        conn.execute(&sql, []).expect("删除失败")
    };
    conn.execute_batch("VACUUM").ok();
    println!("已清空 {note} 的使用时长记录，删除 {n} 行会话。");
}
