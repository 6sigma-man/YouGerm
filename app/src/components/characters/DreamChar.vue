<script setup lang="ts">
// 灵犬但丁（dream 荒野猎人,theme_role §3.4）：深蓝灰卧犬+万寿菊橘项圈+发光眼,大立耳；自绘简化线稿。
// 发音契约：胸口(core)脉动 + 吻部前(out ≈45,85)光屑跳动 + ♪♫ 上浮（.yg-char__* 全局类）。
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
// §3.6：0-1 阶深蓝灰卧犬 → 2-3 阶星辉银犬（高级配色）
const C = computed(() =>
  advanced.value
    ? { fur: "#5a6b83", furDark: "#41506a", collar: "#f28c28", ink: "#27313f", eye: "#ffd27a", muzzle: "#c4cedb" }
    : { fur: "#3d4a5c", furDark: "#2d3846", collar: "#f28c28", ink: "#1f2733", eye: "#ffcf6e", muzzle: "#aeb9c8" },
);
const winterScarf = hasWinterScarf();
</script>

<template>
  <svg viewBox="0 0 210 150">
    <!-- 尾（延伸至 x≈198, idle 轻摇） -->
    <g class="yg-dream__tail">
      <path d="M158 96 Q182 88 196 62" fill="none" :style="{ stroke: C.furDark }" stroke-width="10" stroke-linecap="round" />
      <path d="M190 68 Q196 58 198 50" fill="none" :style="{ stroke: C.muzzle }" stroke-width="6" stroke-linecap="round" opacity="0.8" />
    </g>
    <!-- 卧姿身体（≈cx100 cy95） -->
    <g class="yg-dream__body">
      <path d="M48 118 Q42 82 78 68 Q112 56 146 74 Q166 88 160 112 Q158 124 142 124 L60 124 Q48 124 48 118 Z" :style="{ fill: C.fur, stroke: C.ink }" stroke-width="3" stroke-linejoin="round" />
      <!-- 前爪（伏） -->
      <path d="M56 118 q-12 2 -18 6 M64 120 q-10 4 -14 8" fill="none" :style="{ stroke: C.ink }" stroke-width="2.6" stroke-linecap="round" />
      <!-- 身侧斑纹 -->
      <path d="M120 78 q14 6 20 18" fill="none" :style="{ stroke: C.furDark }" stroke-width="3" stroke-linecap="round" opacity="0.6" class="yg-char__deco" />
    </g>
    <!-- 大头 + 大立耳（耳 idle 抖动） -->
    <g class="yg-dream__head">
      <g class="yg-dream__ears yg-char__deco">
        <path d="M36 52 L28 18 L50 40 Z" :style="{ fill: C.furDark, stroke: C.ink }" stroke-width="2.8" stroke-linejoin="round" />
        <path d="M64 46 L74 14 L82 44 Z" :style="{ fill: C.furDark, stroke: C.ink }" stroke-width="2.8" stroke-linejoin="round" />
        <path d="M36 46 L32 28 L46 42 Z" :style="{ fill: C.muzzle }" opacity="0.5" />
      </g>
      <circle cx="55" cy="66" r="27" :style="{ fill: C.fur, stroke: C.ink }" stroke-width="3" />
      <!-- 吻部（向左 ≈20~45,85） -->
      <ellipse cx="30" cy="76" rx="15" ry="10" :style="{ fill: C.muzzle, stroke: C.ink }" stroke-width="2.6" />
      <circle cx="22" cy="72" r="3.4" :style="{ fill: C.ink }" />
      <path d="M26 82 q6 4 12 1" fill="none" :style="{ stroke: C.ink }" stroke-width="2.2" stroke-linecap="round" />
      <!-- 发光眼 -->
      <ellipse class="yg-char__deco" cx="52" cy="60" rx="5.4" ry="6" :style="{ fill: C.eye }" />
      <ellipse class="yg-char__deco" cx="68" cy="60" rx="4.4" ry="5.2" :style="{ fill: C.eye }" />
      <circle class="yg-char__deco" cx="53" cy="58.6" r="1.7" fill="#fff" />
    </g>
    <!-- 万寿菊橘项圈（光点） -->
    <g class="yg-char__deco">
      <path d="M40 86 Q60 98 84 90" fill="none" :style="{ stroke: C.collar }" stroke-width="6" stroke-linecap="round" />
      <circle cx="62" cy="96" r="4" fill="#ffc064" :style="{ stroke: C.ink }" stroke-width="1.6" />
      <circle cx="46" cy="90" r="2.2" fill="#ffc064" opacity="0.85" />
      <circle cx="78" cy="92" r="2.2" fill="#ffc064" opacity="0.85" />
    </g>
    <!-- 出口（吻部前光屑,≈45,85）：发音/吐泡时跳动 -->
    <g class="yg-char__deco" :class="['yg-char__out', live ? 'yg-char__out--live' : '']">
      <circle cx="16" cy="62" r="3" :style="{ fill: C.eye }" opacity="0.85" />
      <circle cx="10" cy="50" r="2.2" :style="{ fill: C.collar }" opacity="0.6" />
      <circle cx="18" cy="40" r="1.6" :style="{ fill: C.eye }" opacity="0.45" />
    </g>
    <!-- 胸口（发声腹区）：发音 0.6s 脉动 -->
    <ellipse
      :class="['yg-char__core', speaking ? 'yg-char__core--speaking' : '']"
      cx="90" cy="106" rx="52" ry="20"
      :style="{ fill: C.muzzle }" fill-opacity="0.3" :stroke="C.ink" stroke-width="1.8" stroke-dasharray="4 4" opacity="0.9"
    />
    <!-- 冬季围巾：万寿菊橘 -->
    <g v-if="winterScarf" class="yg-char__deco">
      <path d="M38 84 Q60 96 86 88 L84 96 Q58 102 36 92 Z" fill="#f28c28" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
      <path d="M74 92 L80 110 L70 108 L68 94 Z" fill="#f28c28" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
    </g>
    <!-- 光环（1阶+） -->
    <ellipse
      v-if="stage >= 1"
      class="yg-char__halo yg-char__deco"
      cx="54" cy="58" rx="46" ry="42"
      fill="none" :style="{ stroke: 'var(--w-halo)' }" stroke-width="3" stroke-dasharray="10 8" opacity="0.75"
    />
    <!-- 星星（2阶+） -->
    <text v-if="stage >= 2" class="yg-char__star yg-char__deco" x="170" y="30" font-size="16" :style="{ fill: 'var(--w3-s2)' }">✦</text>
    <text v-if="stage >= 2" class="yg-char__star yg-char__star--2b yg-char__deco" x="12" y="112" font-size="12" :style="{ fill: 'var(--w2-a)' }">✦</text>
    <text v-if="stage >= 3" class="yg-char__star yg-char__star--3 yg-char__deco" x="120" y="14" font-size="14" :style="{ fill: 'var(--w3-s1)' }">✦</text>
    <!-- 3阶特效环：万寿菊花瓣环绕（梦之花瓣） -->
    <g v-if="stage >= 3" class="yg-char__fx yg-char__deco">
      <ellipse v-for="a in [0, 45, 90, 135, 180, 225, 270, 315]" :key="a" cx="95" cy="14" rx="6" ry="3.4" fill="#f2a65a" opacity="0.75" :transform="`rotate(${a} 95 85)`" />
    </g>
    <!-- 发音音符 -->
    <text v-if="speaking" class="yg-char__note yg-char__deco" x="150" y="34" font-size="20" :style="{ fill: 'var(--w-note)' }">♪</text>
    <text v-if="speaking" class="yg-char__note yg-char__note--2 yg-char__deco" x="18" y="30" font-size="15" :style="{ fill: 'var(--w-note)' }">♫</text>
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
/* idle：卧犬呼吸起伏 + 耳朵轻抖 + 尾慢摇 */
.yg-dream__body {
  transform-box: fill-box;
  transform-origin: center bottom;
  animation: yg-dream-breathe 3.6s ease-in-out infinite;
}
@keyframes yg-dream-breathe {
  0%, 100% { transform: scaleY(1); }
  50% { transform: scaleY(1.025); }
}
.yg-dream__head {
  animation: yg-dream-nod 5.2s ease-in-out infinite;
}
@keyframes yg-dream-nod {
  0%, 100% { transform: translateY(0); }
  50% { transform: translateY(-2.5px); }
}
.yg-dream__ears {
  transform-box: fill-box;
  transform-origin: center bottom;
  animation: yg-dream-ear 4.4s ease-in-out infinite;
}
@keyframes yg-dream-ear {
  0%, 86%, 100% { transform: rotate(0deg); }
  90% { transform: rotate(-4deg); }
  94% { transform: rotate(3deg); }
}
.yg-dream__tail {
  transform-box: fill-box;
  transform-origin: left bottom;
  animation: yg-dream-wag 2.6s ease-in-out infinite;
}
@keyframes yg-dream-wag {
  0%, 100% { transform: rotate(-5deg); }
  50% { transform: rotate(6deg); }
}
@media (prefers-reduced-motion: reduce) {
  .yg-dream__body, .yg-dream__head, .yg-dream__ears, .yg-dream__tail { animation: none; }
}
</style>
