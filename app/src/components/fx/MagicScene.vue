<script setup lang="ts">
// 🎵 魔音一号场景（阶段45）：平台专属荣誉标识——深色舞台 + 巨大 Y 字母立体火箭（流光/金属反光）
// + 环绕的声波律动线条与 EQ 竖条；旋转展示后尾焰拉长、加速升空直到消失。
// 纯内联 SVG + CSS keyframes，零素材；音符粒子由 Canvas 引擎发射。
const props = defineProps<{ phase: number; beat: number }>();
</script>

<template>
  <div class="sc sc--magic" :data-phase="props.phase">
    <!-- 深色舞台：顶部两道聚光灯锥 + 地面光池 -->
    <div class="sc__spot sc__spot--l" :style="{ animationDuration: `${props.beat * 8}ms` }" />
    <div class="sc__spot sc__spot--r" :style="{ animationDuration: `${props.beat * 10}ms` }" />
    <div class="sc__pool" />

    <!-- 声波律动：同心环 + 底部 EQ 竖条 -->
    <div class="sc__waves">
      <i v-for="n in 4" :key="n" :style="{ animationDelay: `${n * props.beat * 2}ms`, animationDuration: `${props.beat * 8}ms` }" />
    </div>
    <div class="sc__eq">
      <b v-for="n in 18" :key="n" :style="{ animationDelay: `${(n % 6) * 90}ms`, animationDuration: `${props.beat * 2}ms` }" />
    </div>

    <!-- 主体：Y 字母火箭 -->
    <div class="sc__launch">
      <div class="sc__spin3d" :style="{ animationDuration: `${props.beat * 6}ms` }">
        <svg class="sc__rocket" viewBox="0 0 200 380" aria-hidden="true">
          <defs>
            <linearGradient id="yg-magic-body" x1="0" y1="0" x2="1" y2="0">
              <stop offset="0" stop-color="#c7b8ff" />
              <stop offset="0.32" stop-color="#f5f3ff" />
              <stop offset="0.55" stop-color="#ffffff" />
              <stop offset="0.8" stop-color="#a5b4fc" />
              <stop offset="1" stop-color="#6d5bd0" />
            </linearGradient>
            <clipPath id="yg-magic-clip">
              <path d="M100 8 C132 62 142 118 142 190 L142 286 L58 286 L58 190 C58 118 68 62 100 8 Z" />
            </clipPath>
          </defs>
          <!-- 尾翼 -->
          <path d="M58 232 L18 320 L58 300 Z" fill="#8b5cf6" stroke="#ddd6fe" stroke-width="3" />
          <path d="M142 232 L182 320 L142 300 Z" fill="#8b5cf6" stroke="#ddd6fe" stroke-width="3" />
          <!-- 机身 -->
          <path d="M100 8 C132 62 142 118 142 190 L142 286 L58 286 L58 190 C58 118 68 62 100 8 Z" fill="url(#yg-magic-body)" stroke="#e9d5ff" stroke-width="3" />
          <!-- 舷窗 -->
          <circle cx="100" cy="86" r="15" fill="#0f172a" stroke="#22d3ee" stroke-width="4" />
          <!-- 品牌 Y 字母（金属反光靠渐变，不写 filter） -->
          <path d="M78 140 L100 186 L122 140" fill="none" stroke="#ffd45e" stroke-width="13" stroke-linecap="round" stroke-linejoin="round" />
          <path d="M100 186 L100 244" stroke="#ffd45e" stroke-width="13" stroke-linecap="round" />
          <path d="M100 190 L100 244" stroke="#fff3c4" stroke-width="4" stroke-linecap="round" opacity="0.85" />
          <!-- 喷嘴 -->
          <path d="M76 286 L124 286 L134 320 L66 320 Z" fill="#4c1d95" stroke="#c4b5fd" stroke-width="3" />
          <!-- 流光扫过：clipPath 内一条斜向高光带循环平移 -->
          <g clip-path="url(#yg-magic-clip)">
            <rect class="sc__gloss" x="-120" y="-60" width="70" height="500" fill="rgb(255 255 255 / 0.55)" transform="rotate(12 100 190)" :style="{ animationDuration: `${props.beat * 5}ms` }" />
          </g>
        </svg>
        <!-- 尾焰：高潮后拉长 -->
        <div class="sc__flame" :style="{ animationDuration: `${props.beat}ms` }" />
      </div>
    </div>

    <!-- 升空后的破空光环 -->
    <div v-if="props.phase >= 4" class="sc__break" :key="`b${props.phase}`" />
  </div>
</template>

<style scoped>
.sc {
  position: absolute;
  inset: 0;
  pointer-events: none;
  overflow: hidden;
}

/* ---------- 舞台光 ---------- */
.sc__spot {
  position: absolute;
  top: -6%;
  width: 26vw;
  height: 92%;
  background: linear-gradient(to bottom, rgb(139 92 246 / 0.42), rgb(139 92 246 / 0) 82%);
  clip-path: polygon(44% 0, 56% 0, 100% 100%, 0 100%);
  transform-origin: 50% 0;
  opacity: 0;
  transition: opacity 0.5s ease;
  will-change: transform;
}
.sc__spot--l {
  left: 12%;
  animation: sc-sweep-l ease-in-out infinite;
}
.sc__spot--r {
  right: 12%;
  background: linear-gradient(to bottom, rgb(34 211 238 / 0.36), rgb(34 211 238 / 0) 82%);
  animation: sc-sweep-r ease-in-out infinite;
}
[data-phase="1"] .sc__spot,
[data-phase="2"] .sc__spot,
[data-phase="3"] .sc__spot,
[data-phase="4"] .sc__spot,
[data-phase="5"] .sc__spot {
  opacity: 1;
}
.sc__pool {
  position: absolute;
  left: 50%;
  bottom: 10%;
  width: 60vw;
  height: 14vh;
  transform: translateX(-50%);
  background: radial-gradient(ellipse at center, rgb(167 139 250 / 0.4), transparent 70%);
  opacity: 0;
  transition: opacity 0.6s ease;
}
[data-phase="2"] .sc__pool,
[data-phase="3"] .sc__pool {
  opacity: 1;
}

