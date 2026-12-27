/**
 * 结构比较组「同值同色」调色板与分配逻辑（阶段18 引入）。
 * ContentCard 胶囊与 ConjugationTable 变位表单元格共用。
 * ⚠ 调色板必须写成静态 Tailwind 类（v4 只生成源码中出现过的类，动态拼接不生效）。
 */
export const PALETTE: Record<string, string> = {
  amber: "bg-amber-100 text-amber-800 border-amber-300",
  sky: "bg-sky-100 text-sky-800 border-sky-300",
  violet: "bg-violet-100 text-violet-800 border-violet-300",
  emerald: "bg-emerald-100 text-emerald-800 border-emerald-300",
  rose: "bg-rose-100 text-rose-800 border-rose-300",
};

export const NEUTRAL = "bg-slate-100 text-slate-700 border-slate-200";

const COLOR_ORDER = ["amber", "sky", "violet", "emerald", "rose"];

/** 出现 ≥2 次的非空值 → 按首次出现顺序分配调色板色。entries 只需 raw 字段。 */
export function colorAssign(entries: { raw: string }[]): Record<string, string> {
  const count: Record<string, number> = {};
  for (const e of entries) if (e.raw) count[e.raw] = (count[e.raw] ?? 0) + 1;
  const assign: Record<string, string> = {};
  let ci = 0;
  for (const e of entries) {
    if (e.raw && count[e.raw] >= 2 && !(e.raw in assign)) {
      assign[e.raw] = COLOR_ORDER[ci % COLOR_ORDER.length];
      ci++;
    }
  }
  return assign;
}
