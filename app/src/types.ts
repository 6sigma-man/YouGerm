// 与 src-tauri/src/models.rs 对齐的前端类型（六功能通用引擎）。

/** 六大功能标识（serde 小写串）。 */
export type Feature = "gender" | "plural" | "noun" | "verb" | "adjective" | "special";

/** 例句子对象。 */
export interface Example {
  de?: string | null;
  phonetic?: string | null;
  zh?: string | null;
  en?: string | null;
}

/** 展示字段条目：key 用于本地化标签，value 原样文本。 */
export interface Entry {
  key: string;
  value: string;
}

/** 展示分组：group 决定渲染样式（number/conjugation/info/detail）。 */
export interface Section {
  group: string;
  entries: Entry[];
}

/** 通用内容项：所有功能共用，按 feature 填充 gender/sections。 */
export interface ContentItem {
  id: number;
  feature: Feature;
  germanWord: string;
  phonetic?: string | null;
  module?: string | null;
  meaningZh?: string | null;
  meaningEn?: string | null;
  /** 仅 gender/noun（共用 words 表）有值。 */
  gender?: string | null;
  example?: Example | null;
  sections: Section[];
}

/** 含义三选一的单个选项（复数题复用：textZh=复数词形，textEn 空）。 */
export interface QuizOption {
  textZh: string;
  textEn: string;
  correct: boolean;
}

/** 一道题：内容项 + 选项（含义/复数题=3 张卡；冠词题选项为空，答案取 item.gender）。 */
export interface Question {
  item: ContentItem;
  options: QuizOption[];
}

/** 模块列表项（list_modules）：原样 slug + 词数。 */
export interface ModuleInfo {
  name: string;
  count: number;
}

/** 场景子类：稳定 id + 三语名称 + 当前功能下的词数。 */
export interface SceneSubInfo {
  id: string;
  mainId: string;
  nameZh: string;
  nameEn: string;
  nameDe: string;
  count: number;
}

/** 场景主类及其子类（list_scenes）。 */
export interface SceneMainInfo {
  id: string;
  nameZh: string;
  nameEn: string;
  nameDe: string;
  count: number;
  subs: SceneSubInfo[];
}

/** 单词当前场景及来源（get_word_scenes）。 */
export interface WordSceneInfo {
  mainId: string;
  subId: string;
  source: "auto" | "manual";
  mainNameZh: string;
  mainNameEn: string;
  mainNameDe: string;
  subNameZh: string;
  subNameEn: string;
  subNameDe: string;
}

export interface User {
  id: number;
  username: string;
  isAdmin?: boolean;
}

/** 使用时长信息（begin_usage / get_usage_info 返回）。永久管理员 remainingSeconds = -1 不限时；临时管理员与普通人返回剩余秒数。 */
export interface UsageInfo {
  sessionId: number;
  isAdmin: boolean;
  limitSeconds: number;
  usedSeconds: number;
  remainingSeconds: number;
}

/** 学习模式“已学过 / 未学过 / 错题本”三块的词数。 */
export interface LearningCounts {
  learned: number;
  unlearned: number;
  mistake: number;
}

/** 单词审查（阶段51）四块词数：未审查/已审查 + 发音/书写两本错题。 */
export interface AuditCounts {
  reviewed: number;
  unreviewed: number;
  voiceWrong: number;
  writeWrong: number;
}

/** 单题作答明细（前端提交）。userAnswer 为所选含义文本或冠词；answerMs 该题耗时（阶段33）。 */
export interface TestDetailDto {
  wordId: number;
  userAnswer: string;
  isCorrect: boolean;
  answerMs: number;
  /** 跨表测试时该题的原生功能（后端按其写台账，防四表 id 撞号污染） */
  feature?: string;
}

export interface TestResult {
  recordId: number;
  questionCount: number;
  correctCount: number;
  accuracy: number;
  durationSeconds: number;
  /** 最终完成用时（毫秒，提交确认时冻结并入库）。 */
  durationMs: number;
}

