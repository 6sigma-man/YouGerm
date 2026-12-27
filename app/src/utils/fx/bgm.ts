// 结算特效声音（阶段45 改版）：五个主题特效各自的**定制音效 + 配乐**，全部 Web Audio 实时合成，
// 零音频素材、零依赖。阶段43/44 的「三档 160BPM 太鼓燃曲」已被五个特效取代，速度也各自定：
//   carnival 128 庆典进行曲（礼花炮 + 人群欢呼 + 金币叮当 + 手风琴/铃铛）
//   magic    132 电子荣誉曲（倒计时 → 点火轰鸣 → 上升破空 whoosh → 音符 blip + 卫星 ping）
//   jet      120 luxury 爵士弦乐（两次都卜勒掠过 + 悬停低鸣 + 密集金币雨）
//   car      150 电子摇滚（引擎转速扫描 + 换挡回火 + 轮胎尖叫 + 冲出都卜勒）
//   cruise    96 舒缓电影（三次汽笛 + 浪涌拍岸 + 螺旋桨低脉动 + 甲板烟花）
// 调度沿用阶段43 的**事件表前瞻调度器**：挂载那一帧不做几百个节点（会掉帧），每 25ms 只向前排 150ms，
// 时序由音频时钟驱动；落后超过 50ms 的事件直接丢弃，避免"几十个乐器同一帧开火"的爆音。
import { soundOn } from "../soundPref";
import { FX_DURATION_MS, FX_PRE_ROLL_MS, type FxId } from "./tiers";

const SEC = FX_DURATION_MS / 1000; // 10 秒
const LOOKAHEAD = 0.15;
const TICK_MS = 25;

interface Ev {
  /** 相对特效起点的秒数 */
  t: number;
  /** 回调收到绝对音频时刻 */
  f: (at: number) => void;
}

let ctx: AudioContext | null = null;
let master: GainNode | null = null;
let sfxBus: GainNode | null = null;
let musicBus: GainNode | null = null;
let driveIn: GainNode | null = null; // 失真支路入口（引擎/贝斯）
let noiseBuf: AudioBuffer | null = null;
let driveCurve: Float32Array<ArrayBuffer> | null = null;

let events: Ev[] = [];
let cursor = 0;
let startAbs = 0;
let timer = 0;
const live: AudioScheduledSourceNode[] = [];

// ---------------- 图 ----------------
function curveOf(): Float32Array<ArrayBuffer> {
  if (!driveCurve) {
    const n = 1024;
    driveCurve = new Float32Array(new ArrayBuffer(n * 4));
    for (let i = 0; i < n; i++) {
      const x = (i / (n - 1)) * 2 - 1;
      driveCurve[i] = Math.tanh(x * 2.4) * 0.82; // 软削波：够粗粝但不糊
    }
  }
  return driveCurve;
}

function buildGraph(): boolean {
  if (!ctx) return false;
  // 幂等：图只建一次。否则每播一个特效都往 destination 多接一条 compressor+总线链（旧链从不 disconnect，
  // 只把增益拉零），跑十次就是十条静默链路挂在输出端长期占 CPU（阶段43 复盘第 14 条同款坑）。
  if (master) return true;
  const c = ctx;
  const comp = c.createDynamicsCompressor();
  comp.threshold.value = -14;
  comp.knee.value = 12;
  comp.ratio.value = 6;
  comp.attack.value = 0.004;
  comp.release.value = 0.16;
  comp.connect(c.destination);

  master = c.createGain();
  master.gain.value = 0.0001;
  master.connect(comp);

  sfxBus = c.createGain();
  sfxBus.gain.value = 1;
  sfxBus.connect(master);

  musicBus = c.createGain();
  musicBus.gain.value = 1;
  musicBus.connect(master);

  // 失真支路：waveshaper 后回 master
  const drive = c.createWaveShaper();
  drive.curve = curveOf();
  drive.oversample = "2x";
  driveIn = c.createGain();
  driveIn.gain.value = 1;
  driveIn.connect(drive);
  const driveOut = c.createGain();
  driveOut.gain.value = 0.7;
  drive.connect(driveOut);
  driveOut.connect(master);
  return true;
}

function noiseOf(dur = 2): AudioBuffer {
  if (!noiseBuf && ctx) {
    const len = Math.floor(ctx.sampleRate * dur);
    noiseBuf = ctx.createBuffer(1, len, ctx.sampleRate);
    const d = noiseBuf.getChannelData(0);
    for (let i = 0; i < len; i++) d[i] = Math.random() * 2 - 1;
  }
  return noiseBuf!;
}

function keep(node: AudioScheduledSourceNode): void {
  live.push(node);
  // 自然结束的源及时从登记表摘除，10 秒里不至于攒上千个引用
  node.onended = () => {
    const i = live.indexOf(node);
    if (i >= 0) live.splice(i, 1);
    node.onended = null;
  };
}

const midiHz = (m: number) => 440 * Math.pow(2, (m - 69) / 12);

/** 包络：`env` 用 [时长比例, 峰值比例] 描述任意形状（ swell/双峰/都卜勒音量），否则走 attack→衰减。 */
function gainEnv(g: GainNode, t: number, dur: number, peak: number, attack?: number, env?: [number, number][]): void {
  g.gain.setValueAtTime(0.0001, t);
  if (env) {
    for (const [fr, v] of env) g.gain.exponentialRampToValueAtTime(Math.max(peak * v, 0.0002), t + dur * fr);
  } else {
    g.gain.exponentialRampToValueAtTime(Math.max(peak, 0.0002), t + (attack ?? 0.006));
  }
  g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
}

