<script setup lang="ts">
/**
 * spider 平行宇宙「多元宇宙·漫画裂空」（new_theme.md §二.7）。
 * 三层纵深：远·撞色天空(一侧波普网点/一侧日漫扁平,斜向裂缝撕开) → 中·城市天际线剪影+裂缝透霓虹 → 近·墨线抖动/涂鸦喷溅/定格帧顿挫粒子。
 * 配色 霓虹紫#9b59b6→荧光粉#ff2d95→深黑#111 撞色 + 米白网点#f5f0e6。裂缝居中斜贯,上中留亮+scrim 供 hero 文字。
 */
import { scatter, pStyle } from "../../utils/decor";

const dots = scatter({ count: 14, y: [4, 92], size: [5, 14], dur: [3, 7], op: [0.2, 0.44], salt: 3 });
const splash = scatter({ count: 10, y: [10, 90], size: [6, 16], dur: [8, 14], op: [0.22, 0.5], salt: 6 });
const step = scatter({ count: 8, y: [14, 84], size: [10, 18], dur: [4, 8], op: [0.26, 0.5], salt: 9 });
</script>

<template>
  <div class="yg-dx yg-dx--spider">
    <!-- 撞色天空：斜向两半 -->
    <div class="yg-dx__sky"></div>
    <!-- 日漫扁平侧(左上)大色块 -->
    <svg class="yg-dx__flat" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <path d="M0 0 H 820 L 360 900 H 0 Z" fill="rgba(155,89,182,0.16)"/>
    </svg>
    <!-- 波普网点侧(右下) -->
    <div class="yg-dx__halftone"></div>

    <!-- 中景：城市天际线 + 霓虹裂缝 -->
    <svg class="yg-dx__skyline" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <g fill="rgba(17,17,17,0.28)">
        <rect x="60" y="620" width="90" height="280"/><rect x="180" y="560" width="70" height="340"/>
        <rect x="280" y="660" width="110" height="240"/><rect x="1040" y="580" width="90" height="320"/>
        <rect x="1160" y="640" width="80" height="260"/><rect x="1270" y="560" width="110" height="340"/>
      </g>
      <!-- 斜向裂缝：撕开透霓虹 -->
      <path class="yg-dx__rift" d="M1360 40 L 980 340 L 1120 420 L 640 720 L 760 800 L 300 880"
            fill="none" stroke="#ff2d95" stroke-width="8" stroke-linejoin="miter"/>
      <path d="M1360 40 L 980 340 L 1120 420 L 640 720 L 760 800 L 300 880"
            fill="none" stroke="#8ef0ff" stroke-width="2.5" stroke-linejoin="miter" opacity="0.8"/>
    </svg>

    <!-- 墨线抖动 -->
    <svg class="yg-dx__ink" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <path v-for="i in 4" :key="'ik'+i" :d="`M${80 + i*320} 120 q 30 ${i*10} 60 0 t 60 0`" fill="none" stroke="#111" stroke-width="2.4" opacity="0.22"/>
    </svg>

    <!-- 波普网点闪 -->
    <span v-for="(d, i) in dots" :key="'dt'+i" class="yg-dx__p yg-dx__p--dot m-flick" :style="pStyle(d)"></span>
    <!-- 涂鸦喷溅 -->
    <span v-for="(s, i) in splash" :key="'sp'+i" class="yg-dx__p yg-dx__p--splash m-rise" :style="pStyle(s)"></span>
    <!-- 定格帧顿挫(一拍二 steps) -->
    <span v-for="(t, i) in step" :key="'st'+i" class="yg-dx__p yg-dx__p--step m-step" :style="pStyle(t)"></span>

    <div class="yg-dx__scrim"></div>
  </div>
</template>

<style scoped>
.yg-dx { position: absolute; inset: 0; }
.yg-dx__sky { position: absolute; inset: 0;
  background: linear-gradient(120deg, rgba(155,89,182,0.16) 0%, rgba(255,45,149,0.14) 48%, rgba(17,17,17,0.18) 100%); }
.yg-dx__flat, .yg-dx__skyline, .yg-dx__ink { position: absolute; inset: 0; width: 100%; height: 100%; }
.yg-dx__halftone { position: absolute; inset: 0; opacity: 0.28;
  background: radial-gradient(circle, rgba(255,45,149,0.5) 1.4px, transparent 1.6px); background-size: 22px 22px;
  clip-path: polygon(56% 0, 100% 0, 100% 100%, 18% 100%); }
.yg-dx__rift { animation: yg-sp-rift 2.4s steps(2, jump-none) infinite; }
.yg-dx__ink path { animation: yg-sp-jitter 1.6s steps(3) infinite; transform-box: fill-box; }
.yg-dx__scrim { position: absolute; inset: 0;
  background: radial-gradient(56% 44% at 50% 32%, rgba(247,250,253,0.5) 0%, rgba(247,250,253,0) 70%); }

.yg-dx__p { position: absolute; will-change: transform; }
.yg-dx__p--dot { border-radius: 50%; background: #f5f0e6; box-shadow: 0 0 0 1px rgba(17,17,17,0.3); }
.yg-dx__p--splash { border-radius: 40% 60% 55% 45%; background: #8ef0ff; }
.yg-dx__p--step { border-radius: 3px; background: #ff2d95; }
.m-flick { animation-name: yg-sp-flick; animation-timing-function: steps(2); animation-iteration-count: infinite; animation-delay: var(--dl); }
.m-rise { animation-name: yg-sp-splash; animation-timing-function: ease-out; animation-iteration-count: infinite; animation-delay: var(--dl); }
.m-step { animation-name: yg-sp-stepmove; animation-timing-function: steps(6); animation-iteration-count: infinite; animation-delay: var(--dl); }

@keyframes yg-sp-flick { 0%,100% { opacity: 0.2; } 50% { opacity: 0.6; } }
@keyframes yg-sp-splash { 0% { transform: translateY(6vh) scale(0.6); opacity: 0; } 25% { opacity: 1; } 100% { transform: translateY(-30vh) scale(1.2); opacity: 0; } }
@keyframes yg-sp-stepmove { 0% { transform: translateX(0); } 100% { transform: translateX(-30px); } }
@keyframes yg-sp-rift { 0%,100% { stroke-width: 8; } 50% { stroke-width: 12; } }
@keyframes yg-sp-jitter { 0% { transform: translate(0,0); } 50% { transform: translate(2px,-2px); } 100% { transform: translate(-2px,1px); } }

@media (prefers-reduced-motion: reduce) {
  .yg-dx__rift, .yg-dx__ink path, .yg-dx__p { animation: none !important; }
}
</style>
