"""Taxonomy v9: classify the 16 c1-word modules (2,117 words across 4 tables).

Strategy:
  1) Manual curation of 113 novel / low-confidence C1 words.
  2) Keep curated v8 exact rules (100 points) as authoritative.
  3) Mined high-precision Chinese/English keywords from the 9,561 already-classified words.
  4) kNN fallback on TF-IDF meanings for the rest.
  5) Emit exact-word rules for every C1 word + 8 new C1 sub-scenes into scene_taxonomy.json.
"""
import collections
import json
import math
import pathlib
import re
import sqlite3

import numpy as np
from sklearn.feature_extraction.text import TfidfVectorizer
from sklearn.metrics.pairwise import linear_kernel

ROOT = pathlib.Path(__file__).resolve().parents[1]
TAX_PATH = ROOT / "scene_taxonomy.json"
OVERLAY = pathlib.Path(r"C:\Users\87115\AppData\Roaming\com.yougerm.app\yougerm_overlay.db")
BASE = ROOT / "app/src-tauri/resources/base.db"
DB_RS = ROOT / "app/src-tauri/src/db.rs"

NEW_SUB_LIST = [
    ("law_politics", "law_politics_g5", "诉讼审判与犯罪惩治", "Litigation, Trials and Criminal Punishment",
     "Gerichtsverfahren, Urteile und Strafverfolgung",
     ["诉讼", "审判", "庭审", "原告", "被告", "证人", "证词", "判决", "裁决", "上诉",
      "修订", "审核", "绑架", "劫持", "伪造", "赝品", "贿赂", "收买", "走私", "偷运",
      "抢劫", "盗窃", "谋杀", "自杀", "卖淫", "斩首", "绞死", "勒死", "鞭打", "亵渎",
      "前科", "无责任能力", "替罪羊", "恶棍", "叛徒", "刽子手", "指纹", "prostitution",
      "litigation", "trial", "plaintiff", "kidnapping", "forgery", "bribe", "smuggle"]),
    ("law_politics", "law_politics_g6", "军事编制与武器装备", "Military Forces and Weaponry",
     "Militärstruktur und Waffenausrüstung",
     ["炮兵", "火炮", "步兵", "大炮", "军舰", "战舰", "武器", "弹药", "战役", "征讨",
      "反攻", "反击", "突袭", "爆破", "炸毁", "巡逻", "驻军", "占领", "老兵", "退伍",
      "平民", "船员", "海军", "陆军", "空军", "将军", "上将", "弓箭", "箭头", "停战",
      "artillery", "infantry", "cannon", "warship", "veteran", "civilian", "patrol"]),
    ("social_community", "social_community_g4", "宗教仪式与人生礼仪", "Religious Rites and Life Ceremonies",
     "Religiöse Riten und Lebenszeremonien",
     ["葬礼", "下葬", "安葬", "火化", "石棺", "棺椁", "掘墓", "加冕", "布道", "说教",
      "圣餐", "教皇", "教廷", "熏香", "乳香", "盛宴", "宴席", "洗礼", "婚礼", "宗教",
      "信仰", "无神论", "改宗", "殉道", "朝圣", "祈祷", "悼念", "哀悼",
      "funeral", "burial", "cremate", "coronation", "preach", "papal", "rite", "ritual"]),
    ("body_health_life", "body_health_life_g6", "疾病诊疗与药物预防", "Clinical Diseases, Medication and Prevention",
     "Krankheitsdiagnose, Behandlung und Vorbeugung",
     ["肝炎", "肺炎", "结核", "肿瘤", "疫苗", "药物", "药剂", "脑震荡", "挫伤", "青肿",
      "窒息", "传染", "感染", "症状", "诊断", "治疗", "预防", "超声", "手术", "麻醉",
      "并发症", "慢性病", "急性", "病理", "hepatitis", "pneumonia",
      "tuberculosis", "tumor", "vaccine", "ultrasound", "concussion", "bruise"]),
    ("science_research", "science_research_g2", "数学与基础科学学科", "Mathematics and Fundamental Sciences",
     "Mathematik und Grundlagenwissenschaften",
     ["几何", "算法", "天文", "物理", "化学", "生物", "数学", "原子", "分子", "细菌",
      "病毒", "细胞", "定理", "公式", "方程式", "微积分", "统计学", "生态学", "遗传",
      "geometrie", "geometry", "algorithm", "astronomy", "atom", "physics", "chemistry"]),
    ("economy_finance", "economy_finance_g6", "拍卖交易与珠宝珍品", "Auctions, Valuables and Luxury Goods",
     "Auktionen, Schmuck und Wertgegenstände",
     ["拍卖", "竞卖", "珠宝", "宝石", "珍宝", "钟表", "金饰", "奢侈品", "奖金", "保费",
      "奖品", "收藏", "古董", "artifact", "auction", "jewel", "jeweler", "premium"]),
    ("transport_travel", "transport_travel_g4", "船舶海事与航运", "Ships, Maritime and Shipping",
     "Schiffe, Seefahrt und Schifffahrt",
     ["游艇", "快艇", "货船", "货轮", "军舰", "战舰", "船体", "船员", "港口", "码头",
      "锚", "航行", "海运", "渡轮", "帆船", "船舱", "甲板",
      "yacht", "ship", "vessel", "harbor", "maritime", "crew", "voyage"]),
    ("nature_geography", "nature_geography_g7", "岩石矿物与荒野地貌", "Rocks, Minerals and Wilderness",
     "Gesteine, Mineralien und Wildnislandschaften",
     ["花岗岩", "岩石", "矿物", "矿石", "大理石", "砂岩", "荒野", "旷野", "沙漠", "沼泽",
      "悬崖", "峡谷", "冰川", "火山", "granite", "mineral", "wilderness", "canyon", "glacier"]),
]