export interface LeaderboardEntry {
  rank: number;
  username: string;
  accuracy: number;
  durationSeconds: number;
  /** 完成用时（毫秒）；排行榜排序口径。 */
  durationMs: number;
  createdAt: string;
}

/** 娱乐分区(消消乐词义配对,阶段33 批次4)榜单条目:每用户最快通关。 */
export interface MemoryEntry {
  rank: number;
  username: string;
  elapsedSec: number;
  pairs: number;
  createdAt: string;
}

/** 词库地图(阶段33 批次5)节点:完整内容项 + 状态 due/wrong/learned/new。 */
export interface WordMapItemDto {
  item: ContentItem;
  status: "due" | "wrong" | "learned" | "new";
}

/** 词库地图饼图总览:四张合并表词数与全库合计(gender/noun 同源 words)。
 * plural 是 words 的子集（有复数词形的名词）,不计入 total。 */
export interface WordTableCountsDto {
  words: number;
  plural: number;
  verbs: number;
  adjectives: number;
  special: number;
  total: number;
}

/** 词库地图模块×词表词数（顶部等级矩阵数据源；等级由 wordLevel(module) 前端派生）。 */
export interface ModuleTypeCountDto {
  table: string;
  module: string;
  count: number;
}

/** 词库地图真实检索命中:每词表命中 id 集(模块图标点亮 + 当前模块点阵高亮)。 */
export interface WordMapTableHitsDto {
  table: string;
  ids: number[];
}

/** 鲸鱼成长档案(阶段33 批次6):跨 feature 汇总的形态/水族缸解锁依据。 */
export interface GrowthProfileDto {
  totalCorrect: number;
  learnedWords: number;
  graduatedWords: number;
}

/** 时间胶囊(阶段33 批次9):openAt 为 unix 秒。 */
export interface CapsuleDto {
  id: number;
  note: string;
  openAt: number;
  opened: boolean;
  createdAt: string;
}

/** 首页鲸鱼泡泡随机词（阶段34）：四表等概率抽一行,gender 仅名词有 */
export interface RandomWordDto {
  /** 词表行 id（发音音频定位用,阶段35） */
  id: number;
  feature: string;
  germanWord: string;
  phonetic: string | null;
  wordClass: string | null;
  gender: string | null;
  meaningZh: string | null;
  meaningEn: string | null;
  /** 名词性别联想短句（仅名词有值）。 */
  genderRecog?: string | null;
}

/** 词条音频（get_word_audio）：base64 载荷,前端转 data URL 播放（阶段35 发音体系）。 */
export interface VoiceAudioDto {
  engine: string;
  mime: string;
  data: string;
}

/** 语音库状态（get_voice_status,配置页统计用）。 */
export interface VoiceStatusDto {
  userDir: string;
  resourceDir: string | null;
  supertonicInstalled: boolean;
  engines: { name: string; count: number }[];
  totalWords: number;
}

/** 某 (lang,engine) 渲染进度快照（get_render_status / start_render_batch，配置页一键渲染用）。 */
export interface RenderStatusDto {
  lang: string;
  engine: string;
  sid: number;
  supported: boolean;
  installed: boolean;
  total: number;
  rendered: number;
}

/** 分类渲染树叶子：某音色（sid）在全库词表口径下的已渲染/未渲染计数（get_render_overview）。 */
export interface RenderVoiceDto {
  sid: number;
  rendered: number;
  unrendered: number;
}
export interface RenderEngineDto {
  engine: string;
  installed: boolean;
  voices: RenderVoiceDto[];
}
export interface RenderLangDto {
  lang: string;
  total: number;
  engines: RenderEngineDto[];
}

/** 发音评测台词条（get_voice_test_words,阶段A 预渲染 50 词清单;en/zh 含义由后端按 feature+id 回填,供三语试听取词）。 */
export interface VoiceTestWord {
  feature: string;
  id: number;
  germanWord: string;
  meaningEn?: string | null;
  meaningZh?: string | null;
}

