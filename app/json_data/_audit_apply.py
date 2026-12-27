#!/usr/bin/env python3
"""YouGerm 全量词库审查修订脚本（只读预览 / 受控落库）。

用法：
    python app/json_data/_audit_apply.py            # dry-run，仅打印计划
    python app/json_data/_audit_apply.py --apply    # 先备份 overlay，再按 word_edits 规则落库
"""
import argparse
import shutil
import sqlite3
import sys
from collections import defaultdict
from datetime import datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from _audit_common import BASE_DB, COLUMNS, OVERLAY_DB, connect, effective_rows, form_of, ipa_of  # noqa: E402


def connect_rw():
    con = sqlite3.connect(OVERLAY_DB)
    con.row_factory = sqlite3.Row
    con.execute(f"ATTACH DATABASE '{BASE_DB}' AS base")
    return con


# 由并行审查补出的 b1-lesson-9 复数 IPA：id -> "复数词 [IPA]"
PLURAL_IPA = {
    1002748: "die Mehrgenerationenhäuser [ˌmeːɐ̯ɡenəʁaˈtsi̯oːnənˌhɔʏ̯zɐ]",
    1002749: "die Treffpunkte [ˈtʁɛfpʊŋktə]",
    1002751: "die Kinderbetreuungen [ˈkɪndɐbəˌtʁɔʏ̯ʊŋən]",
    1002752: "die Tagesmütter [ˈtaːɡəsˌmʏtɐ]",
    1002753: "die Babysitter [ˈbeːbiˌzɪtɐ]",
    1002755: "die Lebensalter [ˈleːbn̩sˌʔaltɐ]",
    1002756: "die Alterservices [ˈaltɐˌzɛʁvɪs]",
    1002757: "die Tagesbetreuungen [ˈtaːɡəsbəˌtʁɔʏ̯ʊŋən]",
    1002758: "die Haushaltshilfen [ˈhaʊ̯shaltsˌhɪlfən]",
    1002759: "die Ferienangebote [ˈfeːʁiənˌʔanɡəboːtə]",
    1002760: "die Alleinerziehenden [ˈaɪ̯nʔɛɐ̯ˌtsiːəndən]",
    1002761: "die Lieblinge [ˈliːplɪŋə]",
    1002762: "die Einweihungsfeiern [ˈaɪ̯nvaɪ̯ʊŋsˌfaɪ̯ɐn]",
    1002764: "die Schulhöfe [ˈʃuːlˌhøːfə]",
    1002765: "die Wangen [ˈvaŋən]",
    1002766: "die Rötungen [ˈʁøːtʊŋən]",
    1002767: "die Donner [ˈdɔnɐ]",
    1002769: "die Tränen [ˈtʁɛːnən]",
    1002770: "die Augenbrauen [ˈaʊ̯ɡn̩ˌbʁaʊ̯ən]",
    1002772: "die Zungen [ˈtsʊŋən]",
    1002773: "die Eintragungen [ˈaɪ̯ntʁaːɡʊŋən]",
    1002774: "die Sinne [ˈzɪnə]",
    1002778: "die Bahnhofshallen [ˈbaːnhoːfsˌhalən]",
    1002779: "die Schulsachen [ˈʃuːlˌzaxən]",
    1002780: "die Generationen [ɡenəʁaˈtsi̯oːnən]",
    1002783: "die Wohnungsschlüssel [ˈvoːnʊŋsˌʃlʏsl̩]",
    1002784: "die Bürotüren [byˈʁoːˌtyːʁən]",
    1002785: "die Einträge [ˈaɪ̯ntʁɛːɡə]",
    1002786: "die Zahnarzttermine [ˈtsaːnʔaːɐ̯tsttɛʁˌmiːnə]",
    1002787: "die Taschenkalender [ˈtaʃn̩kaˌlɛndɐ]",
    1002789: "die Geburtstagstorten [ɡəˈbuːɐ̯tstaːksˌtɔʁtən]",
    1002790: "die Lottos [ˈlɔtos]",
    1002791: "die Gedächtnisse [ɡəˈdɛçtnɪsə]",
    1002792: "die Hausflure [ˈhaʊ̯sˌfluːʁə]",
    1002793: "die Wohnungstüren [ˈvoːnʊŋsˌtyːʁən]",
    1002794: "die Merkbücher [ˈmɛʁkˌbyːçɐ]",
    1002796: "die Schirme [ˈʃɪʁmə]",
    1002797: "die Willen [ˈvɪlən]",
}

