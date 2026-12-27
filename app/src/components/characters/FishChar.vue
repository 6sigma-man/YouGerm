<script setup lang="ts">
// 鲲（fish 大鱼海棠,theme_role §3.4）：朱红身+白肚+金鳍,尾鳍如海棠花瓣；自绘简化线稿。
// 撞色铁律：朱红近 der 红,以大面积白肚/金鳍平衡,角色周边留白由 ThemeDecor 保证。
// 发音契约：发声腹区(core)脉动 + 口前(out)气泡串跳动 + ♪♫(note)上浮,均挂全局 .yg-char__* 类。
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
// §3.6：0-1 阶红白锦鲤 → 2-3 阶金鳞鲲（高级配色）
const C = computed(() =>
  advanced.value
    ? { body: "#d4a017", belly: "#fff6dd", fin: "#f6e7b8", ink: "#8a5a00", blush: "#e2712f", scarf: "#1a7f6b" }
    : { body: "#c0392b", belly: "#fdf6ee", fin: "#d4a017", ink: "#7b241c", blush: "#e88f7d", scarf: "#1a7f6b" },
);
const winterScarf = hasWinterScarf();
</script>

<template>
  <svg viewBox="0 0 210 150">
    <!-- 尾鳍·海棠花瓣形：8s 缓慢摆尾,吐泡时加速（clickAnim 等价） -->
    <g class="yg-fish__tail" :class="{ 'yg-fish__tail--fast': props.blowing }">
      <path
        d="M155 85 Q175 55 198 47 Q189 68 195 84 Q189 100 198 122 Q175 113 155 92 Z"
        :style="{ fill: C.fin, stroke: C.ink }"
        fill-opacity="0.85"
        stroke-width="3"
        stroke-linejoin="round"
      />
      <path d="M162 86 Q177 70 189 59 M162 90 Q177 103 189 111" fill="none" :style="{ stroke: C.ink }" stroke-width="1.6" opacity="0.45" />
    </g>
    <!-- 主体轮廓（≈cx95 cy85 rx72 ry46）+ 背鳍 + 胸鳍 -->
    <g class="yg-fish__body">
      <path d="M80 44 Q98 22 124 40" fill="none" :style="{ stroke: C.fin }" stroke-width="3.4" stroke-linecap="round" />
      <ellipse cx="95" cy="85" rx="72" ry="46" :style="{ fill: C.body, stroke: C.ink }" stroke-width="3" />
      <path d="M56 106 Q44 120 30 122 Q40 106 46 100" :style="{ fill: C.fin, stroke: C.ink }" stroke-width="2.4" stroke-linejoin="round" fill-opacity="0.9" />
      <!-- 鳞纹示意（deco 不拦截点击） -->
      <path class="yg-char__deco" d="M84 52 q10 8 0 16 M104 50 q10 8 0 16 M124 54 q10 8 0 16" fill="none" :style="{ stroke: C.ink }" stroke-width="1.8" opacity="0.35" stroke-linecap="round" />
    </g>
    <!-- 眼 + 高光 + 腮红 + 微笑口线 -->
    <circle class="yg-char__deco" cx="52" cy="74" r="5" :style="{ fill: C.ink }" />
    <circle class="yg-char__deco" cx="53.6" cy="72.4" r="1.6" fill="#fff" />
    <circle class="yg-char__deco" cx="40" cy="86" r="5" :style="{ fill: C.blush }" opacity="0.75" />
    <path class="yg-char__deco" d="M30 82 Q38 90 48 88" fill="none" :style="{ stroke: C.ink }" stroke-width="2.4" stroke-linecap="round" />
    <!-- 龙须（金,头部上方） -->
    <path class="yg-char__deco" d="M36 66 Q22 58 14 62 M38 72 Q26 70 18 76" fill="none" :style="{ stroke: C.fin }" stroke-width="2" stroke-linecap="round" opacity="0.9" />
    <!-- 发声腹区（白肚）：发音 0.6s 脉动 -->
    <ellipse
      :class="['yg-char__core', props.speaking ? 'yg-char__core--speaking' : '']"
      cx="92" cy="104" rx="52" ry="22"
      :style="{ fill: C.belly, stroke: C.ink }"
      stroke-width="2.4"
    />
    <!-- 出口（约 40,80 口前）：发音时气泡串跳动 -->
    <g class="yg-char__deco" :class="['yg-char__out', live ? 'yg-char__out--live' : '']" fill="none" :style="{ stroke: C.fin }">
      <circle cx="24" cy="66" r="4" stroke-width="2.2" opacity="0.85" />
      <circle cx="16" cy="52" r="3" stroke-width="2" opacity="0.65" />
      <circle cx="11" cy="40" r="2.2" stroke-width="1.8" opacity="0.5" />
    </g>
    <!-- 冬季围巾（11-2 月）：颜色随主题（青绿） -->
    <g v-if="winterScarf" class="yg-char__deco">
      <path d="M40 60 Q60 76 88 70 L86 80 Q58 84 38 68 Z" :style="{ fill: C.scarf }" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
      <path d="M76 76 L82 96 L70 94 L68 78 Z" :style="{ fill: C.scarf }" stroke="rgb(0 0 0 / 0.25)" stroke-width="1.6" />
    </g>
    <!-- 光环（1阶+） -->
    <ellipse
      v-if="stage >= 1"
      class="yg-char__halo yg-char__deco"
      cx="58" cy="64" rx="50" ry="46"
      fill="none" :style="{ stroke: 'var(--w-halo)' }" stroke-width="3" stroke-dasharray="10 8" opacity="0.75"
    />
    <!-- 星星（2阶+） -->
    <text v-if="stage >= 2" class="yg-char__star yg-char__deco" x="168" y="30" font-size="16" :style="{ fill: 'var(--w3-s2)' }">✦</text>
    <text v-if="stage >= 2" class="yg-char__star yg-char__star--2b yg-char__deco" x="14" y="94" font-size="12" :style="{ fill: 'var(--w2-a)' }">✦</text>
    <text v-if="stage >= 3" class="yg-char__star yg-char__star--3 yg-char__deco" x="120" y="16" font-size="14" :style="{ fill: 'var(--w3-s1)' }">✦</text>
    <!-- 3阶特效环：海棠花瓣环绕缓转（五彩鲲） -->
    <g v-if="stage >= 3" class="yg-char__fx yg-char__deco">
      <ellipse v-for="a in [0, 60, 120, 180, 240, 300]" :key="a" cx="95" cy="14" rx="10" ry="5.5" fill="#f0a3b8" opacity="0.7" :transform="`rotate(${a} 95 85)`" />
    </g>
    <!-- 发音音符（颜色随主题 --w-note） -->
    <text v-if="speaking" class="yg-char__note yg-char__deco" x="150" y="36" font-size="20" :style="{ fill: 'var(--w-note)' }">♪</text>
    <text v-if="speaking" class="yg-char__note yg-char__note--2 yg-char__deco" x="20" y="42" font-size="15" :style="{ fill: 'var(--w-note)' }">♫</text>
    <!-- 发音主题母题粒子（规格 §十.2；默认隐藏,theme.css 按 data-theme 显示） -->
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
/* idle：缓慢摆尾 + 身体轻浮；吐泡时摆尾加速 */
.yg-fish__tail {
  transform-box: fill-box;
  transform-origin: left center;
  animation: yg-fish-wag 8s ease-in-out infinite;
}
.yg-fish__tail--fast {
  animation-duration: 2s;
}
@keyframes yg-fish-wag {
  0%, 100% { transform: rotate(-7deg); }
  50% { transform: rotate(7deg); }
}
.yg-fish__body {
  animation: yg-fish-float 4.2s ease-in-out infinite;
}
@keyframes yg-fish-float {
  0%, 100% { transform: translateY(0); }
  50% { transform: translateY(-3px); }
}
</style>
