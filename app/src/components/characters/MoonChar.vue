<script setup lang="ts">
// 机关玄鸟（moon 秦时明月,theme_role §3.4）：青灰铜身+暗金纹,齿轮关节机关鸟；自绘简化线稿。
// 发音契约：胸腔机关(core)脉动 + 喙部(out)开合暗金灵光跳动 + ♪♫ 上浮（.yg-char__* 全局类）。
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
// §3.6：0-1 阶青铜玄鸟 → 2-3 阶鎏金玄鸟（暗金高级配色）
const C = computed(() =>
  advanced.value
    ? { body: "#8a6d1f", trim: "#e6c060", ink: "#4a3a10", belly: "#f0e2b6", eye: "#2f3a44" }
    : { body: "#4a5a6a", trim: "#b8860b", ink: "#2f3a44", belly: "#c4cdd4", eye: "#1c1c1c" },
);
const winterScarf = hasWinterScarf();
</script>

<template>
  <svg viewBox="0 0 210 150">
    <!-- 尾羽三片（延伸至 x≈198） -->
    <g class="yg-moon__tail">
      <path d="M158 80 Q182 62 198 52 M160 88 Q186 78 198 76 M158 96 Q182 100 196 106" fill="none" :style="{ stroke: C.ink }" stroke-width="3" stroke-linecap="round" />
      <path d="M160 74 Q180 60 194 50 L198 58 Q182 68 166 80 Z" :style="{ fill: C.body, stroke: C.ink }" stroke-width="2" opacity="0.9" />
    </g>
    <!-- 翅 + 肩齿轮（idle：翅微张合、齿轮缓转） -->
    <g class="yg-moon__wing">
      <path d="M92 70 Q136 52 160 76 Q132 96 92 88 Z" :style="{ fill: C.body, stroke: C.ink }" stroke-width="3" stroke-linejoin="round" fill-opacity="0.92" />
      <path d="M104 78 Q128 68 148 78" fill="none" :style="{ stroke: C.trim }" stroke-width="2" opacity="0.8" />
    </g>
    <g transform="translate(128,70)" class="yg-char__deco">
      <g class="yg-moon__gear">
        <circle r="10.5" :style="{ fill: C.trim, stroke: C.ink }" stroke-width="2.2" fill-opacity="0.9" />
        <path d="M0 -13 v-3 M0 13 v3 M-13 0 h-3 M13 0 h3 M9.2 -9.2 l2.1 -2.1 M-9.2 9.2 l-2.1 2.1 M9.2 9.2 l2.1 2.1 M-9.2 -9.2 l-2.1 -2.1" :style="{ stroke: C.ink }" stroke-width="2.6" stroke-linecap="round" />
        <circle r="3.4" :style="{ fill: C.ink }" />
      </g>
    </g>
    <!-- 身体（≈cx95 cy85 rx70 ry46）+ 头 -->
    <g class="yg-moon__body">
      <ellipse cx="95" cy="86" rx="70" ry="45" :style="{ fill: C.body, stroke: C.ink }" stroke-width="3" />
      <circle cx="50" cy="58" r="24" :style="{ fill: C.body, stroke: C.ink }" stroke-width="3" />
      <!-- 头铜纹 -->
      <path d="M38 46 Q50 38 62 46" fill="none" :style="{ stroke: C.trim }" stroke-width="2.4" stroke-linecap="round" />
    </g>
    <!-- 喙（出口 ≈35,75 前）：开合 + 暗金灵光 -->
    <path d="M28 56 L10 62 L28 66 Z" :style="{ fill: C.trim, stroke: C.ink }" stroke-width="2.4" stroke-linejoin="round" />
    <g class="yg-char__deco" :class="['yg-char__out', live ? 'yg-char__out--live' : '']">
      <circle cx="16" cy="48" r="3" :style="{ fill: C.trim }" opacity="0.9" />
      <circle cx="9" cy="38" r="2.2" :style="{ fill: C.trim }" opacity="0.6" />
      <path d="M26 68 L12 72 L26 74 Z" :style="{ fill: C.body, stroke: C.ink }" stroke-width="2" class="yg-moon__jaw" />
    </g>
    <!-- 眼 -->
    <circle class="yg-char__deco" cx="46" cy="54" r="4.2" :style="{ fill: C.eye }" />
    <circle class="yg-char__deco" cx="47.4" cy="52.6" r="1.4" fill="#fff" />
    <!-- 胸腔机关（发声腹区）：发音 0.6s 脉动 -->
    <g :class="['yg-char__core', speaking ? 'yg-char__core--speaking' : '']">
      <ellipse cx="90" cy="104" rx="50" ry="21" :style="{ fill: C.belly, stroke: C.ink }" stroke-width="2.4" />
      <path d="M70 100 q8 6 0 12 M90 98 q8 7 0 14 M110 100 q8 6 0 12" fill="none" :style="{ stroke: C.trim }" stroke-width="1.8" opacity="0.55" stroke-linecap="round" />
    </g>
    <!-- 冬季围巾：暗金 -->
    <g v-if="winterScarf" class="yg-char__deco">
      <path d="M34 72 Q54 84 78 78 L76 86 Q52 90 32 78 Z" fill="#b8860b" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
      <path d="M66 82 L72 100 L62 98 L60 84 Z" fill="#b8860b" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
    </g>
    <!-- 光环（1阶+） -->
    <ellipse
      v-if="stage >= 1"
      class="yg-char__halo yg-char__deco"
      cx="50" cy="56" rx="46" ry="42"
      fill="none" :style="{ stroke: 'var(--w-halo)' }" stroke-width="3" stroke-dasharray="10 8" opacity="0.75"
    />
    <!-- 星星（2阶+） -->
    <text v-if="stage >= 2" class="yg-char__star yg-char__deco" x="168" y="30" font-size="16" :style="{ fill: 'var(--w3-s2)' }">✦</text>
    <text v-if="stage >= 2" class="yg-char__star yg-char__star--2b yg-char__deco" x="14" y="94" font-size="12" :style="{ fill: 'var(--w2-a)' }">✦</text>
    <text v-if="stage >= 3" class="yg-char__star yg-char__star--3 yg-char__deco" x="120" y="16" font-size="14" :style="{ fill: 'var(--w3-s1)' }">✦</text>
    <!-- 3阶特效环：剑气细线环（鎏金玄鸟） -->
    <g v-if="stage >= 3" class="yg-char__fx yg-char__deco">
      <path v-for="a in [0, 45, 90, 135, 180, 225, 270, 315]" :key="a" d="M95 12 q4 5 0 10" fill="none" stroke="#e6d5a8" stroke-width="2.4" stroke-linecap="round" opacity="0.75" :transform="`rotate(${a} 95 85)`" />
    </g>
    <!-- 发音音符 -->
    <text v-if="speaking" class="yg-char__note yg-char__deco" x="150" y="36" font-size="20" :style="{ fill: 'var(--w-note)' }">♪</text>
    <text v-if="speaking" class="yg-char__note yg-char__note--2 yg-char__deco" x="20" y="42" font-size="15" :style="{ fill: 'var(--w-note)' }">♫</text>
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
/* idle：齿轮缓转 + 翅膀微张合 + 尾羽轻摆 */
.yg-moon__gear {
  transform-box: fill-box;
  transform-origin: center;
  animation: yg-moon-spin 12s linear infinite;
}
@keyframes yg-moon-spin {
  to { transform: rotate(360deg); }
}
.yg-moon__wing {
  transform-box: fill-box;
  transform-origin: left center;
  animation: yg-moon-flap 5s ease-in-out infinite;
}
@keyframes yg-moon-flap {
  0%, 100% { transform: rotate(-2.5deg); }
  50% { transform: rotate(3deg); }
}
.yg-moon__tail {
  transform-box: fill-box;
  transform-origin: left center;
  animation: yg-moon-tail 6s ease-in-out infinite;
}
@keyframes yg-moon-tail {
  0%, 100% { transform: rotate(-1.8deg); }
  50% { transform: rotate(1.8deg); }
}
@media (prefers-reduced-motion: reduce) {
  .yg-moon__gear, .yg-moon__wing, .yg-moon__tail { animation: none; }
}
</style>
