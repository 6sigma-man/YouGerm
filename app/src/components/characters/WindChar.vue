<script setup lang="ts">
// 纸鸢（wind 起风了,theme_role §3.4）：米白纸面+晴空蓝描边+翠绿折线,横向滑翔纸飞机带尾迹；自绘简化线稿。
// 发音契约：纸面折腹(core)脉动 + 机头(out ≈35,75)气流弧跳动 + ♪♫ 上浮（.yg-char__* 全局类）。
import { computed } from "vue";
import { hasWinterScarf } from "../../utils/season";

const props = withDefaults(
  defineProps<{
    size?: "speaker" | "home" | "bubble";
    speaking?: boolean;
    blowing?: boolean;
    stage?: number;
  }>(),
  { size: "speaker", speaking: false, blowing: false, stage: 0 },
);

const advanced = computed(() => props.stage >= 2);
const live = computed(() => props.speaking || (props.size === "home" && props.blowing));
// §3.6：0-1 阶米白晴蓝 → 2-3 阶茶金纸鸢（高级配色）
const C = computed(() =>
  advanced.value
    ? { paper: "#f3e9cd", edge: "#8a6d1f", fold: "#3cb371", trail: "#b8860b" }
    : { paper: "#f5f0e6", edge: "#4a90d9", fold: "#3cb371", trail: "#4a90d9" },
);
const winterScarf = hasWinterScarf();
</script>