/** 频率/参数扫描：`pts` 为 [时长比例, 值]，指数插值（音高与滤波都适合指数感知）。 */
function sweep(param: AudioParam, t: number, dur: number, from: number, pts?: [number, number][]): void {
  param.setValueAtTime(Math.max(from, 1), t);
  if (!pts) return;
  for (const [fr, v] of pts) param.exponentialRampToValueAtTime(Math.max(v, 1), t + dur * fr);
}

interface OscOpts {
  type?: OscillatorType;
  hz: number;
  hzEnv?: [number, number][];
  dur: number;
  peak: number;
  attack?: number;
  env?: [number, number][];
  detune?: number;
  lp?: number;
  lpEnv?: [number, number][];
  q?: number;
  hp?: number;
  dest?: "sfx" | "music" | "drive";
}

/** 单个振荡器声部（可带频率扫描 + 低通扫描 = 引擎、汽笛、铜管、pad 全靠它）。 */
function osc(t: number, o: OscOpts): void {
  if (!ctx || !master) return;
  const c = ctx;
  const os = c.createOscillator();
  os.type = o.type ?? "sine";
  sweep(os.frequency, t, o.dur, o.hz, o.hzEnv);
  if (o.detune) os.detune.value = o.detune;
  let out: AudioNode = os;
  if (o.lp) {
    const f = c.createBiquadFilter();
    f.type = "lowpass";
    sweep(f.frequency, t, o.dur, o.lp, o.lpEnv);
    f.Q.value = o.q ?? 0.9;
    out.connect(f);
    out = f;
  }
  if (o.hp) {
    const f = c.createBiquadFilter();
    f.type = "highpass";
    f.frequency.value = o.hp;
    out.connect(f);
    out = f;
  }
  const g = c.createGain();
  gainEnv(g, t, o.dur, o.peak, o.attack, o.env);
  out.connect(g);
  g.connect(o.dest === "music" ? musicBus! : o.dest === "drive" ? driveIn! : o.dest === "sfx" ? sfxBus! : master);
  os.start(t);
  os.stop(t + o.dur + 0.08);
  keep(os);
}

interface NoiseOpts {
  dur: number;
  peak: number;
  ftype?: BiquadFilterType;
  f: number;
  fEnv?: [number, number][];
  q?: number;
  attack?: number;
  env?: [number, number][];
  dest?: "sfx" | "music" | "drive";
}

/** 噪声声部（镲/沙锤/欢呼/浪/风/胎噪/皮膜全靠滤波后的它）。 */
function nz(t: number, o: NoiseOpts): void {
  if (!ctx || !master) return;
  const c = ctx;
  const s = c.createBufferSource();
  s.buffer = noiseOf();
  s.loop = true;
  const f = c.createBiquadFilter();
  f.type = o.ftype ?? "bandpass";
  sweep(f.frequency, t, o.dur, o.f, o.fEnv);
  f.Q.value = o.q ?? 1;
  const g = c.createGain();
  gainEnv(g, t, o.dur, o.peak, o.attack ?? 0.004, o.env);
  s.connect(f);
  f.connect(g);
  g.connect(o.dest === "music" ? musicBus! : o.dest === "drive" ? driveIn! : o.dest === "sfx" ? sfxBus! : master);
  s.start(t, Math.random());
  s.stop(t + o.dur + 0.08);
  keep(s);
}

// ---------------- 乐器 / 音效积木 ----------------
const kick = (t: number, vel = 1): void => {
  osc(t, { hz: 150, hzEnv: [[0.12, 44]], dur: 0.22, peak: 0.55 * vel, dest: "music" });
};
const snare = (t: number, vel = 1): void => {
  nz(t, { dur: 0.16, peak: 0.22 * vel, f: 1800, q: 0.7, dest: "music" });
  osc(t, { type: "triangle", hz: 210, hzEnv: [[0.1, 150]], dur: 0.12, peak: 0.16 * vel, dest: "music" });
};
const hat = (t: number, vel = 1): void => {
  nz(t, { dur: 0.05, peak: 0.09 * vel, ftype: "highpass", f: 7200, dest: "music" });
};
/** 铃/叮当：短 sine + 上泛音，金币与手风琴铃铛共用 */
const ping = (t: number, hz: number, dur = 0.3, peak = 0.16): void => {
  osc(t, { hz, dur, peak, attack: 0.002 });
  osc(t, { hz: hz * 2, dur: dur * 0.6, peak: peak * 0.4, attack: 0.002 });
};
/** 拨弦/竖琴/木琴：三角 + 快起快收 */
const pluck = (t: number, m: number, dur = 0.5, peak = 0.2, dest: OscOpts["dest"] = "music"): void => {
  osc(t, { type: "triangle", hz: midiHz(m), dur, peak, attack: 0.004, dest });
  osc(t, { type: "sine", hz: midiHz(m + 12), dur: dur * 0.6, peak: peak * 0.35, attack: 0.004, dest });
};
/** 和弦垫：每个音叠两只微失谐振荡器，慢起音做弦乐/合成 pad */
function pad(t: number, midis: number[], dur: number, peak: number, type: OscillatorType = "triangle"): void {
  for (const m of midis) {
    osc(t, { type, hz: midiHz(m), dur, peak, attack: dur * 0.22, env: [[0.35, 1], [0.75, 0.72]], dest: "music" });
    osc(t, { type, hz: midiHz(m), detune: 9, dur, peak: peak * 0.7, attack: dur * 0.24, dest: "music" });
  }
}
/** 铜管/圆号：锯齿过低通 + 起音上滑（bwah） */
function brass(t: number, m: number, dur: number, peak = 0.26): void {
  osc(t, { type: "sawtooth", hz: midiHz(m) * 0.96, hzEnv: [[0.12, 1]], dur, peak, attack: 0.03, lp: 900, lpEnv: [[0.2, 2600], [0.8, 1100]], q: 1.1, dest: "music" });
}
/** 短 beep（倒计时/哨音） */
const beep = (t: number, hz: number, dur = 0.12, peak = 0.24): void => {
  osc(t, { hz, dur, peak, attack: 0.005, env: [[0.5, 1]] });
};

