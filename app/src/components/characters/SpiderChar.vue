<script setup lang="ts">
// Q版蜘蛛侠（spider 平行宇宙,theme_role §3.4）：蹲伏姿态,大面积蓝主色+红色面罩（蓝平衡红）+黑网纹+白目罩。
// 撞色铁律：面罩红近 der 红,以大面积蓝身/深蓝描边平衡,红色仅占面罩小块。
// 发音契约：胸口蛛徽(core)脉动 + 手腕(out ≈40,80)蛛丝甩出跳动 + ♪♫ 上浮（.yg-char__* 全局类）。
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
// §3.6：0-1 阶经典蓝红 → 2-3 阶夜金战衣（高级配色,红→赭红降饱和）
const C = computed(() =>
  advanced.value
    ? { suit: "#1e2a4f", suitHi: "#31446f", mask: "#a33a3a", web: "#0d1526", eye: "#f2e9d4", emblem: "#e0b34a" }
    : { suit: "#2b3a67", suitHi: "#3f5487", mask: "#e23636", web: "#141a2b", eye: "#f5f5f5", emblem: "#141a2b" },
);
const winterScarf = hasWinterScarf();
</script>

<template>
  <svg viewBox="0 0 210 150">
    <!-- 蛛丝吊线（自右上垂下,延伸至 x≈198;idle 微摆如荡丝） -->
    <g class="yg-spider__swing">
      <!-- 后腿（蹲伏,蹬地） -->
      <path d="M128 112 Q148 116 158 128 Q162 134 156 136 L140 132" :style="{ fill: C.suit, stroke: C.web }" stroke-width="3" stroke-linejoin="round" />
      <path d="M110 116 Q124 128 122 136 L106 136 Q104 126 100 118" :style="{ fill: C.suitHi, stroke: C.web }" stroke-width="3" stroke-linejoin="round" />
      <!-- 身体（蹲伏前倾） -->
      <g class="yg-spider__crouch">
        <ellipse cx="98" cy="98" rx="44" ry="30" :style="{ fill: C.suit, stroke: C.web }" stroke-width="3" />
        <!-- 腹侧网点 -->
        <circle class="yg-char__deco" cx="118" cy="104" r="2" :style="{ fill: C.web }" opacity="0.5" />
        <circle class="yg-char__deco" cx="126" cy="94" r="1.6" :style="{ fill: C.web }" opacity="0.4" />
        <circle class="yg-char__deco" cx="110" cy="114" r="1.6" :style="{ fill: C.web }" opacity="0.4" />
        <!-- 胸口蛛徽（发声腹区,头下胸腹可见区）：发音 0.6s 脉动 -->
        <g :class="['yg-char__core', speaking ? 'yg-char__core--speaking' : '']">
          <path d="M84 100 l-8 -10 m8 10 l0 -12 m0 12 l8 -10 m-8 10 l-12 6 m12 -6 l12 6 m-12 -6 l-6 12 m6 -12 l6 12" fill="none" :style="{ stroke: C.emblem }" stroke-width="2.4" stroke-linecap="round" />
          <ellipse cx="84" cy="102" rx="4.4" ry="6.4" :style="{ fill: C.emblem, stroke: C.web }" stroke-width="1.4" />
        </g>
        <!-- 支撑臂（按地） -->
        <path d="M66 104 Q54 116 48 130 Q46 136 54 136 L66 132" :style="{ fill: C.suitHi, stroke: C.web }" stroke-width="3" stroke-linejoin="round" />
        <!-- 抬腕（向左前,蛛丝出口 ≈40,80） -->
        <path d="M62 90 Q44 84 34 80" fill="none" :style="{ stroke: C.web }" stroke-width="9" stroke-linecap="round" />
        <path d="M62 90 Q44 84 34 80" fill="none" :style="{ stroke: C.suit }" stroke-width="6" stroke-linecap="round" />
        <circle cx="31" cy="79" r="6" :style="{ fill: C.suitHi, stroke: C.web }" stroke-width="2.6" />
      </g>
      <!-- 头（大,面罩+黑网纹+白目罩） -->
      <g class="yg-spider__head">
        <circle cx="96" cy="52" r="28" :style="{ fill: C.mask, stroke: C.web }" stroke-width="3" />
        <!-- 网纹（自头顶放射） -->
        <path class="yg-char__deco" d="M96 24 v56 M70 40 Q96 52 122 40 M68 56 Q96 66 124 56 M78 28 Q96 76 114 28" fill="none" :style="{ stroke: C.web }" stroke-width="1.5" opacity="0.55" />
        <!-- 白目罩（大眼,平行宇宙风） -->
        <path class="yg-char__deco" d="M76 46 Q84 38 94 44 Q92 54 82 54 Q75 52 76 46 Z" :style="{ fill: C.eye, stroke: C.web }" stroke-width="2.2" />
        <path class="yg-char__deco" d="M102 43 Q112 37 118 46 Q118 53 110 54 Q101 52 102 43 Z" :style="{ fill: C.eye, stroke: C.web }" stroke-width="2.2" />
      </g>
    </g>
    <!-- 出口（手腕蛛丝甩出,≈40,80）：发音/吐泡时跳动 -->
    <g class="yg-char__deco" :class="['yg-char__out', live ? 'yg-char__out--live' : '']">
      <path d="M28 76 Q16 66 8 52" fill="none" :style="{ stroke: C.eye }" stroke-width="2.2" stroke-linecap="round" opacity="0.9" />
      <path d="M28 80 Q14 78 4 70" fill="none" :style="{ stroke: C.eye }" stroke-width="1.6" stroke-linecap="round" opacity="0.6" />
      <path d="M26 72 Q20 58 22 44" fill="none" :style="{ stroke: C.eye }" stroke-width="1.6" stroke-linecap="round" opacity="0.5" />
    </g>
    <!-- 吊线（画布顶至头部,deco） -->
    <path class="yg-char__deco" d="M112 0 L102 26" :style="{ stroke: C.eye }" stroke-width="1.8" opacity="0.6" />
    <!-- 冬季围巾：靛蓝（绕颈） -->
    <g v-if="winterScarf" class="yg-char__deco">
      <path d="M76 74 Q96 84 118 76 L116 84 Q96 92 74 82 Z" fill="#2b3a67" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
      <path d="M106 80 L112 98 L102 96 L100 82 Z" fill="#2b3a67" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
    </g>
    <!-- 光环（1阶+） -->
    <ellipse
      v-if="stage >= 1"
      class="yg-char__halo yg-char__deco"
      cx="96" cy="50" rx="46" ry="42"
      fill="none" :style="{ stroke: 'var(--w-halo)' }" stroke-width="3" stroke-dasharray="10 8" opacity="0.75"
    />
    <!-- 星星（2阶+） -->
    <text v-if="stage >= 2" class="yg-char__star yg-char__deco" x="170" y="30" font-size="16" :style="{ fill: 'var(--w3-s2)' }">✦</text>
    <text v-if="stage >= 2" class="yg-char__star yg-char__star--2b yg-char__deco" x="12" y="106" font-size="12" :style="{ fill: 'var(--w2-a)' }">✦</text>
    <text v-if="stage >= 3" class="yg-char__star yg-char__star--3 yg-char__deco" x="126" y="14" font-size="14" :style="{ fill: 'var(--w3-s1)' }">✦</text>
    <!-- 3阶特效环：漫画网点环绕（平行宇宙波普） -->
    <g v-if="stage >= 3" class="yg-char__fx yg-char__deco">
      <circle v-for="a in [0, 40, 80, 120, 160, 200, 240, 280, 320]" :key="a" :cx="95" :cy="12" :r="a % 80 === 0 ? 3.6 : 2.2" :fill="a % 80 === 0 ? '#e0b34a' : '#e88ac4'" opacity="0.7" :transform="`rotate(${a} 95 85)`" />
    </g>
    <!-- 发音音符 -->
    <text v-if="speaking" class="yg-char__note yg-char__deco" x="152" y="40" font-size="20" :style="{ fill: 'var(--w-note)' }">♪</text>
    <text v-if="speaking" class="yg-char__note yg-char__note--2 yg-char__deco" x="20" y="34" font-size="15" :style="{ fill: 'var(--w-note)' }">♫</text>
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
/* idle：蹲伏呼吸起伏 + 整体如吊丝微摆 */
.yg-spider__crouch {
  transform-box: fill-box;
  transform-origin: center bottom;
  animation: yg-spider-breathe 3.2s ease-in-out infinite;
}
@keyframes yg-spider-breathe {
  0%, 100% { transform: scaleY(1); }
  50% { transform: scaleY(1.03); }
}
.yg-spider__head {
  animation: yg-spider-tilt 5.6s ease-in-out infinite;
}
@keyframes yg-spider-tilt {
  0%, 100% { transform: rotate(-1.6deg); }
  50% { transform: rotate(1.6deg); }
}
.yg-spider__swing {
  transform-box: fill-box;
  transform-origin: 52% 0%;
  animation: yg-spider-hang 6.4s ease-in-out infinite;
}
@keyframes yg-spider-hang {
  0%, 100% { transform: rotate(-1.2deg); }
  50% { transform: rotate(1.2deg); }
}
@media (prefers-reduced-motion: reduce) {
  .yg-spider__crouch, .yg-spider__head, .yg-spider__swing { animation: none; }
}
</style>