export interface HistoryRecord {
  id: number;
  questionCount: number;
  correctCount: number;
  accuracy: number;
  durationSeconds: number;
  /** 完成用时（毫秒）。 */
  durationMs: number;
  createdAt: string;
}

/** 历史详情单条：内容项 + 本次所选 + 对错 + 该题耗时 ms（旧行 0 表无数据显 -）。 */
export interface DetailItem {
  item: ContentItem;
  userAnswer: string;
  isCorrect: boolean;
  answerMs: number;
}

export interface ImportStats {
  total: number;
  inserted: number;
  skipped: number;
}

/** JSON 导入未命中语义场景的单条问题词（后端 NO_SCENE_MATCH 结构化错误负载）。 */
export interface ImportSceneIssue {
  index: number;
  table: string;
  germanWord: string;
  meaningZh: string;
  meaningEn: string;
  reason: string;
}

export interface ImportSceneIssueReport {
  count: number;
  issues: ImportSceneIssue[];
}

/** 数据导入历史单条（import_history 表，含失败记录）。 */
export interface ImportHistoryRow {
  id: number;
  userId: number;
  username: string;
  feature: string;
  fileName: string;
  status: "success" | "failed";
  total: number;
  skipped: number;
  inserted: number;
  /** 本轮导入是否开启单词去重（阶段41）；false = 同拼写被重复新增 */
  dedupe: boolean;
  errorMsg?: string | null;
  createdAt?: string | null;
}

export type WordSource = "db" | "modules" | "tested" | "untested" | "test_mistake";

/** 单词管理（阶段31）检索命中项：四张合并表中的定位信息 + 展示字段。 */
export interface WordSearchHit {
  id: number;
  /** "base" | "overlay"（按 id 分段判定） */
  source: string;
  /** 物理表名：words / verbs / adjectives / special_words */
  table: string;
  germanWord: string;
  phonetic?: string | null;
  meaningZh?: string | null;
  meaningEn?: string | null;
  /** 额外展示列的列名（gender / word_class；其余为 null）。 */
  extraKey?: string | null;
  extraValue?: string | null;
  /** 名词性别联想短句（仅 words 表有值）。 */
  genderRecog?: string | null;
  /** 该词是否已有「纠正发音」覆盖音频（阶段44；有则回传扩展名,如 aac/mp3/wav）。 */
  voiceOverride?: string | null;
}

/** 新增单词（阶段36）：overlay 新行 id + 该词音频 key（`<表前缀>_<id>`）。 */
export interface WordAddResult {
  id: number;
  key: string;
}

/** 回收站条目（阶段38）：删除的词可还原，纯增量词可彻底删除。 */
export interface DeletedWordDto {
  /** word_edits.id：还原/彻底删除都传它 */
  recordId: number;
  table: string;
  /** 原行 id（仅展示） */
  id: number;
  germanWord: string;
  deletedAt: string;
  /** "base" | "overlay" */
  source: string;
  purgeable: boolean;
}

/** 备份文件（阶段38，设置页数据备份区块）。 */
export interface BackupFileDto {
  path: string;
  name: string;
  bytes: number;
  /** epoch 秒 */
  createdAt: number;
  /** "auto" | "manual" | "pre_restore" */
  kind: string;
}

/** 检索分页结果（阶段38）：hits + 四表命中总数 + 是否还有更多。 */
export interface SearchResult {
  hits: WordSearchHit[];
  total: number;
  hasMore: boolean;
}

/** 单个「语言·引擎」运行时缓存占用（阶段38）。 */
export interface CacheStat {
  lang: string;
  engine: string;
  files: number;
  bytes: number;
}

/** 语音缓存目录汇总（阶段38）。 */
export interface CacheStats {
  dir: string;
  totalFiles: number;
  totalBytes: number;
  items: CacheStat[];
}

/** 缓存清理结果（阶段38）。 */
export interface ClearResult {
  removedFiles: number;
  freedBytes: number;
}