/* ---------- 火箭与升空 ---------- */
.sc__launch {
  position: absolute;
  left: 50%;
  top: 48%;
  width: min(40vw, 300px);
  transform: translate(-50%, -50%);
  transition: transform 1.9s cubic-bezier(0.5, 0, 0.9, 0.4), opacity 0.4s linear;
  will-change: transform;
}
[data-phase="1"] .sc__launch {
  transform: translate(-50%, -34%) scale(0.62);
  opacity: 0.2;
}
[data-phase="2"] .sc__launch {
  transform: translate(-50%, -50%) scale(1);
  opacity: 1;
}
/* 高潮：加速升空直到消失（位移出屏 + 拉伸出鞘感） */
[data-phase="3"] .sc__launch {
  transform: translate(-50%, -168%) scaleY(1.22);
  opacity: 0;
}
[data-phase="4"] .sc__launch,
[data-phase="5"] .sc__launch {
  transform: translate(-50%, -220%) scaleY(1.3);
  opacity: 0;
}
/* 旋转展示：靠 scaleX 振荡做"绕立轴转"的金属反光感 */
.sc__spin3d {
  position: relative;
  transform-origin: 50% 60%;
  animation: sc-turn ease-in-out infinite;
  will-change: transform;
}
.sc__rocket {
  width: 100%;
  height: auto;
  display: block;
}
.sc__gloss {
  animation: sc-gloss linear infinite;
}
.sc__flame {
  position: absolute;
  left: 50%;
  bottom: -6%;
  width: 26%;
  height: 22%;
  transform: translateX(-50%);
  background: linear-gradient(to bottom, #fff6d8, #22d3ee 40%, transparent);
  clip-path: polygon(30% 0, 70% 0, 52% 100%, 48% 100%);
  filter: none;
  animation: sc-flicker ease-in-out infinite;
  opacity: 0.75;
}
[data-phase="3"] .sc__flame {
  height: 52%;
  opacity: 1;
}

/* ---------- 声波律动 ---------- */
.sc__waves {
  position: absolute;
  left: 50%;
  top: 48%;
  width: 0;
  height: 0;
}
.sc__waves i {
  position: absolute;
  left: 0;
  top: 0;
  width: 34vmin;
  height: 34vmin;
  margin: -17vmin 0 0 -17vmin;
  border: 2px solid rgb(34 211 238 / 0.5);
  border-radius: 50%;
  animation: sc-sonar linear infinite;
  will-change: transform, opacity;
}
.sc__eq {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 16%;
  display: flex;
  align-items: flex-end;
  justify-content: space-around;
  opacity: 0;
  transition: opacity 0.5s ease;
}
[data-phase="2"] .sc__eq,
[data-phase="3"] .sc__eq,
[data-phase="4"] .sc__eq {
  opacity: 0.8;
}
.sc__eq b {
  width: 2.2vw;
  height: 22%;
  background: linear-gradient(to top, #8b5cf6, #22d3ee);
  border-radius: 9999px 9999px 0 0;
  transform-origin: bottom center;
  animation: sc-bounce ease-in-out infinite;
  will-change: transform;
}

/* ---------- 破空光环 ---------- */
.sc__break {
  position: absolute;
  left: 50%;
  top: 18%;
  width: 22vmin;
  height: 22vmin;
  border-radius: 50%;
  border: 4px solid rgb(224 242 254 / 0.8);
  transform: translate(-50%, -50%);
  animation: sc-break 1.1s ease-out forwards;
}

@keyframes sc-sweep-l {
  0%,
  100% {
    transform: rotate(-13deg);
  }
  50% {
    transform: rotate(9deg);
  }
}
@keyframes sc-sweep-r {
  0%,
  100% {
    transform: rotate(12deg);
  }
  50% {
    transform: rotate(-10deg);
  }
}
@keyframes sc-turn {
  0%,
  100% {
    transform: scaleX(1) rotate(-2deg);
  }
  25% {
    transform: scaleX(0.62) rotate(0deg);
  }
  50% {
    transform: scaleX(1) rotate(2deg);
  }
  75% {
    transform: scaleX(0.62) rotate(0deg);
  }
}
@keyframes sc-gloss {
  from {
    transform: translateX(0);
  }
  to {
    transform: translateX(420px);
  }
}
@keyframes sc-flicker {
  0%,
  100% {
    transform: translateX(-50%) scaleY(1);
    opacity: 0.72;
  }
  50% {
    transform: translateX(-50%) scaleY(1.35);
    opacity: 1;
  }
}
@keyframes sc-sonar {
  from {
    transform: scale(0.2);
    opacity: 0.85;
  }
  to {
    transform: scale(2.6);
    opacity: 0;
  }
}
@keyframes sc-bounce {
  0%,
  100% {
    transform: scaleY(0.5);
  }
  50% {
    transform: scaleY(2.4);
  }
}
@keyframes sc-break {
  from {
    opacity: 0.9;
    transform: translate(-50%, -50%) scale(0.2);
  }
  to {
    opacity: 0;
    transform: translate(-50%, -50%) scale(5);
  }
}
</style>
