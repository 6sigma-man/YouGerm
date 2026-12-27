/** 时长格式化工具：测试计时与结果页共用，保证两处显示口径一致。 */

function pad(n: number, len: number): string {
  return String(n).padStart(len, "0");
}

/**
 * 毫秒 → `hh:mm:ss`（withMs 为 true 时追加 `.mmm`）。
 * 例：0 → "00:00:00.000"；65_432 → "00:01:05.432"
 */
export function formatDuration(ms: number, withMs = false): string {
  const total = Math.max(0, Math.floor(ms));
  const h = Math.floor(total / 3_600_000);
  const m = Math.floor((total % 3_600_000) / 60_000);
  const s = Math.floor((total % 60_000) / 1000);
  const base = `${pad(h, 2)}:${pad(m, 2)}:${pad(s, 2)}`;
  return withMs ? `${base}.${pad(total % 1000, 3)}` : base;
}

/** 秒 → `hh:mm:ss`（后端 durationSeconds 为整秒时的展示）。 */
export function formatSeconds(sec: number): string {
  return formatDuration(Math.max(0, Math.floor(sec)) * 1000, false);
}
