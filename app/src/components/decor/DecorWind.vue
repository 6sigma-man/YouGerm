<script setup lang="ts">
/**
 * wind 起风了「积云苍穹·风起田野」（new_theme.md §二.4）。
 * 三层纵深：远·晴空蓝+上半巨型积云团(云隙光柱) → 中·远山与翠绿田野 → 近·草浪起伏/纸飞机滑翔/阳伞飘过/气流线贯穿。
 * 配色 晴空蓝#4a90d9→翠绿#3cb371 + 米白#f5f0e6 云高光。积云偏亮白,hero 暗色文字直接可读。
 */
import { scatter, pStyle } from "../../utils/decor";

const motes = scatter({ count: 12, x: [4, 96], y: [24, 88], size: [3, 7], dur: [12, 20], op: [0.24, 0.5], salt: 4 });
const gusts = scatter({ count: 6, x: [-10, 80], y: [30, 70], size: [80, 180], dur: [9, 15], op: [0.16, 0.34], salt: 7 });
</script>

<template>
  <div class="yg-dx yg-dx--wind">
    <div class="yg-dx__sky"></div>
    <!-- 远山 + 田野 -->
    <svg class="yg-dx__land" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <defs>
        <linearGradient id="wind-field" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#5bbf7a"/><stop offset="1" stop-color="#2e8b57"/>
        </linearGradient>
      </defs>
      <path d="M0 560 Q 360 500 720 545 T 1440 530 V 900 H 0 Z" fill="rgba(74,144,217,0.14)"/>
      <path d="M0 640 Q 420 590 840 630 T 1440 620 V 900 H 0 Z" fill="url(#wind-field)" opacity="0.28"/>
      <path d="M0 720 Q 480 680 960 715 T 1440 705 V 900 H 0 Z" fill="url(#wind-field)" opacity="0.22"/>
    </svg>

    <!-- 上半：巨型积云团 + 云隙光柱 -->
    <svg class="yg-dx__cloud" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <defs>
        <radialGradient id="wind-puff" cx="0.4" cy="0.35" r="0.7">
          <stop offset="0" stop-color="#ffffff" stop-opacity="0.85"/><stop offset="1" stop-color="#eaf1f8" stop-opacity="0.1"/>
        </radialGradient>
        <linearGradient id="wind-shaft" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#fff7dd" stop-opacity="0.5"/><stop offset="1" stop-color="#fff7dd" stop-opacity="0"/>
        </linearGradient>
      </defs>
      <g class="yg-dx__drift">
        <circle cx="420" cy="180" r="130" fill="url(#wind-puff)"/>
        <circle cx="560" cy="150" r="150" fill="url(#wind-puff)"/>
        <circle cx="720" cy="190" r="120" fill="url(#wind-puff)"/>
        <circle cx="980" cy="140" r="160" fill="url(#wind-puff)"/>
        <circle cx="1160" cy="190" r="120" fill="url(#wind-puff)"/>
      </g>
      <g class="yg-dx__shafts" fill="url(#wind-shaft)">
        <path d="M500 240 l 40 0 l -70 320 l -60 0 Z"/>
        <path d="M820 240 l 46 0 l -60 340 l -66 0 Z"/>
        <path d="M1080 240 l 40 0 l -80 300 l -56 0 Z"/>
      </g>
    </svg>

    <!-- 气流线贯穿 -->
    <span v-for="(g, i) in gusts" :key="'gu'+i" class="yg-dx__p yg-dx__p--gust m-gust" :style="pStyle(g)"></span>
    <!-- 纸飞机滑翔 -->
    <svg class="yg-dx__plane" viewBox="0 0 44 30">
      <path d="M2 16 L42 2 L24 26 L18 18 Z" fill="none" stroke="#3a6ea5" stroke-width="2"/>
      <path d="M42 2 L18 18 L22 26" fill="none" stroke="#3a6ea5" stroke-width="1.4"/>
    </svg>
    <!-- 阳伞飘过 -->
    <svg class="yg-dx__parasol" viewBox="0 0 48 44">
      <path d="M4 20 Q 24 -4 44 20 Z" fill="#e2536b" opacity="0.6"/>
      <path d="M4 20 Q 24 12 44 20" fill="none" stroke="#b23a4e" stroke-width="1.6"/>
      <path d="M24 20 V 40" stroke="#7a4a2b" stroke-width="2"/>
    </svg>
    <!-- 草籽浮尘 -->
    <span v-for="(m, i) in motes" :key="'mo'+i" class="yg-dx__p yg-dx__p--mote m-rise" :style="pStyle(m)"></span>

    <div class="yg-dx__scrim"></div>
  </div>
</template>

<style scoped>
.yg-dx { position: absolute; inset: 0; }
.yg-dx__sky { position: absolute; inset: 0;
  background: linear-gradient(175deg, rgba(74,144,217,0.20) 0%, rgba(150,200,235,0.16) 40%, rgba(60,179,113,0.18) 100%); }
.yg-dx__land, .yg-dx__cloud { position: absolute; inset: 0; width: 100%; height: 100%; }
.yg-dx__drift { animation: yg-wind-drift 46s ease-in-out infinite; }
.yg-dx__shafts { animation: yg-wind-shimmer 7s ease-in-out infinite; transform-box: fill-box; transform-origin: top center; }
.yg-dx__plane { position: absolute; left: -8%; top: 30%; width: 46px; animation: yg-wind-glide 26s linear infinite; }
.yg-dx__parasol { position: absolute; left: -8%; top: 56%; width: 42px; animation: yg-wind-glide 34s linear infinite; animation-delay: -10s; }
.yg-dx__scrim { position: absolute; inset: 0;
  background: radial-gradient(60% 44% at 50% 40%, rgba(247,250,253,0.5) 0%, rgba(247,250,253,0) 72%); }

.yg-dx__p { position: absolute; will-change: transform; }
.yg-dx__p--mote { border-radius: 50%; background: #ffffff; }
.yg-dx__p--gust { height: 2px !important; border-radius: 3px; background: linear-gradient(90deg, transparent, rgba(255,255,255,0.9), transparent); }
.m-rise { animation-name: yg-wind-rise; animation-timing-function: linear; animation-iteration-count: infinite; animation-delay: var(--dl); }
.m-gust { animation-name: yg-wind-gustline; animation-timing-function: linear; animation-iteration-count: infinite; animation-delay: var(--dl); }

@keyframes yg-wind-drift { 0%,100% { transform: translateX(-24px); } 50% { transform: translateX(24px); } }
@keyframes yg-wind-shimmer { 0%,100% { opacity: 0.7; } 50% { opacity: 1; } }
@keyframes yg-wind-glide { 0% { transform: translate(-6vw,0) rotate(-4deg); } 50% { transform: translate(52vw,-6vh) rotate(3deg); } 100% { transform: translate(112vw,2vh) rotate(-4deg); } }
@keyframes yg-wind-rise { 0% { transform: translate(0,4vh); opacity: 0; } 20% { opacity: 1; } 100% { transform: translate(8vw,-34vh); opacity: 0; } }
@keyframes yg-wind-gustline { 0% { transform: translateX(-20vw) scaleX(0.4); opacity: 0; } 30% { opacity: 1; } 100% { transform: translateX(120vw) scaleX(1); opacity: 0; } }

@media (prefers-reduced-motion: reduce) {
  .yg-dx__drift, .yg-dx__shafts, .yg-dx__plane, .yg-dx__parasol, .yg-dx__p { animation: none !important; }
}
</style>
