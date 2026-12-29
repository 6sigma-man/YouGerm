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

/**
 * SQLite `CURRENT_TIMESTAMP` / `datetime('now')` 存的是 UTC 文本 `YYYY-MM-DD HH:MM:SS`，
 * 界面一律按浏览器本地时区展示，避免 UTC+8 地区看到早 8 小时的时间。
 */
export function parseDbTime(utc?: string | null): Date | null {
  if (!utc) return null;
  const m = /^(\d{4}-\d{2}-\d{2})[ T](\d{2}:\d{2}:\d{2})(?:\.\d+)?/.exec(String(utc).trim());
  if (!m) return null;
  const d = new Date(`${m[1]}T${m[2]}Z`);
  return Number.isNaN(d.getTime()) ? null : d;
}

/** UTC 数据库时间 → 本地 `YYYY-MM-DD HH:MM:SS`（解析失败原样返回）。 */
export function formatDbTime(utc?: string | null): string {
  const d = parseDbTime(utc);
  if (!d) return String(utc ?? "");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1, 2)}-${pad(d.getDate(), 2)} ${pad(d.getHours(), 2)}:${pad(d.getMinutes(), 2)}:${pad(d.getSeconds(), 2)}`;
}

/** UTC 数据库时间 → 本地日期 `YYYY-MM-DD`（排行榜/胶囊按本地自然日展示）。 */
export function formatDbDate(utc?: string | null): string {
  const d = parseDbTime(utc);
  if (!d) return String(utc ?? "").slice(0, 10);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1, 2)}-${pad(d.getDate(), 2)}`;
}