# 113 个新概念/低置信度词的人工语义归类（按德文原形归一化匹配）
MANUAL = {
    "abschaum": ["properties_evaluative_g2", "people_family_g3"],
    "admiral": ["law_politics_g6", "occupations_professions_g1"],
    "algorithmus": ["science_research_g2", "technology_digital_g1"],
    "ambition": ["personality_traits_g2"],
    "arschkriecher": ["people_family_g3", "properties_evaluative_g2"],
    "artillerie": ["law_politics_g6"],
    "auktion": ["economy_finance_g6"],
    "beerdigung": ["social_community_g4"],
    "blutlinie": ["people_family_g1"],
    "dämmerung": ["nature_geography_g4"],
    "entführer": ["law_politics_g5", "people_family_g3"],
    "entführung": ["law_politics_g5"],
    "feindseligkeit": ["emotion_attitude_g3", "social_actions_g2"],
    "festmahl": ["food_drinking_g5", "social_community_g4"],
    "fingerabdruck": ["law_politics_g5", "body_health_life_g1"],
    "fälschung": ["law_politics_g5", "economy_finance_g6"],
    "gegenangriff": ["law_politics_g6", "social_actions_g2"],
    "gehirnerschütterung": ["body_health_life_g6"],
    "gelassenheit": ["personality_traits_g2", "emotion_attitude_g4"],
    "geometrie": ["science_research_g2"],
    "granit": ["nature_geography_g7"],
    "halbinsel": ["nature_geography_g3"],
    "henker": ["law_politics_g5", "occupations_professions_g1"],
    "hepatitis": ["body_health_life_g6"],
    "herrlichkeit": ["properties_evaluative_g1"],
    "heuchler": ["people_family_g3", "properties_evaluative_g2"],
    "homosexualität": ["social_community_g3", "people_family_g1"],
    "impfstoff": ["body_health_life_g6"],
    "infanterie": ["law_politics_g6"],
    "jacht": ["transport_travel_g4"],
    "juwel": ["economy_finance_g6"],
    "juwelier": ["economy_finance_g6", "occupations_professions_g4"],
    "kanone": ["law_politics_g6"],
    "kläger": ["law_politics_g5", "occupations_professions_g1"],
    "kriegsschiff": ["law_politics_g6", "transport_travel_g4"],
    "kronleuchter": ["home_household_g2"],
    "krönung": ["social_community_g4", "law_politics_g1"],
    "lungenentzündung": ["body_health_life_g6"],
    "pfeil": ["law_politics_g6", "materials_objects_g2"],
    "prellung": ["body_health_life_g6"],
    "prostitution": ["law_politics_g5", "social_community_g3"],
    "prämie": ["economy_finance_g6", "economy_finance_g5"],
    "revision": ["law_politics_g5", "workplace_office_g2"],
    "revolte": ["law_politics_g4", "law_politics_g2"],
    "rumpf": ["body_health_life_g1", "transport_travel_g4"],
    "sarkophag": ["social_community_g4", "built_environment_g1"],
    "schlachthof": ["built_environment_g3", "animals_plants_g2"],
    "schurke": ["people_family_g3", "law_politics_g5"],
    "sonnenuntergang": ["nature_geography_g4"],
    "sprengung": ["law_politics_g6", "actions_handling_g3"],
    "statthalter": ["law_politics_g1"],
    "suizid": ["body_health_life_g6", "emotion_attitude_g4"],
    "sündenbock": ["social_actions_g2", "people_family_g3"],
    "totengräber": ["social_community_g4", "occupations_professions_g3"],
    "transponder": ["technology_digital_g3", "transport_travel_g4"],
    "trüffel": ["food_drinking_g1"],
    "tuberkulose": ["body_health_life_g6"],
    "tumor": ["body_health_life_g6"],
    "tätowierung": ["clothing_personal_g2", "body_health_life_g1"],
    "ultraschall": ["body_health_life_g6", "technology_digital_g2"],
    "verräter": ["law_politics_g5", "social_actions_g2"],
    "versteigerung": ["economy_finance_g6"],
    "veteran": ["law_politics_g6", "people_family_g3"],
    "weihrauch": ["social_community_g4", "materials_objects_g1"],
    "wildnis": ["nature_geography_g7"],
    "zivilist": ["law_politics_g6", "people_family_g3"],
    "auspeitschen": ["law_politics_g5", "actions_handling_g3"],
    "barbarisch": ["properties_evaluative_g2", "law_politics_g4"],
    "beamen": ["technology_digital_g1", "actions_motion_g1"],
    "bestechen": ["law_politics_g5", "social_actions_g2"],
    "eichen": ["technology_digital_g2", "quantity_measure_g2"],
    "einäschern": ["social_community_g4"],
    "enthaupten": ["law_politics_g5"],
    "erdrosseln": ["law_politics_g5", "actions_handling_g3"],
    "ersticken": ["body_health_life_g6", "law_politics_g5"],
    "hypnotisieren": ["body_health_life_g5", "cognition_perception_g1"],
    "jubeln": ["emotion_attitude_g1", "communication_speech_g2"],
    "klimpern": ["properties_physical_g3", "arts_culture_g2"],
    "massieren": ["body_health_life_g4", "clothing_personal_g2"],
    "patrouillieren": ["law_politics_g6", "law_politics_g4"],
    "predigen": ["social_community_g4", "communication_speech_g1"],
    "punkten": ["sports_leisure_g1", "quantity_measure_g4"],
    "päpstlich": ["social_community_g4", "law_politics_g1"],
    "reimen": ["language_linguistics_g3", "arts_culture_g1"],
    "ritzen": ["body_health_life_g3", "actions_handling_g3"],
    "schamlos": ["properties_evaluative_g2"],
    "schmeicheln": ["social_actions_g3", "communication_speech_g2"],
    "schmuggeln": ["law_politics_g5", "economy_finance_g4"],
    "schnattern": ["properties_physical_g3", "animals_plants_g1"],
    "schänden": ["social_community_g4", "law_politics_g5"],
    "unverschämt": ["properties_evaluative_g2"],
    "wiehern": ["animals_plants_g1", "properties_physical_g3"],
    "überrumpeln": ["law_politics_g6", "emotion_attitude_g2"],
    "unzurechnungsfähig": ["law_politics_g5", "personality_traits_g1"],
    "durchsickern": ["communication_speech_g3", "actions_general_g4"],
    "verkehren": ["social_actions_g3", "transport_travel_g1"],
    "abartig": ["properties_evaluative_g2", "properties_status_g1"],
    "verblassen": ["properties_physical_g1", "actions_general_g2"],
    "ungeachtet": ["grammar_function_words_g2", "discourse_adverbs_g1"],
    "zumuten": ["social_actions_g2", "communication_speech_g2"],
    "erpicht": ["emotion_attitude_g1", "personality_traits_g2"],
    "stocken": ["actions_general_g4", "actions_motion_g1"],
    "unauffindbar": ["properties_status_g2", "cognition_perception_g1"],
    "schlicht": ["properties_physical_g2", "properties_evaluative_g3"],
    "partikel": ["language_linguistics_g3", "science_research_g2"],
    "vorbestraft": ["law_politics_g5"],
    "besatzung": ["law_politics_g6", "transport_travel_g4"],
    "eitel": ["properties_evaluative_g2", "personality_traits_g3"],
    "erhaltung": ["actions_general_g2", "nature_geography_g6"],
    "vorarbeiter": ["occupations_professions_g3", "workplace_office_g1"],
    "umlegen": ["actions_handling_g2", "economy_finance_g5"],
    "überlastung": ["quantity_measure_g3", "properties_status_g2"],
    "sagenhaft": ["properties_evaluative_g3", "arts_culture_g1"],
    # 抽样复核发现的明显误判
    "innenministerium": ["law_politics_g1"],
    "entbindung": ["body_health_life_g5", "law_politics_g3"],
    "ruhestand": ["economy_finance_g5", "people_family_g3"],
    "pensionierung": ["economy_finance_g5", "people_family_g3"],
    "feldzug": ["law_politics_g6"],
    "frachtschiff": ["transport_travel_g4", "economy_finance_g4"],
    "zischen": ["properties_physical_g3"],
}


