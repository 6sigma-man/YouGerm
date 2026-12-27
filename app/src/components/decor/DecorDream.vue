<script setup lang="ts">
/**
 * dream 寻梦环游记「亡灵之城·万寿菊桥」（new_theme.md §二.6）。
 * 三层纵深：远·深蓝夜空+垂直霓虹城剪影 → 中·发光建筑群(层叠塔楼)+剪纸纹样 → 近·万寿菊花瓣桥横跨+上升光点+飘落花瓣。
 * 配色 深蓝#1b2a4a→万寿菊橘#f28c28 + 霓虹紫#8e44ad。城市底部拔起,上中留夜空(低 alpha 保亮)+scrim 供 hero 文字。
 */
import { scatter, pStyle } from "../../utils/decor";

const petals = scatter({ count: 15, y: [-6, 60], size: [10, 20], dur: [12, 20], op: [0.28, 0.56], rot: 70, salt: 3 });
const glows = scatter({ count: 16, x: [8, 92], y: [30, 92], size: [3, 8], dur: [9, 16], op: [0.3, 0.6], salt: 6 });
</script>

<template>
  <div class="yg-dx yg-dx--dream">
    <div class="yg-dx__sky"></div>
    <!-- 远景：垂直层叠亡灵城剪影(底部拔起) -->
    <svg class="yg-dx__city" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <defs>
        <linearGradient id="dr-city" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#8e44ad"/><stop offset="1" stop-color="#1b2a4a"/>
        </linearGradient>
      </defs>
      <g class="yg-dx__rise" fill="url(#dr-city)" opacity="0.34">
        <rect x="120" y="560" width="90" height="340"/><rect x="150" y="500" width="40" height="60"/>
        <rect x="250" y="480" width="110" height="420"/><rect x="290" y="420" width="40" height="60"/>
        <rect x="420" y="540" width="80" height="360"/>
        <rect x="560" y="440" width="130" height="460"/><rect x="600" y="370" width="50" height="70"/>
        <rect x="760" y="520" width="90" height="380"/>
        <rect x="900" y="460" width="120" height="440"/><rect x="940" y="396" width="46" height="64"/>
        <rect x="1080" y="540" width="86" height="360"/>
        <rect x="1220" y="500" width="110" height="400"/>
      </g>
      <!-- 万家灯火(霓虹窗) -->
      <g class="yg-dx__neon" fill="#ffcf6e">
        <rect v-for="n in 26" :key="'nd'+n" :x="140 + (n % 12) * 108" :y="520 + ((n * 37) % 320)" width="10" height="14" rx="2"/>
      </g>
    </svg>

    <!-- 剪纸纹样(papel picado)飘动 -->
    <svg class="yg-dx__picado" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <g class="yg-dx__flag" :fill="i % 2 ? '#e85d9a' : '#f28c28'" opacity="0.4" v-for="i in 7" :key="'pk'+i">
        <path :d="`M${60 + i*200} 250 h 150 v 60 q -75 26 -150 0 Z`"/>
      </g>
      <path d="M0 250 Q 720 210 1440 250" stroke="#c9a227" stroke-width="3" fill="none" opacity="0.4"/>
    </svg>

    <!-- 万寿菊花瓣桥(前景横跨 + 流光) -->
    <svg class="yg-dx__bridge" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <defs>
        <linearGradient id="dr-bridge" x1="0" y1="0" x2="1" y2="0">
          <stop offset="0" stop-color="#f28c28" stop-opacity="0.2"/><stop offset="0.5" stop-color="#ffb347" stop-opacity="0.55"/><stop offset="1" stop-color="#f28c28" stop-opacity="0.2"/>
        </linearGradient>
      </defs>
      <path d="M-20 760 Q 720 640 1460 760 L 1460 820 Q 720 710 -20 820 Z" fill="url(#dr-bridge)"/>
      <path class="yg-dx__bridgeglow" d="M-20 762 Q 720 642 1460 762" stroke="#ffe0a0" stroke-width="4" fill="none" stroke-dasharray="30 26"/>
    </svg>

    <!-- 上升光点 -->
    <span v-for="(g, i) in glows" :key="'gl'+i" class="yg-dx__p yg-dx__p--glow m-rise" :style="pStyle(g)"></span>
    <!-- 万寿菊花瓣飘落 -->
    <span v-for="(p, i) in petals" :key="'pt'+i" class="yg-dx__p yg-dx__p--petal m-fall" :style="pStyle(p)"></span>

    <div class="yg-dx__scrim"></div>
  </div>
</template>

<style scoped>
.yg-dx { position: absolute; inset: 0; }
.yg-dx__sky { position: absolute; inset: 0;
  background: linear-gradient(170deg, rgba(27,42,74,0.20) 0%, rgba(142,68,173,0.14) 44%, rgba(242,140,40,0.16) 100%); }
.yg-dx__city, .yg-dx__picado, .yg-dx__bridge { position: absolute; inset: 0; width: 100%; height: 100%; }
.yg-dx__neon rect { animation: yg-dr-breathe 3s ease-in-out infinite; }
.yg-dx__flag { transform-box: fill-box; transform-origin: top center; animation: yg-dr-sway 4.5s ease-in-out infinite; }
.yg-dx__bridgeglow { animation: yg-dr-flow 5s linear infinite; }
.yg-dx__scrim { position: absolute; inset: 0;
  background: radial-gradient(58% 46% at 50% 30%, rgba(247,250,253,0.5) 0%, rgba(247,250,253,0) 70%); }

.yg-dx__p { position: absolute; will-change: transform; }
.yg-dx__p--glow { border-radius: 50%; background: #ffdd8a; box-shadow: 0 0 8px 2px rgba(255,190,90,0.7); }
.yg-dx__p--petal { border-radius: 50% 20% 50% 20%; background: radial-gradient(circle at 35% 30%, #ffc06a, #ef7d1a); }
.m-rise { animation-name: yg-dr-rise; animation-timing-function: linear; animation-iteration-count: infinite; animation-delay: var(--dl); }
.m-fall { animation-name: yg-dr-fall; animation-timing-function: linear; animation-iteration-count: infinite; animation-delay: var(--dl); }

@keyframes yg-dr-rise { 0% { transform: translateY(6vh); opacity: 0; } 20% { opacity: 1; } 100% { transform: translateY(-46vh); opacity: 0; } }
@keyframes yg-dr-fall { 0% { transform: translate(0,-12vh) rotate(var(--sw)); } 100% { transform: translate(6vw,114vh) rotate(calc(var(--sw) + 240deg)); } }
@keyframes yg-dr-breathe { 0%,100% { opacity: 0.55; } 50% { opacity: 1; } }
@keyframes yg-dr-sway { 0%,100% { transform: rotate(-3deg); } 50% { transform: rotate(3deg); } }
@keyframes yg-dr-flow { to { stroke-dashoffset: -112; } }

@media (prefers-reduced-motion: reduce) {
  .yg-dx__neon rect, .yg-dx__flag, .yg-dx__bridgeglow, .yg-dx__p { animation: none !important; }
}
</style>
