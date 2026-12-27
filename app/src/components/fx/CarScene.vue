<script setup lang="ts">
// 🏎️ 跑车场景（阶段45）：低底盘跑车从屏外疾驰入（环境反射 + 车灯拖影），一次漂移甩尾留地面光带，
// 再加速冲出画面；背景霓虹赛道 + 城市夜景剪影，全程带引擎轰鸣的节奏性震动（transform 抖动）。
// 纯内联 SVG + CSS keyframes，零素材；火花/胎烟/尘土由 Canvas 引擎发射。
const props = defineProps<{ phase: number; beat: number }>();

/** 城市剪影的楼高（%）：固定数组而不是随机，避免每次重渲都跳一幢楼 */
const SKYLINE = [52, 78, 40, 92, 66, 84, 46, 70, 96, 58, 74, 44];
</script>

<template>
  <div class="sc sc--car" :data-phase="props.phase">
    <!-- 城市夜景剪影 + 霓虹地平线 -->
    <div class="sc__city">
      <b v-for="(h, i) in SKYLINE" :key="i" :style="{ height: `${h}%` }" />
    </div>
    <div class="sc__horizon" />

    <!-- 霓虹赛道：透视地面 + 循环流动的格线 -->
    <div class="sc__road">
      <div class="sc__lanes" :style="{ animationDuration: `${props.beat}ms` }" />
      <div class="sc__glow" />
    </div>

    <!-- 速度线：横向飞过的霓虹流光 -->
    <div class="sc__rush">
      <i v-for="n in 6" :key="n" :style="{ animationDelay: `${n * 70}ms`, animationDuration: `${props.beat * 2}ms` }" />
    </div>

    <!-- 主体：跑车（外层走位移，内层做震动/甩尾） -->
    <div class="sc__drive">
      <div class="sc__shake" :style="{ animationDuration: `${Math.max(60, props.beat / 3)}ms` }">
        <svg class="sc__car" viewBox="0 0 460 160" aria-hidden="true">
          <defs>
            <linearGradient id="yg-car-body" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stop-color="#ff7a90" />
              <stop offset="0.4" stop-color="#ff2d55" />
              <stop offset="1" stop-color="#7f0d22" />
            </linearGradient>
          </defs>
          <!-- 车灯拖影（前向光锥） -->
          <path class="sc__beam" d="M420 96 L460 78 L460 118 Z" fill="rgb(253 230 138 / 0.75)" />
          <!-- 车身：低底盘楔形 -->
          <path
            d="M28 118 C30 96 56 90 92 88 L150 62 C186 46 258 44 300 60 L354 84 C402 88 428 96 430 112 C432 126 414 130 386 130 L64 130 C40 130 26 128 28 118 Z"
            fill="url(#yg-car-body)"
            stroke="#ffd0d8"
            stroke-width="3"
          />
          <!-- 座舱玻璃 -->
          <path d="M168 66 C196 54 254 52 288 64 L312 82 L158 82 Z" fill="#0b1220" stroke="#93c5fd" stroke-width="3" />
          <!-- 环境反射高光条 -->
          <path d="M70 104 L400 104" stroke="rgb(255 255 255 / 0.5)" stroke-width="4" stroke-linecap="round" />
          <!-- 尾翼 -->
          <path d="M28 92 L6 78 L34 76 Z" fill="#facc15" stroke="#7f1d1d" stroke-width="2.5" />
          <!-- 轮毂（随阶段滚动） -->
          <g class="sc__wheel" :style="{ animationDuration: `${Math.max(120, props.beat / 2)}ms` }">
            <circle cx="128" cy="130" r="30" fill="#0b1220" stroke="#e5e7eb" stroke-width="5" />
            <path d="M128 104 L128 156 M102 130 L154 130 M108 110 L148 150 M148 110 L108 150" stroke="#94a3b8" stroke-width="4" />
          </g>
          <g class="sc__wheel" :style="{ animationDuration: `${Math.max(120, props.beat / 2)}ms` }">
            <circle cx="344" cy="130" r="30" fill="#0b1220" stroke="#e5e7eb" stroke-width="5" />
            <path d="M344 104 L344 156 M318 130 L370 130 M324 110 L364 150 M364 110 L324 150" stroke="#94a3b8" stroke-width="4" />
          </g>
        </svg>
        <!-- 甩尾地面光带 -->
        <div class="sc__skidmark" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.sc {
  position: absolute;
  inset: 0;
  pointer-events: none;
  overflow: hidden;
}

