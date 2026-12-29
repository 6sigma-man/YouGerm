/**
 * 模块名统一解析与简写：所有“模块选择/模块分组/单词卡片级别”入口共用，避免各界面显示不一致。
 * 规范模块名：{level}-{lesson|wordsadded|word}-{seq}，例如 a1-lesson-3、b1-wordsadded-1、c1-word-9。
 * - a1-lesson-3      → A1-3
 * - b1-wordsadded-1   → B1-W1（W 前缀与 lesson 序号区分）
 * - c1-word-9         → C1-9
 */
const GROUP_RE = /^([a-z]\d+)/i;
const LESSON_RE = /-lesson-([\d-]+)/i;
const WORDSADDED_RE = /-wordsadded-([\d-]+)/i;
const WORD_RE = /-word-([\d-]+)/i;

export const CEFR_LEVELS = ["A1", "A2", "B1", "B2", "C1"] as const;
export type WordLevel = (typeof CEFR_LEVELS)[number];

/** 由模块名推导唯一 CEFR 级别；按词边界匹配，避免 b12 被误判成 B1。 */
export function wordLevel(name?: string | null): WordLevel | "" {
  const s = String(name ?? "").toLowerCase();
  for (const lv of CEFR_LEVELS) {
    const k = lv.toLowerCase();
    if (new RegExp(`(?:^|[^a-z0-9])${k}(?:$|[^a-z0-9])`).test(s)) return lv;
  }
  return "";
}

export function moduleGroup(name: string): string {
  const m = name.match(GROUP_RE);
  return m ? m[1].toUpperCase() : "•";
}

/** 模块序列数字（取末尾第一段数字，如 b1-wordsadded-12 → 12；区间 1-3 → 1）。 */
export function moduleSeq(name: string): number {
  const m = name.match(/(\d+)(?:-\d+)?$/);
  return m ? Number(m[1]) : Number.MAX_SAFE_INTEGER;
}

export function moduleLesson(name: string): string {
  const w = name.match(WORDSADDED_RE);
  if (w) return `W${w[1]}`;
  const l = name.match(LESSON_RE);
  if (l) return l[1];
  const c = name.match(WORD_RE);
  if (c) return c[1];
  return name;
}

export function moduleShort(name: string): string {
  const group = moduleGroup(name);
  const lesson = moduleLesson(name);
  return group === "•" ? lesson : `${group}-${lesson}`;
}

/** 词库地图排序：级别 A1→C1 → 常规课程序列在前、wordsadded 在后 → 数字递增。 */
export function compareModules(a: string, b: string): number {
  const la = wordLevel(a), lb = wordLevel(b);
  const ia = la ? CEFR_LEVELS.indexOf(la) : CEFR_LEVELS.length;
  const ib = lb ? CEFR_LEVELS.indexOf(lb) : CEFR_LEVELS.length;
  if (ia !== ib) return ia - ib;
  const ka = WORDSADDED_RE.test(a) ? 1 : 0;
  const kb = WORDSADDED_RE.test(b) ? 1 : 0;
  if (ka !== kb) return ka - kb;
  const sa = moduleSeq(a), sb = moduleSeq(b);
  if (sa !== sb) return sa - sb;
  return a.localeCompare(b, "de");
}

/** 模块格子上的短标签：只保留纯数字/数字区间，例如 b1-wordsadded-1 → 1。 */
export function moduleCellLabel(name: string): string {
  const lesson = moduleLesson(name);
  if (/^\d+(-\d+)*$/.test(lesson)) return lesson;
  const nums = name.match(/\d+/g);
  return nums?.length ? nums[nums.length - 1] : name;
}
