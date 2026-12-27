// 全局键盘快捷键（阶段38）：把「按键 → 动作」表挂到 window，供学习/测试页复用。
// 约束：输入框/文本域/contenteditable 内不响应（避免抢用户输入）；带 ctrl/meta/alt 的组合一律放行，
// 不干扰浏览器与系统快捷键；`hotkeysOn` 关闭时不挂监听。
import { onUnmounted } from "vue";
import { hotkeysOn } from "./keyPref";

export type HotkeyMap = Record<string, () => void>;

/** 焦点在可编辑元素里时不劫持按键。 */
function isEditable(el: EventTarget | null): boolean {
  const node = el as HTMLElement | null;
  if (!node || !node.tagName) return false;
  const tag = node.tagName.toLowerCase();
  return tag === "input" || tag === "textarea" || tag === "select" || node.isContentEditable === true;
}

/**
 * 注册快捷键。`map` 传函数而非对象：每次按键都取最新闭包，避免捕获过期的响应式状态。
 * 键名用 `KeyboardEvent.key`（"1"、"Enter"、" "、"ArrowLeft"、"Escape"）。
 */
export function useHotkeys(map: () => HotkeyMap): void {
  if (!hotkeysOn.value) return;

  const onKey = (ev: KeyboardEvent) => {
    if (!hotkeysOn.value) return;
    if (ev.ctrlKey || ev.metaKey || ev.altKey) return;
    if (isEditable(ev.target)) return;
    const fn = map()[ev.key];
    if (!fn) return;
    // 空格默认会滚动页面，命中快捷键后必须阻止
    if (ev.key === " " || ev.key === "Enter") ev.preventDefault();
    fn();
  };

  window.addEventListener("keydown", onKey);
  onUnmounted(() => window.removeEventListener("keydown", onKey));
}
