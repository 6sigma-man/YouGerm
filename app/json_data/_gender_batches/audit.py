#!/usr/bin/env python3
"""按 rule_of_n_recognition.txt 对新生成的单模块 gender_recog 做机械审查。

用法：python audit.py <input.json> <done.json>
输出：JSON 报告，含 key 覆盖、格式、禁用词、场景识别、性别映射、场景统计/上限/连续段。
场景上限超限只作 WARN（锁定规则优先，标准允许不均衡）；其它违规作 ERROR。
"""
import json
import math
import sys

SCENES = {
    1: {"der": (["红色", "红色的"], ["red"]), "die": (["蓝色", "蓝色的"], ["blue"]), "das": (["绿色", "绿色的"], ["green"])},
    2: {"der": (["在天上"], ["in the sky"]), "die": (["在地下"], ["underground"]), "das": (["在地表"], ["on the ground"])},
    3: {"der": (["在上升"], ["rising"]), "die": (["在下降"], ["falling"]), "das": (["停止"], ["stops"])},
    4: {"der": (["很悦耳"], ["melodious"]), "die": (["很吵闹"], ["noisy"]), "das": (["很有节奏"], ["rhythmic"])},
    5: {"der": (["很热"], ["hot"]), "die": (["很冷"], ["cold"]), "das": (["很温和"], ["mild"])},
    6: {
        "der": (["有男人", "里有男人", "是男人"], ["has a man", "there is a man", "is a man"]),
        "die": (["有女人", "里有女人", "是女人"], ["has a woman", "there is a woman", "is a woman"]),
        "das": (["有孩子", "里有孩子", "是孩子"], ["has a child", "there is a child", "is a child"]),
    },
    7: {
        "der": (["速度快"], ["is fast"]),
        "die": (["速度慢"], ["is slow"]),
        "das": (["是匀速的", "速度匀速"], ["keeps a steady speed"]),
    },
    8: {
        "der": (["是美式风格"], ["American style"]),
        "die": (["是德式风格"], ["German style"]),
        "das": (["是中式风味", "有中国味", "有中国人"], ["Chinese flavor", "Chinese vibe", "Chinese people"]),
    },
    9: {"der": (["很甜"], ["sweet"]), "die": (["很苦"], ["bitter"]), "das": (["很酸"], ["sour"])},
    10: {"der": (["很硬"], ["hard"]), "die": (["很软"], ["soft"]), "das": (["有弹性"], ["springy"])},
}
BAN = [
    "像", "仿佛", "变成", "做成", "戴上", "穿上", "披着", "举着", "帽子", "斗篷",
    "弹簧", "蜗牛", "爬楼梯", "飞上天空", "喷火", "翻跟头", "敲门",
    "苏式", "Soviet", "der ", "die ", "das ", "阳性", "阴性", "中性",
]


def detect(gender, sentence, zh, en):
    low = en.lower()
    hits = []
    for sid, mapping in SCENES.items():
        keys_zh, keys_en = mapping[gender]
        if any(k in zh for k in keys_zh) and any(k.lower() in low for k in keys_en):
            hits.append(sid)
    return hits


def audit(input_path, done_path):
    with open(input_path, encoding="utf-8") as f:
        items = json.load(f)
    with open(done_path, encoding="utf-8") as f:
        done = json.load(f)

    errors, warnings = [], []
    expected = {r["word"] for r in items}
    actual = set(done)
    for w in sorted(expected - actual):
        errors.append({"word": w, "type": "MISSING_KEY"})
    for w in sorted(actual - expected):
        errors.append({"word": w, "type": "EXTRA_KEY"})

    scenes = []
    for r in items:
        w, g = r["word"], r["gender"]
        s = done.get(w)
        if s is None:
            continue
        if not isinstance(s, str):
            errors.append({"word": w, "type": "NOT_STRING"})
            scenes.append(None)
            continue
        if s.count(";") != 1:
            errors.append({"word": w, "type": "SEMICOLON", "value": s})
            scenes.append(None)
            continue
        zh, en = s.split(";", 1)
        hits = detect(g, s, zh, en)
        if len(hits) != 1:
            errors.append({"word": w, "type": "SCENE_UNCLEAR_OR_MIXED", "hits": hits, "value": s})
            scenes.append(hits[0] if hits else None)
        else:
            scenes.append(hits[0])
        banned = [b for b in BAN if b in s]
        if banned:
            errors.append({"word": w, "type": "BANNED", "tokens": banned, "value": s})
        # 标准写“尽量 4-12 字”，硬下限取 3，避免“茶很甜”这类合规短句误判。
        if not (3 <= len(zh.strip()) <= 30) or not (3 <= len(en.split()) <= 12):
            errors.append({"word": w, "type": "LENGTH", "value": s})

    n = len(items)
    counts = {i: scenes.count(i) for i in SCENES}
    limit = math.ceil(n / 10) + 1
    if counts.get(1, 0) > n * 0.2:
        warnings.append({"type": "COLOR_RATIO", "count": counts[1], "max": n * 0.2})
    for sid, c in counts.items():
        if c > limit:
            warnings.append({"type": "SCENE_OVER_LIMIT", "scene": sid, "count": c, "limit": limit})
    run = 1
    for i in range(1, len(scenes)):
        if scenes[i] is not None and scenes[i] == scenes[i - 1]:
            run += 1
        else:
            run = 1
        if run >= 3:
            warnings.append({"type": "CONSECUTIVE_SAME_SCENE", "index": i, "scene": scenes[i], "run": run})

    return {
        "words": n,
        "keys": len(done),
        "scenes": counts,
        "sceneLimit": limit,
        "colorRatio": round(counts.get(1, 0) / n, 4) if n else 0,
        "errors": errors,
        "warnings": warnings,
    }


if __name__ == "__main__":
    print(json.dumps(audit(sys.argv[1], sys.argv[2]), ensure_ascii=False, indent=2))