# 高精度概念词规则（按最长匹配优先）；专门纠正 C1 新概念在 kNN 中的典型误判
CURATED_TERMS: list[tuple[str, str]] = [
    ("拘留", "law_politics_g5"), ("监禁", "law_politics_g5"), ("禁闭", "law_politics_g5"),
    ("法警", "law_politics_g5"), ("量刑", "law_politics_g5"), ("刑罚", "law_politics_g5"),
    ("搜查", "law_politics_g5"), ("追捕", "law_politics_g5"), ("引渡", "law_politics_g5"),
    ("屠杀", "law_politics_g5"), ("劫持", "law_politics_g5"), ("绑架", "law_politics_g5"),
    ("伪造", "law_politics_g5"), ("赝品", "law_politics_g5"), ("贿赂", "law_politics_g5"),
    ("走私", "law_politics_g5"), ("抢劫", "law_politics_g5"), ("盗窃", "law_politics_g5"),
    ("谋杀", "law_politics_g5"), ("卖淫", "law_politics_g5"), ("斩首", "law_politics_g5"),
    ("绞死", "law_politics_g5"), ("勒死", "law_politics_g5"), ("鞭打", "law_politics_g5"),
    ("亵渎", "law_politics_g5"), ("前科", "law_politics_g5"), ("替罪羊", "law_politics_g5"),
    ("刽子手", "law_politics_g5"), ("指纹", "law_politics_g5"), ("人口贩卖", "law_politics_g5"),
    ("掠夺", "law_politics_g5"), ("犯罪分子", "law_politics_g5"), ("骗子", "law_politics_g5"),
    ("炮兵", "law_politics_g6"), ("火炮", "law_politics_g6"), ("步兵", "law_politics_g6"),
    ("大炮", "law_politics_g6"), ("军舰", "law_politics_g6"), ("战舰", "law_politics_g6"),
    ("武器", "law_politics_g6"), ("弹药", "law_politics_g6"), ("战役", "law_politics_g6"),
    ("征讨", "law_politics_g6"), ("反攻", "law_politics_g6"), ("突袭", "law_politics_g6"),
    ("爆破", "law_politics_g6"), ("炸毁", "law_politics_g6"), ("巡逻", "law_politics_g6"),
    ("驻军", "law_politics_g6"), ("老兵", "law_politics_g6"), ("退伍", "law_politics_g6"),
    ("平民", "law_politics_g6"), ("海军", "law_politics_g6"), ("上将", "law_politics_g6"),
    ("特遣队", "law_politics_g6"), ("国防", "law_politics_g6"), ("枪械", "law_politics_g6"),
    ("部长", "law_politics_g1"), ("参议员", "law_politics_g1"), ("政府首脑", "law_politics_g1"),
    ("内政", "law_politics_g1"), ("外交", "law_politics_g1"), ("内阁", "law_politics_g1"),
    ("总统", "law_politics_g1"), ("议会", "law_politics_g1"), ("州长", "law_politics_g1"),
    ("公务员", "law_politics_g1"), ("总督", "law_politics_g1"), ("监事会", "economy_finance_g2"),
    ("葬礼", "social_community_g4"), ("下葬", "social_community_g4"), ("安葬", "social_community_g4"),
    ("火化", "social_community_g4"), ("石棺", "social_community_g4"), ("掘墓", "social_community_g4"),
    ("加冕", "social_community_g4"), ("布道", "social_community_g4"), ("教皇", "social_community_g4"),
    ("教廷", "social_community_g4"), ("圣餐", "social_community_g4"), ("熏香", "social_community_g4"),
    ("洗礼", "social_community_g4"), ("婚礼", "social_community_g4"), ("祈祷", "social_community_g4"),
    ("悼念", "social_community_g4"), ("上帝", "social_community_g4"), ("信仰", "social_community_g4"),
    ("肝炎", "body_health_life_g6"), ("肺炎", "body_health_life_g6"), ("结核", "body_health_life_g6"),
    ("肿瘤", "body_health_life_g6"), ("疫苗", "body_health_life_g6"), ("药剂", "body_health_life_g6"),
    ("脑震荡", "body_health_life_g6"), ("挫伤", "body_health_life_g6"), ("青肿", "body_health_life_g6"),
    ("窒息", "body_health_life_g6"), ("炎症", "body_health_life_g6"), ("乳腺癌", "body_health_life_g6"),
    ("偏头痛", "body_health_life_g6"), ("剂量", "body_health_life_g6"), ("注射", "body_health_life_g6"),
    ("恶心", "body_health_life_g3"), ("反胃", "body_health_life_g3"), ("疼痛", "body_health_life_g3"),
    ("受伤", "body_health_life_g3"), ("疾病", "body_health_life_g3"), ("消化", "body_health_life_g1"),
    ("几何", "science_research_g2"), ("算法", "science_research_g2"), ("天文", "science_research_g2"),
    ("物理", "science_research_g2"), ("化学", "science_research_g2"), ("生物", "science_research_g2"),
    ("数学", "science_research_g2"), ("原子", "science_research_g2"), ("力学", "science_research_g2"),
    ("机械学", "technology_digital_g2"), ("拍卖", "economy_finance_g6"), ("竞卖", "economy_finance_g6"),
    ("珠宝", "economy_finance_g6"), ("宝石", "economy_finance_g6"), ("珍宝", "economy_finance_g6"),
    ("收藏品", "economy_finance_g6"), ("奖金", "economy_finance_g6"), ("保费", "economy_finance_g6"),
    ("游艇", "transport_travel_g4"), ("快艇", "transport_travel_g4"), ("货船", "transport_travel_g4"),
    ("货轮", "transport_travel_g4"), ("船体", "transport_travel_g4"), ("船员", "transport_travel_g4"),
    ("港口", "transport_travel_g4"), ("码头", "transport_travel_g4"), ("航行", "transport_travel_g4"),
    ("海运", "transport_travel_g4"), ("渡轮", "transport_travel_g4"), ("帆船", "transport_travel_g4"),
    ("花岗岩", "nature_geography_g7"), ("岩石", "nature_geography_g7"), ("矿物", "nature_geography_g7"),
    ("矿石", "nature_geography_g7"), ("荒野", "nature_geography_g7"), ("旷野", "nature_geography_g7"),
    ("沙漠", "nature_geography_g7"), ("沼泽", "nature_geography_g7"), ("悬崖", "nature_geography_g7"),
    ("峡谷", "nature_geography_g7"), ("冰川", "nature_geography_g7"), ("水域", "nature_geography_g3"),
    ("水体", "nature_geography_g3"), ("半岛", "nature_geography_g3"), ("拍岸浪", "nature_geography_g4"),
    ("退休", "economy_finance_g5"), ("加薪", "economy_finance_g5"), ("工资", "economy_finance_g5"),
    ("薪水", "economy_finance_g5"), ("养老金", "economy_finance_g5"), ("保险", "economy_finance_g5"),
    ("意识形态", "abstract_concepts_g3"), ("思想体系", "abstract_concepts_g3"),
    ("数据库", "technology_digital_g1"), ("缩微胶片", "media_publishing_g1"),
    ("恶意", "properties_evaluative_g2"), ("恶毒", "properties_evaluative_g2"),
    ("邪恶", "properties_evaluative_g2"), ("阴险", "properties_evaluative_g2"),
    ("无耻", "properties_evaluative_g2"), ("卑劣", "properties_evaluative_g2"),
    ("性别歧视", "social_community_g3"), ("歧视", "social_community_g3"),
    ("量刑", "law_politics_g5"), ("同意", "social_actions_g2"), ("认可", "social_actions_g2"),
    ("允诺", "social_actions_g2"), ("疏散", "actions_motion_g1"), ("撤离", "actions_motion_g1"),
    ("输入", "technology_digital_g1"),     ("摘要", "workplace_office_g2"), ("卷宗", "workplace_office_g2"),
    ("档案", "workplace_office_g2"), ("簿记", "economy_finance_g1"), ("记账", "economy_finance_g1"),
    ("假设", "science_research_g1"), ("假说", "science_research_g1"),
    ("拍摄", "arts_culture_g3"), ("外景", "arts_culture_g3"), ("剧本", "arts_culture_g3"),
    ("任命", "workplace_office_g1"), ("委派", "workplace_office_g1"),
    ("航天", "technology_digital_g2"), ("太空", "science_research_g1"),
    ("沉默寡言", "personality_traits_g3"), ("起诉", "law_politics_g5"), ("控告", "law_politics_g5"),
    ("处决", "law_politics_g5"), ("死刑", "law_politics_g5"), ("供认", "law_politics_g5"),
    ("坦白", "law_politics_g5"), ("威胁", "law_politics_g5"), ("恐吓", "law_politics_g5"),
    ("抗争", "social_actions_g2"), ("对抗", "social_actions_g2"), ("引诱", "social_actions_g2"),
    ("诱惑", "social_actions_g2"), ("搭讪", "social_actions_g3"), ("乞讨", "social_actions_g3"),
    ("迷路", "actions_motion_g1"), ("扶起", "actions_handling_g2"), ("挺直", "actions_handling_g2"),
    ("无知", "properties_status_g1"), ("不知情", "properties_status_g1"),
    ("经济衰退", "economy_finance_g2"), ("迷信", "social_community_g4"),
    ("牺牲", "social_community_g4"), ("献祭", "social_community_g4"),
    ("义务", "law_politics_g3"), ("职责", "workplace_office_g1"),
    ("伪装", "law_politics_g4"), ("隐蔽", "law_politics_g4"),
    ("图表", "media_publishing_g1"), ("图解", "media_publishing_g1"),
    ("签名", "communication_speech_g3"), ("支柱", "built_environment_g1"),
    ("盘点", "quantity_measure_g4"), ("挤满", "quantity_measure_g4"),
    ("预言", "cognition_perception_g3"), ("预测", "cognition_perception_g3"),
    ("核对", "workplace_office_g2"), ("草案", "workplace_office_g2"),
    ("财产", "economy_finance_g1"), ("所有权", "law_politics_g3"),
    ("传票", "law_politics_g5"), ("传唤", "law_politics_g5"),
    ("贬低", "social_actions_g2"), ("羞辱", "social_actions_g2"),
    ("公益", "social_community_g2"), ("非营利", "social_community_g2"),
    ("亡灵", "social_community_g4"), ("加倍", "quantity_measure_fraction"),
    ("翻倍", "quantity_measure_fraction"), ("无品味", "properties_evaluative_g2"),
    ("俗气", "properties_evaluative_g2"), ("乏味", "properties_evaluative_g2"),
    ("无私", "personality_traits_g3"), ("利他", "personality_traits_g3"),
    ("囤积", "actions_handling_g2"), ("储存", "actions_handling_g2"),
    ("继任", "workplace_office_g1"), ("接班", "workplace_office_g1"),
    ("辩护", "law_politics_g5"), ("赔偿", "economy_finance_g5"),
    ("补偿", "economy_finance_g5"), ("收养", "people_family_g1"),
    ("卷走", "actions_motion_g1"), ("冲走", "actions_motion_g1"),
    ("审阅", "workplace_office_g2"), ("悬而未决", "actions_general_g4"),
    ("卷入", "actions_general_g4"), ("牵连", "actions_general_g4"),
    ("修订", "workplace_office_g2"), ("批准", "law_politics_g3"),
    ("准予", "law_politics_g3"), ("谴责", "law_politics_g5"),
    ("诅咒", "social_community_g4"), ("判罪", "law_politics_g5"),
    ("颁奖", "economy_finance_g6"), ("消毒", "body_health_life_g6"),
    ("灭菌", "body_health_life_g6"), ("祝福", "social_community_g4"),
    ("副作用", "body_health_life_g6"), ("预见", "cognition_perception_g3"),
    ("预料", "cognition_perception_g3"), ("房地产", "economy_finance_g2"),
]


