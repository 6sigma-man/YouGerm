// 错误码收敛（阶段38）：后端统一抛 `SCREAMING_SNAKE_CASE` 错误码，前端只做码 → 本地文案映射。
// 目的：不再把 Rust 的 `String(e)`（含中文/英文栈片段）直接弹给用户；三语界面下文案与语言一致。
// 未登记的码统一落到 `error.unknown`，同时 console.warn 保留原始串供排查。
import { i18n } from "../i18n";

/** 错误码形态：全大写 + 下划线，长度 ≥3（如 DUPLICATE_WORD）。 */
const CODE_RE = /^[A-Z][A-Z0-9_]{2,}$/;

/** 从任意抛出物里提取错误串（Tauri command 的 Err 会以字符串 reject）。 */
function rawOf(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e ?? "");
}

/** 仅在需要展示后端结构化详情（如导入场景未匹配清单）时取原始错误串。 */
export function rawErrorText(e: unknown): string {
  return rawOf(e);
}

/**
 * 取错误码：兼容 `CODE: 详情` 形式（如 `RENDER_BUSY: xxx`）。
 * 不是码形态时返回空串（调用方据此走兜底文案）。
 */
export function errCode(e: unknown): string {
  const code = rawOf(e).split(":")[0].trim();
  return CODE_RE.test(code) ? code : "";
}

/**
 * 错误 → 当前语言的提示文案。
 * 已登记码返回 `error.<CODE>`；未登记则 console.warn 原文并返回 `error.unknown`。
 */
export function errText(e: unknown): string {
  const raw = rawOf(e);
  const code = errCode(e);
  const key = code ? `error.${code}` : "";
  if (code && i18n.global.te(key)) return i18n.global.t(key);
  console.warn("[YouGerm] 未归类错误:", raw);
  return i18n.global.t("error.unknown");
}
