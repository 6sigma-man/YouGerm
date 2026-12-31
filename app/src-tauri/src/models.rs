//! 前后端共享的数据结构（serde 序列化给 Vue）。

use serde::{Deserialize, Serialize};

/// 六大功能标识。贯穿 DB feature 维度 / 命令分派 / 路由 / 前端 store。
/// serde 小写串：gender / plural / noun / verb / adjective / special。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Feature {
    Gender,
    /// 复数识别：给名词选正确的复数词形（与 gender/noun 同源 words 表）。
    Plural,
    Noun,
    Verb,
    Adjective,
    Special,
}

impl Feature {
    pub fn as_str(&self) -> &'static str {
        match self {
            Feature::Gender => "gender",
            Feature::Plural => "plural",
            Feature::Noun => "noun",
            Feature::Verb => "verb",
            Feature::Adjective => "adjective",
            Feature::Special => "special",
        }
    }
    /// 题型：gender=选冠词(der/die/das)，plural=三选一选复数词形，其余=三选一选含义。
    pub fn is_article_quiz(&self) -> bool {
        matches!(self, Feature::Gender)
    }
    pub fn is_plural_quiz(&self) -> bool {
        matches!(self, Feature::Plural)
    }
}

/// 例句子对象（与 JSON `example` 对应）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Example {
    pub de: Option<String>,
    pub phonetic: Option<String>,
    pub zh: Option<String>,
    pub en: Option<String>,
}

/// 展示字段条目：key（前端据此取本地化标签）+ value（原样文本）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub key: String,
    pub value: String,
}

/// 展示分组：group 决定前端渲染样式（number/conjugation/info/detail…）；
/// 组内值相等（非空）的条目由前端分配同色胶囊以辅助辨别。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub group: String,
    pub entries: Vec<Entry>,
}

/// 通用内容项：所有功能共用一套结构，按 feature 填充 gender/sections。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentItem {
    pub id: i64,
    pub feature: Feature,
    pub german_word: String,
    pub phonetic: Option<String>,
    pub module: Option<String>,
    pub meaning_zh: Option<String>,
    pub meaning_en: Option<String>,
    /// 仅 gender/noun（共用 words 表）有值；其余为 None。
    pub gender: Option<String>,
    pub example: Option<Example>,
    pub sections: Vec<Section>,
}

/// 含义三选一的单个选项。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizOption {
    pub text_zh: String,
    pub text_en: String,
    pub correct: bool,
}

/// 一道题：内容项 + 选项（含义题=3 张卡；冠词题选项为空，答案取 item.gender）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub item: ContentItem,
    pub options: Vec<QuizOption>,
}

/// 模块列表项：模块名（原样 slug）+ 该模块词数，供选模块 UI。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleInfo {
    pub name: String,
    pub count: i64,
}

/// 场景子项：稳定 id + 三语名称 + 当前功能下的词数。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneSubInfo {
    pub id: String,
    pub main_id: String,
    pub name_zh: String,
    pub name_en: String,
    pub name_de: String,
    pub count: i64,
}

/// 场景主类及其子类，供「自选场景」与单词管理编辑使用。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneMainInfo {
    pub id: String,
    pub name_zh: String,
    pub name_en: String,
    pub name_de: String,
    pub count: i64,
    pub subs: Vec<SceneSubInfo>,
}

/// 前端提交的场景选择；main_id/sub_id 均为稳定 id。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SceneSelection {
    pub main_id: String,
    pub sub_id: String,
}

/// 单个单词当前场景（含名称与来源，便于单词管理直接展示）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordSceneInfo {
    pub main_id: String,
    pub sub_id: String,
    pub source: String,
    pub main_name_zh: String,
    pub main_name_en: String,
    pub main_name_de: String,
    pub sub_name_zh: String,
    pub sub_name_en: String,
    pub sub_name_de: String,
}

/// 登录返回的用户信息（注册已关闭，阶段28）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: i64,
    pub username: String,
    pub is_admin: bool,
}

