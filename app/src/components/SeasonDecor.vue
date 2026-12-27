<script setup lang="ts">
// 季节/节日叠层（阶段33 批次8）：挂在 AnimalDecor 内的月份主题层。
// 纯背景 fixed + pointer-events:none;飘落粒子用索引伪随机错峰,负延迟让画面开场即满。
import { computed } from "vue";
import { currentTheme, isDecember } from "../utils/season";

const theme = currentTheme();
const december = isDecember();

/** 飘落粒子（秋叶/雪/气泡）：left/大小/时长/延迟/横向漂移方向 */
const particles = computed(() => {
  const n = theme === "winter" ? 16 : theme === "autumn" ? 10 : theme === "summer" ? 9 : 0;
  return Array.from({ length: n }, (_, i) => ({
    left: `${(4 + i * 9.3) % 96}%`,
    size: 12 + ((i * 7) % 12),
    duration: `${8 + ((i * 3.1) % 9)}s`,
    delay: `${-((i * 2.7) % 12)}s`,
    sway: i % 2 === 0 ? 1 : -1,
  }));
});

// 落叶/雪花/气泡配色循环
const AUTUMN = ["#f59e0b", "#ef4444", "#b45309", "#f97316", "#dc2626"];
function particleColor(i: number) {
  if (theme === "autumn") return AUTUMN[i % AUTUMN.length];
  if (theme === "winter") return i % 3 === 0 ? "#93c5fd" : "#bfdbfe";
  return i % 2 === 0 ? "#38bdf8" : "#67e8f9";
}

// 复活节：静态彩蛋（页面底部两角 + 顶部散落）与新芽
interface Egg {
  left: string;
  bottom?: string;
  top?: string;
  size: number;
  delay: string;
  color: string;
  zig: string;
}
const EGGS: Egg[] = [
  { left: "6%", bottom: "8%", size: 30, delay: "0s", color: "#f472b6", zig: "#38bdf8" },
  { left: "13%", bottom: "4%", size: 24, delay: "0.6s", color: "#38bdf8", zig: "#fbbf24" },
  { left: "86%", bottom: "7%", size: 28, delay: "0.3s", color: "#a78bfa", zig: "#34d399" },
  { left: "93%", bottom: "4%", size: 22, delay: "0.9s", color: "#fbbf24", zig: "#f472b6" },
  { left: "38%", bottom: "3%", size: 20, delay: "1.2s", color: "#34d399", zig: "#a78bfa" },
  { left: "70%", top: "14%", size: 18, delay: "0.5s", color: "#f472b6", zig: "#38bdf8" },
];
// 视觉主题彩蛋纹样（规格 §二.4 春）：默认隐藏，theme.css 按 html[data-theme] 显示对应一枚并替换锯齿纹。
const EGG_MOTIFS: Record<string, string> = {
  moon: "M5 14 H19 V24 H11 V19 H16",                                    // 云雷纹
  castle: "M6 17 q6 -7 12 0 q-6 7 -12 0 M12 10 v-2 M12 24 v2",          // 藤蔓齿轮
  wind: "M3 15 Q8 11 12 15 T21 15 M3 21 Q8 17 12 21 T21 21",            // 风纹水波
  name: "M4 14 q4 5 8 0 t8 0 M4 22 q4 -5 8 0 t8 0",                     // 结绳纹
  dream: "M12 10 l7 7 -7 7 -7 -7 z M12 15 l2 2 -2 2 -2 -2 z",           // 剪纸菱形
  spider: "M12 9 l2 6 6 2 -6 2 -2 6 -2 -6 -6 -2 6 -2 z",                // 涂鸦星芒
  fish: "M7 17 a5 4 0 1 1 10 0 a4 3 0 1 1 -8 0",                         // 涟漪同心圆
};
</script>

