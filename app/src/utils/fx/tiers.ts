// 结算特效注册表（阶段45 改版）：五个主题特效的元数据 = 动画 / 粒子 / 音效共用的唯一事实源。
// 阶段43 的「错题数三档（王者荣光/千军独秀/冲锋陷阵）」已被用户口径整体替换：
//   学习模式学完最后一词 → 魔音一号（固定，不看正确率）
//   测试模式结束测试   → 先放「跑车」10 秒，再按正确率放第二段 10 秒：
//     100% = 美年华（替换原王者荣光）/ 95–99% = 私人飞机（替换原千军独秀）/ <95% = 邮轮（替换原冲锋陷阵）
// 五个特效统一遵循「入场 → 展示 → 高潮（喷发/定格）→ 退场」四段式，每段 10 秒定长。
export type FxId = "carnival" | "magic" | "jet" | "car" | "cruise";

/** 特效总时长：需求明确每个都是 10 秒（测试模式两段串联 = 20 秒）。 */
export const FX_DURATION_MS = 10000;

/**
 * 音频起音留白（ms）：调度器需要一个不贴着 `currentTime` 的首个排期点，否则首事件容易排到过去被丢弃。
 * **代价是音频网格比挂载时刻（舞台 `setTimeout` 的零点）晚 80ms**，所以舞台所有锚点都需 +FX_PRE_ROLL_MS，
 * 否则画面永远比声音早半格（80ms 正在"踩不准"的敏感区里）。
 */
export const FX_PRE_ROLL_MS = 80;

/** 四段式锚点（ms，全部落在该特效自己 BPM 的整拍上 → 画面事件必然踩在鼓上）。 */
export interface FxMarks {
  /** 入场：主体开始进屏 */
  enter: number;
  /** 展示：主体到位、姿态定格/环绕 */
  show: number;
  /** 高潮：主喷发（彩带/升空/金币雨/漂移/汽笛） */
  climax: number;
  /** 二段峰值：第二次爆发或第二次扫射 */
  peak2: number;
  /** 退场：主体离场、粒子收束（标题此前已砸入） */
  exit: number;
}

export interface FxDef {
  id: FxId;
  /** i18n 标题/副标题键 */
  titleKey: string;
  subKey: string;
  /** 特效主色：[主体核心, 高光, 氛围, 亮白闪] */
  palette: [string, string, string, string];
  /** 该特效自己的速度（BPM）：五个特效气质差别极大，不再共用一个 160 */
  bpm: number;
  /** 一拍毫秒（由 bpm 推导，舞蹈/环绕/扫描类循环动画用它取 duration） */
  beat: number;
  marks: FxMarks;
  /** 全屏抖动时长（ms）：跑车最猛、邮轮最轻——"体量大但舒缓"是邮轮的口径 */
  shakeMs: number;
  /** 常驻氛围发射器种类（particles.ts 按它选发射组合） */
  ambience: "confetti" | "note" | "coin" | "spark" | "spray";
  /** 高潮喷发的粒子组合（particles.ts 的 climax 入口按它分发） */
  burst: "festival" | "launch" | "cash" | "drift" | "ocean";
}

/** 一拍毫秒：整数化后仍与音频网格同源（音频侧用秒做指数排期，不受取整影响）。 */
const beatMs = (bpm: number) => Math.round(60000 / bpm);

/** 生成一份锚点：`[入场拍, 展示拍, 高潮拍, 二段拍, 退场拍]`（整数拍 → 必踩在鼓上）。 */
function marks(b: number, beats: [number, number, number, number, number]): FxMarks {
  return { enter: b * beats[0], show: b * beats[1], climax: b * beats[2], peak2: b * beats[3], exit: b * beats[4] };
}

