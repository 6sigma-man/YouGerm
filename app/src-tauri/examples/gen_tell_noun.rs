//! gen_tell_noun —— 由 nouns_dump.json + categories.json 生成根目录 tell_noun.md。
//!
//! 用法（在 app/src-tauri 目录）：
//!   cargo run --example gen_tell_noun
//! 规则：
//!   - 大类 → 小类两级；小类内按 der→die→das 稳定排序（保持映射表内的"相近相邻"次序）。
//!   - 全文连续编号；词条间用 --- 分隔。
//!   - 硬校验：categories 中不存在的词、重复分配的词、未分类的 dump 词——任一出现即报错退出。

use std::collections::{HashMap, HashSet};
use serde::Deserialize;

#[derive(Deserialize)]
struct Noun {
    german: String,
    gender: String,
    #[allow(dead_code)]
    #[serde(default)]
    ipa: String,
    #[serde(default)]
    cn: String,
    #[serde(default)]
    en: String,
    #[serde(default)]
    single: String,
    #[serde(default)]
    plural: String,
}

#[derive(Deserialize)]
struct Sub {
    name: String,
    words: Vec<String>,
}

#[derive(Deserialize)]
struct Big {
    big: String,
    subs: Vec<Sub>,
}

fn gender_rank(g: &str) -> u8 {
    match g {
        "der" => 0,
        "die" => 1,
        "das" => 2,
        _ => 3,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dump: Vec<Noun> = serde_json::from_str(&std::fs::read_to_string("../../nouns_dump.json")?)?;
    let cats: Vec<Big> = serde_json::from_str(&std::fs::read_to_string("../../categories.json")?)?;

    // 词典：小写词形 → 词条（dump 已按词形去重）。
    let mut dict: HashMap<String, &Noun> = HashMap::new();
    for n in &dump {
        dict.insert(n.german.to_lowercase(), n);
    }

    let mut assigned: HashSet<String> = HashSet::new();
    let mut unknown: Vec<String> = Vec::new();
    let mut dup: Vec<String> = Vec::new();
    let mut out = String::new();
    out.push_str("# YouGerm 名词总表（tell_noun.md）\n\n");
    out.push_str("来源：resources/base.db 名词库（feature=gender），按「大类 → 小类」两级分类；\n");
    out.push_str("每个小类内按阳性(der)→阴性(die)→中性(das)排列，意思相近的名词相邻，全文连续编号。\n\n");

    let mut idx = 0usize;
    let mut big_no = 0usize;
    for big in &cats {
        big_no += 1;
        out.push_str(&format!("\n## {}、{}\n\n", num_cn(big_no), big.big));
        for sub in &big.subs {
            out.push_str(&format!("### {}\n\n", sub.name));
            // 解析词条并按性别稳定排序
            let mut entries: Vec<&Noun> = Vec::new();
            for w in &sub.words {
                let key = w.to_lowercase();
                if !assigned.insert(key.clone()) {
                    dup.push(w.clone());
                    continue;
                }
                match dict.get(&key) {
                    Some(n) => entries.push(n),
                    None => unknown.push(w.clone()),
                }
            }
            entries.sort_by_key(|n| gender_rank(&n.gender));
            for n in entries {
                idx += 1;
                let title = if n.single.is_empty() {
                    format!("{} {}", n.gender, n.german)
                } else {
                    n.single.clone()
                };
                let plural = if n.plural.is_empty() { "-" } else { &n.plural };
                let cn = if n.cn.is_empty() { "-" } else { &n.cn };
                let en = if n.en.is_empty() { "-" } else { &n.en };
                out.push_str(&format!(
                    "**{}. {}**\n\n- 词性：{}\n- 单数：{}\n- 复数：{}\n- 中文：{}\n- 英文：{}\n\n---\n\n",
                    idx, title, n.gender, if n.single.is_empty() { title.clone() } else { n.single.clone() },
                    plural, cn, en
                ));
            }
        }
    }

    // 硬校验
    let mut errs: Vec<String> = Vec::new();
    if !unknown.is_empty() {
        errs.push(format!("分类表中 {unknown:?}"));
    }
    if !dup.is_empty() {
        errs.push(format!("重复分配 {dup:?}"));
    }
    let missing: Vec<&String> = dump
        .iter()
        .filter(|n| !assigned.contains(&n.german.to_lowercase()))
        .map(|n| &n.german)
        .collect();
    if !missing.is_empty() {
        let list: Vec<&str> = missing.iter().map(|s| s.as_str()).collect();
        errs.push(format!("未分类 {} 个: {list:?}", missing.len()));
    }
    if !errs.is_empty() {
        eprintln!("[gen] 校验失败：\n{}", errs.join("\n"));
        std::process::exit(1);
    }

    out.push_str(&format!("\n> 共 {idx} 个名词词条。\n"));
    std::fs::write("../../tell_noun.md", out)?;
    eprintln!("[gen] 完成：{idx} 词条 → e:/funny_project/YouGerm/tell_noun.md");
    Ok(())
}

/// 1..N 的中文数字（大类编号用）。
fn num_cn(n: usize) -> String {
    let digits = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九", "十"];
    if n <= 10 {
        digits[n].to_string()
    } else if n < 20 {
        format!("十{}", digits[n - 10])
    } else {
        format!("{}十", digits[n / 10])
    }
}