def curated_sub(texts: list[str]) -> str | None:
    joined = " ".join(texts)
    hits = [(len(term), sid) for term, sid in CURATED_TERMS if term in joined]
    if not hits:
        return None
    hits.sort(key=lambda x: -x[0])
    return hits[0][1]


def norm(s: str) -> str:
    return s.strip().lower()


def is_cjk(ch: str) -> bool:
    return "\u3400" <= ch <= "\u9fff"


def keyword_hit(texts: list[str], keyword: str) -> bool:
    k = norm(keyword)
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


EN_STOP = {
    "against", "between", "through", "about", "before", "after", "under", "above",
    "although", "because", "however", "therefore", "during", "without", "within",
    "another", "although", "whether", "whatever", "whenever", "into", "onto",
}


def meaning_terms(zh: str, en: str) -> set[str]:
    """只用于规则挖掘：中文二字词 + 7 字母以上实词，避免英文虚词误伤。"""
    out: set[str] = set()
    for seg in re.sub(r"[^\u3400-\u9fff]", " ", zh or "").split():
        out.update(seg[i:i + 2] for i in range(len(seg) - 1))
    out.update(
        t for t in re.findall(r"[a-z]{7,}", re.sub(r"\[[^\]]*\]", " ", en or "").lower())
        if t not in EN_STOP
    )
    return out


