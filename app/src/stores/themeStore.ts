// 主题 store（八主题视觉系统 Phase 0 + theme_role 改版 + 每日轮换/当天永久覆盖/自定义背景图）
// 只存前端偏好：localStorage 持久化 + html[data-theme] 属性驱动 theme.css 变量覆盖；
// whale = 原版基线（无 data-theme 属性）。业务逻辑/路由/数据不感知主题。
// 主题打开优先级：今日「当天」覆盖 > 永久主题 > 按星期轮换。
import { defineStore } from "pinia";
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { isThemeId, type ThemeId } from "../themes/themeConfigs";

export type AppTheme = ThemeId;

/** 设置页主题卡片清单：id + i18n 名键 + 三枚预览色板。
 *  词性三色为八主题统一铁律（der红/die蓝/das绿），各主题只加外围描边；
 *  故预览色板取各主题「四基准母题色」中的三枚，作为真正的主题区分标识。 */
export const THEME_LIST: { id: AppTheme; nameKey: string; swatches: [string, string, string] }[] = [
  { id: "whale", nameKey: "theme.whale", swatches: ["#2563eb", "#7c3aed", "#06b6d4"] },
  { id: "fish", nameKey: "theme.fish", swatches: ["#c2333a", "#d4af37", "#1e3a8a"] },
  { id: "moon", nameKey: "theme.moon", swatches: ["#8b4513", "#b8860b", "#4a5568"] },
  { id: "castle", nameKey: "theme.castle", swatches: ["#5f9ea0", "#b8864e", "#8b5a2b"] },
  { id: "wind", nameKey: "theme.wind", swatches: ["#7ec8e3", "#7fb069", "#8b6f47"] },
  { id: "name", nameKey: "theme.name", swatches: ["#5bb8e8", "#f59e0b", "#4c1d95"] },
  { id: "dream", nameKey: "theme.dream", swatches: ["#f59e0b", "#a855f7", "#22d3ee"] },
  { id: "spider", nameKey: "theme.spider", swatches: ["#a855f7", "#ff2d95", "#22d3ee"] },
];

/** 每日轮换默认顺序：周一→fish / 周二→moon / 周三→castle / 周四→wind / 周五→name / 周六→dream / 周日→spider。
 *  whale 不进轮换（仅可手动/永久）。 */
export const ROTATION: ThemeId[] = ["fish", "moon", "castle", "wind", "name", "dream", "spider"];

/** 打开优先级：今日「当天」覆盖 > 永久主题 > 按星期轮换。 */
export interface ThemeMode {
  mode: "rotate" | "permanent";
  permanent?: ThemeId;
  /** 仅当天生效的临时覆盖（date=本地 YYYY-MM-DD；隔天自动清除）。 */
  override?: { date: string; theme: ThemeId };
}

const STORAGE_KEY = "yougerm.theme"; // 旧单值（迁移来源）
const MODE_KEY = "yougerm.themeMode"; // 新持久化模式对象（JSON）

/** 应用主题到根元素；whale = 移除属性走 :root 基线。 */
export function applyThemeDom(t: AppTheme) {
  if (t === "whale") document.documentElement.removeAttribute("data-theme");
  else document.documentElement.setAttribute("data-theme", t);
}

