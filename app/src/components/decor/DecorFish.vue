<script setup lang="ts">
/**
 * fish 大鱼海棠「土楼环海·海棠漫天」（new_theme.md §二.1）。
 * 三层纵深：远·水墨远山+倒悬星河 → 中·巨型福建土楼环楼(暖窗光)+漂浮云海 → 近·海棠花瓣飘落+锦鲤线稿游过。
 * 配色 朱红#c0392b→青绿#1a7f6b→深蓝#1b2a4a 160° + 金 #d4a017。地标自底部拔起,hero 上中区留亮天空保证文字可读。
 */
import { scatter, pStyle } from "../../utils/decor";

const petals = scatter({ count: 16, y: [-8, 60], size: [12, 24], dur: [14, 24], op: [0.22, 0.5], rot: 60, salt: 3 });
const koi = scatter({ count: 3, x: [-10, 40], y: [66, 82], size: [46, 68], dur: [40, 58], op: [0.16, 0.28], salt: 5 });
const stars = scatter({ count: 14, x: [4, 96], y: [4, 34], size: [2, 5], dur: [3, 6], op: [0.24, 0.6], salt: 9 });
</script>

<template>
  <div class="yg-dx yg-dx--fish">
    <!-- 远景：160° 海天渐变 + 倒悬星空微光 -->
    <div class="yg-dx__sky"></div>
    <svg class="yg-dx__far" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <!-- 水墨远山 -->
      <path d="M0 300 Q 220 210 440 280 T 900 250 T 1440 290 V 900 H 0 Z" fill="rgba(27,42,74,0.14)"/>
      <path d="M0 360 Q 320 300 640 350 T 1120 330 T 1440 360 V 900 H 0 Z" fill="rgba(27,42,74,0.10)"/>
    </svg>

    <!-- 中景：巨型土楼环楼（底部拔起 · 暖窗光 · 缓浮） -->
    <svg class="yg-dx__mid" viewBox="0 0 1440 900" preserveAspectRatio="xMidYMid slice">
      <defs>
        <linearGradient id="fish-tulou" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#c0392b"/><stop offset="1" stop-color="#1b2a4a"/>
        </linearGradient>
        <radialGradient id="fish-glow" cx="0.5" cy="0.5" r="0.5">
          <stop offset="0" stop-color="#ffd27a" stop-opacity="0.9"/><stop offset="1" stop-color="#ffd27a" stop-opacity="0"/>
        </radialGradient>
      </defs>
      <g class="yg-dx__float">
        <!-- 环楼主体：椭圆环（土楼环形,3/4 视） -->
        <ellipse cx="720" cy="640" rx="360" ry="150" fill="url(#fish-tulou)" opacity="0.4"/>
        <ellipse cx="720" cy="600" rx="360" ry="140" fill="none" stroke="#d4a017" stroke-width="4" opacity="0.5"/>
        <ellipse cx="720" cy="600" rx="230" ry="88" fill="rgba(27,42,74,0.5)" stroke="#d4a017" stroke-width="2.5" opacity="0.5"/>
        <!-- 重檐屋顶 -->
        <path d="M370 560 Q 720 470 1070 560 L 1010 585 Q 720 505 430 585 Z" fill="#8b2f22" opacity="0.5"/>
        <path d="M430 585 Q 720 505 1010 585 L 960 605 Q 720 535 480 605 Z" fill="#6d2419" opacity="0.5"/>
        <!-- 暖窗光点 -->
        <g class="yg-dx__windows" fill="url(#fish-glow)">
          <circle v-for="n in 11" :key="'w'+n" :cx="410 + n * 58" cy="612" r="10"/>
        </g>
      </g>
      <!-- 漂浮灯笼 -->
      <g class="yg-dx__lantern" fill="#e8853c" opacity="0.5">
        <rect x="300" y="360" width="20" height="26" rx="6"/><rect x="1120" y="300" width="16" height="22" rx="5"/><rect x="980" y="420" width="14" height="20" rx="5"/>
      </g>
    </svg>

    <!-- 近景：锦鲤线稿游过（左→右横漂） -->
    <svg v-for="(f, i) in koi" :key="'koi'+i" class="yg-dx__koi" :style="pStyle(f)" viewBox="0 0 40 24">
      <path d="M4 12 Q 16 3 28 12 Q 16 21 4 12 Z M28 12 l 8 -6 v 12 z" fill="none" stroke="#c0392b" stroke-width="1.6" opacity="0.7"/>
      <circle cx="10" cy="11" r="1.4" fill="#c0392b"/>
    </svg>

    <!-- 海棠花瓣飘落（朱红/粉金） -->
    <span v-for="(p, i) in petals" :key="'pt'+i" class="yg-dx__p yg-dx__p--petal m-fall" :style="pStyle(p)"></span>
    <!-- 星空微光呼吸 -->
    <span v-for="(s, i) in stars" :key="'st'+i" class="yg-dx__p yg-dx__p--star m-twinkle" :style="pStyle(s)"></span>

    <!-- hero scrim：上中区柔光,压住花瓣/星河保证标题+角色可读,不拦点击 -->
    <div class="yg-dx__scrim"></div>
  </div>