// ---------------- 五个特效专属的音效层 ----------------
/** 礼花筒：一声「嘭」——低频弹跳 + 高频噪声爆 + 彩带簌簌 */
function cannon(t: number, vel = 1): void {
  osc(t, { hz: 220, hzEnv: [[0.08, 60]], dur: 0.24, peak: 0.5 * vel });
  nz(t, { dur: 0.5, peak: 0.2 * vel, f: 2600, fEnv: [[0.15, 5200], [1, 900]], q: 0.6 });
  nz(t + 0.06, { dur: 0.9, peak: 0.06 * vel, ftype: "highpass", f: 5200, env: [[0.3, 0.8], [1, 0.2]] });
}
/** 人群欢呼：带通噪声缓慢起伏 + 高频口哨 */
function cheer(t: number, dur: number, vel = 1): void {
  nz(t, { dur, peak: 0.1 * vel, f: 1500, fEnv: [[0.25, 2400], [0.6, 1300], [1, 2100]], q: 0.5, attack: dur * 0.2, env: [[0.2, 0.7], [0.5, 1], [0.85, 0.75], [1, 0.3]] });
  osc(t + 0.2, { hz: 2400, hzEnv: [[0.4, 3200], [1, 2100]], dur: dur * 0.5, peak: 0.035 * vel, attack: 0.1 });
}
/** 金币叮当雨：一串随机高频 ping + 金属噪声 */
function coins(t: number, n: number, spread: number, vel = 1): void {
  for (let i = 0; i < n; i++) {
    const dt = (i / n) * spread + Math.random() * 0.06;
    ping(t + dt, 1600 + Math.random() * 2200, 0.16 + Math.random() * 0.2, 0.09 * vel);
  }
  nz(t, { dur: spread, peak: 0.035 * vel, ftype: "highpass", f: 6000, env: [[0.4, 0.9], [1, 0.2]] });
}
/** 火箭点火轰鸣：低通噪声由闷到开 + 次声下压 + 锯齿引擎上转 */
function ignition(t: number, dur: number, vel = 1): void {
  nz(t, { dur, peak: 0.3 * vel, ftype: "lowpass", f: 180, fEnv: [[0.25, 900], [0.7, 1600], [1, 2400]], q: 0.7, attack: 0.18, env: [[0.15, 0.75], [0.4, 1], [1, 0.55]] });
  osc(t, { type: "sawtooth", hz: 46, hzEnv: [[0.35, 92], [1, 168]], dur: dur * 0.95, peak: 0.16 * vel, attack: 0.12, lp: 400, lpEnv: [[0.5, 1400], [1, 2200]], q: 1.4, dest: "drive" });
  osc(t, { hz: 34, hzEnv: [[1, 20]], dur: dur * 0.6, peak: 0.3 * vel, attack: 0.05 });
}
/** 上升 whoosh：带通频率一路上扫（配合火箭加速） */
function whooshUp(t: number, dur: number, vel = 1): void {
  nz(t, { dur, peak: 0.16 * vel, f: 320, fEnv: [[0.55, 3200], [1, 9000]], q: 1.8, attack: dur * 0.55, env: [[0.6, 0.9], [1, 0.25]] });
  osc(t, { hz: 120, hzEnv: [[0.6, 900], [1, 2600]], dur, peak: 0.05 * vel, attack: dur * 0.5 });
}
/** 破空爆：低频下坠 + 高频闪 + 短噪声裂 */
function boom(t: number, vel = 1): void {
  osc(t, { hz: 180, hzEnv: [[0.2, 34]], dur: 0.7, peak: 0.55 * vel, attack: 0.004 });
  nz(t, { dur: 0.4, peak: 0.16 * vel, f: 3200, fEnv: [[0.2, 900]], q: 0.5 });
  nz(t + 0.03, { dur: 1.3, peak: 0.05 * vel, ftype: "highpass", f: 5000, env: [[0.25, 0.9], [1, 0.15]] });
}
/** 飞行器都卜勒掠过：音量与频率先升后降（直升机/飞机/跑车冲出共用） */
function flyBy(t: number, dur: number, hz: number, vel = 1): void {
  osc(t, { type: "sawtooth", hz: hz * 0.55, hzEnv: [[0.42, 1.35], [1, 0.5]], dur, peak: 0.1 * vel, attack: dur * 0.3, lp: 1400, lpEnv: [[0.45, 3600], [1, 900]], q: 1.2, dest: "drive" });
  nz(t, { dur, peak: 0.12 * vel, f: 900, fEnv: [[0.42, 2600], [1, 620]], q: 1.1, attack: dur * 0.32, env: [[0.45, 1], [1, 0.25]] });
}
/** 涡轮持续低鸣（悬停）：双锯齿 + 低通 + 轻微颤动 */
function turbineHum(t: number, dur: number, vel = 1): void {
  osc(t, { type: "sawtooth", hz: 214, dur, peak: 0.06 * vel, attack: 0.18, lp: 1100, q: 0.9, dest: "music" });
  osc(t, { type: "sawtooth", hz: 214, detune: 14, dur, peak: 0.05 * vel, attack: 0.22, lp: 1100, q: 0.9, dest: "music" });
  nz(t, { dur, peak: 0.045 * vel, f: 2300, fEnv: [[0.5, 2600], [1, 2000]], q: 1.6, attack: 0.2 });
}
/** 引擎转速（跑车）：基频随 RPM 走，油门开合靠低通扫；`revs` 决定几段轰油 */
function engine(t: number, dur: number, revs: [number, number][], vel = 1): void {
  osc(t, { type: "sawtooth", hz: 62, hzEnv: revs, dur, peak: 0.17 * vel, attack: 0.05, lp: 500, lpEnv: revs.map(([f, v]) => [f, 320 + v * 2400] as [number, number]), q: 2.2, dest: "drive" });
  osc(t, { type: "square", hz: 31, hzEnv: revs.map(([f, v]) => [f, v * 0.5]) as [number, number][], dur, peak: 0.07 * vel, attack: 0.06, lp: 260, dest: "drive" });
  nz(t, { dur, peak: 0.05 * vel, ftype: "lowpass", f: 700, fEnv: revs.map(([f, v]) => [f, 500 + v * 900]) as [number, number][], attack: 0.1, dest: "drive" });
}
/** 排气回火「啪啪」 */
function backfire(t: number, vel = 1): void {
  nz(t, { dur: 0.09, peak: 0.2 * vel, ftype: "lowpass", f: 1600, q: 0.5 });
  osc(t, { hz: 90, hzEnv: [[0.06, 45]], dur: 0.12, peak: 0.16 * vel });
}
/** 轮胎尖叫：带通噪声高频摆动 + 正弦尖叫 */
function skid(t: number, dur: number, vel = 1): void {
  nz(t, { dur, peak: 0.13 * vel, f: 2100, fEnv: [[0.2, 3200], [0.45, 1700], [0.7, 2800], [1, 1200]], q: 3.2, attack: 0.06, env: [[0.2, 1], [0.7, 0.85], [1, 0.3]] });
  osc(t, { hz: 1350, hzEnv: [[0.3, 2100], [0.65, 1200], [1, 1700]], dur, peak: 0.045 * vel, attack: 0.05 });
  nz(t, { dur: dur * 0.5, peak: 0.06 * vel, ftype: "lowpass", f: 400, attack: 0.02 }); // 胎面拍地
}
/** 邮轮汽笛：两只失谐锯齿过低通，慢起慢收 + 轻微下滑 */
function horn(t: number, dur: number, hz: number, vel = 1): void {
  for (const d of [0, 11, -7]) {
    osc(t, { type: "sawtooth", hz, hzEnv: [[0.85, 1], [1, 0.9]], detune: d, dur, peak: 0.1 * vel, attack: 0.22, env: [[0.18, 1], [0.72, 0.92], [1, 0.2]], lp: 700, lpEnv: [[0.3, 1500], [1, 620]], q: 0.8, dest: "sfx" });
  }
  nz(t, { dur: dur * 0.9, peak: 0.03 * vel, ftype: "lowpass", f: 520, attack: 0.3, dest: "sfx" }); // 气声
}
/** 浪涌拍岸：低通噪声一道一道地涌 */
function waveSwell(t: number, dur: number, vel = 1): void {
  nz(t, { dur, peak: 0.075 * vel, ftype: "lowpass", f: 380, fEnv: [[0.35, 1500], [1, 520]], q: 0.6, attack: dur * 0.4, env: [[0.45, 1], [1, 0.2]] });
  nz(t + dur * 0.4, { dur: dur * 0.5, peak: 0.035 * vel, ftype: "highpass", f: 3400, attack: 0.05 }); // 白沫
}
/** 螺旋桨/主机低脉动 */
function prop(t: number, vel = 1): void {
  osc(t, { hz: 54, hzEnv: [[0.4, 42]], dur: 0.4, peak: 0.11 * vel, attack: 0.02, lp: 200 });
}

