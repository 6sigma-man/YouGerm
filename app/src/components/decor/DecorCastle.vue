<script setup lang="ts">
/**
 * castle 哈尔的移动城堡「铁皮巨城·云上跋涉」（new_theme.md §二.3）。
 * 三层纵深：远·柔青绿山峦+淡蓝天空 → 中·巨型移动城堡侧影(铁皮拼贴/烟囱林立/齿轮外露/机械腿踏云)+小镇屋顶 → 近·蒸汽白烟上升+黄铜光点漂浮。
 * 配色 柔青绿#5f9ea0→淡蓝#a8c8e0 + 黄铜#c9a227 + 铁皮#8b7355。城堡居中偏底,上中留晴空给 hero 文字。
 */
import { scatter, pStyle } from "../../utils/decor";

const steam = scatter({ count: 12, x: [40, 62], y: [8, 40], size: [16, 34], dur: [9, 16], op: [0.18, 0.4], salt: 3 });
const sparks = scatter({ count: 14, y: [10, 82], size: [3, 7], dur: [8, 15], op: [0.24, 0.55], salt: 6 });
const clouds = scatter({ count: 4, x: [-14, 70], y: [14, 44], size: [140, 260], dur: [50, 80], op: [0.12, 0.22], salt: 9 });
</script>

<template>
  <div class="yg-dx yg-dx--castle">
    <div class="yg-dx__sky"></div>
    <!-- 远景：柔青山峦 -->
    <svg class="yg-dx__far" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <path d="M0 380 Q 300 300 620 360 T 1180 340 T 1440 380 V 900 H 0 Z" fill="rgba(95,158,160,0.16)"/>
      <path d="M0 470 Q 380 400 760 460 T 1440 440 V 900 H 0 Z" fill="rgba(95,158,160,0.12)"/>
    </svg>
    <!-- 横移云 -->
    <span v-for="(c, i) in clouds" :key="'cl'+i" class="yg-dx__p yg-dx__p--cloud m-drift" :style="pStyle(c)"></span>

    <!-- 中景：移动城堡 -->
    <svg class="yg-dx__mid" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <defs>
        <linearGradient id="cas-iron" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#8b7355"/><stop offset="1" stop-color="#5b6b78"/>
        </linearGradient>
      </defs>
      <g class="yg-dx__trudge" fill="url(#cas-iron)" opacity="0.44" stroke="#4a4238" stroke-width="2">
        <!-- 主体拼贴塔群 -->
        <path d="M600 820 V 520 h 90 v 300 Z"/>
        <path d="M690 820 V 430 h 120 v 390 Z"/>
        <path d="M810 820 V 560 h 80 v 260 Z"/>
        <path d="M560 520 q 45 -70 90 0 Z"/>
        <path d="M690 430 q 60 -110 120 0 Z"/>
        <path d="M810 560 q 40 -60 80 0 Z"/>
        <!-- 前伸大烟囱 -->
        <path d="M520 560 V 420 h 34 v 140 Z" fill="#7a6446"/>
        <path d="M900 620 V 500 h 30 v 120 Z" fill="#7a6446"/>
        <!-- 机械腿 -->
        <g stroke="#4a4238" stroke-width="8" fill="none">
          <path d="M600 820 l -30 60 m 30 -60 l 30 60"/>
          <path d="M720 820 l -24 64 m 24 -64 l 24 64"/>
          <path d="M840 820 l -28 58 m 28 -58 l 28 58"/>
        </g>
      </g>
      <!-- 黄铜齿轮（缓转,两层 g） -->
      <g transform="translate(660 620)">
        <g class="yg-dx__cog" fill="none" stroke="#c9a227" stroke-width="6" opacity="0.42">
          <circle r="40"/><circle r="14"/>
          <path v-for="a in 8" :key="'g1'+a" :d="`M0 -40 L0 -54`" :transform="`rotate(${a*45})`"/>
        </g>
      </g>
      <!-- 暖窗光呼吸 -->
      <g class="yg-dx__win" fill="#ffd98a">
        <rect x="628" y="560" width="14" height="18" rx="3"/><rect x="742" y="470" width="14" height="18" rx="3"/><rect x="742" y="540" width="14" height="18" rx="3"/><rect x="836" y="600" width="12" height="16" rx="3"/>
      </g>
    </svg>

    <!-- 阿尔萨斯小镇屋顶 -->
    <svg class="yg-dx__town" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <g fill="rgba(90,107,120,0.30)">
        <path d="M120 900 V 800 h 90 v 100 Z M165 800 l 45 -40 l 45 40 Z"/>
        <path d="M1200 900 V 810 h 100 v 90 Z M1250 810 l 50 -44 l 50 44 Z"/>
        <path d="M1320 900 V 830 h 80 v 70 Z"/>
      </g>
    </svg>

    <!-- 蒸汽白烟上升 -->
    <span v-for="(s, i) in steam" :key="'sm'+i" class="yg-dx__p yg-dx__p--steam m-rise" :style="pStyle(s)"></span>
    <!-- 黄铜光点漂浮 -->
    <span v-for="(k, i) in sparks" :key="'sp'+i" class="yg-dx__p yg-dx__p--spark m-rise" :style="pStyle(k)"></span>

    <div class="yg-dx__scrim"></div>
  </div>
