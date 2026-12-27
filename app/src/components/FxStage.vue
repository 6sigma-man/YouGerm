<script setup lang="ts">
// 结算特效舞台（阶段45 改版）：10 秒定长的全屏庆祝 overlay——主题场景（载具/庆典主体）+ Canvas 粒子 + 定制音效配乐。
// 由 ResultView（测完，先跑车再按正确率放第二段）/ LearningView（学完末题放魔音一号）在 shouldPlayFx() 为真时挂载，
// 播完 emit("done")。
// 音画同轨的关键：本组件的阶段推进与音效排期都取自 FX_DEFS 的整拍锚点，并同样叠加 FX_PRE_ROLL_MS 补偿
// （音频网格比挂载时刻晚 80ms，不补就永远差半格）。
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import FxScene from "./fx/FxScene.vue";
import { FX_DEFS, FX_DURATION_MS, FX_PRE_ROLL_MS, type FxId } from "../utils/fx/tiers";
import { createFxEngine, type FxEngine } from "../utils/fx/particles";
import { playFxSound, stopFxSound } from "../utils/fx/bgm";

const props = defineProps<{
  fx: FxId;
  /** 标题下的补充数据行（如「正确率 100% · 0 错」「本组 20 词已学完」），空则不占位 */
  line?: string;
}>();
const emit = defineEmits<{ (e: "done"): void }>();

const { t } = useI18n();
const def = computed(() => FX_DEFS[props.fx]);

const rootEl = ref<HTMLDivElement | null>(null);
const canvasEl = ref<HTMLCanvasElement | null>(null);
/** 四段式阶段：0 待入场 → 1 入场 → 2 展示 → 3 高潮 → 4 二段 → 5 退场（场景组件按 data-phase 播各自的位移） */
const phase = ref(0);
const shaking = ref(false);
const leaving = ref(false);
/** 闪白：每次高潮重挂一次以重放动画 */
const flashKey = ref(0);

let engine: FxEngine | null = null;
let rigTimer = 0;
const timers: number[] = [];

/** 统一锚点：所有视觉时间点在 def.marks 上再加 BGM 的起音留白，否则画面比对应音效早 80ms */
function at(ms: number, fn: () => void): void {
  timers.push(window.setTimeout(fn, ms + FX_PRE_ROLL_MS));
}

/** 取屏内百分比坐标（粒子喷口要跟着场景主体的位置走） */
function pt(xp: number, yp: number): [number, number] {
  const r = rootEl.value?.getBoundingClientRect();
  const w = r?.width ?? window.innerWidth;
  const h = r?.height ?? window.innerHeight;
  return [w * xp, h * yp];
}

function center(): [number, number] {
  return pt(0.5, 0.46);
}

function doShake(): void {
  shaking.value = true;
  timers.push(window.setTimeout(() => (shaking.value = false), def.value.shakeMs));
}

/** 高潮喷发：闪白 + 抖动 + 粒子主爆（三者同帧） */
function erupt(scale = 1.3): void {
  flashKey.value += 1;
  doShake();
  engine?.climax(...center(), scale);
}

function skip(): void {
  finish();
  emit("done");
}

function finish(): void {
  timers.forEach(clearTimeout);
  timers.length = 0;
  if (rigTimer) {
    window.clearInterval(rigTimer);
    rigTimer = 0;
  }
  stopFxSound();
  engine?.destroy();
  engine = null;
}

function closeOut(): void {
  leaving.value = true;
  // 收尾淡出 320ms 后再交还页面，避免动画硬切
  timers.push(window.setTimeout(() => emit("done"), 320));
}

/**
 * 路径喷口：主体的运动轨迹上要持续冒对应的东西（火箭尾烟、飞机烟迹与洒币、跑车胎火、轮船浪花）。
 * 140ms 一发——比 ambience 更贴路径，且节点量小（每次几颗粒子）。
 */
