<script setup lang="ts">
// 🛳️ 邮轮场景（阶段45）：多层豪华游轮从屏幕下方缓缓驶入（船体灯火通明 + 烟囱轻烟 + 两侧浪花），
// 横穿屏幕时甲板升起烟花、探照灯光束扫射；背景星空海面，节奏舒缓、体量大。
// 纯内联 SVG + CSS keyframes，零素材；浪花/轻烟/烟花粒子由 Canvas 引擎发射。
const props = defineProps<{ phase: number; beat: number }>();

/** 甲板舷窗：三层，每层灯数不同（写死数组，逐帧渲染稳定） */
const DECKS = [
  { y: 150, n: 12 },
  { y: 172, n: 14 },
  { y: 194, n: 16 },
];
</script>

<template>
  <div class="sc sc--cruise" :data-phase="props.phase">
    <!-- 星空 + 海面 -->
    <div class="sc__stars" />
    <div class="sc__moon" />
    <div class="sc__sea">
      <div class="sc__wave sc__wave--a" :style="{ animationDuration: `${props.beat * 6}ms` }" />
      <div class="sc__wave sc__wave--b" :style="{ animationDuration: `${props.beat * 9}ms` }" />
      <div class="sc__glint" :style="{ animationDuration: `${props.beat * 4}ms` }" />
    </div>

    <!-- 探照灯光束（高潮起扫射） -->
    <div class="sc__beams">
      <i :style="{ animationDuration: `${props.beat * 6}ms` }" />
      <i :style="{ animationDuration: `${props.beat * 7}ms` }" />
    </div>

    <!-- 主体：游轮（外层走航线，内层做摇荡） -->
    <div class="sc__lane">
      <div class="sc__roll" :style="{ animationDuration: `${props.beat * 6}ms` }">
        <svg class="sc__ship" viewBox="0 0 620 300" aria-hidden="true">
          <defs>
            <linearGradient id="yg-cruise-hull" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stop-color="#f8fafc" />
              <stop offset="0.55" stop-color="#cbd5e1" />
              <stop offset="1" stop-color="#1e3a8a" />
            </linearGradient>
          </defs>
          <!-- 船体 -->
          <path d="M60 210 L560 210 L520 272 L112 272 Z" fill="url(#yg-cruise-hull)" stroke="#e2e8f0" stroke-width="4" />
          <path d="M60 210 L560 210 L552 226 L68 226 Z" fill="#be123c" opacity="0.85" />
          <!-- 上层建筑：三层甲板 -->
          <rect x="120" y="140" width="380" height="72" rx="8" fill="#f1f5f9" stroke="#cbd5e1" stroke-width="3" />
          <rect x="158" y="108" width="300" height="36" rx="6" fill="#e2e8f0" stroke="#cbd5e1" stroke-width="3" />
          <rect x="196" y="78" width="212" height="32" rx="6" fill="#dbeafe" stroke="#93c5fd" stroke-width="3" />
          <!-- 舷窗灯阵 -->
          <g class="sc__portholes">
            <template v-for="(d, di) in DECKS" :key="di">
              <circle
                v-for="i in d.n"
                :key="`${di}-${i}`"
                :cx="140 + i * (360 / (d.n + 1))"
                :cy="d.y"
                r="5.4"
                fill="#fde68a"
                :style="{ animationDelay: `${(i % 5) * 120 + di * 60}ms` }"
              />
            </template>
          </g>
          <!-- 烟囱（冒轻烟） -->
          <path d="M250 46 L290 46 L282 80 L258 80 Z" fill="#1e3a8a" stroke="#93c5fd" stroke-width="3" />
          <path d="M330 46 L370 46 L362 80 L338 80 Z" fill="#be123c" stroke="#fecdd3" stroke-width="3" />
          <!-- 桅杆与雷达 -->
          <path d="M420 78 L420 34 M404 44 L436 44" stroke="#94a3b8" stroke-width="4" stroke-linecap="round" />
          <circle cx="420" cy="30" r="5" fill="#fde68a" />
          <!-- 船头锚与灯 -->
          <circle cx="536" cy="196" r="6" fill="#fde68a" />
          <circle cx="86" cy="196" r="6" fill="#fde68a" />
        </svg>
        <!-- 烟囱轻烟 -->
        <div class="sc__smoke">
          <i v-for="n in 3" :key="n" :style="{ animationDelay: `${n * 700}ms`, animationDuration: `${props.beat * 8}ms` }" />
        </div>
      </div>
    </div>

    <!-- 船头劈浪的白沫 -->
    <div class="sc__foam sc__foam--l" />
    <div class="sc__foam sc__foam--r" />
  </div>