</template>

<style scoped>
.yg-dx { position: absolute; inset: 0; }
.yg-dx__sky { position: absolute; inset: 0;
  background: linear-gradient(170deg, rgba(168,200,224,0.20) 0%, rgba(95,158,160,0.16) 58%, rgba(139,115,85,0.12) 100%); }
.yg-dx__far, .yg-dx__mid, .yg-dx__town { position: absolute; inset: 0; width: 100%; height: 100%; }
.yg-dx__trudge { transform-box: fill-box; transform-origin: center bottom; animation: yg-cas-trudge 6s ease-in-out infinite; }
.yg-dx__cog { transform-box: fill-box; transform-origin: center; animation: yg-cas-spin 26s linear infinite; }
.yg-dx__win rect { animation: yg-cas-flick 3.6s ease-in-out infinite; }
.yg-dx__scrim { position: absolute; inset: 0;
  background: radial-gradient(56% 46% at 50% 30%, rgba(247,250,253,0.44) 0%, rgba(247,250,253,0) 70%); }

.yg-dx__p { position: absolute; will-change: transform; }
.yg-dx__p--steam { border-radius: 50%; background: radial-gradient(circle, rgba(255,255,255,0.9), rgba(255,255,255,0)); }
.yg-dx__p--spark { border-radius: 50%; background: #e7c66b; }
.yg-dx__p--cloud { border-radius: 50%; background: radial-gradient(circle at 40% 40%, rgba(255,255,255,0.6), rgba(255,255,255,0)); }
.m-rise { animation-name: yg-cas-rise; animation-timing-function: ease-out; animation-iteration-count: infinite; animation-delay: var(--dl); }
.m-drift { animation-name: yg-cas-drift; animation-timing-function: linear; animation-iteration-count: infinite; animation-delay: var(--dl); }

@keyframes yg-cas-rise { 0% { transform: translateY(10vh) scale(0.6); opacity: 0; } 25% { opacity: 1; } 100% { transform: translateY(-40vh) scale(1.4); opacity: 0; } }
@keyframes yg-cas-drift { 0% { transform: translateX(-30vw); } 100% { transform: translateX(130vw); } }
@keyframes yg-cas-trudge { 0%,100% { transform: translateY(0) rotate(-0.6deg); } 50% { transform: translateY(-8px) rotate(0.6deg); } }
@keyframes yg-cas-spin { to { transform: rotate(360deg); } }
@keyframes yg-cas-flick { 0%,100% { opacity: 0.55; } 50% { opacity: 1; } }

@media (prefers-reduced-motion: reduce) {
  .yg-dx__trudge, .yg-dx__cog, .yg-dx__win rect, .yg-dx__p { animation: none !important; }
}
</style>
