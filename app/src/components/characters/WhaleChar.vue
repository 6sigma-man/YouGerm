<script setup lang="ts">
// 蓝鲸角色（theme_role B1）：原 WhaleSpeaker/HomeWhale 内部图形 1:1 迁移,行为逐像素不变。
// size 决定类名前缀家族（.yg-whale__* / .yg-hwhale__*）,theme.css §十.1 逐主题缓动选择器原样命中；
// 根 svg 的尺寸/hover/active/漂浮规则留在各壳组件（根节点同时携带壳的 scoped data-v 属性）。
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

const P = computed(() => (props.size === "home" ? "yg-hwhale" : "yg-whale"));
/** 水柱活跃态：home 在发音或吐泡时跳动（--live）,speaker 仅发音时（--speaking） */
const spoutLive = computed(() => props.speaking || (props.size === "home" && props.blowing));
const spoutActiveCls = computed(() =>
  props.size === "home" ? "yg-hwhale__spout--live" : "yg-whale__spout--speaking",
);
/** 渐变 defs id 前缀：与原两组件保持一致（同页共存不串色） */
const gradPrefix = computed(() => (props.size === "home" ? "hw" : "yg"));

const golden = computed(() => props.stage >= 2);
// 冬季围巾（11-2 月）：金鲸配红、蓝鲸配绿
const winterScarf = hasWinterScarf();
const scarfFill = computed(() => (golden.value ? "var(--w-scarf-gold)" : "var(--w-scarf-blue)"));

// 形态配色：经 CSS 变量引主题令牌（SVG 呈现属性不吃 var()，改由 :style 绑定）
const bodyFill = computed(() =>
  props.stage >= 3 ? `url(#${gradPrefix.value}-rainbow)` : golden.value ? `url(#${gradPrefix.value}-gold)` : "var(--w0-body)",
);
const tailFill = computed(() =>
  props.stage >= 3 ? "var(--w3-tail)" : golden.value ? "var(--w2-tail)" : "var(--w0-tail)",
);
const ink = computed(() => (golden.value ? "var(--w2-ink)" : "var(--w0-ink)"));
const bellyFill = computed(() => (golden.value ? "var(--w2-belly)" : "var(--w0-belly)"));
const eyeInk = computed(() => (golden.value ? "var(--w2-eye)" : "var(--w0-eye)"));
const blushFill = computed(() => (golden.value ? "var(--w2-blush)" : "var(--w0-blush)"));
const stripeStroke = computed(() => (golden.value ? "var(--w2-tail)" : "var(--w-spout)"));
</script>