ARTICLE_IPA = {"der": "deːɐ̯", "die": "diː", "das": "das"}


def build_fixes(con):
    fixes = defaultdict(dict)

    def add(table, row_id, **fields):
        fixes[(table, int(row_id))].update({k: v for k, v in fields.items() if v is not None})

    # ---------- 名词：确定错误 ----------
    add("words", 13, single_format="das Emirat [das emiˈʁaːt]")
    add(
        "words", 1004884,
        german_word="Kaufsüchtige",
        phonetic="[ˈkaʊ̯fˌzʏçtɪɡə]",
        single_format="die Kaufsüchtige [diː ˈkaʊ̯fˌzʏçtɪɡə]",
        plural_format="die Kaufsüchtigen [diː ˈkaʊ̯fˌzʏçtɪɡən]",
        example_de="Das ist die Kaufsüchtige.",
        example_phonetic="[das ɪst diː ˈkaʊ̯fˌzʏçtɪɡə]",
    )
    phonetic_fill = {
        3: "bəˈhɑːməz",
        11: "dominiˈkaːnɪʃə ʁepuˌbliːk",
        68: "fɛɐ̯ˈaɪ̯nɪçtn̩ aˈʁaːbɪʃn̩ emiˈʁaːtə",
        70: "t͡sɛnˈtʁaːlʔaːfʁikaːnɪʃə ʁepuˌbliːk",
        255: "ʁaɪ̯n maɪ̯n ˈɛːɐ̯pɔːɐ̯t",
    }
    for row_id, ipa in phonetic_fill.items():
        add("words", row_id, phonetic=f"[{ipa}]")
    add(
        "words", 1002015,
        phonetic="[ˈdaʊ̯ɐ̯ˌfaːʁən]",
        single_format="das Dauerfahren [das ˈdaʊ̯ɐ̯ˌfaːʁən]",
        example_phonetic="[ˈdaʊ̯ɐ̯ˌfaːʁən kan zeːɐ̯ anˈʃtʁɛŋənt zaɪ̯n]",
    )

    words = {r["id"]: r for r in effective_rows(con, "words")}
    for r in words.values():
        if r["module"] != "b1-lesson-9" or "[" in (r.get("single_format") or ""):
            continue
        ipa = ipa_of(r.get("phonetic"))
        if not ipa:
            continue
        single = (r.get("single_format") or "").strip()
        article = single.split(" ", 1)[0].lower()
        art_ipa = ARTICLE_IPA.get(article, "")
        new_single = f"{single} [{art_ipa} {ipa}]".replace("  ", " ") if art_ipa else f"{single} [{ipa}]"
        fields = {"single_format": new_single}
        plural = (r.get("plural_format") or "").strip()
        if plural and plural not in ("-", "—", "–", "−") and r["id"] in PLURAL_IPA:
            fields["plural_format"] = PLURAL_IPA[r["id"]]
        add("words", r["id"], **fields)

    # ---------- 动词：确定错误 ----------
    du_ipa = {
        1000900: ("conj_present_du", "[taʊ̯xst]"),
        1000952: ("conj_present_du", "[ˈʃʁʊmpfst]"),
        1001243: ("conj_present_du", "[ɡʁaɪ̯fst]"),
        1001249: ("conj_present_du", "[hɔfst]"),
        1001250: ("conj_present_du", "[huːpst]"),
        1001255: ("conj_present_du", "[maxst kaˈpʊt]"),
        1001260: ("conj_present_du", "[ˈmɪʃst]"),
        1000305: ("conj_past_du", "[bʁaːxst]"),
        1000724: ("conj_past_du", "[ˈbandəst]"),
    }
    for row_id, (field, ipa) in du_ipa.items():
        row = next(r for r in effective_rows(con, "verbs") if r["id"] == row_id)
        form = form_of(row[field])
        add("verbs", row_id, **{field: f"{form} {ipa}"})

    add("verbs", 1001492,
        conj_present_du="rüstest nach [ˈʁʏstəst naːx]",
        conj_past_du="rütestest nach [ˈʁʏstətəst naːx]")
    add("verbs", 1001501,
        conj_present_du="rüstest aus [ˈʁʏstəst aʊ̯s]",
        conj_past_du="rütestest aus [ˈʁʏstətəst aʊ̯s]")
    add("verbs", 1000805,
        past_participle="phrasiert [fʁaˈziːɐ̯t]",
        third_person_singular_present="phrasiert [fʁaˈziːɐ̯t]",
        conj_present_ich="phrasiere [fʁaˈziːɐ̯ə]",
        conj_present_er_es_sie="phrasiert [fʁaˈziːɐ̯t]",
        conj_present_ihr="phrasiert [fʁaˈziːɐ̯t]")
    add("verbs", 1001113, conj_present_ich="signalisiere [zɪɡnaliˈziːʁə]")

    verbs = {r["id"]: r for r in effective_rows(con, "verbs")}

    # umtreiben：权威来源认定为可分动词，有限形式前缀后置
    row = verbs[1001483]
    add("verbs", 1001483,
        separable=1,
        phonetic="[ˈʊmˌtʁaɪ̯bn̩]",
        original_format="umtreiben [ˈʊmˌtʁaɪ̯bn̩]",
        third_person_singular_present="treibt um [tʁaɪ̯pt ʊm]",
        third_person_singular_past="trieb um [tʁiːp ʊm]",
        conj_present_ich="treibe um [ˈtʁaɪ̯bə ʊm]",
        conj_present_du="treibst um [tʁaɪ̯bst ʊm]",
        conj_present_er_es_sie="treibt um [tʁaɪ̯pt ʊm]",
        conj_present_ihr="treibt um [tʁaɪ̯pt ʊm]",
        conj_present_wir_sie_Sie="treiben um [ˈtʁaɪ̯bn̩ ʊm]",
        conj_past_ich="trieb um [tʁiːp ʊm]",
        conj_past_du="triebst um [tʁiːpst ʊm]",
        conj_past_er_es_sie="trieb um [tʁiːp ʊm]",
        conj_past_ihr="triebt um [tʁiːpt ʊm]",
        conj_past_wir_sie_Sie="trieben um [ˈtʁiːbn̩ ʊm]",
        example_de="Das treibt mich um.",
        example_phonetic="[das tʁaɪ̯pt mɪç ʊm]")

    add("verbs", 1001273,
        phonetic="[ˈtʁɔkn̩]",
        original_format="trocknen [ˈtʁɔkn̩]",
        conj_present_wir_sie_Sie="trocknen [ˈtʁɔkn̩]")
    add("verbs", 1000784,
        conj_present_ich="berücksichtige [bəˈʁʏkzɪçtɪɡə]",
        conj_past_ihr="berücksichtiget [bəˈʁʏkzɪçtɪɡət]")
    add("verbs", 1001374, conj_present_wir_sie_Sie="wuchern [ˈvuːxɐn]")

    # mailen：全行统一为 /meː/（英语借词 mail）
    mail_fields = [
        "phonetic", "original_format", "third_person_singular_present",
        "third_person_singular_past", "conj_present_ich", "conj_present_du",
        "conj_present_er_es_sie", "conj_present_ihr", "conj_present_wir_sie_Sie",
        "past_participle", "conj_past_ich", "conj_past_du", "conj_past_er_es_sie",
        "conj_past_ihr", "conj_past_wir_sie_Sie", "example_phonetic",
    ]
    mail = {}
    for f in mail_fields:
        v = str(verbs[1000212].get(f) or "")
        new = v.replace("maɪ̯", "meː").replace("meɪ̯", "meː")
        if new != v:
            mail[f] = new
    add("verbs", 1000212, **mail)

    # versalzen：z 统一读 /ts/，与 phonetic/du 一致
    add("verbs", 1001472,
        past_participle="versalzt [fɛɐ̯ˈzalts]",
        third_person_singular_present="versalzt [fɛɐ̯ˈzalts]",
        third_person_singular_past="versalzte [fɛɐ̯ˈzaltsə]",
        conj_present_ich="versalze [fɛɐ̯ˈzaltsə]",
        conj_present_er_es_sie="versalzt [fɛɐ̯ˈzalts]",
        conj_present_ihr="versalzt [fɛɐ̯ˈzalts]",
        conj_present_wir_sie_Sie="versalzen [fɛɐ̯ˈzaltsn̩]",
        conj_past_ich="versalzte [fɛɐ̯ˈzaltsə]",
        conj_past_du="versalztest [fɛɐ̯ˈzaltsəst]",
        conj_past_er_es_sie="versalzte [fɛɐ̯ˈzaltsə]",
        conj_past_ihr="versalztet [fɛɐ̯ˈzaltsət]",
        conj_past_wir_sie_Sie="versalzten [fɛɐ̯ˈzaltsən]",
        example_phonetic="[ɪç fɛɐ̯ˈzaltsə]")

    add("verbs", 1000292,
        third_person_singular_present="nimmt mit [nɪmt mɪt]",
        third_person_singular_past="nahm mit [naːm mɪt]",
        past_participle="mitgenommen [mɪtɡəˈnɔmən]")

    # ---------- 形容词：确定错误 + ɔɪ→ɔʏ 写法统一 ----------
    add("adjectives", 1000106, original_format="violett [vi̯oˈlɛt]")
    add("adjectives", 1001241,
        phonetic="[ˈflaɪ̯ʃˌlastɪç]",
        original_format="fleischlastig [ˈflaɪ̯ʃˌlastɪç]",
        comparative="fleischlastiger [ˈflaɪ̯ʃˌlastɪɡɐ]",
        superlative="am fleischlastigsten [am ˈflaɪ̯ʃˌlastɪɡstn̩]",
        example_phonetic="[das ɪst zeːɐ̯ ˈflaɪ̯ʃˌlastɪç]")
    add("adjectives", 1000667,
        phonetic="[ˈnaːəˌliːɡn̩t]",
        original_format="naheliegend [ˈnaːəˌliːɡn̩t]",
        comparative="naheliegender [ˈnaːəˌliːɡn̩dɐ]",
        superlative="am naheliegendsten [am ˈnaːəˌliːɡn̩tstn̩]",
        example_phonetic="[das ɪst diː ˈnaːəˌliːɡn̩də ˈløːzʊŋ]")
    add("adjectives", 1000639,
        phonetic="[ˌdɪfəʁɛnˈt͡siːɐ̯t]",
        original_format="differenziert [ˌdɪfəʁɛnˈt͡siːɐ̯t]",
        comparative="differenzierter [ˌdɪfəʁɛnˈt͡siːɐ̯tɐ]",
        superlative="am differenziertesten [am ˌdɪfəʁɛnˈt͡siːɐ̯təstn̩]",
        example_phonetic="[eːɐ̯ hat ˈaɪ̯nə ˌdɪfəʁɛnˈt͡siːɐ̯tə ˈmaɪ̯nʊŋ]")

    adjs = {r["id"]: r for r in effective_rows(con, "adjectives")}
    ipa_fields = ["phonetic", "original_format", "comparative", "superlative", "example_phonetic"]
    for row_id in [19, 1000178, 1000228, 1000396, 1000454, 1000461, 1000500]:
        changed = {}
        for f in ipa_fields:
            v = str(adjs[row_id].get(f) or "")
            new = v.replace("ɔɪ", "ɔʏ")
            if new != v:
                changed[f] = new
        add("adjectives", row_id, **changed)

    # ---------- 特殊词：确定错误 ----------
    add("special_words", 1000346,
        special_original="bald [balt]",
        special_superlative="am ehesten [am ˈeːəstn̩]",
        special_note_zh="bald 的比较级",
        special_note_en="comparative form of bald")
    add("special_words", 1000390,
        phonetic="[ˈdaːhɪnˌɡeːənt]",
        single_format="dahingehend [ˈdaːhɪnˌɡeːənt]",
        example_phonetic="[das ɪst ˈdaːhɪnˌɡeːənt]")

    # 功能词首字母大写项（Wie/Während 等）虽不合正字法，但库内已有对应小写词条；
    # 改名会制造有效重复，按已完成的去重口径保持原样，仅在此记录保留理由。

    return dict(fixes)


