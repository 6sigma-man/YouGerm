// 答题动物音效（阶段32）：Web Audio 振荡器合成，零音频素材、不增包体。
// 答对=海豚哨（上扬清亮）、答错=青蛙（低沉嘎嘎）、下一题=小鸭（短促呱呱）。受 soundOn 总开关控制。
import { soundOn } from "./soundPref";

let ctx: AudioContext | null = null;

function audio(): AudioContext | null {
  if (typeof window === "undefined") return null;
  if (!ctx) {
    const AC =
      window.AudioContext ??
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AC) return null;
    ctx = new AC();
  }
  // 浏览器自动播放策略：首次用户手势后才能出声，挂起时尝试恢复
  if (ctx.state === "suspended") ctx.resume().catch(() => {});
  return ctx;
}

interface ToneOpts {
  type: OscillatorType;
  from: number;
  to: number;
  at: number; // 相对现在的起始秒
  dur: number;
  peak: number; // 0~1
  filter?: { type: BiquadFilterType; freq: number };
}

function tone(c: AudioContext, o: ToneOpts) {
  const t0 = c.currentTime + o.at;
  const osc = c.createOscillator();
  osc.type = o.type;
  osc.frequency.setValueAtTime(o.from, t0);
  osc.frequency.exponentialRampToValueAtTime(Math.max(o.to, 1), t0 + o.dur);
  const gain = c.createGain();
  gain.gain.setValueAtTime(0.0001, t0);
  gain.gain.exponentialRampToValueAtTime(o.peak, t0 + 0.02);
  gain.gain.exponentialRampToValueAtTime(0.0001, t0 + o.dur);
  if (o.filter) {
    const f = c.createBiquadFilter();
    f.type = o.filter.type;
    f.frequency.value = o.filter.freq;
    osc.connect(f);
    f.connect(gain);
  } else {
    osc.connect(gain);
  }
  gain.connect(c.destination);
  osc.start(t0);
  osc.stop(t0 + o.dur + 0.05);
}

/** 答对：海豚两声上扬哨音（eee-eee!） */
export function playCorrect() {
  const c = audio();
  if (!c || !soundOn.value) return;
  tone(c, { type: "sine", from: 700, to: 2600, at: 0, dur: 0.14, peak: 0.28 });
  tone(c, { type: "sine", from: 1000, to: 3200, at: 0.18, dur: 0.16, peak: 0.3 });
  themeSfx("correct");
}

/** 答错：青蛙两声低闷“嘎、嘎”（kroak-kroak） */
export function playWrong() {
  const c = audio();
  if (!c || !soundOn.value) return;
  const f = { type: "lowpass" as const, freq: 480 };
  tone(c, { type: "square", from: 170, to: 80, at: 0, dur: 0.12, peak: 0.22, filter: f });
  tone(c, { type: "square", from: 150, to: 70, at: 0.2, dur: 0.15, peak: 0.22, filter: f });
  themeSfx("wrong");
}

/** 下一题：小鸭子两声短“嘎嘎”（quack-quack） */
export function playNext() {
  const c = audio();
  if (!c || !soundOn.value) return;
  const f = { type: "bandpass" as const, freq: 1100 };
  tone(c, { type: "sawtooth", from: 520, to: 300, at: 0, dur: 0.09, peak: 0.25, filter: f });
  tone(c, { type: "sawtooth", from: 470, to: 260, at: 0.13, dur: 0.12, peak: 0.25, filter: f });
  themeSfx("next");
}

// ---------------- 主题音色层（八主题 Phase 2，规格 style_1022 §十.3） ----------------
// 在既有主音之后叠一层极轻主题音色（峰值≤主音 20%）；触发点/主音/soundOn 总开关/
// 首次手势策略全部不变；original（无 data-theme）无叠层 → 零回归。
// 直接读 DOM 属性（themeStore.applyThemeDom 是唯一写入方），避免 utils 依赖 pinia。

type SfxKind = "correct" | "wrong" | "next";

