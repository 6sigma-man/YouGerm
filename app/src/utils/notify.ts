// 内置轻量通知：toast(message) + 确认对话框(dialog),替代 naive-ui 的 createDiscreteApi。
// 背景：naive-ui(≈12MB) 全项目仅用于离散 message/dialog,无任何 naive-ui 组件。移除它后
// Vite dev 冷启动不再 esbuild 预打包 12MB(启动从 ~8.2s 降到亚秒),打包体积也更小。
// 保持与既有调用点兼容的 API,业务代码 message.xxx(...) / dialog.xxx(...) 一字不改。
import { render, type VNode } from "vue";

type ToastType = "error" | "info" | "success" | "warning";
type MsgOpts = { duration?: number } | undefined;

// ---------------- 样式(自带,不依赖 Tailwind/naive-ui) ----------------
let styleReady = false;
function ensureStyle(): void {
  if (styleReady || typeof document === "undefined") return;
  styleReady = true;
  const s = document.createElement("style");
  s.textContent = `
.yg-notify-root{position:fixed;top:16px;left:50%;transform:translateX(-50%);z-index:10000;display:flex;flex-direction:column;align-items:center;gap:8px;pointer-events:none}
.yg-toast{pointer-events:auto;min-width:120px;max-width:80vw;padding:9px 16px;border-radius:10px;font:14px/1.5 "Segoe UI","Microsoft YaHei",system-ui,sans-serif;color:#fff;box-shadow:0 8px 24px rgba(0,0,0,.18);opacity:0;transform:translateY(-8px);transition:opacity .18s ease,transform .18s ease}
.yg-toast--in{opacity:1;transform:translateY(0)}
.yg-toast--error{background:#dc2626}.yg-toast--success{background:#059669}.yg-toast--warning{background:#d97706}.yg-toast--info{background:#2563eb}
.yg-dlg-mask{position:fixed;inset:0;z-index:9999;background:rgba(15,23,42,.45);display:flex;align-items:center;justify-content:center;padding:16px;opacity:0;transition:opacity .16s ease}
.yg-dlg-mask--in{opacity:1}
.yg-dlg{background:#fff;color:#1f2937;border-radius:16px;box-shadow:0 20px 60px rgba(0,0,0,.28);max-width:420px;width:100%;padding:22px 22px 18px;transform:scale(.96);transition:transform .16s ease;font-family:"Segoe UI","Microsoft YaHei",system-ui,sans-serif}
.yg-dlg-mask--in .yg-dlg{transform:scale(1)}
.yg-dlg__title{font-size:16px;font-weight:700;margin:0 0 10px}
.yg-dlg__body{font-size:14px;line-height:1.6;color:#374151;margin-bottom:20px;white-space:pre-wrap}
.yg-dlg__foot{display:flex;justify-content:flex-end;gap:10px}
.yg-dlg__btn{padding:7px 18px;border-radius:10px;font-size:14px;font-weight:600;cursor:pointer;border:1px solid transparent;transition:filter .12s ease,background .12s ease}
.yg-dlg__btn--ghost{background:#f3f4f6;color:#374151;border-color:#e5e7eb}
.yg-dlg__btn--ghost:hover{background:#e5e7eb}
.yg-dlg__btn--primary{background:#2563eb;color:#fff}
.yg-dlg__btn--primary:hover{filter:brightness(1.08)}
`;
  document.head.appendChild(s);
}

// ---------------- toast ----------------
let toastRoot: HTMLDivElement | null = null;
function showToast(type: ToastType, content: string, opts?: MsgOpts): void {
  ensureStyle();
  if (!toastRoot) {
    toastRoot = document.createElement("div");
    toastRoot.className = "yg-notify-root";
    document.body.appendChild(toastRoot);
  }
  const el = document.createElement("div");
  el.className = `yg-toast yg-toast--${type}`;
  el.textContent = content;
  toastRoot.appendChild(el);
  requestAnimationFrame(() => el.classList.add("yg-toast--in"));
  const duration = opts?.duration ?? 3000;
  window.setTimeout(() => {
    el.classList.remove("yg-toast--in");
    window.setTimeout(() => el.remove(), 200);
  }, duration);
}