/// 首页鲸鱼泡泡随机词（阶段34）：从四张词表等概率抽一行的展示快照。
/// feature 标记来源表；gender 仅名词（words 表）有值。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RandomWord {
    /// 词表行 id（发音体系按 id 定位预渲染音频,阶段35）
    pub id: i64,
    pub feature: String,
    pub german_word: String,
    pub phonetic: Option<String>,
    pub word_class: Option<String>,
    pub gender: Option<String>,
    pub meaning_zh: Option<String>,
    pub meaning_en: Option<String>,
    /// 名词性别联想短句（仅 words 表有值）。
    pub gender_recog: Option<String>,
}

/// 使用时长信息（阶段28）：登录后 begin_usage 返回，前端据此倒计时/心跳。
/// 管理员 remaining_seconds = -1 表示不限时；session_id = 0 表示未开会话（仅查询）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageInfo {
    pub session_id: i64,
    pub is_admin: bool,
    pub limit_seconds: i64,
    pub used_seconds: i64,
    pub remaining_seconds: i64,
}

/// 单题作答明细（前端提交）。user_answer 为所选含义文本或冠词；answer_ms 为该题作答耗时（阶段33）。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestDetailDto {
    pub word_id: i64,
    pub user_answer: String,
    pub is_correct: bool,
    #[serde(default)]
    pub answer_ms: i64,
    /// 跨表测试时该题的原生功能（words/verbs/adjectives/special_words 各自台账）；
    /// 缺省回退整卷 feature（单表测试不变）。审计修复·高危1。
    #[serde(default)]
    pub feature: Option<String>,
}

/// 提交测试后返回的结果概要。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResult {
    pub record_id: i64,
    pub question_count: i32,
    pub correct_count: i32,
    pub accuracy: f64,
    pub duration_seconds: i64,
    /// 本次最终完成用时（毫秒，提交确认时冻结）
    pub duration_ms: i64,
}

/// 排行榜条目。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaderboardEntry {
    pub rank: i64,
    pub username: String,
    pub accuracy: f64,
    pub duration_seconds: i64,
    /// 完成用时（毫秒）；排行榜排序口径（同正确率取 ms 更小者）
    pub duration_ms: i64,
    pub created_at: String,
}

/// 学习模式“已学过 / 未学过 / 错题本”三块的词数（供选块 UI）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningCounts {
    pub learned: i64,
    pub unlearned: i64,
    /// 该模式（learn）错题本词数（listen_progress mode='learn' 且 last_wrong 非空）。
    pub mistake: i64,
}

/// 单词审查（阶段51）四块词数：未审查/已审查 + 发音/书写两本错题（listen_progress mode='audit*'）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditCounts {
    pub reviewed: i64,
    pub unreviewed: i64,
    /// 发音错题本词数（mode='audit_voice' 且 last_wrong 非空）。
    pub voice_wrong: i64,
    /// 书写错题本词数（mode='audit_write' 且 last_wrong 非空）。
    pub write_wrong: i64,
}

/// 答题历史记录（个人中心）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRecord {
    pub id: i64,
    pub question_count: i32,
    pub correct_count: i32,
    pub accuracy: f64,
    pub duration_seconds: i64,
    /// 完成用时（毫秒）；旧数据由迁移按 duration_seconds*1000 回填
    pub duration_ms: i64,
    pub created_at: String,
}

/// 历史详情单条：内容项 + 本次所选 + 对错 + 该题耗时 ms（阶段33；旧行 0 表无数据）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailItem {
    pub item: ContentItem,
    pub user_answer: String,
    pub is_correct: bool,
    pub answer_ms: i64,
}

/// 各功能待复习到期数（阶段33 SRS，功能选择页/工作区红点）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureCount {
    pub feature: String,
    pub count: i64,
}

/// 娱乐分区（消消乐词义配对，阶段33 批次4）榜单条目：每用户最快通关成绩。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEntry {
    pub rank: i64,
    pub username: String,
    pub elapsed_sec: i64,
    pub pairs: i64,
    pub created_at: String,
}

