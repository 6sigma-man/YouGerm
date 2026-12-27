<script setup lang="ts">
// ✈️ 私人飞机场景（阶段45）：流线公务机侧滑入屏（金属高光 + 舷窗暖光 + 尾部长烟迹），
// 绕屏一圈后中央悬停向下喷洒金币，背景是渐变蓝天 + 夜景跑道灯带。
// 纯内联 SVG + CSS keyframes，零素材；金币/烟迹粒子由 Canvas 引擎发射（FxStage 的 rig 回调）。
const props = defineProps<{ phase: number; beat: number }>();
</script>

<template>
  <div class="sc sc--jet" :data-phase="props.phase">
    <!-- 天空渐变 + 云带 -->
    <div class="sc__sky" />
    <div class="sc__cloud sc__cloud--a" :style="{ animationDuration: `${props.beat * 24}ms` }" />
    <div class="sc__cloud sc__cloud--b" :style="{ animationDuration: `${props.beat * 32}ms` }" />

    <!-- 主体：飞机（外层负责航线位移，内层负责俯仰与悬停抖动） -->
    <div class="sc__route">
      <div class="sc__bank" :style="{ animationDuration: `${props.beat * 8}ms` }">
        <!-- 尾烟：三段渐隐的拖影 -->
        <div class="sc__trail"><i /><i /><i /></div>
        <svg class="sc__plane" viewBox="0 0 420 170" aria-hidden="true">
          <defs>
            <linearGradient id="yg-jet-body" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stop-color="#ffffff" />
              <stop offset="0.42" stop-color="#dbe7f5" />
              <stop offset="0.62" stop-color="#8fa9c6" />
              <stop offset="1" stop-color="#5b7ba0" />
            </linearGradient>
          </defs>
          <!-- 尾翼与主翼 -->
          <path d="M64 96 L20 22 L52 24 L96 78 Z" fill="#b9cee6" stroke="#eef4fb" stroke-width="3" />
          <path d="M212 92 L160 152 L206 148 L252 96 Z" fill="#a9c1dc" stroke="#eef4fb" stroke-width="3" />
          <!-- 机身：流线公务机（机头右侧） -->
          <path
            d="M392 78 C408 84 412 96 396 104 L120 122 C86 124 62 118 60 104 C58 90 82 84 120 84 Z"
            fill="url(#yg-jet-body)"
            stroke="#f3c96b"
            stroke-width="3"
          />
          <!-- 驾驶舱风挡 + 舷窗暖光 -->
          <path d="M362 84 C378 86 386 92 384 98 L356 100 Z" fill="#0f172a" stroke="#dbe7f5" stroke-width="2" />
          <g class="sc__windows">
            <circle v-for="n in 9" :key="n" :cx="300 - n * 24" cy="94" r="4.6" fill="#f3c96b" :style="{ animationDelay: `${n * 70}ms` }" />
          </g>
          <!-- 发动机 -->
          <ellipse cx="196" cy="118" rx="26" ry="10" fill="#6b8bb0" stroke="#dbe7f5" stroke-width="2.5" />
        </svg>
      </div>
    </div>

    <!-- 夜景跑道灯带 + 中央降落光圈（悬停阶段亮起） -->
    <div class="sc__runway">
      <b v-for="n in 22" :key="n" :style="{ animationDelay: `${(n % 6) * 110}ms`, animationDuration: `${props.beat * 2}ms` }" />
    </div>
    <div v-if="props.phase >= 3" class="sc__halo" />
    <!-- 金币落地的光斑 -->
    <div v-if="props.phase >= 3" class="sc__floorlight" />
  </div>
</template>

<style scoped>
.sc {
  position: absolute;
  inset: 0;
  pointer-events: none;
  overflow: hidden;
}

/* ---------- 天空与云 ---------- */
.sc__sky {
  position: absolute;
  inset: 0;
  background: linear-gradient(to bottom, rgb(30 58 138 / 0.55), rgb(56 130 246 / 0.28) 46%, rgb(8 15 34 / 0.72));
  opacity: 0;
  transition: opacity 0.8s ease;
}
[data-phase="1"] .sc__sky,
[data-phase="2"] .sc__sky,
[data-phase="3"] .sc__sky,
[data-phase="4"] .sc__sky,
[data-phase="5"] .sc__sky {
  opacity: 1;
}
.sc__cloud {
  position: absolute;
  height: 12vh;
  width: 46vw;
  border-radius: 9999px;
  background: linear-gradient(to bottom, rgb(226 232 240 / 0.3), transparent);
  animation: sc-drift linear infinite;
  will-change: transform;
}
.sc__cloud--a {
  top: 26%;
}
.sc__cloud--b {
  top: 58%;
  height: 9vh;
  width: 60vw;
  opacity: 0.7;
}

