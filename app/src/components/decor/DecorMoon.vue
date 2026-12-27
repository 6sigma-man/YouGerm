<script setup lang="ts">
/**
 * moon 秦时明月「咸阳宫阙·剑气长空」（new_theme.md §二.2）。
 * 三层纵深：远·墨色远山+巨月 → 中·层叠秦汉宫阙(飞檐斗拱)+机关齿轮塔 → 近·竹叶飘落+剑气细线划空+飞鸟掠过。
 * 配色 青灰#4a5a6a→墨黑#1a1f26→赭石#6b4a2b + 暗金#b8860b。宫阙底部拔起,上中留月夜亮空供 hero 文字。
 */
import { scatter, pStyle } from "../../utils/decor";

const leaves = scatter({ count: 15, y: [-6, 54], size: [12, 22], dur: [13, 22], op: [0.22, 0.46], rot: 70, salt: 4 });
const birds = scatter({ count: 4, x: [-8, 30], y: [18, 40], size: [22, 34], dur: [30, 46], op: [0.22, 0.4], salt: 6 });
const qi = scatter({ count: 6, x: [8, 92], y: [12, 46], size: [60, 130], dur: [6, 11], op: [0.14, 0.32], salt: 8 });
</script>

<template>
  <div class="yg-dx yg-dx--moon">
    <div class="yg-dx__sky"></div>
    <!-- 远景：巨月 + 墨色远山 -->
    <svg class="yg-dx__far" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <defs>
        <radialGradient id="moon-disc" cx="0.5" cy="0.5" r="0.5">
          <stop offset="0" stop-color="#f7f0d8" stop-opacity="0.9"/><stop offset="0.7" stop-color="#e7dcae" stop-opacity="0.55"/><stop offset="1" stop-color="#e7dcae" stop-opacity="0"/>
        </radialGradient>
      </defs>
      <circle class="yg-dx__moonglow" cx="1050" cy="220" r="200" fill="url(#moon-disc)"/>
      <circle cx="1050" cy="220" r="118" fill="#f3ecd4" opacity="0.5"/>
      <path d="M0 420 Q 260 320 520 400 T 1040 360 T 1440 410 V 900 H 0 Z" fill="rgba(26,31,38,0.16)"/>
      <path d="M0 500 Q 360 430 720 490 T 1440 470 V 900 H 0 Z" fill="rgba(26,31,38,0.12)"/>
    </svg>

    <!-- 中景：层叠宫阙 + 齿轮塔 -->
    <svg class="yg-dx__mid" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <defs>
        <linearGradient id="moon-pal" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#3a4656"/><stop offset="1" stop-color="#1a1f26"/>
        </linearGradient>
      </defs>
      <g class="yg-dx__palace" fill="url(#moon-pal)" opacity="0.46">
        <!-- 三级台基重檐宫阙(自底部拔起) -->
        <path d="M560 900 V 640 H 880 V 900 Z"/>
        <path d="M520 640 l 40 -46 h 320 l 40 46 Z"/>
        <path d="M500 600 Q 720 560 940 600 l -30 20 Q 720 585 530 620 Z"/>
        <path d="M600 560 V 470 H 840 V 560 Z"/>
        <path d="M576 470 l 30 -38 h 258 l 30 38 Z"/>
        <path d="M640 432 V 372 H 800 V 432 Z"/>
        <path d="M620 372 Q 720 344 820 372 l -22 16 Q 720 362 642 388 Z"/>
        <!-- 侧殿 -->
        <path d="M360 900 V 720 H 520 V 900 Z"/>
        <path d="M340 720 l 30 -34 h 140 l 30 34 Z"/>
        <path d="M920 900 V 720 H 1080 V 900 Z"/>
        <path d="M900 720 l 30 -34 h 150 l 30 34 Z"/>
      </g>
      <!-- 暗金飞檐描线 -->
      <g stroke="#b8860b" stroke-width="2.5" fill="none" opacity="0.4">
        <path d="M500 600 Q 720 560 940 600"/><path d="M620 372 Q 720 344 820 372"/>
      </g>
      <!-- 机关齿轮塔（外层 g 持 translate 定位,内层 g 仅 CSS rotate——避开 transform 覆盖坑） -->
      <g transform="translate(240 560)">
        <g class="yg-dx__cog" fill="none" stroke="#b8860b" stroke-width="6" opacity="0.36">
          <circle r="46"/><circle r="16"/>
          <path v-for="a in 8" :key="'c1'+a" :d="`M0 -46 L0 -60`" :transform="`rotate(${a*45})`"/>
        </g>
      </g>
      <g transform="translate(1200 520)">
        <g class="yg-dx__cog yg-dx__cog--rev" fill="none" stroke="#6b4a2b" stroke-width="5" opacity="0.34">
          <circle r="34"/><circle r="12"/>
          <path v-for="a in 8" :key="'c2'+a" :d="`M0 -34 L0 -46`" :transform="`rotate(${a*45})`"/>
        </g>
      </g>
      <!-- 宫灯暖光呼吸 -->
      <g class="yg-dx__lanterns" fill="#ffb84d">
        <circle cx="470" cy="640" r="9"/><circle cx="970" cy="640" r="9"/><circle cx="720" cy="470" r="8"/>
      </g>
    </svg>

    <!-- 剑气细线划空 -->
    <span v-for="(q, i) in qi" :key="'qi'+i" class="yg-dx__p yg-dx__p--qi m-qi" :style="pStyle(q)"></span>
    <!-- 飞鸟剪影掠过 -->
    <svg v-for="(b, i) in birds" :key="'bd'+i" class="yg-dx__bird" :style="pStyle(b)" viewBox="0 0 40 16">
      <path d="M2 10 Q 10 2 18 10 Q 26 2 34 10" fill="none" stroke="#1a1f26" stroke-width="1.8"/>
    </svg>
    <!-- 竹叶飘落 -->
    <span v-for="(l, i) in leaves" :key="'lf'+i" class="yg-dx__p yg-dx__p--leaf m-fall" :style="pStyle(l)"></span>

    <div class="yg-dx__scrim"></div>
  </div>
