// 主题配置表（theme_role.md §1）：JS 侧消费点 = 角色选择、WordBubble 尾泡（spoutAnchor）、ThemeDecor 渐变/accent。
// 页面整体配色仍由 theme.css 的 html[data-theme] 令牌覆盖驱动，不依赖本表；whale = 原版基线（无 data-theme）。
export type ThemeId =
  | "whale"
  | "fish"
  | "moon"
  | "castle"
  | "wind"
  | "name"
  | "dream"
  | "spider";

export interface ThemeConfig {
  id: ThemeId;
  label: { zh: string; en: string; de: string };
  /** 主题基底渐变（半透,叠加在 #f7fafd 上）；whale 不铺（沿用原版点阵底） */
  bgGradient: string;
  /** 主题强调色（避开词性三色 der红/die蓝/das绿） */
  accent: string;
  /** 装饰层子块名（ThemeDecor 按此渲染；whale 走原 AnimalDecor） */
  decorComponent: string;
  character: {
    name: string;
    /** 统一画布（固定 7:5,尺寸 1:1 复刻原鲸鱼） */
    viewBox: string;
    /** 主色板（供角色组件与预览引用；大面积主色避开三色） */
    palette: string[];
    idleAnim: string;
    speakAnim: string;
    clickAnim: string;
    /** 发声口坐标（viewBox 210×150 内）,供 WordBubble 尾泡指向 */
    spoutAnchor: { x: number; y: number };
  };
}