// ---------------- 五份谱面 ----------------
const B4 = (bpm: number) => 60 / bpm; // 一拍（秒）

/** 🎡 美年华：128BPM 大调庆典，I–V–vi–IV；礼花开场、手风琴+铃铛、高潮定音鼓滚奏 + 金币雨。 */
function cueCarnival(): Ev[] {
  const B = B4(128);
  const e: Ev[] = [];
  const prog = [
    { root: 50, tri: [50, 54, 57] }, // D
    { root: 45, tri: [45, 49, 52] }, // A
    { root: 47, tri: [47, 50, 54] }, // Bm
    { root: 43, tri: [43, 47, 50] }, // G
  ];
  e.push({ t: 0, f: (a) => cannon(a, 1) });
  e.push({ t: 0.18, f: (a) => cannon(a, 0.7) });
  e.push({ t: 0, f: (a) => cheer(a, 3.6, 1) });
  for (let b = 0; b < 22; b++) {
    const t = b * B;
    if (t > SEC) break;
    const ch = prog[Math.floor(b / 4) % 4];
    if (b % 4 === 0 || b % 4 === 2) e.push({ t, f: (a) => kick(a, 0.9) });
    if (b % 4 === 1 || b % 4 === 3) e.push({ t, f: (a) => snare(a, 0.75) });
    e.push({ t, f: (a) => hat(a, 0.8) });
    e.push({ t: t + B / 2, f: (a) => hat(a, 0.5) });
    // 手风琴式和弦（每小节头 + 第三拍）
    if (b % 4 === 0 || b % 4 === 2) {
      const tri = ch.tri;
      e.push({ t, f: (a) => pad(a, tri, B * 1.8, 0.1, "square") });
    }
    // 低音行走
    e.push({ t, f: (a) => osc(a, { type: "triangle", hz: midiHz(ch.root - 12), dur: B * 0.9, peak: 0.2, dest: "music" }) });
    // 铃铛 16 分琶音（展示段起）
    if (b >= 6 && b % 2 === 0) {
      const arp = [ch.tri[0] + 12, ch.tri[1] + 12, ch.tri[2] + 12, ch.tri[1] + 12];
      for (let i = 0; i < 4; i++) {
        const tt = t + (i * B) / 4;
        const m = arp[i];
        e.push({ t: tt, f: (a) => ping(a, midiHz(m + 12), 0.24, 0.07) });
      }
    }
  }
  // 高潮（10 拍）：定音鼓滚奏 + 大镲 + 金币雨 + 号角
  e.push({ t: 10 * B, f: (a) => boom(a, 1.1) });
  e.push({ t: 10 * B, f: (a) => coins(a, 20, 1.4, 1.1) });
  for (let i = 0; i < 4; i++) e.push({ t: 10 * B - 0.3 + i * 0.075, f: (a) => snare(a, 0.5 + i * 0.12) });
  e.push({ t: 10 * B, f: (a) => brass(a, 62, 1.2, 0.3) });
  e.push({ t: 10 * B + 0.47, f: (a) => brass(a, 66, 0.9, 0.26) });
  e.push({ t: 10 * B + 0.94, f: (a) => brass(a, 69, 1.4, 0.24) });
  e.push({ t: 10 * B, f: (a) => cheer(a, 2.6, 1.2) });
  // 二段峰值（14 拍）：两朵烟花 + 彩带炮
  e.push({ t: 14 * B, f: (a) => cannon(a, 0.9) });
  e.push({ t: 14 * B + 0.1, f: (a) => boom(a, 0.8) });
  e.push({ t: 14 * B + 0.55, f: (a) => boom(a, 0.7) });
  e.push({ t: 14 * B, f: (a) => coins(a, 14, 1.1, 0.9) });
  // 退场（19 拍）：大调终止 + 余韵
  e.push({ t: 19 * B, f: (a) => pad(a, [50, 54, 57, 62], 1.6, 0.14, "triangle") });
  e.push({ t: 19 * B, f: (a) => boom(a, 0.6) });
  e.push({ t: 19 * B + 0.1, f: (a) => cheer(a, 1.5, 0.9) });
  return e;
}

