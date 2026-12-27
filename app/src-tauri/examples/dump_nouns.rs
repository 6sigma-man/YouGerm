//! dump_nouns —— 只读导出 base.db（若有 overlay 亦合并）全部名词到 JSON，供生成 tell_noun.md。
//!
//! 用法（在 app/src-tauri 目录）：
//!   cargo run --example dump_nouns
//! 输出：
//!   e:/funny_project/YouGerm/nouns_dump.json —— [{german,gender,ipa,cn,en,single,plural}]
//!   按 german_word（小写）去重保留首个；overlay 字段非空优先于 base。

use rusqlite::{params, Connection, OpenFlags};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Serialize)]
struct Noun {
    german: String,
    gender: String,
    ipa: String,
    cn: String,
    en: String,
    single: String,
    plural: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let conn = Connection::open_with_flags("resources/base.db", OpenFlags::SQLITE_OPEN_READ_ONLY)?;

    // overlay 若存在则 ATTACH（本机运行时数据优先）；不存在时只读 base。
    let overlay_path = std::env::var("APPDATA")
        .map(|d| std::path::PathBuf::from(d).join("com.yougerm.app").join("yougerm_overlay.db"))
        .ok()
        .filter(|p| p.exists());
    let has_overlay = match &overlay_path {
        Some(p) => conn
            .execute("ATTACH DATABASE ?1 AS overlay", params![p.to_string_lossy()])
            .is_ok(),
        None => false,
    };
    eprintln!("[dump] overlay attached = {has_overlay}");

    let cols = ["german_word", "gender", "phonetic", "meaning_zh", "meaning_en", "single_format", "plural_format"]
        .iter()
        .map(|c| if *c == "german_word" || *c == "gender" {
            format!("COALESCE(o.{c}, b.{c})")
        } else {
            format!("COALESCE(NULLIF(o.{c}, ''), NULLIF(b.{c}, ''), '')")
        })
        .collect::<Vec<_>>()
        .join(", ");
    let join = if has_overlay {
        "LEFT JOIN overlay.words o ON o.german_word = b.german_word AND o.gender = b.gender"
    } else {
        ""
    };
    // overlay 独有词（base 没有的）也要收：UNION 一份反向查询。
    let overlay_only = if has_overlay {
        "UNION ALL SELECT o.german_word, o.gender, COALESCE(o.phonetic,''), COALESCE(o.meaning_zh,''), \
         COALESCE(o.meaning_en,''), COALESCE(o.single_format,''), COALESCE(o.plural_format,'') \
         FROM overlay.words o LEFT JOIN main.words b ON b.german_word = o.german_word AND b.gender = o.gender \
         WHERE b.id IS NULL"
    } else {
        ""
    };
    let sql = format!(
        "SELECT {cols} FROM main.words b {join} {overlay_only} ORDER BY 1 COLLATE NOCASE;"
    );

    let mut stmt = conn.prepare(&sql)?;
    let mut seen = HashSet::new();
    let nouns: Vec<Noun> = stmt
        .query_map([], |r| {
            Ok(Noun {
                german: r.get(0)?,
                gender: r.get(1)?,
                ipa: r.get(2)?,
                cn: r.get(3)?,
                en: r.get(4)?,
                single: r.get(5)?,
                plural: r.get(6)?,
            })
        })?
        .filter_map(|x| x.ok())
        .filter(|n| seen.insert(n.german.to_lowercase()))
        .collect();
    eprintln!("[dump] 名词总数（按词形去重）= {}", nouns.len());

    let out = std::path::Path::new("../../nouns_dump.json");
    std::fs::write(out, serde_json::to_string_pretty(&nouns)?)?;
    eprintln!(
        "[dump] 已写入 {}",
        out.canonicalize().unwrap_or(out.to_path_buf()).display()
    );
    Ok(())
}