</template>

<style scoped>
.yg-dx { position: absolute; inset: 0; }
.yg-dx__sky { position: absolute; inset: 0;
  background: linear-gradient(160deg, rgba(192,57,43,0.16) 0%, rgba(26,127,107,0.14) 46%, rgba(27,42,74,0.26) 100%); }
.yg-dx__far, .yg-dx__mid { position: absolute; inset: 0; width: 100%; height: 100%; }
.yg-dx__float { animation: yg-fish-float 12s ease-in-out infinite; transform-box: fill-box; transform-origin: center; }
.yg-dx__lantern { animation: yg-fish-drift 20s ease-in-out infinite; }
.yg-dx__windows circle { animation: yg-fish-flick 4.5s ease-in-out infinite; }
.yg-dx__koi { position: absolute; animation: yg-fish-swim linear infinite; }
.yg-dx__scrim { position: absolute; inset: 0;
  background: radial-gradient(58% 46% at 50% 34%, rgba(247,250,253,0.42) 0%, rgba(247,250,253,0) 70%); }

.yg-dx__p { position: absolute; will-change: transform; }
.yg-dx__p--petal { border-radius: 60% 20% 60% 20%; background: radial-gradient(circle at 32% 30%, #f4a58c, #c0392b); }
.yg-dx__p--star { border-radius: 50%; background: #ffe6a8; }
.m-fall { animation-name: yg-fish-fall; animation-timing-function: linear; animation-iteration-count: infinite; animation-delay: var(--dl); }
.m-twinkle { animation-name: yg-fish-twinkle; animation-timing-function: ease-in-out; animation-iteration-count: infinite; animation-delay: var(--dl); }

@keyframes yg-fish-fall { 0% { transform: translate(0,-14vh) rotate(var(--sw)); } 100% { transform: translate(10vw,116vh) rotate(calc(var(--sw) + 220deg)); } }
@keyframes yg-fish-swim { 0% { transform: translate(-14vw,0); } 50% { transform: translate(52vw,-6vh); } 100% { transform: translate(122vw,0); } }
@keyframes yg-fish-float { 0%,100% { transform: translateY(0); } 50% { transform: translateY(-12px); } }
@keyframes yg-fish-drift { 0%,100% { transform: translateX(0); } 50% { transform: translateX(48px); } }
@keyframes yg-fish-twinkle { 0%,100% { opacity: 0.24; } 50% { opacity: 0.7; } }
@keyframes yg-fish-flick { 0%,100% { opacity: 0.55; } 45% { opacity: 1; } }

@media (prefers-reduced-motion: reduce) {
  .yg-dx__float, .yg-dx__lantern, .yg-dx__windows circle, .yg-dx__koi, .yg-dx__p { animation: none !important; }
}
</style>