/** 🎵 魔音一号：132BPM 电子荣誉曲，倒计时 → 点火 → 上升破空 → 卫星 ping。 */
function cueMagic(): Ev[] {
  const B = B4(132);
  const e: Ev[] = [];
  // 倒计时三声 + "go" 上跳
  e.push({ t: 0, f: (a) => beep(a, 880, 0.14) });
  e.push({ t: B, f: (a) => beep(a, 880, 0.14) });
  e.push({ t: 2 * B, f: (a) => beep(a, 880, 0.14) });
  e.push({ t: 3 * B, f: (a) => osc(a, { hz: 1320, hzEnv: [[0.5, 1980]], dur: 0.5, peak: 0.24, attack: 0.01, dest: "music" }) });
  // 点火：轰鸣 + 次声下压 + 音符被掀起来
  e.push({ t: 3 * B + 0.1, f: (a) => ignition(a, 3.2, 1.1) });
  e.push({ t: 3 * B + 0.1, f: (a) => osc(a, { hz: 40, hzEnv: [[1, 140]], dur: 1.2, peak: 0.4, attack: 0.05 }) });
  // 上升 whoosh（6 拍）→ 破空爆（12 拍）
  e.push({ t: 6 * B, f: (a) => whooshUp(a, 2.4, 1.1) });
  e.push({ t: 12 * B, f: (a) => boom(a, 1.15) });
  e.push({ t: 12 * B, f: (a) => osc(a, { hz: 2400, hzEnv: [[0.6, 5200]], dur: 1.4, peak: 0.05, attack: 0.05, env: [[0.3, 1]] }) });
  // 二段（16 拍）：卫星 ping 三连 + 上行琶音
  for (let i = 0; i < 3; i++) e.push({ t: 16 * B + i * 0.34, f: (a) => ping(a, 2093, 0.4, 0.13) });
  e.push({ t: 16 * B, f: (a) => whooshUp(a, 1.4, 0.6) });
  // 退场（20 拍）：余音与远去的哨音
  e.push({ t: 20 * B, f: (a) => osc(a, { hz: midiHz(81), dur: 1.1, peak: 0.12, attack: 0.1, env: [[0.4, 1]] }) });
  // 音乐床：每拍底鼓 + 16 分 hi-hat（5 拍后）+ 锯齿低音 ostinato + 音符 blip 旋律
  const scale = [62, 65, 69, 74];
  for (let b = 4; b < 21; b++) {
    const t = b * B;
    if (t > SEC) break;
    e.push({ t, f: (a) => kick(a, b % 4 === 0 ? 1 : 0.7) });
    if (b % 4 === 2) e.push({ t, f: (a) => snare(a, 0.7) });
    for (let i = 0; i < 4; i++) e.push({ t: t + (i * B) / 4, f: (a) => hat(a, i % 2 ? 0.35 : 0.7) });
    const root = b % 8 < 4 ? 50 : 45;
    e.push({ t, f: (a) => osc(a, { type: "sawtooth", hz: midiHz(root - 12), dur: B * 0.85, peak: 0.13, lp: 700, lpEnv: [[0.5, 1600], [1, 500]], dest: "music" }) });
    // 跳跃音符：每拍一个上行走的 blip（与音符粒子同点）
    const m = scale[(b + Math.floor(b / 4)) % 4] + (b % 8 >= 4 ? 12 : 0);
    e.push({ t: t + B / 2, f: (a) => osc(a, { type: "triangle", hz: midiHz(m), dur: 0.16, peak: 0.11, dest: "music" }) });
  }
  // 声波律动：每两拍一次低频 pulse（对应 ring 粒子）
  for (let b = 6; b < 20; b += 2) e.push({ t: b * B, f: (a) => osc(a, { hz: 90, hzEnv: [[0.5, 60]], dur: 0.5, peak: 0.14, attack: 0.02 }) });
  // 和声垫
  e.push({ t: 6 * B, f: (a) => pad(a, [62, 65, 69], 4.2, 0.07) });
  e.push({ t: 12 * B, f: (a) => pad(a, [57, 64, 69, 76], 4.6, 0.08) });
  e.push({ t: 16 * B, f: (a) => pad(a, [62, 69, 74, 81], 3.4, 0.07) });
  return e;
}

