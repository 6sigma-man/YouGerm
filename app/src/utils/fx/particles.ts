// 结算特效粒子引擎（阶段45 改版）：Canvas 2D 手绘，零依赖、零素材。
// 十个粒子种类服务五个特效：彩带 confetti / 金币 coin / 音符 note / 烟雾 smoke / 浪花 spray /
// 碎片 shard / 火花 spark / 冲击环 ring / 火星 ember / 尘土 dust。
// 与音效同步的做法：调用方（FxStage / 场景组件）在同一个毫秒锚点上先切 CSS 阶段、再调对应发射器，
// 于是画面喷发与鼓点/汽笛/引擎轰鸣同帧。
import type { FxDef } from "./tiers";

type Kind =
  | "shard"
  | "spark"
  | "ring"
  | "ember"
  | "dust"
  | "confetti"
  | "coin"
  | "note"
  | "smoke"
  | "spray";

interface Particle {
  kind: Kind;
  x: number;
  y: number;
  vx: number;
  vy: number;
  /** 剩余寿命（ms） */
  life: number;
  maxLife: number;
  size: number;
  rot: number;
  vr: number;
  color: string;
  /** ring 专用：初始半径系数 */
  r: number;
  /** 横向摆动幅度（彩带飘落 / 音符跳动 / 浪花外扩用），0 表示纯直线 */
  sw: number;
}

export interface FxEngine {
  /** 入场：主体进屏带起的流光/气流（各特效各自的组合） */
  enter(x: number, y: number): void;
  /** 高潮主喷发（按 def.burst 分发：festival/launch/cash/drift/ocean） */
  climax(x: number, y: number, scale?: number): void;
  /** 二段峰值：第二次爆发/扫射/金币雨 */
  peak(x: number, y: number, scale?: number): void;
  /** 退场定格：一次轻爆收尾 */
  tail(x: number, y: number): void;
  /** 定点喷口：场景组件在动画路径上回调（漂移火花、船头浪花、火箭尾焰、飞机烟迹、金币雨） */
  puff(kind: "smoke" | "spark" | "spray" | "coin" | "confetti" | "note", x: number, y: number, n?: number): void;
  /** 一朵烟花：先升空再在半空炸开 */
  firework(x: number, y: number): void;
  /** 冲击环：光波扩散（声波律动、探照灯扫过、漂移甩尾都用它） */
  ripple(x: number, y: number, scale?: number, color?: string): void;
  /** 启动 rAF；重复调用安全 */
  start(): void;
  /** 停循环并清空（组件卸载 / 用户跳过必调，否则后台继续吃 CPU） */
  destroy(): void;
}

/** 基础重力（px/ms²）：碎片/金币/彩带下坠，负值表示上浮。 */
const GRAVITY = 0.00035;
const DRAG = 0.0012;
/** 同屏粒子上限：彩带+金币是常驻雨，上限比阶段43 略放宽，但仍远小于会掉帧的量。 */
const POOL_CAP = 520;

/** 每种的浮力系数：>0 下坠、<0 上浮、0 悬停扩散。 */
const LIFT: Record<Kind, number> = {
  shard: 1,
  spark: 0.6,
  ring: 0,
  ember: -0.55,
  dust: -0.2,
  confetti: 0.34,
  coin: 1.15,
  note: -0.3,
  smoke: -0.34,
  spray: 1.3,
};

