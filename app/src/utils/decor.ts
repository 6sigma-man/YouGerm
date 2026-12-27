// 宏大背景装饰层共享工具（new_theme.md §三）：索引伪随机 scatter + 粒子样式拼装。
// 各 ThemeDecorXxx.vue 消费,保证「循环无跳变 + 左位/时长/负延迟伪随机分布」写法统一。

/** 线性同余取小数位（与 SeasonDecor 同思路,稳定可复现） */
export function rnd(i: number, salt: number): number {
  return Math.abs(((i + 1) * 2654435761 + salt * 40503) % 100000) / 100000;
}

export interface Particle {
  /** left:% */
  x: number;
  /** top:% */
  y: number;
  /** size:px */
  s: number;
  /** duration:s */
  d: number;
  /** delay(负):s */
  dl: number;
  /** opacity */
  o: number;
  /** rotate:deg */
  r: number;
}

export interface ScatterOpts {
  count: number;
  x?: [number, number]; // left 范围(%) 默认 0~100
  y: [number, number]; // top 范围(%)
  size: [number, number]; // px
  dur: [number, number]; // s
  op?: [number, number]; // 默认 0.16~0.5
  rot?: number; // 随机旋转幅度(±deg),0=不旋转
  salt?: number; // 组盐,避免同相位
}

/** 生成一撮伪随机粒子 */
export function scatter(o: ScatterOpts): Particle[] {
  const x = o.x ?? [0, 100];
  const op = o.op ?? [0.16, 0.5];
  const salt = o.salt ?? 7;
  const out: Particle[] = [];
  for (let i = 0; i < o.count; i++) {
    const n = i + salt * 1000;
    out.push({
      x: +(x[0] + rnd(n, 11) * (x[1] - x[0])).toFixed(2),
      y: +(o.y[0] + rnd(n, 29) * (o.y[1] - o.y[0])).toFixed(2),
      s: +(o.size[0] + rnd(n, 41) * (o.size[1] - o.size[0])).toFixed(1),
      d: +(o.dur[0] + rnd(n, 53) * (o.dur[1] - o.dur[0])).toFixed(2),
      dl: +(-rnd(n, 67) * o.dur[1]).toFixed(2),
      o: +(op[0] + rnd(n, 79) * (op[1] - op[0])).toFixed(2),
      r: o.rot ? +((rnd(n, 83) - 0.5) * 2 * o.rot).toFixed(1) : 0,
    });
  }
  return out;
}

/** 粒子 → inline style 字符串（--dur/--dl/--sw 时序变量 + 定位） */
export function pStyle(p: Particle): string {
  return `left:${p.x}%;top:${p.y}%;width:${p.s}px;height:${p.s}px;--dur:${p.d}s;--dl:${p.dl}s;opacity:${p.o};--sw:${p.r}deg;`;
}