function rigTick(): void {
  if (!engine) return;
  const p = phase.value;
  switch (def.value.burst) {
    case "launch":
      // 点火到升空：尾焰烟柱自下而上追着火箭
      if (p === 1 || p === 2) engine.puff("smoke", ...pt(0.5, 0.66), 3);
      else if (p === 3) engine.puff("smoke", ...pt(0.5, 0.28 + Math.random() * 0.4), 4);
      else if (p === 4) engine.puff("note", ...pt(0.5, 0.7), 2);
      break;
    case "cash":
      // 巡航线冒烟迹，悬停时向下洒币
      if (p === 1 || p === 2) engine.puff("smoke", ...pt(0.3 + Math.random() * 0.3, 0.3), 2);
      else if (p >= 3 && p <= 4) engine.puff("coin", ...pt(0.5, 0.4), 3);
      break;
    case "drift":
      // 入屏拖火花，甩尾在胎点炸火花 + 胎烟，冲出时尾部再次起焰
      if (p === 1) engine.puff("spark", ...pt(0.2 + Math.random() * 0.2, 0.8), 3);
      else if (p === 3) {
        engine.puff("spark", ...pt(0.42 + Math.random() * 0.1, 0.8), 4);
        engine.puff("smoke", ...pt(0.36, 0.78), 2);
      } else if (p === 4) engine.puff("spark", ...pt(0.82, 0.78), 4);
      break;
    case "ocean":
      // 船头两侧劈浪；高潮起甲板放烟花
      if (p >= 2) {
        engine.puff("spray", ...pt(0.68, 0.8), 3);
        engine.puff("smoke", ...pt(0.42, 0.4), 1);
      }
      if (p >= 3 && Math.random() < 0.4) engine.firework(...pt(0.2 + Math.random() * 0.6, 0.14 + Math.random() * 0.18));
      break;
    case "festival":
      // 庆典：中心两侧持续喷彩带，高空偶发烟花
      if (p >= 2) engine.puff("confetti", ...pt(Math.random() < 0.5 ? 0.06 : 0.94, 0.62), 3);
      if (p >= 3 && Math.random() < 0.3) engine.firework(...pt(0.15 + Math.random() * 0.7, 0.16 + Math.random() * 0.2));
      break;
  }
}

onMounted(() => {
  playFxSound(props.fx);
  if (canvasEl.value) {
    engine = createFxEngine(canvasEl.value, def.value);
    engine.start();
  }
  const m = def.value.marks;
  at(m.enter, () => {
    phase.value = 1;
    engine?.enter(...center());
  });
  at(m.show, () => {
    phase.value = 2;
    engine?.ripple(...center(), 1.1);
  });
  // 高潮：主体到位并喷发，标题同时砸入（title 由 phase >= 3 驱动）
  at(m.climax, () => {
    phase.value = 3;
    erupt(1.35);
  });
  at(m.peak2, () => {
    phase.value = 4;
    flashKey.value += 1;
    doShake();
    engine?.peak(...center(), 1.1);
  });
  at(m.exit, () => {
    phase.value = 5;
    engine?.tail(...center());
  });
  // 满 10 秒才淡出交还页面（不是挂载即收尾）
  at(FX_DURATION_MS, closeOut);
  rigTimer = window.setInterval(rigTick, 140);
});

onBeforeUnmount(finish);
</script>

<template>
  <div
    ref="rootEl"
    class="yg-fx"
    :class="[`yg-fx--${props.fx}`, { 'yg-fx--shaking': shaking, 'yg-fx--leaving': leaving }]"
    role="status"
    :aria-label="t(def.titleKey)"
    @click="skip"
  >
    <!-- 幕布：按特效配底色（庆典偏暖、火箭偏紫夜、飞机偏蓝、跑车霓虹、邮轮星空） -->
    <div class="yg-fx__veil" />

    <!-- 主题场景：五套载具/庆典主体（内部按 data-phase 走四段式位移） -->
    <FxScene :fx="props.fx" :phase="phase" :beat="def.beat" />

    <!-- 闪白：对齐落鼓的一帧爆光 -->
    <div v-if="flashKey" class="yg-fx__flash" :key="flashKey" />

    <canvas ref="canvasEl" class="yg-fx__canvas" aria-hidden="true" />

    <!-- 标题：高潮处砸入，带特效配色发光 -->
    <div v-if="phase >= 3" class="yg-fx__title">
      <h2 class="yg-fx__title-main">{{ t(def.titleKey) }}</h2>
      <p class="yg-fx__title-sub">{{ t(def.subKey) }}</p>
      <p v-if="line" class="yg-fx__title-line">{{ line }}</p>
    </div>

    <button type="button" class="yg-fx__skip" @click.stop="skip">{{ t("fx.skip") }} ⏭</button>
    <div class="yg-fx__progress" :style="{ animationDuration: `${FX_DURATION_MS}ms` }" />
  </div>
</template>