<template>
  <svg viewBox="0 0 210 150">
    <!-- 尾迹气流线（延伸至 x≈198） -->
    <g class="yg-char__deco yg-wind__trail">
      <path d="M158 78 Q176 70 198 66" fill="none" :style="{ stroke: C.trail }" stroke-width="2.6" stroke-linecap="round" opacity="0.6" stroke-dasharray="12 7" />
      <path d="M160 92 Q180 92 197 100" fill="none" :style="{ stroke: C.trail }" stroke-width="2.2" stroke-linecap="round" opacity="0.4" stroke-dasharray="9 6" />
    </g>
    <!-- 纸飞机主体（机头朝左 ≈20,机尾 ≈160）：idle 上下漂浮 -->
    <g class="yg-wind__glider">
      <!-- 上翼面 -->
      <path d="M20 76 L160 52 L118 88 Z" :style="{ fill: C.paper, stroke: C.edge }" stroke-width="3" stroke-linejoin="round" />
      <!-- 下翼面（折面,稍深） -->
      <path d="M20 76 L118 88 L96 112 Z" :style="{ fill: C.paper, stroke: C.edge }" stroke-width="3" stroke-linejoin="round" fill-opacity="0.82" />
      <!-- 中脊 + 翠绿折线 -->
      <path d="M20 76 L118 88" :style="{ stroke: C.edge }" stroke-width="2.4" opacity="0.7" class="yg-char__deco" />
      <path d="M44 74 l14 -6 12 8 14 -6 12 8" fill="none" :style="{ stroke: C.fold }" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" class="yg-char__deco" opacity="0.9" />
      <path d="M60 96 l12 -5 10 6" fill="none" :style="{ stroke: C.fold }" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" class="yg-char__deco" opacity="0.6" />
      <!-- 尾翼小折 -->
      <path d="M150 56 L164 44 L160 58 Z" :style="{ fill: C.paper, stroke: C.edge }" stroke-width="2.4" stroke-linejoin="round" />
      <!-- 机面小眼睛（纸鸢有灵） -->
      <circle class="yg-char__deco" cx="42" cy="76" r="2.8" :style="{ fill: C.edge }" />
      <circle class="yg-char__deco" cx="43" cy="75" r="0.9" fill="#fff" />
    </g>
    <!-- 出口（机头 ≈35,75 气流弧）：发音/吐泡时跳动 -->
    <g class="yg-char__deco" :class="['yg-char__out', live ? 'yg-char__out--live' : '']">
      <path d="M34 62 Q22 58 12 62" fill="none" :style="{ stroke: C.trail }" stroke-width="2.6" stroke-linecap="round" opacity="0.85" />
      <path d="M30 88 Q20 92 12 88" fill="none" :style="{ stroke: C.trail }" stroke-width="2.2" stroke-linecap="round" opacity="0.6" />
      <path d="M26 50 Q16 44 8 46" fill="none" :style="{ stroke: C.fold }" stroke-width="2" stroke-linecap="round" opacity="0.5" />
    </g>
    <!-- 发声腹区（下翼折面投影）：发音 0.6s 脉动 -->
    <path
      :class="['yg-char__core', speaking ? 'yg-char__core--speaking' : '']"
      d="M40 82 L104 92 L88 108 Z"
      :style="{ fill: C.fold }" fill-opacity="0.16" :stroke="C.fold" stroke-width="1.6" stroke-dasharray="4 4"
    />
    <!-- 冬季围巾：晴空蓝（系于中脊） -->
    <g v-if="winterScarf" class="yg-char__deco">
      <path d="M64 72 Q80 80 100 76 L98 84 Q78 88 62 80 Z" fill="#4a90d9" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
      <path d="M90 80 L96 96 L86 94 L84 82 Z" fill="#4a90d9" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
    </g>
    <!-- 光环（1阶+） -->
    <ellipse
      v-if="stage >= 1"
      class="yg-char__halo yg-char__deco"
      cx="48" cy="70" rx="42" ry="38"
      fill="none" :style="{ stroke: 'var(--w-halo)' }" stroke-width="3" stroke-dasharray="10 8" opacity="0.75"
    />
    <!-- 星星（2阶+） -->
    <text v-if="stage >= 2" class="yg-char__star yg-char__deco" x="170" y="30" font-size="16" :style="{ fill: 'var(--w3-s2)' }">✦</text>
    <text v-if="stage >= 2" class="yg-char__star yg-char__star--2b yg-char__deco" x="12" y="112" font-size="12" :style="{ fill: 'var(--w2-a)' }">✦</text>
    <text v-if="stage >= 3" class="yg-char__star yg-char__star--3 yg-char__deco" x="122" y="16" font-size="14" :style="{ fill: 'var(--w3-s1)' }">✦</text>
    <!-- 3阶特效环：彩纸屑流环绕（风起纸屑） -->
    <g v-if="stage >= 3" class="yg-char__fx yg-char__deco">
      <template v-for="a in [0, 40, 80, 120, 160, 200, 240, 280, 320]" :key="a">
        <rect :x="92" :y="10" width="7" height="4.4" rx="1" fill="#f2b64c" opacity="0.75" :transform="`rotate(${a} 95 85) rotate(24 95 12)`" />
        <rect v-if="a % 80 === 0" :x="92" :y="10" width="7" height="4.4" rx="1" fill="#3cb371" opacity="0.6" :transform="`rotate(${a + 20} 95 85) rotate(-18 95 12)`" />
      </template>
    </g>
    <!-- 发音音符 -->
    <text v-if="speaking" class="yg-char__note yg-char__deco" x="150" y="34" font-size="20" :style="{ fill: 'var(--w-note)' }">♪</text>
    <text v-if="speaking" class="yg-char__note yg-char__note--2 yg-char__deco" x="18" y="38" font-size="15" :style="{ fill: 'var(--w-note)' }">♫</text>
    <!-- 发音主题母题粒子（§十.2） -->
    <path v-if="speaking" class="yg-wm yg-wm--moon" d="M0 5 Q6 -5 14 -1 Q8 7 0 5 Z" transform="translate(180,52)" />
    <path v-if="speaking" class="yg-wm yg-wm--castle" d="M4 0 a4 4 0 1 1 -8 0 a4 4 0 1 1 8 0 M0 -6 v-2 M0 6 v2 M-6 0 h-2 M6 0 h2 M4.2 -4.2 l1.4 -1.4 M-4.2 4.2 l-1.4 1.4 M4.2 4.2 l1.4 1.4 M-4.2 -4.2 l-1.4 -1.4" transform="translate(184,54)" />
    <path v-if="speaking" class="yg-wm yg-wm--wind" d="M-8 2 Q-3 -4 2 0 T12 -2 M-6 6 Q0 2 6 5" transform="translate(182,54)" />
    <path v-if="speaking" class="yg-wm yg-wm--name" d="M-6 0 Q0 6 6 0 Q0 -6 -6 0 Z M-2 -2 L2 2" transform="translate(184,54)" />
    <path v-if="speaking" class="yg-wm yg-wm--dream" d="M-6 1 Q-6 -5 0 -5 Q6 -5 6 1 Q6 6 0 6 Q-6 6 -6 1 Z M0 -5 v11" transform="translate(184,54)" />
    <path v-if="speaking" class="yg-wm yg-wm--spider" d="M0 -8 L2 -2 L8 0 L2 2 L0 8 L-2 2 L-8 0 L-2 -2 Z" transform="translate(184,54)" />
    <path v-if="speaking" class="yg-wm yg-wm--fish" d="M0 -6 Q5 -2 4 3 Q2 7 0 6 Q-2 7 -4 3 Q-5 -2 0 -6 Z" transform="translate(184,54)" />
  </svg>
</template>

<style scoped>
.yg-wind__deco {
  pointer-events: none;
}
/* idle：纸飞机上下漂浮 + 轻微俯仰（乘风） */
.yg-wind__glider {
  transform-box: fill-box;
  transform-origin: center;
  animation: yg-wind-glide 4.6s ease-in-out infinite;
}
@keyframes yg-wind-glide {
  0%, 100% { transform: translateY(0) rotate(-1.6deg); }
  50% { transform: translateY(-5px) rotate(2.2deg); }
}
/* 尾迹流动（dash 相位滑动） */
.yg-wind__trail path {
  animation: yg-wind-stream 2.8s linear infinite;
}
@keyframes yg-wind-stream {
  to { stroke-dashoffset: -38; }
}
@media (prefers-reduced-motion: reduce) {
  .yg-wind__glider, .yg-wind__trail path { animation: none; }
}
</style>
