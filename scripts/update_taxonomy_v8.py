"""Taxonomy v8 upgrade: add exact-word rules for 57 new nouns and a low-weight semantic keyword layer."""
import collections
import json
import pathlib
import re
import sqlite3

ROOT = pathlib.Path(__file__).resolve().parents[1]
TAX_PATH = ROOT / "scene_taxonomy.json"
OVERLAY = pathlib.Path(r"C:\Users\87115\AppData\Roaming\com.yougerm.app\yougerm_overlay.db")
BASE = ROOT / "app/src-tauri/resources/base.db"
DB_RS = ROOT / "app/src-tauri/src/db.rs"

MAP = {
    "Abbruch": ["actions_handling_g3"],
    "Abdruck": ["media_publishing_g1", "cognition_perception_g1"],
    "Abendmahl": ["food_drinking_g5", "social_community_g1"],
    "Abfindung": ["economy_finance_g5"],
    "Abgang": ["actions_motion_g1", "transport_travel_g3"],
    "Abhandlung": ["education_learning_g4", "media_publishing_g1"],
    "Ablösung": ["materials_objects_g2", "economy_finance_g1"],
    "Abneigung": ["emotion_attitude_g3"],
    "Abrechnung": ["economy_finance_g1"],
    "Abreibung": ["actions_handling_g3"],
    "Abriegelung": ["actions_general_g4", "law_politics_g4"],
    "Abruf": ["communication_speech_g3", "actions_general_g3"],
    "Abschaum": ["properties_evaluative_g2"],
    "Absprung": ["actions_motion_g1"],
    "Absturz": ["actions_motion_g1", "nature_geography_g6"],
    "Abtei": ["built_environment_g1", "social_community_g1"],
    "Abteil": ["workplace_office_g1", "transport_travel_g2"],
    "Abtreibung": ["body_health_life_g4"],
    "Abzweigung": ["transport_travel_g1", "space_direction_g2"],
    "Adlige": ["people_family_g3", "law_politics_g1"],
    "Admiral": ["law_politics_g4", "occupations_professions_g1"],
    "Adoption": ["people_family_g1", "law_politics_g3"],
    "Affengeräusch": ["animals_plants_g1", "properties_physical_g3"],
    "Agenda": ["workplace_office_g2", "time_calendar_g1"],
    "Ahn": ["people_family_g1"],
    "Alarmstufe": ["law_politics_g4", "abstract_concepts_g2"],
    "Algorithmus": ["technology_digital_g1", "science_research_g1"],
    "Alleingang": ["actions_general_g1"],
    "Allerletzte": ["people_family_g3", "time_calendar_g2"],
    "Allgemeinheit": ["social_community_g2", "abstract_concepts_g2"],
    "Allianz": ["law_politics_g2", "law_politics_g1"],
    "Alptraum": ["body_health_life_g2", "emotion_attitude_g2"],
    "Ambition": ["personality_traits_g2", "emotion_attitude_g4"],
    "Analytiker": ["occupations_professions_g4", "science_research_g1"],
    "Anbau": ["animals_plants_g2", "built_environment_g1"],
    "Anblick": ["cognition_perception_g1", "properties_physical_g1"],
    "Anflug": ["transport_travel_g2", "abstract_concepts_g2"],
    "Angelegenheit": ["abstract_concepts_g2", "workplace_office_g2"],
    "Angesicht": ["body_health_life_g1"],
    "Anhieb": ["actions_general_g1", "actions_handling_g3"],
    "Animation": ["arts_culture_g3", "technology_digital_g1"],
    "Ankündigung": ["communication_speech_g1", "media_publishing_g2"],
    "Anlauf": ["actions_general_g1", "sports_leisure_g2"],
    "Anleihe": ["economy_finance_g1"],
    "Anmerkung": ["workplace_office_g2", "media_publishing_g1"],
    "Anomalie": ["properties_evaluative_g2", "abstract_concepts_g2"],
    "Anordnung": ["law_politics_g3", "workplace_office_g1"],
    "Ansammlung": ["quantity_measure_g4", "social_community_g2"],
    "Anschein": ["properties_physical_g1", "abstract_concepts_g2"],
    "Anschlag": ["law_politics_g4", "actions_handling_g3"],
    "Anspannung": ["emotion_attitude_g2"],
    "Anspielung": ["communication_speech_g1"],
    "Anstalt": ["built_environment_g3", "law_politics_g1"],
    "Anstellung": ["workplace_office_g1", "economy_finance_g5"],
    "Anstiftung": ["law_politics_g4", "social_actions_g2"],
    "Anstoß": ["cognition_perception_g2", "social_actions_g2"],
    "Anweisung": ["workplace_office_g2", "communication_speech_g1"],
}


def is_cjk(ch: str) -> bool:
    return "\u3400" <= ch <= "\u9fff"


def keyword_hit(texts: list[str], keyword: str) -> bool:
    k = keyword.strip().lower()
    if not k:
        return False
    if k.startswith("-"):
        return texts[0].endswith(k[1:])
    if k.startswith("^"):
        return texts[0].startswith(k[1:])
    for text in texts:
        if len(k) == 1 and all(is_cjk(c) for c in k):
            if text.strip() == k:
                return True
        elif k.isascii() and len(k) <= 3:
            if any(tok == k for tok in re.split(r"[^0-9a-zA-Z]+", text) if tok):
                return True
        elif k in text:
            return True
    return False