</template>

<style scoped>
.yg-dx { position: absolute; inset: 0; }
.yg-dx__sky { position: absolute; inset: 0;
  background: linear-gradient(165deg, rgba(74,90,106,0.16) 0%, rgba(26,31,38,0.20) 55%, rgba(107,74,43,0.16) 100%); }
.yg-dx__far, .yg-dx__mid { position: absolute; inset: 0; width: 100%; height: 100%; }
.yg-dx__moonglow { animation: yg-moon-halo 9s ease-in-out infinite; transform-box: fill-box; transform-origin: center; }
.yg-dx__cog { transform-box: fill-box; transform-origin: center; animation: yg-moon-spin 40s linear infinite; }
.yg-dx__cog--rev { animation-direction: reverse; animation-duration: 30s; }
.yg-dx__lanterns circle { animation: yg-moon-breathe 4s ease-in-out infinite; }
.yg-dx__bird { position: absolute; animation: yg-moon-fly linear infinite; }
.yg-dx__scrim { position: absolute; inset: 0;
  background: radial-gradient(56% 44% at 50% 32%, rgba(247,250,253,0.4) 0%, rgba(247,250,253,0) 70%); }

.yg-dx__p { position: absolute; will-change: transform; }
.yg-dx__p--leaf { border-radius: 0 60% 0 60%; background: linear-gradient(120deg, #4a6a3a, #2f4a24); }
.yg-dx__p--qi { height: 1.5px !important; border-radius: 2px; background: linear-gradient(90deg, transparent, #cdd6e0, transparent); }
.m-fall { animation-name: yg-moon-fall; animation-timing-function: linear; animation-iteration-count: infinite; animation-delay: var(--dl); }
.m-qi { animation-name: yg-moon-qistreak; animation-timing-function: ease-out; animation-iteration-count: infinite; animation-delay: var(--dl); }

@keyframes yg-moon-fall { 0% { transform: translate(0,-12vh) rotate(var(--sw)); } 100% { transform: translate(-8vw,114vh) rotate(calc(var(--sw) + 200deg)); } }
@keyframes yg-moon-fly { 0% { transform: translate(-12vw,0); } 100% { transform: translate(118vw,-8vh); } }
@keyframes yg-moon-spin { to { transform: rotate(360deg); } }
@keyframes yg-moon-halo { 0%,100% { opacity: 0.85; } 50% { opacity: 1; } }
@keyframes yg-moon-breathe { 0%,100% { opacity: 0.5; } 50% { opacity: 1; } }
@keyframes yg-moon-qistreak { 0% { transform: translateX(0) scaleX(0.2); opacity: 0; } 40% { opacity: 1; } 100% { transform: translateX(140px) scaleX(1); opacity: 0; } }

@media (prefers-reduced-motion: reduce) {
  .yg-dx__moonglow, .yg-dx__cog, .yg-dx__lanterns circle, .yg-dx__bird, .yg-dx__p { animation: none !important; }
}
</style>