/** 本地 YYYY-MM-DD（不用 UTC，避免跨时区错日）。 */
export function todayStr(): string {
  const d = new Date();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${m}-${day}`;
}

/** 按星期轮换取主题：getDay() 0=周日 → ROTATION 索引（周一=0）。 */
export function weekdayTheme(): ThemeId {
  return ROTATION[(new Date().getDay() + 6) % 7];
}

/** 旧 yougerm.theme 单值 → 新模型迁移：历史显式选择尊重为永久；无值 → 默认轮换。迁移后删旧 key。 */
function migrateLegacy(): ThemeMode {
  let saved: string | null = localStorage.getItem(STORAGE_KEY);
  if (saved === "original") saved = "whale"; // 上代命名，视觉基线同一
  const mode: ThemeMode = isThemeId(saved)
    ? { mode: "permanent", permanent: saved } // 含 whale→永久 whale（尊重历史选择）
    : { mode: "rotate" }; // 无值→新默认轮换
  localStorage.setItem(MODE_KEY, JSON.stringify(mode));
  localStorage.removeItem(STORAGE_KEY);
  return mode;
}

/** 读取持久化模式对象；无/非法则触发旧值迁移。 */
function loadMode(): ThemeMode {
  const raw = localStorage.getItem(MODE_KEY);
  if (raw) {
    try {
      const p = JSON.parse(raw) as Partial<ThemeMode>;
      if (p && (p.mode === "rotate" || p.mode === "permanent")) {
        const m: ThemeMode = { mode: p.mode };
        if (isThemeId(p.permanent)) m.permanent = p.permanent;
        const o = p.override;
        if (o && typeof o.date === "string" && isThemeId(o.theme)) m.override = { date: o.date, theme: o.theme };
        return m;
      }
    } catch {
      /* 落回迁移 */
    }
  }
  return migrateLegacy();
}

export const useThemeStore = defineStore("theme", () => {
  const mode = ref<ThemeMode>(loadMode());
  const theme = ref<AppTheme>(weekdayTheme());
  /** 各主题自定义背景图缓存（data URL；null=该主题无自定义图,显示默认装饰）。 */
  const customBg = ref<Partial<Record<ThemeId, string | null>>>({});

  function persist(m: ThemeMode) {
    localStorage.setItem(MODE_KEY, JSON.stringify(m));
  }
  function apply(t: AppTheme) {
    theme.value = t;
    applyThemeDom(t);
  }

  /** 依优先级解析生效主题；顺带清除隔天过期的 override 并落盘。 */
  function resolveEffective(): ThemeId {
    const m = mode.value;
    const today = todayStr();
    // ① 今日「当天」覆盖
    if (m.override && m.override.date === today) return m.override.theme;
    // 隔天过期：清除 override 落盘
    if (m.override) {
      const next: ThemeMode = { mode: m.mode, permanent: m.permanent };
      mode.value = next;
      persist(next);
    }
    // ② 永久
    if (m.mode === "permanent" && m.permanent) return m.permanent;
    // ③ 按星期轮换
    return weekdayTheme();
  }

  // 启动即解析（含过期清理）并落 DOM；main.ts 已在挂载前实例化本 store。
  apply(resolveEffective());
  void refreshCustomBg(theme.value);

  /** 底层即时预览：仅改 DOM/theme ref,不动持久化模式（设置页改调 setPermanent/setTodayOnly）。 */
  function setTheme(t: AppTheme) {
    apply(t);
  }

  /** 永久锁定某主题（清 override）。 */
  function setPermanent(t: AppTheme) {
    const next: ThemeMode = { mode: "permanent", permanent: t };
    mode.value = next;
    persist(next);
    apply(t);
    void refreshCustomBg(t);
  }

  /** 仅当天临时套用某主题（不改 mode,写 override=今天）。 */
  function setTodayOnly(t: AppTheme) {
    const next: ThemeMode = { mode: mode.value.mode, permanent: mode.value.permanent, override: { date: todayStr(), theme: t } };
    mode.value = next;
    persist(next);
    apply(t);
    void refreshCustomBg(t);
  }

  /** 恢复每日轮换（清 permanent + override）。 */
  function resumeRotation() {
    const next: ThemeMode = { mode: "rotate" };
    mode.value = next;
    persist(next);
    apply(resolveEffective());
    void refreshCustomBg(theme.value);
  }

  // ---------------- 自定义背景图（每主题各存各的,后端 voice_data/theme_bg） ----------------

  /** 拉取某主题自定义图 → data URL 缓存（无则 null）。 */
  async function refreshCustomBg(t: AppTheme): Promise<void> {
    try {
      const a = await invoke<{ mime: string; data: string } | null>("get_theme_custom_bg", { themeId: t });
      customBg.value = { ...customBg.value, [t]: a ? `data:${a.mime};base64,${a.data}` : null };
    } catch {
      customBg.value = { ...customBg.value, [t]: null };
    }
  }

  /** 上传（data URL → 拆 ext/base64 → 后端落盘 → 刷新缓存）。 */
  async function uploadCustomBg(t: AppTheme, dataUrl: string): Promise<void> {
    const m = /^data:([^;]+);base64,(.*)$/s.exec(dataUrl);
    if (!m) throw new Error("invalid image data url");
    const mime = m[1].toLowerCase();
    const ext = mime.includes("png")
      ? "png"
      : mime.includes("webp")
        ? "webp"
        : mime.includes("gif")
          ? "gif"
          : mime.includes("bmp")
            ? "bmp"
            : "jpg";
    await invoke("save_theme_custom_bg", { themeId: t, dataB64: m[2], ext });
    customBg.value = { ...customBg.value, [t]: dataUrl };
  }

  /** 取消某主题自定义图（后端删文件 → 清缓存,恢复默认装饰）。 */
  async function clearCustomBg(t: AppTheme): Promise<void> {
    try {
      await invoke("delete_theme_custom_bg", { themeId: t });
    } catch {
      /* 文件本就不存在视为已取消 */
    }
    customBg.value = { ...customBg.value, [t]: null };
  }

  return {
    theme,
    mode,
    customBg,
    setTheme,
    setPermanent,
    setTodayOnly,
    resumeRotation,
    refreshCustomBg,
    uploadCustomBg,
    clearCustomBg,
  };
});