<template>
  <svg viewBox="0 0 210 150">
    <defs>
      <linearGradient :id="`${gradPrefix}-gold`" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" :style="{ stopColor: 'var(--w2-a)' }" />
        <stop offset="1" :style="{ stopColor: 'var(--w2-b)' }" />
      </linearGradient>
      <linearGradient :id="`${gradPrefix}-rainbow`" x1="0" y1="0" x2="1" y2="0">
        <stop offset="0" :style="{ stopColor: 'var(--w3-s1)' }" />
        <stop offset="0.3" :style="{ stopColor: 'var(--w3-s2)' }" />
        <stop offset="0.55" :style="{ stopColor: 'var(--w3-s3)' }" />
        <stop offset="0.8" :style="{ stopColor: 'var(--w3-s4)' }" />
        <stop offset="1" :style="{ stopColor: 'var(--w3-s5)' }" />
      </linearGradient>
    </defs>
    <!-- 光环（形态1+）：绕头慢转 -->
    <ellipse
      v-if="stage >= 1"
      :class="[`${P}__halo`, `${P}__deco`]"
      cx="60"
      cy="66"
      rx="55"
      ry="50"
      fill="none"
      :style="{ stroke: 'var(--w-halo)' }"
      stroke-width="3"
      stroke-dasharray="10 8"
      opacity="0.75"
    />
    <!-- 水柱（发音中跳动；彩虹鲸三色水柱） -->
    <g :class="[`${P}__spout`, spoutLive ? spoutActiveCls : '']">
      <path d="M52 30 Q46 16 52 4" fill="none" :style="{ stroke: stage >= 3 ? 'var(--w3-s1)' : 'var(--w-spout)' }" stroke-width="3.5" stroke-linecap="round" />
      <path d="M62 30 Q68 16 62 4" fill="none" :style="{ stroke: stage >= 3 ? 'var(--w3-s3)' : 'var(--w-spout)' }" stroke-width="3.5" stroke-linecap="round" />
      <path v-if="stage >= 3" d="M57 28 Q57 14 57 2" fill="none" :style="{ stroke: 'var(--w3-s2)' }" stroke-width="3.5" stroke-linecap="round" />
      <circle cx="57" cy="3" r="3" :style="{ fill: stage >= 3 ? 'var(--w3-s5)' : 'var(--w-spout-tip)' }" />
    </g>
    <!-- 尾鳍 -->
    <path
      d="M158 78 Q178 58 198 48 Q192 72 196 84 Q192 96 198 120 Q178 110 158 90 Z"
      :style="{ fill: tailFill, stroke: ink }"
      stroke-width="3"
      stroke-linejoin="round"
    />
    <!-- 身体 -->
    <ellipse cx="95" cy="85" rx="72" ry="52" :style="{ fill: bodyFill, stroke: ink }" stroke-width="3" />
    <!-- 眼睛 + 高光 + 腮红 + 微笑 -->
    <circle cx="55" cy="62" r="5" :style="{ fill: eyeInk }" />
    <circle cx="56.6" cy="60.4" r="1.6" fill="#fff" />
    <circle cx="38" cy="76" r="5.5" :style="{ fill: blushFill }" opacity="0.9" />
    <path d="M46 78 Q56 86 68 80" fill="none" :style="{ stroke: ink }" stroke-width="2.6" stroke-linecap="round" />
    <!-- 大肚子：浅色区，发音时脉动（点击已扩到全身） -->
    <ellipse
      :class="[`${P}__belly`, speaking ? `${P}__belly--speaking` : '']"
      cx="93"
      cy="108"
      rx="56"
      ry="26"
      :style="{ fill: bellyFill, stroke: ink }"
      stroke-width="2.4"
    />
    <!-- 肚子条纹（不拦截点击） -->
    <path :class="`${P}__deco`" d="M50 102 Q93 122 136 102 M46 112 Q93 132 140 112" fill="none" :style="{ stroke: stripeStroke }" stroke-width="1.8" opacity="0.5" />
    <!-- 冬季围巾：绕颈弧带+垂尾（绘于肚子之上,不拦截点击） -->
    <g v-if="winterScarf" :class="`${P}__deco`">
      <path d="M28 74 Q48 92 78 86 L76 94 Q46 98 26 82 Z" :style="{ fill: scarfFill }" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
      <path d="M66 90 L72 112 L60 110 L58 92 Z" :style="{ fill: scarfFill }" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
      <path d="M60 110 72 112" :style="{ stroke: ink }" stroke-width="2" />
    </g>
    <!-- 星星环绕（形态2+；彩虹鲸多一颗彩星） -->
    <text v-if="stage >= 2" :class="[`${P}__star`, `${P}__deco`]" x="168" y="30" font-size="16" :style="{ fill: 'var(--w3-s2)' }">✦</text>
    <text v-if="stage >= 2" :class="[`${P}__star`, `${P}__star--2b`, `${P}__deco`]" x="14" y="94" font-size="12" :style="{ fill: 'var(--w2-a)' }">✦</text>
    <text v-if="stage >= 3" :class="[`${P}__star`, `${P}__star--3`, `${P}__deco`]" x="120" y="16" font-size="14" :style="{ fill: 'var(--w3-s1)' }">✦</text>
    <!-- 发音中的音符 -->
    <text v-if="speaking" :class="[`${P}__note`, `${P}__deco`]" x="150" y="36" font-size="20" :style="{ fill: 'var(--w-note)' }">♪</text>
    <text v-if="speaking" :class="[`${P}__note`, `${P}__note--2`, `${P}__deco`]" x="20" y="42" font-size="15" :style="{ fill: 'var(--w-note)' }">♫</text>
    <!-- 发音主题母题粒子（规格 §十.2；默认隐藏，theme.css 按 data-theme 显示） -->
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
/* 内部件规则：两前缀家族并集（speaker/home 同款动画,行为与原两组件一致） */
.yg-whale__deco,
.yg-hwhale__deco {
  pointer-events: none;
}
/* 光环缓慢旋转 */
.yg-whale__halo,
.yg-hwhale__halo {
  transform-box: fill-box;
  transform-origin: center;
  animation: yg-wc-halo 14s linear infinite;
}
@keyframes yg-wc-halo {
  to {
    transform: rotate(360deg);
  }
}
/* 星星闪烁 */
.yg-whale__star,
.yg-hwhale__star {
  animation: yg-wc-twinkle 2.2s ease-in-out infinite;
}
.yg-whale__star--2b,
.yg-hwhale__star--2b {
  animation-delay: 0.8s;
}
.yg-whale__star--3,
.yg-hwhale__star--3 {
  animation-delay: 1.5s;
}
@keyframes yg-wc-twinkle {
  0%,
  100% {
    opacity: 0.35;
  }
  50% {
    opacity: 1;
  }
}
/* 发声腹区：发音脉动 0.6s */
.yg-whale__belly,
.yg-hwhale__belly {
  transform-box: fill-box;
  transform-origin: center;
}
.yg-whale__belly--speaking,
.yg-hwhale__belly--speaking {
  animation: yg-wc-pulse 0.6s ease-in-out infinite;
}
@keyframes yg-wc-pulse {
  0%,
  100% {
    transform: scale(1);
  }
  50% {
    transform: scale(1.06);
  }
}
/* 出口跳动 */
.yg-whale__spout,
.yg-hwhale__spout {
  transform-box: fill-box;
  transform-origin: bottom center;
}
.yg-whale__spout--speaking,
.yg-hwhale__spout--live {
  animation: yg-wc-spout 0.7s ease-in-out infinite;
}
@keyframes yg-wc-spout {
  0%,
  100% {
    transform: scaleY(1);
  }
  50% {
    transform: scaleY(1.3);
  }
}
/* 音符上浮 */
.yg-whale__note,
.yg-hwhale__note {
  animation: yg-wc-float 0.9s ease-in-out infinite;
}
.yg-whale__note--2,
.yg-hwhale__note--2 {
  animation-delay: 0.45s;
}
@keyframes yg-wc-float {
  0%,
  100% {
    opacity: 0.35;
    transform: translateY(0);
  }
  50% {
    opacity: 1;
    transform: translateY(-5px);
  }
}
</style>