const THEME_SFX: Record<string, Partial<Record<SfxKind, ToneOpts[]>>> = {
  // 月亮·武侠化：编钟一响 / 木鱼闷响 / 竹笛短吐音
  moon: {
    correct: [
      { type: "sine", from: 523, to: 480, at: 0.34, dur: 0.4, peak: 0.06 },
      { type: "sine", from: 1046, to: 960, at: 0.34, dur: 0.25, peak: 0.03 },
    ],
    wrong: [{ type: "triangle", from: 300, to: 160, at: 0.02, dur: 0.1, peak: 0.05, filter: { type: "lowpass", freq: 800 } }],
    next: [{ type: "sine", from: 1900, to: 1500, at: 0, dur: 0.09, peak: 0.045, filter: { type: "bandpass", freq: 1600 } }],
  },
  // 鱼·东方化：编钟余韵 / 木鱼闷响 / 竹笛短吐音
  fish: {
    correct: [
      { type: "sine", from: 587, to: 540, at: 0.32, dur: 0.3, peak: 0.06 },
      { type: "sine", from: 1174, to: 1080, at: 0.32, dur: 0.2, peak: 0.03 },
    ],
    wrong: [{ type: "triangle", from: 300, to: 160, at: 0.02, dur: 0.1, peak: 0.05, filter: { type: "lowpass", freq: 800 } }],
    next: [{ type: "sine", from: 1900, to: 1500, at: 0, dur: 0.09, peak: 0.045, filter: { type: "bandpass", freq: 1600 } }],
  },
  // 城堡·奇幻化：八音盒单音 / 齿轮卡顿闷响 / 木管短吐音
  castle: {
    correct: [
      { type: "triangle", from: 1318, to: 1310, at: 0.3, dur: 0.5, peak: 0.05 },
      { type: "sine", from: 2637, to: 2620, at: 0.34, dur: 0.3, peak: 0.025 },
    ],
    wrong: [{ type: "square", from: 130, to: 65, at: 0.02, dur: 0.1, peak: 0.05, filter: { type: "lowpass", freq: 300 } }],
    next: [{ type: "triangle", from: 900, to: 700, at: 0, dur: 0.09, peak: 0.04, filter: { type: "bandpass", freq: 1200 } }],
  },
  // 风·诗意化：风铃单响 / 纸页翻动闷响 / 长笛短吐音
  wind: {
    correct: [{ type: "sine", from: 2093, to: 2000, at: 0.3, dur: 0.5, peak: 0.05 }],
    wrong: [{ type: "sawtooth", from: 2000, to: 800, at: 0.02, dur: 0.07, peak: 0.04, filter: { type: "bandpass", freq: 2500 } }],
    next: [{ type: "sine", from: 1700, to: 1400, at: 0, dur: 0.08, peak: 0.04, filter: { type: "bandpass", freq: 1800 } }],
  },
  // 名字·治愈化：风铃和弦（两音叠置）/ 翻书页闷响 / 钢琴单音
  name: {
    correct: [
      { type: "sine", from: 1975, to: 1900, at: 0.3, dur: 0.6, peak: 0.05 },
      { type: "sine", from: 2637, to: 2560, at: 0.3, dur: 0.5, peak: 0.035 },
    ],
    wrong: [{ type: "sawtooth", from: 500, to: 180, at: 0.02, dur: 0.09, peak: 0.04, filter: { type: "lowpass", freq: 600 } }],
    next: [{ type: "triangle", from: 1046, to: 1040, at: 0, dur: 0.18, peak: 0.05 }],
  },
  // 梦·节庆化：马里亚奇小号 / 木鱼沙锤闷响 / 木琴短音
  dream: {
    correct: [{ type: "sawtooth", from: 1046, to: 1000, at: 0.3, dur: 0.5, peak: 0.05, filter: { type: "bandpass", freq: 1500 } }],
    wrong: [{ type: "square", from: 260, to: 130, at: 0.02, dur: 0.12, peak: 0.05, filter: { type: "lowpass", freq: 700 } }],
    next: [{ type: "triangle", from: 880, to: 820, at: 0, dur: 0.1, peak: 0.045, filter: { type: "bandpass", freq: 1400 } }],
  },
  // 蜘蛛·漫画化：拟声“咔嚓”印刷 / 低音贝斯闷响 / 黑胶唱片刮擦
  spider: {
    correct: [{ type: "sawtooth", from: 3000, to: 1300, at: 0.3, dur: 0.1, peak: 0.05, filter: { type: "bandpass", freq: 2400 } }],
    wrong: [{ type: "sawtooth", from: 90, to: 62, at: 0.02, dur: 0.15, peak: 0.06, filter: { type: "lowpass", freq: 220 } }],
    next: [{ type: "sawtooth", from: 2600, to: 1800, at: 0, dur: 0.09, peak: 0.045, filter: { type: "bandpass", freq: 2200 } }],
  },
};

/** 叠奏当前主题的第二音色层；无主题/无配置则静默。调用方已保证 soundOn 与环境就绪。 */
function themeSfx(kind: SfxKind) {
  if (typeof document === "undefined") return;
  const th = document.documentElement.getAttribute("data-theme");
  if (!th) return;
  const tones = THEME_SFX[th]?.[kind];
  if (!tones) return;
  const c = audio();
  if (!c) return;
  for (const o of tones) tone(c, o);
}