/// 词库地图（阶段33 批次5）节点：完整内容项 + 学习状态。
/// status："due"(今日待复习) > "wrong"(错题本) > "learned"(已学) > "new"(未接触)。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordMapItem {
    pub item: ContentItem,
    pub status: String,
}

/// 词库地图饼图总览：四张合并表（base⊕overlay）词数与全库合计。
/// `plural` 是 words 的子集计数（有复数词形的名词），仅供复数识别徽标显示真实题量，不计入 total。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordTableCounts {
    pub words: i64,
    pub plural: i64,
    pub verbs: i64,
    pub adjectives: i64,
    pub special: i64,
    pub total: i64,
}

/// 词库地图模块×词表词数（合并视图 GROUP BY module；前端按 wordLevel 聚合成 A1-C1×四类矩阵）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleTypeCount {
    /// 物理表名：words / verbs / adjectives / special_words
    pub table: String,
    pub module: String,
    pub count: i64,
}

/// 词库地图真实检索命中：每词表的命中 id 集（驱动模块图标点亮与当前模块点阵高亮）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordMapTableHits {
    /// 物理表名：words / verbs / adjectives / special_words
    pub table: String,
    pub ids: Vec<i64>,
}

/// 鲸鱼成长档案（阶段33 批次6，跨 feature 全量汇总）：形态与水族缸解锁依据。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrowthProfile {
    /// 累计答题正确数（test_details.is_correct=1,含测试/复习重测）
    pub total_correct: i64,
    /// 已掌握词数（learned_words 去重 word_id）
    pub learned_words: i64,
    /// 错题毕业数（srs_graduated 去重 word_id,鲸鱼体型加成依据）
    pub graduated_words: i64,
}

/// 时间胶囊（阶段33 批次9）：open_at 为 unix 秒（INTEGER 口径,同 SRS）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capsule {
    pub id: i64,
    pub note: String,
    pub open_at: i64,
    pub opened: bool,
    pub created_at: String,
}

/// JSON 导入统计。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportStats {
    pub total: usize,
    pub inserted: usize,
    pub skipped: usize,
}

/// 数据导入历史单条（import_history 表）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHistoryRow {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub feature: String,
    pub file_name: String,
    /// "success" | "failed"
    pub status: String,
    pub total: i64,
    pub skipped: i64,
    pub inserted: i64,
    /// 本轮导入是否开启单词去重（阶段41）；false 表示同拼写已重复新增
    pub dedupe: bool,
    pub error_msg: Option<String>,
    pub created_at: Option<String>,
}

/// 单词管理（阶段31）检索命中项：四张合并表中的定位信息 + 卡片展示字段。
/// source: "base" | "overlay"（按 id 分段判定）；table: 物理表名（编辑/删除时需回传）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordSearchHit {
    pub id: i64,
    pub source: String,
    pub table: String,
    pub german_word: String,
    pub phonetic: Option<String>,
    pub meaning_zh: Option<String>,
    pub meaning_en: Option<String>,
    /// 额外展示列的列名（words→gender / special_words→word_class；其余表为 None）。
    pub extra_key: Option<String>,
    pub extra_value: Option<String>,
    /// 名词性别联想短句（仅 words 表有值）。
    pub gender_recog: Option<String>,
    /// 该词已有「纠正发音」覆盖音频时的扩展名（如 mp3/aac/wav）；无则 None（阶段44）。
    pub voice_override: Option<String>,
}

/// 错题本清单条目：单词信息 + 该模式最近一次错答文本（供查看/复制）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MistakeWordDto {
    pub id: i64,
    pub german_word: String,
    pub gender: Option<String>,
    pub phonetic: Option<String>,
    pub meaning_zh: Option<String>,
    pub meaning_en: Option<String>,
    pub module: Option<String>,
    pub last_wrong: String,
    pub updated_at: Option<String>,
}
