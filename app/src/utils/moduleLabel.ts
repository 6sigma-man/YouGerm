/**
 * 模块名统一简写：所有“模块选择/模块分组”入口共用，避免各界面显示不一致。
 * - a1-lesson-3      → A1-3
 * - g1-lesson-1-3    → G1-1-3
 * - 无 lesson 段      → 原样保留（靠 CSS 折行兜底，不再撑破按钮）
 */
const GROUP_RE = /^([a-z]\d+)/i;
const LESSON_RE = /-lesson-([\d-]+)/i;

export function moduleGroup(name: string): string {
  const m = name.match(GROUP_RE);
  return m ? m[1].toUpperCase() : "•";
}

export function moduleLesson(name: string): string {
  const m = name.match(LESSON_RE);
  return m ? m[1] : name;
}

export function moduleShort(name: string): string {
  const group = moduleGroup(name);
  const lesson = moduleLesson(name);
  return group === "•" ? lesson : `${group}-${lesson}`;
}

/** 模块格子上的短标签：只保留纯数字/数字区间，例如 b12-wordsadded-1 → 1。 */
export function moduleCellLabel(name: string): string {
  const lesson = moduleLesson(name);
  if (/^\d+(-\d+)*$/.test(lesson)) return lesson;
  const nums = name.match(/\d+/g);
  return nums?.length ? nums[nums.length - 1] : name;
}
