// 季节主题（阶段33 批次8）：按系统月份映射皮肤,无持久化、无后端。
// 3-4月 复活节 / 7-8月 夏日 / 10月 落叶 / 11-2月 冬季飘雪(12月加圣诞) / 其余无叠层。
export type SeasonTheme = "easter" | "summer" | "autumn" | "winter" | "none";

export function currentTheme(date = new Date()): SeasonTheme {
  const m = date.getMonth(); // 0-11
  if (m === 2 || m === 3) return "easter";
  if (m === 6 || m === 7) return "summer";
  if (m === 9) return "autumn";
  if (m === 10 || m === 11 || m === 0 || m === 1) return "winter";
  return "none";
}

/** 冬季鲸鱼围巾（11-2 月） */
export function hasWinterScarf(date = new Date()): boolean {
  return currentTheme(date) === "winter";
}

/** 12 月圣诞加饰 */
export function isDecember(date = new Date()): boolean {
  return date.getMonth() === 11;
}