</template>

<style scoped>
.sc {
  position: absolute;
  inset: 0;
  pointer-events: none;
  overflow: hidden;
}

/* ---------- 星空与海面 ---------- */
.sc__stars {
  position: absolute;
  inset: 0 0 42% 0;
  background-image: radial-gradient(1.6px 1.6px at 12% 22%, rgb(255 255 255 / 0.9), transparent),
    radial-gradient(1.4px 1.4px at 34% 12%, rgb(255 255 255 / 0.7), transparent),
    radial-gradient(1.8px 1.8px at 58% 26%, rgb(255 255 255 / 0.85), transparent),
    radial-gradient(1.2px 1.2px at 72% 9%, rgb(255 255 255 / 0.65), transparent),
    radial-gradient(1.6px 1.6px at 88% 20%, rgb(255 255 255 / 0.8), transparent),
    radial-gradient(1.3px 1.3px at 22% 34%, rgb(255 255 255 / 0.6), transparent),
    radial-gradient(1.5px 1.5px at 46% 6%, rgb(255 255 255 / 0.75), transparent);
  opacity: 0;
  transition: opacity 1.2s ease;
}
[data-phase="1"] .sc__stars,
[data-phase="2"] .sc__stars,
[data-phase="3"] .sc__stars,
[data-phase="4"] .sc__stars,
[data-phase="5"] .sc__stars {
  opacity: 1;
}
.sc__moon {
  position: absolute;
  right: 12%;
  top: 12%;
  width: 12vmin;
  height: 12vmin;
  border-radius: 50%;
  background: radial-gradient(circle at 38% 34%, #fffbeb, #fcd34d 68%, #b45309);
  box-shadow: 0 0 60px 20px rgb(252 211 77 / 0.25);
  opacity: 0;
  transition: opacity 1.4s ease;
}
[data-phase="2"] .sc__moon,
[data-phase="3"] .sc__moon,
[data-phase="4"] .sc__moon,
[data-phase="5"] .sc__moon {
  opacity: 0.9;
}
.sc__sea {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 44%;
  background: linear-gradient(to bottom, rgb(8 20 48 / 0.85), rgb(3 8 24 / 0.96));
  overflow: hidden;
}
.sc__wave {
  position: absolute;
  left: -20%;
  right: -20%;
  height: 24%;
  background: linear-gradient(to bottom, rgb(96 165 250 / 0.24), transparent);
  border-radius: 44% 56% 0 0 / 100% 100% 0 0;
  animation: sc-swell ease-in-out infinite;
  will-change: transform;
}
.sc__wave--a {
  bottom: 44%;
}
.sc__wave--b {
  bottom: 18%;
  opacity: 0.7;
}
.sc__glint {
  position: absolute;
  left: 20%;
  right: 20%;
  bottom: 62%;
  height: 2px;
  background: linear-gradient(to right, transparent, rgb(253 230 138 / 0.7), transparent);
  animation: sc-glint-x ease-in-out infinite;
}

/* ---------- 探照灯 ---------- */
.sc__beams {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 30%;
  height: 70%;
  opacity: 0;
  transition: opacity 0.7s ease;
}
[data-phase="3"] .sc__beams,
[data-phase="4"] .sc__beams,
[data-phase="5"] .sc__beams {
  opacity: 1;
}
.sc__beams i {
  position: absolute;
  bottom: 0;
  left: 50%;
  width: 9vw;
  height: 130%;
  background: linear-gradient(to top, rgb(253 230 138 / 0.38), transparent 82%);
  clip-path: polygon(46% 100%, 54% 100%, 100% 0, 0 0);
  transform-origin: bottom center;
  animation: sc-search ease-in-out infinite;
  will-change: transform;
}
.sc__beams i:nth-child(2) {
  animation-direction: reverse;
  background: linear-gradient(to top, rgb(147 197 253 / 0.34), transparent 82%);
}

/* ---------- 游轮船体 ---------- */
.sc__lane {
  position: absolute;
  left: 50%;
  bottom: 16%;
  width: min(88vw, 720px);
  transform: translate(-50%, 78%);
  transition: transform 2.4s cubic-bezier(0.22, 0.7, 0.3, 1);
  will-change: transform;
}
[data-phase="1"] .sc__lane {
  transform: translate(-58%, 78%);
}
[data-phase="2"] .sc__lane {
  transform: translate(-52%, 10%);
}
[data-phase="3"] .sc__lane,
[data-phase="4"] .sc__lane {
  transform: translate(-50%, 6%);
}
[data-phase="5"] .sc__lane {
  transform: translate(-44%, 10%);
}
.sc__roll {
  position: relative;
  animation: sc-roll-ship ease-in-out infinite;
  will-change: transform;
}
.sc__ship {
  width: 100%;
  height: auto;
  display: block;
}
.sc__portholes circle {
  animation: sc-wink 2.2s ease-in-out infinite;
}
.sc__smoke {
  position: absolute;
  left: 43%;
  top: 6%;
  width: 12%;
  height: 24%;
}
.sc__smoke i {
  position: absolute;
  left: 0;
  bottom: 0;
  width: 30px;
  height: 30px;
  border-radius: 50%;
  background: rgb(226 232 240 / 0.28);
  animation: sc-chimney linear infinite;
  will-change: transform, opacity;
}
.sc__smoke i:nth-child(2) {
  left: 40%;
}
.sc__smoke i:nth-child(3) {
  left: 70%;
}

/* ---------- 船头白沫 ---------- */
.sc__foam {
  position: absolute;
  bottom: 15%;
  width: 16vw;
  height: 5vh;
  border-radius: 9999px;
  background: radial-gradient(ellipse at center, rgb(232 244 255 / 0.5), transparent 70%);
  opacity: 0;
  transition: opacity 0.8s ease;
}
.sc__foam--l {
  left: 6%;
}
.sc__foam--r {
  right: 6%;
}
[data-phase="2"] .sc__foam,
[data-phase="3"] .sc__foam,
[data-phase="4"] .sc__foam,
[data-phase="5"] .sc__foam {
  opacity: 1;
}

@keyframes sc-swell {
  0%,
  100% {
    transform: translateX(-3%) scaleY(1);
  }
  50% {
    transform: translateX(3%) scaleY(1.22);
  }
}
@keyframes sc-glint-x {
  0%,
  100% {
    transform: translateX(-6vw);
    opacity: 0.4;
  }
  50% {
    transform: translateX(6vw);
    opacity: 0.9;
  }
}
@keyframes sc-search {
  0%,
  100% {
    transform: translateX(-50%) rotate(-34deg);
  }
  50% {
    transform: translateX(-50%) rotate(34deg);
  }
}
@keyframes sc-roll-ship {
  0%,
  100% {
    transform: translateY(0) rotate(-0.8deg);
  }
  50% {
    transform: translateY(-9px) rotate(0.9deg);
  }
}
@keyframes sc-wink {
  0%,
  100% {
    opacity: 0.4;
  }
  50% {
    opacity: 1;
  }
}
@keyframes sc-chimney {
  from {
    transform: translate(0, 0) scale(0.5);
    opacity: 0.5;
  }
  to {
    transform: translate(-4vw, -16vh) scale(2.2);
    opacity: 0;
  }
}
</style>