/* ---------- 夜景与赛道 ---------- */
.sc__city {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 42%;
  height: 24%;
  display: flex;
  align-items: flex-end;
  gap: 1.6vw;
  padding: 0 2vw;
  opacity: 0;
  transition: opacity 0.6s ease;
}
[data-phase="1"] .sc__city,
[data-phase="2"] .sc__city,
[data-phase="3"] .sc__city,
[data-phase="4"] .sc__city,
[data-phase="5"] .sc__city {
  opacity: 1;
}
.sc__city b {
  flex: 1;
  background: linear-gradient(to top, rgb(2 6 23 / 0.95), rgb(30 41 59 / 0.6));
  box-shadow: inset 0 0 0 1px rgb(56 189 248 / 0.16);
}
.sc__horizon {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 42%;
  height: 2px;
  background: linear-gradient(to right, transparent, #38bdf8, #facc15, #38bdf8, transparent);
  opacity: 0.8;
}
.sc__road {
  position: absolute;
  left: -10%;
  right: -10%;
  bottom: 0;
  height: 42%;
  background: linear-gradient(to bottom, rgb(10 6 24 / 0.9), rgb(30 8 40 / 0.96));
  transform: perspective(420px) rotateX(58deg);
  transform-origin: bottom center;
}
.sc__lanes {
  position: absolute;
  inset: 0;
  background: repeating-linear-gradient(to right, rgb(250 204 21 / 0.55) 0 6vw, transparent 6vw 14vw);
  animation: sc-road linear infinite;
  will-change: transform;
}
.sc__glow {
  position: absolute;
  inset: 0;
  background: radial-gradient(ellipse at 50% 0%, rgb(255 45 85 / 0.24), transparent 62%);
}

/* ---------- 速度线 ---------- */
.sc__rush {
  position: absolute;
  inset: 0;
  opacity: 0;
  transition: opacity 0.35s ease;
}
[data-phase="1"] .sc__rush,
[data-phase="3"] .sc__rush,
[data-phase="4"] .sc__rush {
  opacity: 1;
}
.sc__rush i {
  position: absolute;
  height: 3px;
  width: 44vw;
  border-radius: 9999px;
  background: linear-gradient(to left, transparent, rgb(56 189 248 / 0.9), transparent);
  animation: sc-rush linear infinite;
  will-change: transform, opacity;
}
.sc__rush i:nth-child(1) { top: 30%; }
.sc__rush i:nth-child(2) { top: 42%; width: 58vw; }
.sc__rush i:nth-child(3) { top: 52%; }
.sc__rush i:nth-child(4) { top: 64%; width: 34vw; }
.sc__rush i:nth-child(5) { top: 74%; }
.sc__rush i:nth-child(6) { top: 22%; width: 50vw; }

/* ---------- 跑车位移：疾驰入 → 甩尾 → 冲出 ---------- */
.sc__drive {
  position: absolute;
  left: 50%;
  bottom: 16%;
  width: min(62vw, 480px);
  transform: translate(-160vw, 0);
  transition: transform 1.2s cubic-bezier(0.1, 0.9, 0.2, 1);
  will-change: transform;
}
[data-phase="1"] .sc__drive {
  /* 疾驰入屏：入场段就剩车尾在屏外，避免前两秒只有空赛道 */
  transition-duration: 0.72s;
  transform: translate(-104%, 0) rotate(0deg);
}
[data-phase="2"] .sc__drive {
  transform: translate(-64%, 0) rotate(0deg);
}
/* 漂移甩尾：车头摆出、车身侧滑 */
[data-phase="3"] .sc__drive {
  transition-duration: 0.62s;
  transform: translate(-46%, -4%) rotate(-17deg);
}
/* 二段：回正并加速冲出 */
[data-phase="4"] .sc__drive {
  transition-duration: 0.9s;
  transition-timing-function: cubic-bezier(0.6, 0, 0.9, 0.3);
  transform: translate(150vw, 0) scaleX(1.14);
}
[data-phase="5"] .sc__drive {
  transform: translate(190vw, 0);
}
/* 引擎震动：全程高频微抖 */
.sc__shake {
  position: relative;
  animation: sc-vibrate linear infinite;
  will-change: transform;
}
.sc__car {
  width: 100%;
  height: auto;
  display: block;
}
.sc__beam {
  opacity: 0.75;
}
.sc__wheel {
  transform-box: fill-box;
  transform-origin: center;
  animation: sc-roll linear infinite;
}
/* 甩尾光带：高潮时才出现，贴地拉开 */
.sc__skidmark {
  position: absolute;
  left: -30%;
  right: -40%;
  bottom: -12%;
  height: 10px;
  border-radius: 9999px;
  background: linear-gradient(to right, transparent, rgb(253 230 138 / 0.85), rgb(255 45 85 / 0.6), transparent);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform 0.5s ease-out;
}
[data-phase="3"] .sc__skidmark {
  transform: scaleX(1);
}

@keyframes sc-road {
  from {
    transform: translateX(0);
  }
  to {
    transform: translateX(-14vw);
  }
}
@keyframes sc-rush {
  from {
    transform: translateX(120vw);
    opacity: 0;
  }
  25% {
    opacity: 1;
  }
  to {
    transform: translateX(-60vw);
    opacity: 0;
  }
}
@keyframes sc-roll {
  to {
    transform: rotate(360deg);
  }
}
@keyframes sc-vibrate {
  0% {
    transform: translate(0, 0);
  }
  25% {
    transform: translate(0.6px, -1px);
  }
  50% {
    transform: translate(0, 0.6px);
  }
  75% {
    transform: translate(-0.6px, -0.6px);
  }
  100% {
    transform: translate(0, 0);
  }
}
</style>