/** ✈️ 私人飞机：120BPM Luxury 爵士弦乐，两次都卜勒掠过 + 悬停低鸣 + 两波金币雨。 */
function cueJet(): Ev[] {
  const B = B4(120);
  const e: Ev[] = [];
  // 入场掠过（1 拍）→ 绕行第二圈（6 拍）
  e.push({ t: B, f: (a) => flyBy(a, 2.4, 170, 1) });
  e.push({ t: 6 * B, f: (a) => flyBy(a, 2.0, 210, 0.75) });
  // 悬停（10 拍）：涡轮低鸣 + 金币倾泻
  e.push({ t: 10 * B, f: (a) => turbineHum(a, 4.2, 1) });
  e.push({ t: 10 * B, f: (a) => coins(a, 26, 2.2, 1.1) });
  e.push({ t: 10 * B + 0.1, f: (a) => osc(a, { hz: 60, hzEnv: [[1, 42]], dur: 1.4, peak: 0.22, attack: 0.2 }) });
  // 二段（15 拍）：第二波金币 + 圆号主题
  e.push({ t: 15 * B, f: (a) => coins(a, 18, 1.6, 0.95) });
  e.push({ t: 15 * B, f: (a) => brass(a, 66, 1.6, 0.22) });
  e.push({ t: 15 * B + 0.5, f: (a) => brass(a, 69, 1.4, 0.2) });
  e.push({ t: 15 * B + 1.0, f: (a) => brass(a, 73, 1.8, 0.18) });
  // 退场（19 拍）：远去都卜勒
  e.push({ t: 19 * B, f: (a) => flyBy(a, 1.9, 150, 0.7) });
  // 音乐床：慢刷鼓 + 贝斯 walking + 弦乐和声 + 钢琴拨弦旋律（D 大调 I–vi–IV–V）
  const prog = [[50, 54, 57], [47, 50, 54], [45, 49, 52], [43, 47, 50]];
  for (let bar = 0; bar < 5; bar++) {
    const tri = prog[bar % 4];
    const bt = bar * 4 * B;
    e.push({ t: bt, f: (a) => pad(a, tri, 2.4, 0.075) });
    e.push({ t: bt, f: (a) => osc(a, { type: "triangle", hz: midiHz(tri[0] - 12), dur: 1.6, peak: 0.16, attack: 0.02, dest: "music" }) });
    e.push({ t: bt + 2 * B, f: (a) => osc(a, { type: "triangle", hz: midiHz(tri[1] - 12), dur: 1.4, peak: 0.13, attack: 0.02, dest: "music" }) });
    for (let b = 0; b < 4; b++) {
      const t = bt + b * B;
      if (t > SEC) break;
      if (b === 0 || b === 2) e.push({ t, f: (a) => kick(a, 0.55) });
      // 爵士刷鼓：8 分软噪声
      for (let i = 0; i < 2; i++) e.push({ t: t + (i * B) / 2, f: (a) => nz(a, { dur: 0.14, peak: 0.045, ftype: "highpass", f: 4200, attack: 0.03, dest: "music" }) });
      // 钢琴拨弦旋律，一条比一条高
      const m = tri[1] + 12 + (b % 2 === 1 ? 3 : 0) + (bar >= 3 ? 12 : 0);
      e.push({ t: t + B / 2, f: (a) => pluck(a, m, 0.8, 0.13) });
    }
  }
  e.push({ t: 19 * B, f: (a) => pad(a, [50, 54, 57, 62], 2.2, 0.09) });
  return e;
}

