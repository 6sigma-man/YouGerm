<script setup lang="ts">
// 结绳彗星灵（name 你的名字,theme_role §3.4）：中心微光核+暖橙/深紫双色绳结环绕+彗尾划过右上；自绘简化线稿。
// 发音契约：光核(core)脉动 + 彗尾(out 覆盖出口 95,85 至尾梢)星尘跳动 + ♪♫ 上浮（.yg-char__* 全局类）。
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
// §3.6：0-1 阶暖橙深紫 → 2-3 阶流金星绳（高级配色）
const C = computed(() =>
  advanced.value
    ? { ropeA: "#ffb347", ropeB: "#8d6ac2", core: "#ffe9b8", ink: "#3d2b5e", glow: "#f7d488" }
    : { ropeA: "#ff8c42", ropeB: "#6a4c93", core: "#ffd9a0", ink: "#4a3566", glow: "#ffbf7a" },
);
const winterScarf = hasWinterScarf();
</script>

<template>
  <svg viewBox="0 0 210 150">
    <!-- 彗尾（自核心向右上 x≈198 拖出,越远越淡） -->
    <g class="yg-char__deco yg-name__tail">
      <path d="M118 72 Q158 48 197 34" fill="none" :style="{ stroke: C.glow }" stroke-width="7" stroke-linecap="round" opacity="0.5" />
      <path d="M112 84 Q154 66 198 58" fill="none" :style="{ stroke: C.ropeA }" stroke-width="3.4" stroke-linecap="round" opacity="0.55" />
      <path d="M114 64 Q150 40 184 24" fill="none" :style="{ stroke: C.ropeB }" stroke-width="2.2" stroke-linecap="round" opacity="0.4" />
    </g>
    <!-- 出口（彗尾星尘串,沿尾方向覆盖出口 95,85→尾梢）：发音/吐泡时跳动 -->
    <g class="yg-char__deco" :class="['yg-char__out', live ? 'yg-char__out--live' : '']">
      <circle cx="128" cy="64" r="3.4" :style="{ fill: C.core }" opacity="0.9" />
      <circle cx="148" cy="52" r="2.6" :style="{ fill: C.ropeA }" opacity="0.7" />
      <circle cx="166" cy="44" r="2" :style="{ fill: C.core }" opacity="0.55" />
      <circle cx="182" cy="36" r="1.5" :style="{ fill: C.ropeA }" opacity="0.4" />
    </g>
    <!-- 双色绳结环（idle：dash 流动,如命运绳编织） -->
    <ellipse
      class="yg-name__rope yg-char__deco"
      cx="95" cy="85" rx="56" ry="42"
      fill="none" :style="{ stroke: C.ropeA }" stroke-width="6.5" stroke-linecap="round" stroke-dasharray="26 12"
      transform="rotate(-16 95 85)"
    />
    <ellipse
      class="yg-name__rope yg-name__rope--b yg-char__deco"
      cx="95" cy="85" rx="56" ry="42"
      fill="none" :style="{ stroke: C.ropeB }" stroke-width="5" stroke-linecap="round" stroke-dasharray="16 22"
      transform="rotate(24 95 85)"
    />
    <!-- 结扣两枚（绳之交点） -->
    <g class="yg-char__deco">
      <path d="M44 66 q6 -8 12 0 q-6 8 -12 0 Z" :style="{ fill: C.ropeB, stroke: C.ink }" stroke-width="2" />
      <path d="M138 106 q6 -8 12 0 q-6 8 -12 0 Z" :style="{ fill: C.ropeA, stroke: C.ink }" stroke-width="2" />
    </g>
    <!-- 中心微光核（发声腹区）：发音 0.6s 脉动 -->
    <g :class="['yg-char__core', speaking ? 'yg-char__core--speaking' : '']">
      <circle cx="95" cy="85" r="30" :style="{ fill: C.glow }" opacity="0.35" class="yg-name__haloed" />
      <circle cx="95" cy="85" r="22" :style="{ fill: C.core, stroke: C.ink }" stroke-width="2.8" />
      <circle cx="95" cy="85" r="12" fill="#fff" opacity="0.85" />
    </g>
    <!-- 眼（光核上的闭目弯线,星灵的安静） -->
    <path class="yg-char__deco" d="M84 82 q4 4 8 0 M99 82 q4 4 8 0" fill="none" :style="{ stroke: C.ink }" stroke-width="2.4" stroke-linecap="round" />
    <path class="yg-char__deco" d="M91 93 q4 3 8 0" fill="none" :style="{ stroke: C.ink }" stroke-width="2" stroke-linecap="round" />
    <!-- 冬季围巾：暖橙（绕核） -->
    <g v-if="winterScarf" class="yg-char__deco">
      <path d="M72 102 Q95 114 118 102 L116 110 Q95 120 74 110 Z" fill="#ff8c42" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
      <path d="M108 106 L114 124 L104 122 L102 108 Z" fill="#ff8c42" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
    </g>
    <!-- 光环（1阶+） -->
    <ellipse
      v-if="stage >= 1"
      class="yg-char__halo yg-char__deco"
      cx="95" cy="85" rx="66" ry="54"
      fill="none" :style="{ stroke: 'var(--w-halo)' }" stroke-width="3" stroke-dasharray="10 8" opacity="0.75"
    />
    <!-- 星星（2阶+） -->
    <text v-if="stage >= 2" class="yg-char__star yg-char__deco" x="170" y="26" font-size="16" :style="{ fill: 'var(--w3-s2)' }">✦</text>
    <text v-if="stage >= 2" class="yg-char__star yg-char__star--2b yg-char__deco" x="14" y="104" font-size="12" :style="{ fill: 'var(--w2-a)' }">✦</text>
    <text v-if="stage >= 3" class="yg-char__star yg-char__star--3 yg-char__deco" x="118" y="14" font-size="14" :style="{ fill: 'var(--w3-s1)' }">✦</text>
    <!-- 3阶特效环：彗星划痕环绕（流星划过） -->
    <g v-if="stage >= 3" class="yg-char__fx yg-char__deco">
      <path v-for="a in [0, 51, 103, 154, 205, 257, 308]" :key="a" d="M88 12 h16 l-3 3 h-14 Z" :style="{ fill: C.glow }" opacity="0.7" :transform="`rotate(${a} 95 85)`" />
    </g>
    <!-- 发音音符 -->
    <text v-if="speaking" class="yg-char__note yg-char__deco" x="150" y="98" font-size="20" :style="{ fill: 'var(--w-note)' }">♪</text>
    <text v-if="speaking" class="yg-char__note yg-char__note--2 yg-char__deco" x="22" y="52" font-size="15" :style="{ fill: 'var(--w-note)' }">♫</text>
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
/* idle：双色绳 dash 反向流动（编织感）+ 彗尾轻曳 */
.yg-name__rope {
  animation: yg-name-weave 9s linear infinite;
}
.yg-name__rope--b {
  animation-direction: reverse;
  animation-duration: 12s;
}
@keyframes yg-name-weave {
  to { stroke-dashoffset: -114; }
}
.yg-name__tail {
  transform-box: fill-box;
  transform-origin: left bottom;
  animation: yg-name-swish 6s ease-in-out infinite;
}
@keyframes yg-name-swish {
  0%, 100% { transform: rotate(-1.4deg); }
  50% { transform: rotate(1.4deg); }
}
@media (prefers-reduced-motion: reduce) {
  .yg-name__rope, .yg-name__tail { animation: none; }
}
</style>