/** 与 naive-ui discrete message 兼容的最小面(项目仅用到这几个方法)。 */
export const message = {
  error: (c: string, o?: MsgOpts) => showToast("error", c, o),
  info: (c: string, o?: MsgOpts) => showToast("info", c, o),
  success: (c: string, o?: MsgOpts) => showToast("success", c, o),
  warning: (c: string, o?: MsgOpts) => showToast("warning", c, o),
};

// ---------------- dialog ----------------
export interface DialogOptions {
  title?: string;
  content?: string | (() => VNode | null);
  positiveText?: string;
  negativeText?: string;
  onPositiveClick?: () => void | boolean | Promise<void | boolean>;
  onNegativeClick?: () => void | boolean | Promise<void | boolean>;
}

function showModal(type: ToastType, options: DialogOptions): void {
  ensureStyle();
  const mask = document.createElement("div");
  mask.className = "yg-dlg-mask";

  const card = document.createElement("div");
  card.className = "yg-dlg";
  card.setAttribute("role", "dialog");
  card.setAttribute("aria-modal", "true");

  if (options.title) {
    const title = document.createElement("div");
    title.className = "yg-dlg__title";
    title.textContent = options.title;
    card.appendChild(title);
  }

  const body = document.createElement("div");
  body.className = "yg-dlg__body";
  let vnodeHolder: HTMLElement | null = null;
  const c = options.content;
  if (typeof c === "function") {
    // 渲染函数(如 AdminView 用 h() 拼的结果详情)→ 用 vue.render 挂进独立容器。
    vnodeHolder = document.createElement("div");
    body.appendChild(vnodeHolder);
    const vnode = c();
    if (vnode) render(vnode, vnodeHolder);
  } else if (typeof c === "string") {
    body.textContent = c;
  }
  card.appendChild(body);

  const close = () => {
    mask.classList.remove("yg-dlg-mask--in");
    window.setTimeout(() => {
      if (vnodeHolder) render(null, vnodeHolder); // 卸载挂在 holder 上的 VNode
      mask.remove();
    }, 160);
  };

  const foot = document.createElement("div");
  foot.className = "yg-dlg__foot";
  const mkBtn = (text: string, ghost: boolean, handler?: DialogOptions["onPositiveClick"]) => {
    const b = document.createElement("button");
    b.className = `yg-dlg__btn ${ghost ? "yg-dlg__btn--ghost" : "yg-dlg__btn--primary"}`;
    b.type = "button";
    b.textContent = text;
    b.addEventListener("click", async () => {
      const r = handler ? await handler() : undefined;
      if (r !== false) close(); // 返回 false 保持打开(对齐 naive-ui 语义)
    });
    return b;
  };
  if (options.negativeText) foot.appendChild(mkBtn(options.negativeText, true, options.onNegativeClick));
  if (options.positiveText) foot.appendChild(mkBtn(options.positiveText, false, options.onPositiveClick));
  card.appendChild(foot);

  mask.appendChild(card);
  // 点击遮罩关闭(无显式取消按钮时也提供退出)。
  mask.addEventListener("click", (e) => {
    if (e.target === mask) close();
  });
  document.body.appendChild(mask);
  requestAnimationFrame(() => mask.classList.add("yg-dlg-mask--in"));
  void type; // 预留:后续可按类型给标题配色
}

/** 与 naive-ui discrete dialog 兼容的最小面(项目仅用到 warning/info)。 */
export const dialog = {
  warning: (o: DialogOptions) => showModal("warning", o),
  info: (o: DialogOptions) => showModal("info", o),
  success: (o: DialogOptions) => showModal("success", o),
  error: (o: DialogOptions) => showModal("error", o),
};