/** 🏎️ 跑车：150BPM 电子摇滚，怠速轰油 → 换挡回火 → 漂移尖叫 → 加速冲出。 */
function cueCar(): Ev[] {
  const B = B4(150);
  const e: Ev[] = [];
  // 入场：怠速 → 三段轰油（1 拍起）
  e.push({ t: B * 0.5, f: (a) => engine(a, 3.4, [[0.22, 1.6], [0.34, 0.8], [0.58, 2.4], [0.72, 1], [1, 3.2]]) });
  e.push({ t: 2 * B + 0.6, f: (a) => backfire(a, 0.9) });
  e.push({ t: 3 * B + 0.2, f: (a) => backfire(a, 0.6) });
  // 换挡（5 拍）：音高下坠 +  whoosh
  e.push({ t: 5 * B, f: (a) => osc(a, { type: "sawtooth", hz: 300, hzEnv: [[0.25, 120]], dur: 0.4, peak: 0.12, attack: 0.02, lp: 1800, dest: "drive" }) });
  e.push({ t: 5 * B, f: (a) => nz(a, { dur: 0.5, peak: 0.1, f: 2400, fEnv: [[1, 600]], q: 1.2 }) });
  // 高潮漂移（11 拍）：轮胎尖叫 + 低频下压 + 火花 tick
  e.push({ t: 11 * B, f: (a) => skid(a, 1.8, 1.15) });
  e.push({ t: 11 * B, f: (a) => osc(a, { hz: 150, hzEnv: [[0.25, 40]], dur: 0.8, peak: 0.42, attack: 0.01 }) });
  for (let i = 0; i < 10; i++) e.push({ t: 11 * B + i * 0.15, f: (a) => ping(a, 2600 + Math.random() * 1800, 0.08, 0.05) });
  // 二段（18 拍）：加速冲出 —— 转速拉到顶 + 都卜勒远去
  e.push({ t: 18 * B, f: (a) => engine(a, 1.5, [[0.5, 2.2], [1, 4.4]], 1.1) });
  e.push({ t: 18 * B + 0.5, f: (a) => flyBy(a, 1.7, 260, 1) });
  e.push({ t: 18 * B + 0.5, f: (a) => whooshUp(a, 1.3, 0.8) });
  // 退场（23 拍）：远处回火与怠速余音
  e.push({ t: 23 * B, f: (a) => backfire(a, 0.5) });
  e.push({ t: 23 * B + 0.35, f: (a) => backfire(a, 0.35) });
  // 音乐床：四踩底鼓 + 2/4 拍军鼓 + 反拍 hi-hat + 失真贝斯 riff（D 小调 16 分）
  const riff = [26, 26, 29, 26, 31, 26, 28, 26];
  for (let b = 4; b < 25; b++) {
    const t = b * B;
    if (t > SEC) break;
    e.push({ t, f: (a) => kick(a, 0.95) });
    if (b % 4 === 2) e.push({ t, f: (a) => snare(a, 0.85) });
    e.push({ t: t + B / 2, f: (a) => hat(a, 0.6) });
    for (let i = 0; i < 4; i++) {
      const m = riff[(b * 4 + i) % 8];
      e.push({ t: t + (i * B) / 4, f: (a) => osc(a, { type: "sawtooth", hz: midiHz(m), dur: B * 0.22, peak: 0.14, lp: 1300, dest: "drive" }) });
    }
    // 合成 stab：反拍切分（每两小节）
    if (b % 4 === 2) e.push({ t: t + B * 0.75, f: (a) => osc(a, { type: "square", hz: midiHz(50), dur: 0.18, peak: 0.1, lp: 2200, dest: "music" }) });
  }
  e.push({ t: 11 * B, f: (a) => pad(a, [50, 53, 57, 62], 2.6, 0.08, "sawtooth") });
  e.push({ t: 18 * B, f: (a) => pad(a, [48, 55, 60, 65], 2.2, 0.08, "sawtooth") });
  return e;
}