/* ---------- 航线：滑入 → 绕屏 → 悬停 → 飞离 ---------- */
.sc__route {
  position: absolute;
  left: 50%;
  top: 40%;
  width: min(70vw, 560px);
  transform: translate(-140vw, 18%) rotate(8deg);
  transition: transform 1.7s cubic-bezier(0.25, 0.9, 0.3, 1);
  will-change: transform;
}
[data-phase="1"] .sc__route {
  /* 入场段就要露出大半机身：停在左半屏（-140vw 会让前三秒只剩空天） */
  transition-duration: 1.4s;
  transform: translate(-104%, -6%) rotate(4deg);
}
/* 绕屏一圈：从右上掠到中心 */
[data-phase="2"] .sc__route {
  transform: translate(-52%, -34%) rotate(-6deg);
}
[data-phase="3"] .sc__route,
[data-phase="4"] .sc__route {
  transform: translate(-50%, -40%) rotate(0deg);
}
[data-phase="5"] .sc__route {
  transform: translate(120vw, -14%) rotate(6deg);
}
.sc__bank {
  position: relative;
  animation: sc-hover ease-in-out infinite;
  will-change: transform;
}
.sc__plane {
  width: 100%;
  height: auto;
  display: block;
}
.sc__windows circle {
  animation: sc-wink 1.4s ease-in-out infinite;
}

/* ---------- 尾烟拖影 ---------- */
.sc__trail {
  position: absolute;
  right: 96%;
  top: 52%;
  width: 120%;
  height: 10%;
}
.sc__trail i {
  position: absolute;
  right: 0;
  top: 0;
  height: 100%;
  border-radius: 9999px;
  background: linear-gradient(to left, rgb(255 255 255 / 0.5), transparent);
}
.sc__trail i:nth-child(1) {
  width: 60%;
  opacity: 0.55;
}
.sc__trail i:nth-child(2) {
  width: 88%;
  top: -34%;
  height: 66%;
  opacity: 0.32;
}
.sc__trail i:nth-child(3) {
  width: 112%;
  top: 44%;
  height: 54%;
  opacity: 0.22;
}

/* ---------- 跑道灯与光圈 ---------- */
.sc__runway {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 7%;
  height: 3px;
  display: flex;
  justify-content: space-between;
  padding: 0 4vw;
}
.sc__runway b {
  width: 12px;
  height: 12px;
  margin-top: -5px;
  border-radius: 50%;
  background: #fde68a;
  animation: sc-wink ease-in-out infinite;
}
.sc__halo {
  position: absolute;
  left: 50%;
  top: 46%;
  width: 44vmin;
  height: 44vmin;
  transform: translate(-50%, -50%);
  border-radius: 50%;
  background: radial-gradient(circle, rgb(243 201 107 / 0.28), transparent 68%);
  animation: sc-breathe 2.4s ease-in-out infinite;
}
.sc__floorlight {
  position: absolute;
  left: 50%;
  bottom: 10%;
  width: 62vw;
  height: 12vh;
  transform: translateX(-50%);
  background: radial-gradient(ellipse at center, rgb(253 230 138 / 0.3), transparent 72%);
}

@keyframes sc-drift {
  from {
    transform: translateX(120vw);
  }
  to {
    transform: translateX(-70vw);
  }
}
@keyframes sc-hover {
  0%,
  100% {
    transform: translateY(0) rotate(-1deg);
  }
  50% {
    transform: translateY(-10px) rotate(1.4deg);
  }
}
@keyframes sc-wink {
  0%,
  100% {
    opacity: 0.35;
  }
  50% {
    opacity: 1;
  }
}
@keyframes sc-breathe {
  0%,
  100% {
    transform: translate(-50%, -50%) scale(1);
    opacity: 0.8;
  }
  50% {
    transform: translate(-50%, -50%) scale(1.12);
    opacity: 1;
  }
}
</style>