def resolve_target(con, table, row_id):
    """返回 (overlay_row_id, created_copy)。遵循 word_edits 覆盖规则。"""
    if con.execute(f"SELECT 1 FROM main.{table} WHERE id=?", (row_id,)).fetchone():
        return row_id, False
    if not con.execute(f"SELECT 1 FROM base.{table} WHERE id=?", (row_id,)).fetchone():
        raise RuntimeError(f"{table}:{row_id} 在 base/overlay 都不存在")
    blocked = con.execute(
        "SELECT 1 FROM word_edits WHERE table_name=? AND base_rowid=? AND tombstone=1",
        (table, row_id),
    ).fetchone()
    if blocked:
        raise RuntimeError(f"{table}:{row_id} 已被软删除，禁止编辑")
    cols = COLUMNS[table]
    names = ", ".join(cols)
    con.execute(
        f"INSERT INTO main.{table}({names}) SELECT {names} FROM base.{table} WHERE id=?",
        (row_id,),
    )
    con.execute(
        "INSERT INTO word_edits(table_name, base_rowid, overlay_rowid, tombstone, updated_at) "
        "VALUES(?,?,?,0,CURRENT_TIMESTAMP)",
        (table, row_id, row_id),
    )
    return row_id, True


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--apply", action="store_true", help="实际写入 overlay（默认只预览）")
    args = ap.parse_args()

    con = connect_rw()
    fixes = build_fixes(con)
    latest = {}
    for table in COLUMNS:
        for r in effective_rows(con, table):
            latest[(table, r["id"])] = r

    by_table = defaultdict(int)
    for (table, _), fields in fixes.items():
        by_table[table] += len(fields)
    print("计划修订词条/字段：")
    for table, n in by_table.items():
        print(f"  {table}: {len([k for k in fixes if k[0]==table])} 条 / {n} 字段")

    if not args.apply:
        print("\n--- DRY RUN 样例（每类前 3 条）---")
        for table in COLUMNS:
            shown = 0
            for (t, rid), fields in fixes.items():
                if t != table:
                    continue
                print(f"{t}:{rid} {latest[(t,rid)]['german_word']}")
                for k, v in fields.items():
                    print(f"    {k}: {latest[(t,rid)].get(k)!r} -> {v!r}")
                shown += 1
                if shown >= 3:
                    break
        print("\n未写数据库。确认后加 --apply 执行。")
        return

    backup_dir = HERE / "_audit_backups"
    backup_dir.mkdir(parents=True, exist_ok=True)
    backup_path = backup_dir / f"yougerm_overlay_before_audit_{datetime.now():%Y%m%d_%H%M%S}.db"
    dest = sqlite3.connect(str(backup_path))
    con.backup(dest)
    dest.close()
    print(f"\n已备份 overlay -> {backup_path}")

    con.execute("BEGIN")
    applied = 0
    copied = 0
    try:
        for (table, row_id), fields in sorted(fixes.items()):
            target, created = resolve_target(con, table, row_id)
            copied += int(created)
            for col, value in fields.items():
                if col not in COLUMNS[table]:
                    raise RuntimeError(f"未知字段 {table}.{col}")
                con.execute(
                    f"UPDATE main.{table} SET {col}=? WHERE id=?",
                    (value, target),
                )
                applied += 1
        con.execute("COMMIT")
    except Exception:
        con.execute("ROLLBACK")
        raise

    result = con.execute("PRAGMA integrity_check").fetchone()[0]
    print(f"已提交：{applied} 字段，{copied} 条 base 行新建 overlay 副本")
    print(f"integrity_check = {result}")
    for table in COLUMNS:
        n = len(effective_rows(con, table))
        print(f"effective {table}: {n}")


if __name__ == "__main__":
    main()