export const FX_DEFS: Record<FxId, FxDef> = {
  // 🎡 美年华：100% 正确率的顶级全屏庆典。高饱和红金、中央旋转木马/摩天轮、彩带+礼花+金币四涌，放射光 + 连续烟花。
  carnival: {
    id: "carnival",
    titleKey: "fx.carnivalTitle",
    subKey: "fx.carnivalSub",
    palette: ["#ff3b47", "#ffd45e", "#ff8a3d", "#fff6d8"],
    bpm: 128,
    beat: beatMs(128),
    // 128BPM 下一拍 469ms → 10 秒只有 21 拍，锚点必须在 0–21 拍内取整（越界会被 clamp 到时长之外，特效直接看不见）
    marks: marks(beatMs(128), [2, 6, 10, 14, 19]),
    shakeMs: 380,
    ambience: "confetti",
    burst: "festival",
  },
  // 🎵 魔音一号：平台专属荣誉标识。深色舞台 + 巨大 Y 字母立体火箭（流光/金属反光），音符粒子与声波律动线环绕，旋转展示后加速升空。
  magic: {
    id: "magic",
    titleKey: "fx.magicTitle",
    subKey: "fx.magicSub",
    palette: ["#8b5cf6", "#22d3ee", "#f5f3ff", "#a78bfa"],
    bpm: 132,
    beat: beatMs(132),
    marks: marks(beatMs(132), [1, 6, 12, 16, 20]),
    shakeMs: 300,
    ambience: "note",
    burst: "launch",
  },
  // ✈️ 私人飞机：高价值礼物。流线公务机侧向滑入（金属高光 + 舷窗暖光 + 长烟迹），绕屏一圈后中央悬停向下喷洒金币雨，渐变蓝天/夜景跑道灯。
  jet: {
    id: "jet",
    titleKey: "fx.jetTitle",
    subKey: "fx.jetSub",
    palette: ["#dbe7f5", "#f3c96b", "#4a7fb5", "#ffffff"],
    bpm: 120,
    beat: beatMs(120),
    marks: marks(beatMs(120), [1, 6, 10, 15, 19]),
    shakeMs: 260,
    ambience: "coin",
    burst: "cash",
  },
  // 🏎️ 跑车：速度感核心。低底盘跑车疾驰入屏（环境反射 + 车灯拖影），轮胎起火花/气流，漂移甩尾留光带，再加速冲出画面；霓虹赛道夜景 + 引擎轰鸣震动。
  car: {
    id: "car",
    titleKey: "fx.carTitle",
    subKey: "fx.carSub",
    palette: ["#ff2d55", "#38bdf8", "#facc15", "#ffffff"],
    bpm: 150,
    beat: beatMs(150),
    marks: marks(beatMs(150), [1, 5, 11, 18, 23]),
    shakeMs: 520,
    ambience: "spark",
    burst: "drift",
  },
  // 🛳️ 邮轮：宏大缓慢的叙事型。多层豪华游轮从下方缓缓驶入（灯火通明 + 轻烟 + 两侧浪花），横穿屏幕时甲板升起烟花、探照灯光束扫射；星空海面。
  cruise: {
    id: "cruise",
    titleKey: "fx.cruiseTitle",
    subKey: "fx.cruiseSub",
    palette: ["#1e3a8a", "#fde68a", "#60a5fa", "#ffffff"],
    bpm: 96,
    beat: beatMs(96),
    marks: marks(beatMs(96), [1, 6, 10, 13, 15]),
    shakeMs: 180,
    ambience: "spray",
    burst: "ocean",
  },
};

/**
 * 测试模式第二段：按**正确率**档位（用户 2026-10-28 裁定的新口径，取代旧的错题数口径）。
 * 入参是百分数（已四舍五入，与结果页显示的 `acc` 同源），避免 94.6% 显示 95% 却掉档的错位。
 */
export function fxForAccuracy(pct: number): FxId {
  if (pct >= 100) return "carnival";
  if (pct >= 95) return "jet";
  return "cruise";
}

/** 测试模式的完整序列：先跑车 10 秒，再按正确率放 10 秒。 */
export function testFxSequence(pct: number): FxId[] {
  return ["car", fxForAccuracy(pct)];
}

/** 学习模式：学完最后一个词固定放魔音一号。 */
export const LEARN_FX: FxId = "magic";

/** 循环动画周期（ms）：取整拍 → 旋转/环绕/扫描必然踩在拍上。 */
export function cycleMs(def: FxDef, beats: number): number {
  return def.beat * beats;
}