def main() -> None:
    tax = json.loads(TAX_PATH.read_text(encoding="utf-8"))
    conn = sqlite3.connect(f"file:{OVERLAY}?mode=ro", uri=True)
    conn.execute("ATTACH DATABASE ? AS base", (str(BASE),))
    src = DB_RS.read_text(encoding="utf-8")
    s = src.index('pub const ALL_WORDS_CTE: &str = "')
    s = src.index('"', s) + 1
    e = src.index('";', s)
    texts = [
        [x.strip().lower() for x in (g, zh, en) if x]
        for g, zh, en in conn.execute(
            src[s:e] + " SELECT w.german_word,w.meaning_zh,w.meaning_en FROM v_all_words w"
        )
    ]
    em = conn.execute(
        "select error_msg from import_history where id=274"
    ).fetchone()[0]
    issues = json.loads(em[len("NO_SCENE_MATCH:"):])["issues"]
    assert set(i["germanWord"] for i in issues) == set(MAP), "57-word list mismatch"

    by_id = {s["id"]: s for m in tax["mains"] for s in m["subs"]}
    assert all(sid in by_id for subs in MAP.values() for sid in subs), "invalid sub id"

    before_exact = sum(len(s.get("exact_words", [])) for s in by_id.values())
    for word, subs in MAP.items():
        form = word.strip().lower()
        for sid in subs:
            ew = by_id[sid].setdefault("exact_words", [])
            if form not in ew:
                ew.append(form)
    for sid, s in by_id.items():
        s["exact_words"] = sorted(set(s.get("exact_words", [])))
    after_exact = sum(len(s["exact_words"]) for s in by_id.values())

    stop_en = {
        "other", "general", "relations", "relation", "states", "state",
        "concepts", "concept", "attributes", "attribute", "and", "the",
        "of", "in", "for", "with", "from", "to", "types", "type", "items",
        "things", "people", "person", "social", "life", "world", "culture",
        "common", "various", "misc", "activities", "activity", "process",
        "processes", "expressions", "expression", "words", "word",
        "language", "system", "systems",
    }
    stop_zh = {
        "其他", "一般", "关系", "状态", "概念", "属性", "类别", "类型",
        "事物", "活动", "过程", "表达", "用语", "语言", "系统", "通用",
        "综合", "各种", "以及", "相关", "方面", "要素", "特征", "行为",
        "事件", "情况", "问题", "方式", "方法", "手段", "阶段", "程度",
        "范围", "领域", "组织", "机构", "人物", "人员", "生活", "社会",
        "文化", "世界", "与", "和", "及", "的",
    }
    name_kw: dict[str, set[str]] = collections.defaultdict(set)
    for sid, s in by_id.items():
        for part in re.split(r"[与、和及/·（）()]", s["zh"]):
            part = part.strip()
            if 2 <= len(part) <= 6 and all(is_cjk(c) for c in part) and part not in stop_zh:
                name_kw[sid].add(part)
        for w in re.findall(r"[A-Za-z]{5,}", s["en"]):
            if w.lower() not in stop_en:
                name_kw[sid].add(w.lower())
    curated_kw: dict[str, set[str]] = collections.defaultdict(set)
    for it in issues:
        subs = MAP[it["germanWord"]]
        for zh in (it["meaningZh"] or "").replace("；", ";").split(";"):
            zh = zh.strip()
            if len(zh) >= 2 and all(is_cjk(c) for c in zh):
                for sid in subs:
                    curated_kw[sid].add(zh)
        en = (it["meaningEn"] or "").split("[")[0]
        for tok in re.findall(r"[a-zA-Z]{5,}", en.lower()):
            for sid in subs:
                curated_kw[sid].add(tok)

    added_kw = 0
    for sid, s in by_id.items():
        existing = set(s.get("exact_words", [])) | set(s.get("keywords", []))
        kws = set(s.get("keywords", []))
        for k in name_kw[sid]:
            if k not in existing and sum(keyword_hit(t, k) for t in texts) <= 15:
                kws.add(k)
        for k in curated_kw[sid]:
            if k not in existing and sum(keyword_hit(t, k) for t in texts) <= 50:
                kws.add(k)
        added_kw += len(kws - set(s.get("keywords", [])))
        s["keywords"] = sorted(kws)

    tax["version"] = 8
    tax["description"] = (
        "Semantic reclassification v8: 40 themes, 126 sub-scenes, "
        "exact-word rules plus low-weight semantic keyword layer."
    )
    TAX_PATH.write_text(
        json.dumps(tax, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print("exact_words:", before_exact, "->", after_exact, "(+", after_exact - before_exact, ")")
    print("keywords added:", added_kw, "total:", sum(len(s["keywords"]) for s in by_id.values()))
    print("subs with keywords:", sum(1 for s in by_id.values() if s["keywords"]), "/", len(by_id))


if __name__ == "__main__":
    main()