<template>
  <div v-if="theme !== 'none'" class="yg-season" aria-hidden="true">
    <!-- 春日：复活节彩蛋 + 新芽 -->
    <template v-if="theme === 'easter'">
      <svg
        v-for="(e, i) in EGGS"
        :key="`egg${i}`"
        class="yg-season__egg"
        :class="'yg-egg-' + i"
        :style="{ left: e.left, bottom: e.bottom, top: e.top, width: `${e.size}px`, animationDelay: e.delay }"
        viewBox="0 0 24 30"
        fill="none"
      >
        <ellipse cx="12" cy="17" rx="10" ry="13" :fill="e.color" opacity="0.5" :stroke="e.color" stroke-width="2" />
        <path class="yg-egg-zig" d="M3 15 Q7 11 12 15 T21 15" :stroke="e.zig" stroke-width="2" fill="none" />
        <path class="yg-egg-zig" d="M4 21 Q8 17 12 21 T20 21" :stroke="e.zig" stroke-width="2" fill="none" />
        <path
          v-for="(d, m) in EGG_MOTIFS"
          :key="m"
          class="yg-egg-motif"
          :class="'yg-em--' + m"
          :d="d"
          fill="none"
          stroke-width="2"
          stroke-linecap="round"
        />
      </svg>
      <svg class="yg-season__sprout" style="left: 22%; bottom: 3%" viewBox="0 0 24 26" fill="none" stroke="#34d399" stroke-width="2.4" stroke-linecap="round">
        <path d="M12 25V12M12 16C8 14 6 9 6 5c4 0 7 4 6 11M12 16c4-2 6-7 6-11-4 0-7 4-6 11" />
      </svg>
      <svg class="yg-season__sprout" style="left: 78%; bottom: 4%" viewBox="0 0 24 26" fill="none" stroke="#34d399" stroke-width="2.4" stroke-linecap="round">
        <path d="M12 25V12M12 16C8 14 6 9 6 5c4 0 7 4 6 11M12 16c4-2 6-7 6-11-4 0-7 4-6 11" />
      </svg>
    </template>

    <!-- 秋叶飘落 / 冬雪 / 夏日气泡 -->
    <span
      v-for="(p, i) in particles"
      :key="i"
      class="yg-season__p"
      :class="theme === 'summer' ? 'yg-season__p--rise' : 'yg-season__p--fall'"
      :style="{ left: p.left, animationDuration: p.duration, animationDelay: p.delay, '--sway': `${p.sway * 26}px` }"
    >
      <!-- 枫叶线稿 -->
      <svg v-if="theme === 'autumn'" :width="p.size" height="14" viewBox="0 0 24 14" fill="none" :stroke="particleColor(i)" stroke-width="2" stroke-linejoin="round" :class="'yg-sc-leaf' + (i % 5)">
        <path d="M12 13V7M12 7 6 1M12 7l6-6M12 9 3 6M12 9l9-3" />
      </svg>
      <!-- 雪花六出 -->
      <svg v-else-if="theme === 'winter'" :width="p.size" height="14" viewBox="0 0 24 24" fill="none" :stroke="particleColor(i)" stroke-width="2" stroke-linecap="round" :class="'yg-sc-snow' + (i % 3 === 0 ? 0 : 1)">
        <path d="M12 2v20M3 7l18 10M21 7 3 17M12 6l-2.5-2M12 6l2.5-2M12 18l-2.5 2M12 18l2.5 2" />
        <circle class="yg-sc-glow" cx="12" cy="12" r="4" fill="none" />
      </svg>
      <!-- 气泡 -->
      <svg v-else :width="p.size" height="14" viewBox="0 0 24 24" fill="none" :stroke="particleColor(i)" stroke-width="2" :class="'yg-sc-bub' + (i % 2)">
        <circle cx="12" cy="12" r="9" opacity="0.8" />
        <path d="M8 6.5 6 8.5" stroke-linecap="round" />
      </svg>
    </span>

    <!-- 12 月圣诞加饰：小树 + 礼物 -->
    <template v-if="theme === 'winter' && december">
      <svg class="yg-season__tree" style="left: 4%; bottom: 6%" viewBox="0 0 32 40" fill="none" stroke="#16a34a" stroke-width="2.4" stroke-linejoin="round">
        <path d="M16 3 8 14h16L16 3ZM16 10 6 23h20L16 10ZM16 18 4 33h24L16 18ZM16 33v5" />
        <path class="yg-tree-star" d="M16 1v2M14.5 1.5h3" stroke="#fbbf24" />
      </svg>
      <svg class="yg-season__gift" style="left: 92%; bottom: 5%" viewBox="0 0 28 26" fill="none" stroke="#dc2626" stroke-width="2.4" stroke-linejoin="round">
        <rect x="3" y="9" width="22" height="15" rx="2" />
        <path class="yg-gift-bow" d="M14 9v15M3 15h22M9 9c-3-5 3-7 5-2 2-5 8-3 5 2" stroke="#f59e0b" />
      </svg>
    </template>
  </div>
</template>

<style scoped>
.yg-season {
  position: absolute;
  inset: 0;
  overflow: hidden;
}
/* 飘落粒子容器（横向 sway 由 --sway 注入） */
.yg-season__p {
  position: absolute;
  top: -4%;
  opacity: 0.55;
}
.yg-season__p--fall {
  animation: yg-fall linear infinite;
}
.yg-season__p--rise {
  top: auto;
  bottom: -6%;
  opacity: 0.45;
  animation: yg-rise linear infinite;
}
@keyframes yg-fall {
  0% {
    transform: translate(0, -4vh) rotate(0deg);
  }
  50% {
    transform: translate(var(--sway, 26px), 52vh) rotate(180deg);
  }
  100% {
    transform: translate(0, 108vh) rotate(360deg);
  }
}
@keyframes yg-rise {
  0% {
    transform: translate(0, 0);
  }
  50% {
    transform: translate(var(--sway, 26px), -55vh);
  }
  100% {
    transform: translate(0, -112vh);
  }
}
/* 复活节彩蛋：底部轻晃卖萌 */
.yg-season__egg {
  position: absolute;
  opacity: 0.75;
  animation: yg-egg-wiggle 3.2s ease-in-out infinite;
  transform-origin: bottom center;
}
@keyframes yg-egg-wiggle {
  0%,
  100% {
    transform: rotate(-6deg);
  }
  50% {
    transform: rotate(6deg);
  }
}
.yg-season__sprout {
  position: absolute;
  width: 26px;
  opacity: 0.6;
}
/* 圣诞装饰 */
.yg-season__tree {
  position: absolute;
  width: 40px;
  opacity: 0.6;
}
.yg-season__gift {
  position: absolute;
  width: 34px;
  opacity: 0.6;
}
@media (prefers-reduced-motion: reduce) {
  .yg-season__p,
  .yg-season__egg {
    animation: none;
  }
}
</style>