/** 🛳️ 邮轮：96BPM 舒缓电影，三次汽笛 + 浪涌拍岸 + 螺旋桨低脉动 + 甲板烟花。 */
function cueCruise(): Ev[] {
  const B = B4(96);
  const e: Ev[] = [];
  // 入场汽笛（1 拍）+ 第二次低五度（6 拍）
  e.push({ t: B, f: (a) => horn(a, 2.4, 146, 1) });
  e.push({ t: 6 * B, f: (a) => horn(a, 2.0, 110, 0.85) });
  // 高潮（10 拍）：甲板烟花 + 探照灯高频闪 + 短汽笛
  e.push({ t: 10 * B, f: (a) => boom(a, 0.95) });
  e.push({ t: 10 * B + 0.6, f: (a) => boom(a, 0.7) });
  e.push({ t: 10 * B, f: (a) => osc(a, { hz: 3200, hzEnv: [[0.5, 5200]], dur: 1.6, peak: 0.04, attack: 0.3, env: [[0.4, 1], [1, 0.2]] }) });
  e.push({ t: 10 * B + 0.2, f: (a) => horn(a, 1.2, 146, 0.6) });
  // 二段（13 拍）：两朵烟花 +  bells
  e.push({ t: 13 * B, f: (a) => boom(a, 0.8) });
  e.push({ t: 13 * B + 0.5, f: (a) => boom(a, 0.6) });
  for (let i = 0; i < 6; i++) e.push({ t: 13 * B + i * 0.22, f: (a) => ping(a, midiHz(74 + (i % 3) * 4), 0.5, 0.08) });
  // 退场（15 拍）：远处汽笛（低音量长音）
  e.push({ t: 15 * B, f: (a) => horn(a, 2.2, 110, 0.5) });
  // 浪涌：每 ~1.5 秒一道，靠岸侧
  for (let t = 0.3; t < SEC; t += 1.5) e.push({ t, f: (a) => waveSwell(a, 1.5, 0.9) });
  // 音乐床：慢弦乐和声（每两小节换）+ 竖琴琶音 + 木琴旋律 + 螺旋桨脉动
  const prog = [
    [45, 52, 57, 64], // A
    [43, 50, 55, 62], // G
    [41, 48, 53, 60], // F
    [40, 47, 52, 59], // E
  ];
  for (let bar = 0; bar < 3; bar++) {
    const tri = prog[bar % 4];
    const bt = bar * 4 * B;
    e.push({ t: bt, f: (a) => pad(a, tri, 5.0, 0.07) });
    // 竖琴琶音：每小节两串
    for (let s = 0; s < 2; s++) {
      for (let i = 0; i < 4; i++) {
        const m = tri[i % 4] + 12 + s * 12;
        e.push({ t: bt + s * 2 * B + i * B * 0.5, f: (a) => pluck(a, m, 1.2, 0.09, "music") });
      }
    }
  }
  // 木琴旋律（高潮后才进，亮起来）
  const mel = [76, 79, 81, 83, 81, 79, 76, 74];
  for (let i = 0; i < 12; i++) {
    const t = (10 + i) * B;
    if (t > SEC) break;
    e.push({ t, f: (a) => pluck(a, mel[i % 8], 0.6, 0.12) });
  }
  // 螺旋桨：整程低脉动（每两拍）
  for (let b = 0; b < 16; b++) e.push({ t: b * 2 * B, f: (a) => prop(a, b % 4 === 0 ? 1 : 0.65) });
  return e;
}

const CUES: Record<FxId, () => Ev[]> = {
  carnival: cueCarnival,
  magic: cueMagic,
  jet: cueJet,
  car: cueCar,
  cruise: cueCruise,
};

// ---------------- 调度 ----------------
function tick(): void {
  if (!ctx) return;
  const now = ctx.currentTime;
  const rel = now - startAbs;
  while (cursor < events.length && events[cursor].t <= rel + LOOKAHEAD) {
    const ev = events[cursor];
    // 落后超 50ms 的事件直接丢弃：否则会"几十个声部在同一帧开火"变成爆音
    if (ev.t >= rel - 0.05) ev.f(startAbs + ev.t);
    cursor += 1;
  }
  if (cursor >= events.length && rel > SEC) {
    window.clearInterval(timer);
    timer = 0;
  }
}

/** 播放该特效的定制音效 + 配乐，约 10 秒；受声音总开关 soundOn 控制。重复调用会先掐掉上一条。 */
export function playFxSound(id: FxId): void {
  stopFxSound();
  if (!soundOn.value) return;
  if (!ctx) {
    const AC =
      window.AudioContext ??
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AC) return;
    ctx = new AC();
  }
  // 自动播放策略：特效必然由作答/点击触发，此时恢复挂起的上下文一定能成功
  if (ctx.state === "suspended") void ctx.resume();
  if (!buildGraph()) return;
  const c = ctx;
  const m = master!;
  startAbs = c.currentTime + FX_PRE_ROLL_MS / 1000;
  // 主音量：起音即满，**只最后 0.4 秒淡出**（收尾终止式必须还响得到）
  m.gain.cancelScheduledValues(c.currentTime);
  m.gain.setValueAtTime(0.0001, c.currentTime);
  m.gain.exponentialRampToValueAtTime(1, startAbs);
  m.gain.setValueAtTime(1, startAbs + SEC - 0.4);
  m.gain.exponentialRampToValueAtTime(0.0001, startAbs + SEC);
  events = CUES[id]().sort((a, b) => a.t - b.t);
  cursor = 0;
  tick();
  timer = window.setInterval(tick, TICK_MS);
}

/** 立即收尾：停调度器、总线快速淡出、停掉全部已排期源（跳过动画与组件卸载都走这里）。 */
export function stopFxSound(): void {
  if (timer) {
    window.clearInterval(timer);
    timer = 0;
  }
  cursor = 0;
  events = [];
  const dying = live;
  live.length = 0;
  if (!ctx || !master) return;
  const now = ctx.currentTime;
  master.gain.cancelScheduledValues(now);
  master.gain.setTargetAtTime(0.0001, now, 0.02);
  window.setTimeout(() => {
    for (const s of dying) {
      try {
        s.stop();
      } catch {
        /* 已结束的源重复 stop 会抛，忽略即可 */
      }
    }
  }, 90);
}