export const THEME_CONFIGS: Record<ThemeId, ThemeConfig> = {
  whale: {
    id: "whale",
    label: { zh: "鲸鱼", en: "Whale", de: "Wal" },
    bgGradient: "none",
    accent: "#2563eb",
    decorComponent: "AnimalDecor",
    character: {
      name: "蓝鲸",
      viewBox: "0 0 210 150",
      palette: ["#38bdf8", "#0ea5e9", "#e0f2fe", "#075985"],
      idleAnim: "3.4s 漂浮 / 呼吸",
      speakAnim: "腹部 0.6s 脉动 + 水柱跳动",
      clickAnim: "鼓身 scale 1.08",
      spoutAnchor: { x: 57, y: 6 },
    },
  },
  fish: {
    id: "fish",
    label: { zh: "鱼", en: "Fish", de: "Fisch" },
    bgGradient:
      "linear-gradient(160deg, rgba(192,57,43,0.14) 0%, rgba(26,127,107,0.11) 52%, rgba(30,58,138,0.16) 100%)",
    accent: "#c0392b",
    decorComponent: "FishDecor",
    character: {
      name: "鲲",
      viewBox: "0 0 210 150",
      palette: ["#c0392b", "#ffffff", "#d4a017", "#7b241c"],
      idleAnim: "8s 缓慢摆尾 + 轻浮",
      speakAnim: "腹鳞 0.6s 脉动 + 口内气泡串跳动",
      clickAnim: "摆尾加速 + 吐海棠花瓣圈",
      spoutAnchor: { x: 40, y: 80 },
    },
  },
  moon: {
    id: "moon",
    label: { zh: "月亮", en: "Moon", de: "Mond" },
    bgGradient:
      "linear-gradient(165deg, rgba(74,90,106,0.15) 0%, rgba(47,58,68,0.12) 55%, rgba(139,69,19,0.12) 100%)",
    accent: "#b8860b",
    decorComponent: "MoonDecor",
    character: {
      name: "机关玄鸟",
      viewBox: "0 0 210 150",
      palette: ["#4a5a6a", "#b8860b", "#2f3a44"],
      idleAnim: "齿轮缓转 + 翅膀微张合",
      speakAnim: "胸腔机关 0.6s 脉动 + 喙部开合光点",
      clickAnim: "展翅 + 齿轮加速 + 剑气细线",
      spoutAnchor: { x: 35, y: 75 },
    },
  },
  castle: {
    id: "castle",
    label: { zh: "城堡", en: "Castle", de: "Burg" },
    bgGradient:
      "linear-gradient(170deg, rgba(95,158,160,0.14) 0%, rgba(173,216,230,0.12) 50%, rgba(201,162,39,0.10) 100%)",
    accent: "#c9a227",
    decorComponent: "CastleDecor",
    character: {
      name: "铁皮城堡兽",
      viewBox: "0 0 210 150",
      palette: ["#8b7355", "#c9a227", "#5f9ea0", "#5c4a32"],
      idleAnim: "烟囱冒蒸汽 + 3.4s 轻晃",
      speakAnim: "烟囱 0.6s 脉动冒烟 + 风向标跳动",
      clickAnim: "喷蒸汽 + 窗户亮灯",
      spoutAnchor: { x: 100, y: 30 },
    },
  },
  wind: {
    id: "wind",
    label: { zh: "风", en: "Wind", de: "Wind" },
    bgGradient:
      "linear-gradient(175deg, rgba(74,144,217,0.16) 0%, rgba(135,206,235,0.10) 45%, rgba(60,179,113,0.14) 100%)",
    accent: "#4a90d9",
    decorComponent: "WindDecor",
    character: {
      name: "纸飞机·风之鸢",
      viewBox: "0 0 210 150",
      palette: ["#f5f0e6", "#3cb371", "#4a90d9"],
      idleAnim: "随风轻摆 + 机翼微颤",
      speakAnim: "机身 0.6s 脉动 + 尾迹气流线跳动",
      clickAnim: "滑翔俯冲 + 拖出气流尾迹",
      spoutAnchor: { x: 35, y: 75 },
    },
  },
  name: {
    id: "name",
    label: { zh: "名字", en: "Name", de: "Name" },
    bgGradient:
      "linear-gradient(160deg, rgba(255,140,66,0.15) 0%, rgba(150,90,150,0.12) 55%, rgba(106,76,147,0.16) 100%)",
    accent: "#ff8c42",
    decorComponent: "NameDecor",
    character: {
      name: "结绳·彗星灵",
      viewBox: "0 0 210 150",
      palette: ["#ff8c42", "#6a4c93", "#ffd9a0"],
      idleAnim: "结绳流动缠绕 + 3.4s 漂浮",
      speakAnim: "光核 0.6s 脉动 + 彗星尾迹跳动",
      clickAnim: "结绳舒展 + 彗星尾划弧",
      spoutAnchor: { x: 95, y: 85 },
    },
  },
  dream: {
    id: "dream",
    label: { zh: "梦", en: "Dream", de: "Traum" },
    bgGradient:
      "linear-gradient(170deg, rgba(30,58,138,0.15) 0%, rgba(90,60,140,0.10) 45%, rgba(242,140,40,0.14) 100%)",
    accent: "#f28c28",
    decorComponent: "DreamDecor",
    character: {
      name: "灵犬但丁",
      viewBox: "0 0 210 150",
      palette: ["#3d4a5c", "#f28c28", "#1f2833"],
      idleAnim: "摇尾 + 耳朵轻抖",
      speakAnim: "胸口 0.6s 脉动 + 项圈光点跳动",
      clickAnim: "蹦跳 + 撒万寿菊花瓣圈",
      spoutAnchor: { x: 45, y: 85 },
    },
  },
  spider: {
    id: "spider",
    label: { zh: "蜘蛛", en: "Spider", de: "Spinne" },
    bgGradient:
      "linear-gradient(155deg, rgba(155,89,182,0.14) 0%, rgba(255,45,149,0.10) 45%, rgba(17,24,39,0.14) 100%)",
    accent: "#9b59b6",
    decorComponent: "SpiderDecor",
    character: {
      name: "Q版蜘蛛侠",
      viewBox: "0 0 210 150",
      palette: ["#2b3a67", "#e23636", "#111827"],
      idleAnim: "蹲伏待机 + 手指微动",
      speakAnim: "胸口蛛徽 0.6s 脉动 + 手腕蛛丝跳动",
      clickAnim: "弹跳 + 甩蛛丝 + 网点闪动",
      spoutAnchor: { x: 40, y: 80 },
    },
  },
};

export const THEME_IDS = Object.keys(THEME_CONFIGS) as ThemeId[];

/** 是否合法主题 id（含 ThemeId 收窄） */
export function isThemeId(v: unknown): v is ThemeId {
  return typeof v === "string" && THEME_IDS.includes(v as ThemeId);
}