<style scoped>
.yg-fx {
  position: fixed;
  inset: 0;
  z-index: 60;
  overflow: hidden;
  cursor: pointer;
  /* 不透明底色：特效要「占据全屏」，不能把底下的卡片/按钮透上来（底色按特效各取一色） */
  background-color: #07070c;
  transition: opacity 0.32s ease;
}
.yg-fx--carnival {
  background-color: #2a0505;
}
.yg-fx--magic {
  background-color: #0a0618;
}
.yg-fx--jet {
  background-color: #071427;
}
.yg-fx--car {
  background-color: #0a0418;
}
.yg-fx--cruise {
  background-color: #030a1c;
}
.yg-fx--leaving {
  opacity: 0;
  pointer-events: none;
}
.yg-fx__veil {
  position: absolute;
  inset: 0;
  background: radial-gradient(120% 90% at 50% 44%, rgb(0 0 0 / 0.2), rgb(0 0 0 / 0.74));
}
.yg-fx--carnival .yg-fx__veil {
  background: radial-gradient(120% 90% at 50% 44%, rgb(120 20 20 / 0.34), rgb(40 6 0 / 0.8));
}
.yg-fx--magic .yg-fx__veil {
  background: radial-gradient(120% 90% at 50% 40%, rgb(40 20 90 / 0.5), rgb(4 4 18 / 0.9));
}
.yg-fx--jet .yg-fx__veil {
  background: radial-gradient(120% 90% at 50% 40%, rgb(20 60 120 / 0.4), rgb(2 10 26 / 0.82));
}
.yg-fx--car .yg-fx__veil {
  background: radial-gradient(120% 90% at 50% 46%, rgb(60 8 60 / 0.46), rgb(6 2 18 / 0.88));
}
.yg-fx--cruise .yg-fx__veil {
  background: radial-gradient(120% 90% at 50% 36%, rgb(10 30 70 / 0.44), rgb(2 6 20 / 0.86));
}
.yg-fx__canvas {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  pointer-events: none;
}
/* 全屏抖动：炸点时刻来一下，力度按特效区分（邮轮最轻、跑车最猛） */
.yg-fx--shaking {
  animation: yg-fx-shake 0.42s cubic-bezier(0.36, 0.07, 0.19, 0.97);
}
.yg-fx--car.yg-fx--shaking {
  animation-duration: 0.56s;
}
.yg-fx--cruise.yg-fx--shaking {
  animation-duration: 0.3s;
}

/* ---------- 闪白 ---------- */
.yg-fx__flash {
  position: absolute;
  inset: 0;
  background: radial-gradient(circle at 50% 46%, rgb(255 255 255 / 0.9), rgb(255 255 255 / 0) 60%);
  animation: yg-fx-flash 0.45s ease-out forwards;
  pointer-events: none;
}

/* ---------- 标题 ---------- */
.yg-fx__title {
  position: absolute;
  left: 50%;
  top: 76%;
  transform: translateX(-50%);
  text-align: center;
  animation: yg-fx-slam 0.6s cubic-bezier(0.2, 1.4, 0.4, 1) both;
}
.yg-fx__title-main {
  font-size: clamp(1.8rem, 6.4vw, 3.6rem);
  font-weight: 900;
  letter-spacing: 0.08em;
  color: #fff;
}
.yg-fx--carnival .yg-fx__title-main {
  color: #ffd45e;
  text-shadow: 0 0 26px rgb(255 59 71 / 0.85), 0 4px 0 rgb(120 40 0 / 0.6);
}
.yg-fx--magic .yg-fx__title-main {
  color: #ddd6fe;
  text-shadow: 0 0 26px rgb(139 92 246 / 0.9), 0 4px 0 rgb(30 10 70 / 0.6);
}
.yg-fx--jet .yg-fx__title-main {
  color: #f3c96b;
  text-shadow: 0 0 24px rgb(74 127 181 / 0.9), 0 4px 0 rgb(10 30 60 / 0.6);
}
.yg-fx--car .yg-fx__title-main {
  color: #ff7a90;
  text-shadow: 0 0 26px rgb(255 45 85 / 0.9), 0 4px 0 rgb(70 0 20 / 0.6);
}
.yg-fx--cruise .yg-fx__title-main {
  color: #bfdbfe;
  text-shadow: 0 0 26px rgb(30 58 138 / 0.95), 0 4px 0 rgb(4 12 40 / 0.6);
}
.yg-fx__title-sub {
  margin-top: 0.35rem;
  font-size: clamp(0.9rem, 2.4vw, 1.2rem);
  color: rgb(255 255 255 / 0.88);
}
.yg-fx__title-line {
  margin-top: 0.2rem;
  font-size: 0.9rem;
  color: rgb(255 255 255 / 0.62);
  font-variant-numeric: tabular-nums;
}

/* ---------- 跳过与进度 ---------- */
.yg-fx__skip {
  position: absolute;
  right: 1rem;
  top: 1rem;
  padding: 0.35rem 0.9rem;
  border-radius: 9999px;
  font-size: 0.8rem;
  color: rgb(255 255 255 / 0.85);
  background: rgb(255 255 255 / 0.12);
  border: 1px solid rgb(255 255 255 / 0.25);
  transition: background 0.16s ease;
  z-index: 2;
}
.yg-fx__skip:hover {
  background: rgb(255 255 255 / 0.24);
}
.yg-fx__progress {
  position: absolute;
  left: 0;
  bottom: 0;
  height: 3px;
  width: 100%;
  transform-origin: left center;
  background: linear-gradient(to right, #ff3b47, #8b5cf6, #f3c96b, #ff2d55, #60a5fa);
  animation: yg-fx-bar linear forwards;
}
</style>
