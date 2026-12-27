<script setup lang="ts">
/**
 * name 你的名字。「彗星裂空·黄昏结绳」（new_theme.md §二.5）。
 * 三层纵深：远·黄昏橙紫云海+斜贯双线巨型彗星 → 中·系守镇湖山与神社剪影+小镇灯火 → 近·结绳流动缠绕+流星碎光划落+湖面波光。
 * 配色 暖橙#ff8c42→深紫#6a4c93 黄昏渐变 + 青蓝#3a6ea5 湖面。黄昏用低 alpha 保亮,hero 文字可读。
 */
import { scatter, pStyle } from "../../utils/decor";

const meteors = scatter({ count: 10, x: [30, 100], y: [-4, 44], size: [2, 5], dur: [5, 9], op: [0.3, 0.65], salt: 3 });
const motes = scatter({ count: 12, y: [8, 88], size: [2, 6], dur: [10, 18], op: [0.22, 0.5], salt: 6 });
</script>

<template>
  <div class="yg-dx yg-dx--name">
    <div class="yg-dx__sky"></div>
    <!-- 黄昏云海 -->
    <svg class="yg-dx__clouds" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <path d="M0 300 Q 300 250 620 290 T 1180 270 T 1440 300 V 900 H 0 Z" fill="rgba(106,76,147,0.14)"/>
      <g class="yg-dx__churn" fill="rgba(255,140,66,0.12)">
        <ellipse cx="360" cy="330" rx="240" ry="46"/><ellipse cx="960" cy="360" rx="300" ry="52"/>
      </g>
    </svg>

    <!-- 巨型双线彗星斜贯(缓移) -->
    <svg class="yg-dx__comet" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <defs>
        <linearGradient id="name-tail" x1="1" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#ffffff" stop-opacity="0.9"/><stop offset="0.5" stop-color="#ffcf9e" stop-opacity="0.5"/><stop offset="1" stop-color="#ff8c42" stop-opacity="0"/>
        </linearGradient>
        <radialGradient id="name-head" cx="0.5" cy="0.5" r="0.5">
          <stop offset="0" stop-color="#fff" stop-opacity="1"/><stop offset="1" stop-color="#ffd9a0" stop-opacity="0"/>
        </radialGradient>
      </defs>
      <g class="yg-dx__cometmove">
        <path d="M1400 60 L 620 460" stroke="url(#name-tail)" stroke-width="26" stroke-linecap="round" fill="none"/>
        <path d="M1420 140 L 760 470" stroke="url(#name-tail)" stroke-width="12" stroke-linecap="round" fill="none" opacity="0.7"/>
        <circle cx="620" cy="460" r="30" fill="url(#name-head)"/>
        <circle cx="760" cy="470" r="16" fill="url(#name-head)"/>
      </g>
    </svg>

    <!-- 中景：湖山 + 神社剪影 + 小镇灯火 -->
    <svg class="yg-dx__lake" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <path d="M0 560 Q 300 500 560 545 T 1040 535 T 1440 560 V 620 H 0 Z" fill="rgba(58,110,165,0.20)"/>
      <!-- 湖面 -->
      <rect x="0" y="620" width="1440" height="280" fill="rgba(58,110,165,0.16)"/>
      <!-- 湖中岛 + 神社鸟居 -->
      <ellipse cx="720" cy="620" rx="120" ry="26" fill="rgba(60,40,90,0.30)"/>
      <g stroke="#5a2d1a" stroke-width="6" fill="none" opacity="0.5">
        <path d="M690 616 V 574 M750 616 V 574 M678 578 h 94 M684 592 h 82"/>
      </g>
      <!-- 小镇灯火 -->
      <g class="yg-dx__lights" fill="#ffcf7a">
        <circle cx="200" cy="600" r="4"/><circle cx="260" cy="608" r="3"/><circle cx="1180" cy="596" r="4"/><circle cx="1240" cy="606" r="3"/><circle cx="1300" cy="600" r="3"/>
      </g>
      <!-- 湖面波光 -->
      <g class="yg-dx__shimmer" stroke="#cfe0f0" stroke-width="2" opacity="0.3" fill="none">
        <path d="M360 700 q 40 8 80 0"/><path d="M900 740 q 40 8 80 0"/><path d="M620 780 q 40 8 80 0"/>
      </g>
    </svg>

    <!-- 结绳流动缠绕（前景双色 dash） -->
    <svg class="yg-dx__knot" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <path class="yg-dx__weave" d="M-40 820 Q 360 760 720 820 T 1480 800" fill="none" stroke="#ff8c42" stroke-width="4" stroke-dasharray="14 12" opacity="0.4"/>
      <path class="yg-dx__weave yg-dx__weave--rev" d="M-40 850 Q 360 800 720 850 T 1480 830" fill="none" stroke="#6a4c93" stroke-width="4" stroke-dasharray="14 12" opacity="0.4"/>
    </svg>

    <!-- 流星碎光划落 -->
    <span v-for="(m, i) in meteors" :key="'mt'+i" class="yg-dx__p yg-dx__p--meteor m-streak" :style="pStyle(m)"></span>
    <span v-for="(o, i) in motes" :key="'om'+i" class="yg-dx__p yg-dx__p--mote m-twinkle" :style="pStyle(o)"></span>

    <div class="yg-dx__scrim"></div>
  </div>