def tfidf_tokens(text: str) -> list[str]:
    s = text.lower()
    out: list[str] = []
    for seg in re.sub(r"[^\u3400-\u9fff]", " ", s).split():
        out.extend(seg[i:i + 2] for i in range(len(seg) - 1))
        if len(seg) == 1:
            out.append(seg)
    out.extend(t for t in re.findall(r"[a-z]{3,}", re.sub(r"\[[^\]]*\]", " ", s)))
    return out


def load_corpus(conn: sqlite3.Connection, src: str):
    def cte(name: str) -> str:
        s = src.index(f'pub const {name}: &str = "')
        s = src.index('"', s) + 1
        e = src.index('";', s)
        return src[s:e]

    labeled, targets = [], []
    for tbl, cn, view in [
        ("words", "ALL_WORDS_CTE", "v_all_words"),
        ("verbs", "ALL_VERBS_CTE", "v_all_verbs"),
        ("adjectives", "ALL_ADJECTIVES_CTE", "v_all_adjectives"),
        ("special_words", "ALL_SPECIAL_CTE", "v_all_special_words"),
    ]:
        q = cte(cn) + (
            f" SELECT w.id,w.german_word,w.meaning_zh,w.meaning_en,w.module,"
            f" (SELECT group_concat(sub_id,'|') FROM (SELECT DISTINCT ws.sub_id"
            f" FROM main.word_scene ws WHERE ws.table_name='{tbl}' AND ws.row_id=w.id"
            f" AND ws.source='auto')) AS subs FROM {view} w"
        )
        for wid, g, zh, en, mod, subs in conn.execute(q):
            text = f"{zh or ''} {en or ''}"
            rec = {"table": tbl, "id": wid, "word": g or "", "zh": zh or "", "en": en or "", "module": mod or ""}
            if rec["module"].startswith("c1-word"):
                targets.append((rec, text))
            elif subs:
                labeled.append((rec, text, subs.split("|")))
    return labeled, targets


