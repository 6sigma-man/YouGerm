<script setup lang="ts">
// 铁皮城堡兽（castle 铁皮齿轮魂,theme_role §3.4）：铁皮身+黄铜烟囱+青绿窗,矮宽屋形带小短腿；自绘简化线稿。
// 发音契约：正面墙板(core)脉动 + 烟囱顶(out ≈100,30)蒸汽白烟跳动 + ♪♫ 上浮（.yg-char__* 全局类）。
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
// §3.6：0-1 阶铁皮黄铜 → 2-3 阶锈金高级配色
const C = computed(() =>
  advanced.value
    ? { iron: "#9a7b3f", brass: "#e0b34a", win: "#7fbfa8", ink: "#4f3a14", roof: "#6b5320" }
    : { iron: "#8b7355", brass: "#c9a227", win: "#5f9ea0", ink: "#5c4a32", roof: "#6e5a42" },
);
const winterScarf = hasWinterScarf();
</script>

<template>
  <svg viewBox="0 0 210 150">
    <!-- 侧塔（延伸至 x≈198,带小旗） -->
    <g class="yg-castle__deco">
      <rect x="150" y="52" width="34" height="62" rx="6" :style="{ fill: C.iron, stroke: C.ink }" stroke-width="3" />
      <path d="M150 52 h34" :style="{ stroke: C.ink }" stroke-width="3" />
      <path d="M152 52 l4 -8 4 8 4 -8 4 8 4 -8 4 8 4 -8 4 8" fill="none" :style="{ stroke: C.ink }" stroke-width="2.4" stroke-linejoin="round" />
      <circle cx="167" cy="72" r="5" fill="none" :style="{ stroke: C.win, fill: 'none' }" stroke-width="2.6" />
      <!-- 塔顶小旗（idle 轻摆） -->
      <g class="yg-castle__flag">
        <path d="M167 36 v14" :style="{ stroke: C.ink }" stroke-width="2.4" stroke-linecap="round" />
        <path d="M167 36 L182 40 L167 45 Z" :style="{ fill: C.brass, stroke: C.ink }" stroke-width="1.8" stroke-linejoin="round" />
      </g>
    </g>
    <!-- 主体屋（≈cx95 cy90,坡顶雉堞） -->
    <g class="yg-castle__house">
      <path d="M24 64 L95 34 L166 64 Z" :style="{ fill: C.roof, stroke: C.ink }" stroke-width="3" stroke-linejoin="round" />
      <rect x="30" y="62" width="130" height="68" rx="10" :style="{ fill: C.iron, stroke: C.ink }" stroke-width="3" />
      <!-- 铆钉拼缝 -->
      <path d="M30 84 h130 M30 106 h130 M72 62 v68 M118 62 v68" fill="none" :style="{ stroke: C.ink }" stroke-width="1.5" opacity="0.3" class="yg-castle__deco" />
      <circle v-for="[x, y] in [[40, 70], [150, 70], [40, 120], [150, 120]]" :key="`${x}-${y}`" :cx="x" :cy="y" r="2" :style="{ fill: C.brass }" class="yg-castle__deco" opacity="0.8" />
      <!-- 木门（拱形） -->
      <path d="M84 130 v-24 a11 11 0 0 1 22 0 v24 Z" :style="{ fill: C.roof, stroke: C.ink }" stroke-width="2.6" />
    </g>
    <!-- 青绿圆窗×2（发光） -->
    <g class="yg-castle__deco">
      <circle cx="54" cy="82" r="7.5" :style="{ fill: C.win, stroke: C.ink }" stroke-width="2.2" />
      <path d="M54 74.5 v15 M46.5 82 h15" :style="{ stroke: C.ink }" stroke-width="1.6" />
      <circle cx="136" cy="82" r="7.5" :style="{ fill: C.win, stroke: C.ink }" stroke-width="2.2" />
      <path d="M136 74.5 v15 M128.5 82 h15" :style="{ stroke: C.ink }" stroke-width="1.6" />
    </g>
    <!-- 小短腿 -->
    <g class="yg-castle__deco">
      <rect x="44" y="128" width="14" height="14" rx="5" :style="{ fill: C.iron, stroke: C.ink }" stroke-width="2.6" />
      <rect x="132" y="128" width="14" height="14" rx="5" :style="{ fill: C.iron, stroke: C.ink }" stroke-width="2.6" />
    </g>
    <!-- 黄铜烟囱 + 出口（蒸汽白烟,发音/吐泡时跳动；idle 常冒细汽） -->
    <rect x="96" y="26" width="14" height="22" rx="3" :style="{ fill: C.brass, stroke: C.ink }" stroke-width="2.6" />
    <g class="yg-char__deco" :class="['yg-char__out', live ? 'yg-char__out--live' : '']">
      <g class="yg-castle__steam">
        <circle cx="101" cy="18" r="4.5" fill="#fff" :style="{ stroke: C.ink }" stroke-width="1.4" opacity="0.85" />
        <circle cx="109" cy="10" r="3.4" fill="#fff" :style="{ stroke: C.ink }" stroke-width="1.2" opacity="0.6" />
        <circle cx="99" cy="4" r="2.4" fill="#fff" opacity="0.45" />
      </g>
    </g>
    <!-- 冬季围巾：黄铜（绕屋颈） -->
    <g v-if="winterScarf" class="yg-char__deco">
      <path d="M34 60 Q60 72 92 66 L90 74 Q58 80 32 68 Z" fill="#c9a227" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
      <path d="M78 70 L84 88 L74 86 L72 72 Z" fill="#c9a227" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
    </g>
    <!-- 正面墙板（发声腹区）：发音 0.6s 脉动 -->
    <ellipse
      :class="['yg-char__core', speaking ? 'yg-char__core--speaking' : '']"
      cx="95" cy="104" rx="54" ry="22"
      :style="{ fill: C.brass }" fill-opacity="0.22"
      :stroke="C.ink" stroke-width="1.8" stroke-dasharray="4 4" opacity="0.9"
    />
    <!-- 光环（1阶+） -->
    <ellipse
      v-if="stage >= 1"
      class="yg-char__halo yg-char__deco"
      cx="60" cy="56" rx="46" ry="42"
      fill="none" :style="{ stroke: 'var(--w-halo)' }" stroke-width="3" stroke-dasharray="10 8" opacity="0.75"
    />
    <!-- 眼（门两侧,铁皮兽的灵慧） -->
    <circle class="yg-char__deco" cx="92" cy="98" r="3" :style="{ fill: C.ink }" />
    <circle class="yg-char__deco" cx="99" cy="98" r="3" :style="{ fill: C.ink }" />
    <!-- 星星（2阶+） -->
    <text v-if="stage >= 2" class="yg-char__star yg-char__deco" x="168" y="26" font-size="16" :style="{ fill: 'var(--w3-s2)' }">✦</text>
    <text v-if="stage >= 2" class="yg-char__star yg-char__star--2b yg-char__deco" x="12" y="100" font-size="12" :style="{ fill: 'var(--w2-a)' }">✦</text>
    <text v-if="stage >= 3" class="yg-char__star yg-char__star--3 yg-char__deco" x="120" y="14" font-size="14" :style="{ fill: 'var(--w3-s1)' }">✦</text>
    <!-- 3阶特效环：黄铜光点环绕（蒸汽朋克） -->
    <g v-if="stage >= 3" class="yg-char__fx yg-char__deco">
      <circle v-for="a in [0, 45, 90, 135, 180, 225, 270, 315]" :key="a" cx="95" cy="13" r="3.4" fill="#e0b34a" opacity="0.8" :transform="`rotate(${a} 95 85)`" />
    </g>
    <!-- 发音音符 -->
    <text v-if="speaking" class="yg-char__note yg-char__deco" x="150" y="30" font-size="20" :style="{ fill: 'var(--w-note)' }">♪</text>
    <text v-if="speaking" class="yg-char__note yg-char__note--2 yg-char__deco" x="16" y="40" font-size="15" :style="{ fill: 'var(--w-note)' }">♫</text>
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
.yg-castle__deco {
  pointer-events: none;
}
/* idle：屋身轻晃 + 烟囱冒汽 + 小旗轻摆 */
.yg-castle__house {
  animation: yg-castle-sway 3.4s ease-in-out infinite;
}
@keyframes yg-castle-sway {
  0%, 100% { transform: translateY(0); }
  50% { transform: translateY(-2px); }
}
.yg-castle__steam {
  transform-box: fill-box;
  transform-origin: center bottom;
  animation: yg-castle-puff 3s ease-in-out infinite;
}
@keyframes yg-castle-puff {
  0%, 100% { transform: translateY(0) scale(0.85); opacity: 0.55; }
  50% { transform: translateY(-3px) scale(1); opacity: 1; }
}
.yg-castle__flag {
  transform-box: fill-box;
  transform-origin: left center;
  animation: yg-castle-flag 2.6s ease-in-out infinite;
}
@keyframes yg-castle-flag {
  0%, 100% { transform: rotate(-4deg); }
  50% { transform: rotate(5deg); }
}
@media (prefers-reduced-motion: reduce) {
  .yg-castle__house, .yg-castle__steam, .yg-castle__flag { animation: none; }
}
</style>