/** 生成粒子引擎。palette 来自特效元数据，保证五个特效观感区分明确。 */
export function createFxEngine(canvas: HTMLCanvasElement, def: FxDef): FxEngine {
  const ctx = canvas.getContext("2d");
  const [cCore, cHi, cAmb, cFlash] = def.palette;
  const pool: Particle[] = [];
  let raf = 0;
  let prev = 0;
  let w = 0;
  let h = 0;
  let ambienceTimer = 0;
  let destroyed = false;
  /** 自适应画质：帧时过长就减量发射，弱机上也顺，强机不浪费 */
  let frameEma = 16;
  let quality = 1;
  const glowCache = new Map<string, HTMLCanvasElement>();

  /**
   * DPR 适配：高分屏上 canvas 后备缓冲是视口像素的 dpr² 倍，全屏 clearRect + 大圆填充是纯填充率瓶颈，
   * 所以既夹 dpr 上限，又给总像素设预算（粒子是发光碎屑，1.25× 与 2× 肉眼几乎无差别）。
   */
  function resize(): void {
    w = canvas.clientWidth;
    h = canvas.clientHeight;
    const px = Math.max(1, w * h);
    let dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    const budget = 2_400_000;
    if (px * dpr * dpr > budget) dpr = Math.max(0.8, Math.sqrt(budget / px));
    canvas.width = Math.max(1, Math.floor(w * dpr));
    canvas.height = Math.max(1, Math.floor(h * dpr));
    if (ctx) ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  /** 光晕预渲染成小贴图：canvas shadowBlur 每次 draw 都要重算一张模糊图，是最贵的一项，改用 drawImage。 */
  function glow(color: string): HTMLCanvasElement {
    let s = glowCache.get(color);
    if (!s) {
      s = document.createElement("canvas");
      s.width = s.height = 32;
      const g = s.getContext("2d")!;
      const rg = g.createRadialGradient(16, 16, 0, 16, 16, 16);
      rg.addColorStop(0, color);
      rg.addColorStop(0.35, color);
      rg.addColorStop(1, "rgba(0,0,0,0)");
      g.globalAlpha = 0.9;
      g.fillStyle = rg;
      g.fillRect(0, 0, 32, 32);
      glowCache.set(color, s);
    }
    return s;
  }

  const rnd = (a: number, b: number) => a + Math.random() * (b - a);
  const pick = (...cs: string[]) => cs[Math.floor(Math.random() * cs.length)];

  function push(p: Particle): void {
    // 上限兜底：常驻雨 + 多次喷发会堆到上限，超量就丢最老的，保证不掉帧
    if (pool.length >= POOL_CAP) pool.splice(0, pool.length - POOL_CAP + 1);
    pool.push(p);
  }

  /** 发射数量统一走这个门，弱机自动减量 */
  const q = (n: number) => Math.max(2, Math.round(n * quality));

  function mk(
    kind: Kind,
    x: number,
    y: number,
    vx: number,
    vy: number,
    life: number,
    size: number,
    color: string,
    rot = 0,
    vr = 0,
    sw = 0,
  ): void {
    push({ kind, x, y, vx, vy, life, maxLife: life, size, rot, vr, color, r: 0, sw });
  }

  // ---------------- 各类粒子 ----------------

  function shard(x: number, y: number, n: number, scale: number): void {
    for (let i = 0; i < n; i++) {
      const a = rnd(0, Math.PI * 2);
      const sp = rnd(0.18, 0.62) * scale;
      const life = rnd(900, 1700);
      mk("shard", x, y, Math.cos(a) * sp, Math.sin(a) * sp - rnd(0.05, 0.18), life, rnd(6, 18) * scale, pick(cCore, cAmb, cFlash), rnd(0, Math.PI * 2), rnd(-0.006, 0.006));
    }
  }

  function spark(x: number, y: number, n: number, scale: number): void {
    for (let i = 0; i < n; i++) {
      const a = rnd(0, Math.PI * 2);
      const sp = rnd(0.6, 1.7) * scale;
      const life = rnd(260, 620);
      mk("spark", x, y, Math.cos(a) * sp, Math.sin(a) * sp, life, rnd(1.4, 3.4) * scale, pick(cHi, cFlash), a);
    }
  }

  function ring(x: number, y: number, scale: number, color: string): void {
    const life = rnd(520, 760);
    mk("ring", x, y, 0, 0, life, 8 * scale, color);
  }

  function ember(x: number, y: number, n: number): void {
    for (let i = 0; i < n; i++) {
      const life = rnd(1100, 2200);
      mk("ember", x, y, rnd(-0.05, 0.22), rnd(-0.22, -0.06), life, rnd(1.6, 4), pick(cCore, cHi, cAmb));
    }
  }

  function dust(x: number, y: number, n: number): void {
    for (let i = 0; i < n; i++) {
      const life = rnd(900, 1500);
      mk("dust", x, y, rnd(-0.42, -0.08), rnd(-0.12, 0.05), life, rnd(14, 42), cAmb, rnd(0, Math.PI * 2), rnd(-0.001, 0.001));
    }
  }

  /** 彩带：细长条，靠 rot 自转 + sw 横向摆动做飘落；颜色走红金庆典高饱和 */
  function confetti(x: number, y: number, n: number, spread = 0.28): void {
    for (let i = 0; i < n; i++) {
      const life = rnd(1800, 3200);
      mk(
        "confetti",
        x,
        y,
        rnd(-spread, spread) * 0.5,
        rnd(0.06, 0.2),
        life,
        rnd(7, 16),
        pick(cCore, cHi, cAmb, cFlash),
        rnd(0, Math.PI * 2),
        rnd(-0.008, 0.008),
        rnd(0.02, 0.08),
      );
    }
  }

  /** 金币：椭圆压扁做旋转感，下坠快、落地前淡出 */
  function coin(x: number, y: number, n: number, vy0 = 0.1): void {
    for (let i = 0; i < n; i++) {
      const life = rnd(1200, 2400);
      mk("coin", x, y, rnd(-0.2, 0.2), rnd(vy0, vy0 + 0.16), life, rnd(6, 12), pick("#ffd45e", "#f3c96b", cHi, "#fff3c4"), rnd(0, Math.PI * 2), rnd(-0.01, 0.01), rnd(0, 0.05));
    }
  }

  /** 音符：头 + 柄 + 旗，上浮并左右跳 */
  function note(x: number, y: number, n: number): void {
    for (let i = 0; i < n; i++) {
      const life = rnd(1500, 2600);
      mk("note", x, y, rnd(-0.06, 0.1), rnd(-0.16, -0.06), life, rnd(7, 13), pick(cFlash, cCore, cHi), rnd(-0.2, 0.2), 0, rnd(0.03, 0.09));
    }
  }

  /** 烟雾：径向软光斑，边扩边淡（飞机烟迹、邮轮轻烟、跑车胎烟） */
  function smoke(x: number, y: number, n: number, tint?: string): void {
    for (let i = 0; i < n; i++) {
      const life = rnd(900, 1800);
      mk("smoke", x, y, rnd(-0.12, 0.02), rnd(-0.08, -0.01), life, rnd(16, 40), tint ?? "rgba(226,232,240,0.9)", rnd(0, Math.PI * 2), rnd(-0.0008, 0.0008));
    }
  }

  /** 浪花：白沫小滴，抛弧线下坠（邮轮船身两侧、船头劈浪） */
  function spray(x: number, y: number, n: number): void {
    for (let i = 0; i < n; i++) {
      const life = rnd(700, 1300);
      const a = rnd(-Math.PI * 0.85, -Math.PI * 0.15);
      const sp = rnd(0.12, 0.4);
      mk("spray", x, y, Math.cos(a) * sp, Math.sin(a) * sp, life, rnd(1.6, 4.2), pick("#e8f4ff", "#bfd8ff", cFlash, "#9ec5e8"));
    }
  }

  // ---------------- 四段式的喷发组合 ----------------

  function enter(x: number, y: number): void {
    if (def.burst === "drift") {
      // 跑车疾驰入屏：地面拖出火花与气流
      spark(x, y, q(20), 1.1);
      dust(x, y, q(4));
    } else if (def.burst === "ocean") {
      spray(x, y, q(14));
      ring(x, y, 0.8, cFlash);
    } else if (def.burst === "cash") {
      smoke(x, y, q(4));
      spark(x, y, q(10), 0.8);
    } else if (def.burst === "launch") {
      smoke(x, y, q(7), "rgba(200,200,220,0.85)");
      spark(x, y, q(14), 0.9);
    } else {
      confetti(x, y, q(10));
      ring(x, y, 0.9, cFlash);
    }
  }

  function climax(x: number, y: number, scale = 1): void {
    ring(x, y, scale * 1.6, cFlash);
    ring(x, y, scale * 2.6, cAmb);
    switch (def.burst) {
      case "festival":
        // 礼花筒从中心四散 + 彩带雨 + 金币闪
        shard(x, y, q(26), scale);
        spark(x, y, q(44), scale);
        confetti(x, y - h * 0.1, q(46), 1.1);
        coin(x, y, q(16), -0.1);
        break;
      case "launch":
        // 火箭点火：浓烟 + 向上冲击环 + 音符被气浪掀起来
        smoke(x, y + h * 0.1, q(12), "rgba(210,214,230,0.9)");
        spark(x, y + h * 0.06, q(30), 1.2);
        note(x - w * 0.18, y, q(12));
        note(x + w * 0.18, y, q(12));
        shard(x, y, q(16), 0.9);
        break;
      case "cash":
        // 悬停喷洒：金币从飞机高度倾泻 + 少量闪光
        coin(x, y - h * 0.1, q(58), 0.06);
        spark(x, y, q(18), 0.9);
        ring(x, y, scale, cHi);
        break;
      case "drift":
        // 漂移甩尾：胎火四溅 + 尘土 + 地面光带环
        spark(x, y, q(56), 1.5);
        dust(x, y, q(9));
        shard(x, y, q(18), 1.1);
        smoke(x - w * 0.1, y, q(6), "rgba(210,215,225,0.85)");
        break;
      case "ocean":
        // 汽笛 + 甲板烟花：两侧浪花翻涌 + 空中炸开
        spray(x - w * 0.22, y, q(22));
        spray(x + w * 0.22, y, q(22));
        firework(x, y - h * 0.22);
        ring(x, y, scale * 1.2, cFlash);
        break;
    }
  }

  function peak(x: number, y: number, scale = 1): void {
    switch (def.burst) {
      case "festival":
        confetti(x, y - h * 0.2, q(40), 1.3);
        coin(x, y - h * 0.15, q(20), -0.05);
        spark(x, y, q(30), scale);
        ring(x, y, scale * 1.4, cHi);
        break;
      case "launch":
        // 升空破音障：高空冲击环 + 音符尾迹
        ring(x, y - h * 0.2, scale * 2, cFlash);
        spark(x, y - h * 0.2, q(26), 1.2);
        note(x, y - h * 0.15, q(10));
        break;
      case "cash":
        coin(x, y - h * 0.12, q(46), 0.05);
        spark(x, y, q(14), 0.8);
        break;
      case "drift":
        spark(x, y, q(40), 1.3);
        smoke(x, y, q(6), "rgba(215,220,230,0.85)");
        ring(x, y, scale * 1.6, cCore);
        break;
      case "ocean":
        firework(x - w * 0.2, y - h * 0.05);
        firework(x + w * 0.2, y - h * 0.12);
        spray(x, y, q(16));
        break;
    }
  }

  function tail(x: number, y: number): void {
    ring(x, y, 1.1, cFlash);
    spark(x, y, q(22), 0.9);
    if (def.burst === "festival" || def.burst === "cash") coin(x, y - h * 0.2, q(14), 0.08);
  }

  /** 一朵烟花：先升空（拖一颗火星），到高度后炸开成球状火花 + 环。 */
  function firework(x: number, y: number): void {
    mk("ember", x, h * 0.92, 0, -(h * 0.92 - y) / 700, 700, 3, pick(cHi, cFlash));
    window.setTimeout(() => {
      if (destroyed) return;
      spark(x, y, q(28), 1.3);
      ring(x, y, 1.4, cFlash);
      ember(x, y, q(8));
    }, 700);
  }

  function puff(kind: Parameters<FxEngine["puff"]>[0], x: number, y: number, n = 4): void {
    if (destroyed) return;
    switch (kind) {
      case "smoke":
        smoke(x, y, q(n));
        break;
      case "spark":
        spark(x, y, q(n * 2), 1);
        break;
      case "spray":
        spray(x, y, q(n * 2));
        break;
      case "coin":
        coin(x, y, q(n * 3), 0.05);
        break;
      case "confetti":
        confetti(x, y, q(n * 3), 0.6);
        break;
      case "note":
        note(x, y, q(n * 2));
        break;
    }
  }

  function ripple(x: number, y: number, scale = 1, color?: string): void {
    if (destroyed) return;
    ring(x, y, scale, color ?? cFlash);
  }

  // ---------------- 常驻氛围 ----------------

  function ambience(): void {
    if (destroyed) return;
    // 已经掉帧就不再叠氛围层（氛围是连续发射的，是堆到上限的主力）
    if (quality < 0.75 && pool.length > POOL_CAP * 0.6) {
      ambienceTimer = window.setTimeout(ambience, 320);
      return;
    }
    switch (def.ambience) {
      case "confetti":
        // 彩带 + 金币从四周喷涌，偶发一朵烟花
        confetti(rnd(0, w), -20, q(4), 0.5);
        if (Math.random() < 0.3) coin(rnd(0, w), -20, q(2));
        if (Math.random() < 0.06) firework(rnd(w * 0.1, w * 0.9), rnd(h * 0.12, h * 0.34));
        break;
      case "note":
        note(rnd(w * 0.1, w * 0.9), h - rnd(0, h * 0.2), q(2));
        if (Math.random() < 0.25) ring(rnd(0, w), rnd(h * 0.2, h * 0.8), 0.6, cCore);
        break;
      case "coin":
        coin(rnd(0, w), -20, q(3), 0.12);
        if (Math.random() < 0.3) spark(rnd(0, w), rnd(h * 0.1, h * 0.7), q(3), 0.7);
        break;
      case "spark":
        // 霓虹赛道：横向飞过的流光 + 地面火星
        spark(rnd(w * 0.5, w), rnd(h * 0.2, h * 0.85), q(4), 1.2);
        if (Math.random() < 0.35) ember(rnd(0, w * 0.4), h - rnd(0, 60), q(4));
        break;
      case "spray":
        spray(rnd(0, w), h - rnd(0, h * 0.22), q(4));
        if (Math.random() < 0.3) ember(rnd(0, w), rnd(h * 0.1, h * 0.5), q(3));
        break;
    }
    // 邮轮节奏慢（体量大但舒缓），跑车/庆典最密
    const gap = def.ambience === "spray" ? 260 : def.ambience === "coin" ? 150 : 120;
    ambienceTimer = window.setTimeout(ambience, gap / Math.max(quality, 0.5));
  }

  /**
   * 绘制：全部手写顶点旋转或 ctx.ellipse，不用 save/restore/translate/rotate——
   * 几百个粒子×每帧四次矩阵操作与状态栈，在 canvas 上是真开销，且数学上完全等价。
   */
  function draw(p: Particle, alpha: number): void {
    if (!ctx) return;
    ctx.globalAlpha = alpha;
    switch (p.kind) {
      case "ring": {
        const grow = 1 - p.life / p.maxLife;
        ctx.strokeStyle = p.color;
        ctx.lineWidth = Math.max(0.6, 6 * (1 - grow));
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.size + grow * 260, 0, Math.PI * 2);
        ctx.stroke();
        break;
      }
      case "spark": {
        const len = p.size * (4 + 10 * (p.life / p.maxLife));
        const c = Math.cos(p.rot);
        const s = Math.sin(p.rot);
        ctx.strokeStyle = p.color;
        ctx.lineWidth = p.size * 0.5;
        ctx.beginPath();
        ctx.moveTo(p.x, p.y);
        ctx.lineTo(p.x + len * c, p.y + len * s);
        ctx.stroke();
        break;
      }
      case "confetti": {
        // 细长条：x 方向按 rot 收缩做"翻面"，y 为带宽
        const sx = Math.abs(Math.cos(p.rot * 2));
        const hw = (p.size / 2) * Math.max(0.18, sx);
        const hh = p.size / 6;
        const c = Math.cos(p.rot);
        const s = Math.sin(p.rot);
        ctx.fillStyle = p.color;
        ctx.beginPath();
        for (let i = 0; i < 4; i++) {
          const dx = i === 0 || i === 3 ? -hw : hw;
          const dy = i < 2 ? -hh : hh;
          const px = p.x + dx * c - dy * s;
          const py = p.y + dx * s + dy * c;
          if (i) ctx.lineTo(px, py);
          else ctx.moveTo(px, py);
        }
        ctx.closePath();
        ctx.fill();
        break;
      }
      case "coin": {
        // 旋转感靠椭圆短轴：rx 随 rot 变化，ry 固定，加一条暗边
        const rx = Math.max(0.9, p.size * Math.abs(Math.cos(p.rot)));
        const ry = p.size * 0.86;
        ctx.fillStyle = p.color;
        ctx.beginPath();
        ctx.ellipse(p.x, p.y, rx, ry, 0, 0, Math.PI * 2);
        ctx.fill();
        ctx.strokeStyle = "rgb(180 120 20 / 0.75)";
        ctx.lineWidth = Math.max(0.5, p.size * 0.14);
        ctx.stroke();
        break;
      }
      case "note": {
        const c = Math.cos(p.rot);
        const s = Math.sin(p.rot);
        const sz = p.size;
        ctx.strokeStyle = p.color;
        ctx.fillStyle = p.color;
        ctx.lineWidth = Math.max(0.8, sz * 0.18);
        // 符头（压扁的椭圆）+ 符干（沿 rot 方向）+ 小旗
        ctx.beginPath();
        ctx.ellipse(p.x, p.y, sz * 0.42, sz * 0.3, p.rot, 0, Math.PI * 2);
        ctx.fill();
        const sx2 = p.x + c * sz * 0.34;
        const sy2 = p.y + s * sz * 0.34;
        const tx = sx2 - s * sz * 1.1;
        const ty = sy2 + c * sz * 1.1;
        ctx.beginPath();
        ctx.moveTo(sx2, sy2);
        ctx.lineTo(tx, ty);
        ctx.stroke();
        ctx.beginPath();
        ctx.moveTo(tx, ty);
        ctx.quadraticCurveTo(tx + c * sz * 0.7, ty + s * sz * 0.7, tx - s * sz * 0.2, ty + c * sz * 0.2 + sz * 0.5);
        ctx.stroke();
        break;
      }
      case "smoke": {
        const grow = 1 - p.life / p.maxLife;
        ctx.globalAlpha = alpha * 0.3 * (1 - grow * 0.8);
        const sp = glow(p.color);
        const r = p.size * (1 + grow * 1.8) * 1.6;
        ctx.drawImage(sp, p.x - r, p.y - r, r * 2, r * 2);
        break;
      }
      case "spray": {
        ctx.fillStyle = p.color;
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
        ctx.fill();
        break;
      }
      case "dust": {
        ctx.globalAlpha = alpha * 0.28;
        ctx.fillStyle = p.color;
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.size * (1.4 - p.life / p.maxLife), 0, Math.PI * 2);
        ctx.fill();
        break;
      }
      case "ember": {
        const sp = glow(p.color);
        const r = p.size * 3.2;
        ctx.drawImage(sp, p.x - r, p.y - r, r * 2, r * 2);
        break;
      }
      case "shard": {
        const c = Math.cos(p.rot);
        const s = Math.sin(p.rot);
        ctx.fillStyle = p.color;
        ctx.beginPath();
        const pts: [number, number][] = [
          [-p.size * 0.5, -p.size * 0.28],
          [p.size * 0.5, 0],
          [-p.size * 0.42, p.size * 0.34],
        ];
        for (let i = 0; i < 3; i++) {
          const px = p.x + pts[i][0] * c - pts[i][1] * s;
          const py = p.y + pts[i][0] * s + pts[i][1] * c;
          if (i) ctx.lineTo(px, py);
          else ctx.moveTo(px, py);
        }
        ctx.closePath();
        ctx.fill();
        break;
      }
    }
  }

  function frame(now: number): void {
    if (destroyed) return;
    const raw = prev ? now - prev : 16;
    const dt = Math.min(raw, 40);
    prev = now;
    if (!ctx) return;
    // 帧时滑动均值→画质档位：只在真掉帧时减量，不把正常情调砍稀
    frameEma = frameEma * 0.85 + Math.min(raw, 60) * 0.15;
    if (frameEma > 34) quality = 0.45;
    else if (frameEma > 25) quality = 0.7;
    else if (frameEma < 19) quality = 1;
    ctx.clearRect(0, 0, w, h);
    ctx.globalCompositeOperation = "lighter";
    ctx.lineCap = "round"; // 提到帧级：逐粒子设线端会反复触发状态切换
    let n = pool.length;
    for (let i = 0; i < n; ) {
      const p = pool[i];
      p.life -= dt;
      if (p.life <= 0) {
        // 与末尾交换后收缩：比 splice 的 O(n) 删除便宜（绘制顺序无关）
        n -= 1;
        pool[i] = pool[n];
        continue;
      }
      if (p.kind !== "ring") {
        p.vy += GRAVITY * dt * LIFT[p.kind];
        const k = Math.max(0, 1 - DRAG * dt * (p.kind === "smoke" ? 1.6 : 1));
        p.vx *= k;
        p.vy *= k;
        // 摆动：不占速度通道，纯位置偏移，彩带/音符/金币的"飘"全靠它
        const sw = p.sw ? Math.sin((p.maxLife - p.life) * 0.006 + p.rot) * p.sw * dt : 0;
        p.x += p.vx * dt + sw;
        p.y += p.vy * dt;
        p.rot += p.vr * dt;
      }
      const t = p.life / p.maxLife;
      draw(p, p.kind === "spark" ? t : Math.min(1, t * 1.6));
      i += 1;
    }
    pool.length = n;
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = "source-over";
    raf = requestAnimationFrame(frame);
  }

  function start(): void {
    resize();
    window.addEventListener("resize", resize);
    ambience();
    if (!raf) raf = requestAnimationFrame(frame);
  }

  function destroy(): void {
    destroyed = true;
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    clearTimeout(ambienceTimer);
    pool.length = 0;
    glowCache.clear();
    window.removeEventListener("resize", resize);
  }

  return { enter, climax, peak, tail, puff, firework, ripple, start, destroy };
}