def main() -> None:
    tax = json.loads(TAX_PATH.read_text(encoding="utf-8"))
    src = DB_RS.read_text(encoding="utf-8")
    conn = sqlite3.connect(f"file:{OVERLAY}?mode=ro", uri=True)
    conn.execute("ATTACH DATABASE ? AS base", (str(BASE),))
    labeled, targets = load_corpus(conn, src)

    # 1) 新增 8 个子场景
    main_by_id = {m["id"]: m for m in tax["mains"]}
    existing_ids = {s["id"] for m in tax["mains"] for s in m["subs"]}
    kw_by_sub: dict[str, set[str]] = collections.defaultdict(set)
    for main_id, sid, zh, en, de, kws in NEW_SUB_LIST:
        assert main_id in main_by_id and sid not in existing_ids
        sub_obj = {"id": sid, "zh": zh, "en": en, "de": de, "keywords": [], "exact_words": []}
        main_by_id[main_id]["subs"].append(sub_obj)
        kw_by_sub[sid].update(norm(k) for k in kws if not k.startswith("."))
        existing_ids.add(sid)

    # 2) 从 9,561 个已归类词释义中挖掘高精度关键词
    sub_terms = collections.defaultdict(collections.Counter)
    sub_docs = collections.Counter()
    doc_subs = collections.defaultdict(set)
    for rec, text, subs in labeled:
        ts = meaning_terms(rec["zh"], rec["en"])
        for sid in subs:
            if sid not in existing_ids - {x[1] for x in NEW_SUB_LIST}:
                continue
            sub_docs[sid] += 1
            for t in ts:
                sub_terms[sid][t] += 1
                doc_subs[t].add(sid)
    mined_kw: dict[str, list[str]] = {}
    for sid, cnt in sub_terms.items():
        scored = [
            ((n / sub_docs[sid]) / math.log(1 + len(doc_subs[t])), t)
            for t, n in cnt.items()
            if n >= 2 and len(doc_subs[t]) <= 2
        ]
        scored.sort(reverse=True)
        mined_kw[sid] = [t for _, t in scored[:20]]
        kw_by_sub[sid].update(mined_kw[sid])

    # 3) v8 精确规则（100 分）
    exact_rules: dict[str, set[str]] = collections.defaultdict(set)
    for m in tax["mains"]:
        for s in m["subs"]:
            for w in s.get("exact_words", []):
                exact_rules[norm(w)].add(s["id"])

    # 4) 关键词规则（1 分），按 app/src-tauri/src/scene.rs 的算法
    kw_rules = [
        (norm(k), s["id"])
        for m in tax["mains"]
        for s in m["subs"]
        for k in kw_by_sub[s["id"]]
    ]

    def by_keywords(ts: list[str]) -> list[tuple[str, float]]:
        scores: dict[str, float] = collections.defaultdict(float)
        for k, sid in kw_rules:
            if keyword_hit(ts, k):
                scores[sid] += 1.0
        if not scores:
            return []
        ranked = sorted(scores.items(), key=lambda x: -x[1])
        top = [ranked[0]]
        if len(ranked) > 1 and ranked[1][1] >= 0.6 * ranked[0][1]:
            top.append(ranked[1])
        return top

    # 5) kNN 兜底
    vec = TfidfVectorizer(tokenizer=tfidf_tokens, token_pattern=None, min_df=1, sublinear_tf=True)
    X = vec.fit_transform([t for _, t, _ in labeled])
    Y = vec.transform([t for _, t in targets])
    S = (Y @ X.T).toarray()

    def by_knn(i: int) -> list[str]:
        order = np.argsort(-S[i])[:20]
        votes: dict[str, float] = collections.defaultdict(float)
        for j in order:
            w = float(S[i][j]) ** 2
            if w < 0.002:
                continue
            for sid in labeled[j][2]:
                if sid in existing_ids:
                    votes[sid] += w
        if not votes:
            return []
        ranked = sorted(votes.items(), key=lambda x: -x[1])
        out = [ranked[0][0]]
        if len(ranked) > 1 and ranked[1][1] >= 0.6 * ranked[0][1]:
            out.append(ranked[1][0])
        return out

    assignments: dict[str, list[str]] = {}
    sources = collections.Counter()
    subzh = {s["id"]: s["zh"] for m in tax["mains"] for s in m["subs"]}
    review_lines: list[str] = []
    for i, (rec, text) in enumerate(targets):
        w = norm(rec["word"])
        ts = [norm(x) for x in (rec["word"], rec["zh"], rec["en"]) if x]
        curated = curated_sub([rec["zh"], rec["en"]])
        if w in MANUAL:
            subs = MANUAL[w]
            sources["manual"] += 1
        elif w in exact_rules and curated is None:
            subs = sorted(exact_rules[w])
            sources["v8_exact"] += 1
        elif curated is not None:
            subs = [curated]
            sources["curated"] += 1
        else:
            kw = by_keywords(ts)
            if kw:
                subs = [s for s, _ in kw]
                sources["keyword"] += 1
            else:
                subs = by_knn(i)
                sources["knn"] += 1
        if not subs:
            raise RuntimeError(f"无法归类: {rec}")
        assignments[w] = subs
        review_lines.append(
            f"{rec['module']:<12} {rec['table'][:3]:<3} {rec['word']:<24} {rec['zh']:<26} -> "
            + ",".join(subzh.get(s, s) for s in subs)
        )
    pathlib.Path.home().joinpath("AppData/Local/Temp/c1_v9_review.txt").write_text(
        "\n".join(review_lines), encoding="utf-8"
    )

    # 6) 写入 taxonomy：新增子场景关键词 + 全部 2,117 词精确归类
    by_id = {s["id"]: s for m in tax["mains"] for s in m["subs"]}
    for sid, kws in kw_by_sub.items():
        by_id[sid]["keywords"] = sorted(set(by_id[sid].get("keywords", [])) | kws)
    for w, subs in assignments.items():
        for sid in subs:
            ew = by_id[sid].setdefault("exact_words", [])
            if w not in ew:
                ew.append(w)
    for sid in by_id:
        by_id[sid]["exact_words"] = sorted(set(by_id[sid].get("exact_words", [])))
    tax["version"] = 9
    tax["description"] = (
        "Semantic reclassification v9: 40 themes, 134 sub-scenes, "
        "exact-word rules plus mined semantic keyword layer (incl. C1 vocabulary)."
    )
    TAX_PATH.write_text(json.dumps(tax, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    print("targets:", len(targets), "sources:", dict(sources))
    print("mains:", len(tax["mains"]), "subs:", len(by_id))
    print("exact rules:", sum(len(s["exact_words"]) for s in by_id.values()))
    print("keywords:", sum(len(s["keywords"]) for s in by_id.values()))
    print("mined keywords:", sum(len(v) for v in mined_kw.values()))
    dist = collections.Counter(sid for subs in assignments.values() for sid in subs)
    print("assignments per sub (top 15):", dist.most_common(15))
    print("new sub counts:", {x[1]: dist[x[1]] for x in NEW_SUB_LIST})
    print("sample:", [(k, assignments[k]) for k in list(assignments)[:8]])


if __name__ == "__main__":
    main()