</template>

<style scoped>
.yg-dx { position: absolute; inset: 0; }
.yg-dx__sky { position: absolute; inset: 0;
  background: linear-gradient(165deg, rgba(255,140,66,0.16) 0%, rgba(180,110,150,0.14) 40%, rgba(106,76,147,0.20) 100%); }
.yg-dx__clouds, .yg-dx__comet, .yg-dx__lake, .yg-dx__knot { position: absolute; inset: 0; width: 100%; height: 100%; }
.yg-dx__churn { animation: yg-name-churn 24s ease-in-out infinite; }
.yg-dx__cometmove { animation: yg-name-comet 18s ease-in-out infinite; }
.yg-dx__lights circle { animation: yg-name-breathe 3.4s ease-in-out infinite; }
.yg-dx__shimmer { animation: yg-name-shimmer 5s ease-in-out infinite; }
.yg-dx__weave { animation: yg-name-weave 6s linear infinite; }
.yg-dx__weave--rev { animation-direction: reverse; }
.yg-dx__scrim { position: absolute; inset: 0;
  background: radial-gradient(58% 46% at 50% 32%, rgba(247,250,253,0.46) 0%, rgba(247,250,253,0) 70%); }

.yg-dx__p { position: absolute; will-change: transform; }
.yg-dx__p--meteor { border-radius: 50%; background: #fff2cf; box-shadow: 0 0 6px 1px rgba(255,220,150,0.8); }
.yg-dx__p--mote { border-radius: 50%; background: #ffe4b8; }
.m-streak { animation-name: yg-name-streak; animation-timing-function: linear; animation-iteration-count: infinite; animation-delay: var(--dl); }
.m-twinkle { animation-name: yg-name-twinkle; animation-timing-function: ease-in-out; animation-iteration-count: infinite; animation-delay: var(--dl); }

@keyframes yg-name-churn { 0%,100% { transform: translateX(0); } 50% { transform: translateX(40px); } }
@keyframes yg-name-comet { 0%,100% { transform: translate(0,0); opacity: 0.8; } 50% { transform: translate(-30px,20px); opacity: 1; } }
@keyframes yg-name-breathe { 0%,100% { opacity: 0.5; } 50% { opacity: 1; } }
@keyframes yg-name-shimmer { 0%,100% { opacity: 0.18; transform: translateX(0); } 50% { opacity: 0.4; transform: translateX(20px); } }
@keyframes yg-name-weave { to { stroke-dashoffset: -104; } }
@keyframes yg-name-streak { 0% { transform: translate(0,-6vh) rotate(20deg); opacity: 0; } 20% { opacity: 1; } 100% { transform: translate(-16vw,60vh) rotate(20deg); opacity: 0; } }
@keyframes yg-name-twinkle { 0%,100% { opacity: 0.22; } 50% { opacity: 0.7; } }

@media (prefers-reduced-motion: reduce) {
  .yg-dx__churn, .yg-dx__cometmove, .yg-dx__lights circle, .yg-dx__shimmer, .yg-dx__weave, .yg-dx__p { animation: none !important; }
}
</style>
