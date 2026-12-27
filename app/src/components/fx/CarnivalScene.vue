<script setup lang="ts">
// 🎡 美年华场景（阶段45）：高饱和红金全屏庆典——中央旋转的摩天轮（辐条 + 吊舱 + 灯串）+ 放射光 + 彩带帘幕。
// 纯内联 SVG + CSS keyframes，零素材。粒子（彩带/礼花/金币）由 FxStage 的 Canvas 引擎负责，这里只做主体与氛围。
// phase：0 未开始 → 1 入场 → 2 展示 → 3 高潮 → 4 二段 → 5 退场（由 FxStage 按 FX_DEFS.marks 推进）。
const props = defineProps<{ phase: number; beat: number }>();
</script>

<template>
  <div class="sc sc--carnival" :data-phase="props.phase">
    <!-- 放射状扩散光：conic 渐变慢转，高潮再叠一层反向转 -->
    <div class="sc__rays" :style="{ animationDuration: `${props.beat * 16}ms` }" />
    <div class="sc__rays sc__rays--b" :style="{ animationDuration: `${props.beat * 22}ms` }" />

    <!-- 主体：摩天轮 -->
    <div class="sc__ride">
      <div class="sc__ride-in">
        <svg class="sc__wheel" viewBox="0 0 420 420" aria-hidden="true">
          <!-- 支架 -->
          <path d="M210 210 L150 400 M210 210 L270 400 M120 400 L300 400" stroke="#b4862b" stroke-width="10" stroke-linecap="round" fill="none" />
          <g class="sc__spin" :style="{ animationDuration: `${props.beat * 8}ms` }">
            <circle cx="210" cy="200" r="168" fill="none" stroke="#ffd45e" stroke-width="7" />
            <circle cx="210" cy="200" r="140" fill="none" stroke="#ff3b47" stroke-width="4" />
            <!-- 12 根辐条 + 吊舱 -->
            <g v-for="i in 12" :key="i">
              <line
                x1="210"
                y1="200"
                :x2="210 + 168 * Math.cos((i * Math.PI) / 6)"
                :y2="200 + 168 * Math.sin((i * Math.PI) / 6)"
                stroke="#fff6d8"
                stroke-width="3"
                opacity="0.8"
              />
              <circle
                :cx="210 + 168 * Math.cos((i * Math.PI) / 6)"
                :cy="200 + 168 * Math.sin((i * Math.PI) / 6)"
                r="15"
                :fill="i % 2 ? '#ff3b47' : '#ffd45e'"
                stroke="#7c3a00"
                stroke-width="2.5"
              />
            </g>
          </g>
          <circle cx="210" cy="200" r="22" fill="#ff8a3d" stroke="#fff6d8" stroke-width="4" />
        </svg>
      </div>
      <!-- 顶部彩旗帘幕 -->
      <div class="sc__flags">
        <i v-for="n in 14" :key="n" :style="{ animationDelay: `${n * 60}ms` }" />
      </div>
    </div>

    <!-- 高潮：金环外扩 + 灯泡串闪 -->
    <div v-if="props.phase >= 3" class="sc__pulse" :key="`p${props.phase}`" />
    <div class="sc__bulbs">
      <b v-for="n in 20" :key="n" :style="{ animationDelay: `${(n % 7) * 90}ms` }" />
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

/* ---------- 放射光 ---------- */
.sc__rays {
  position: absolute;
  left: 50%;
  top: 44%;
  width: 160vmax;
  height: 160vmax;
  transform: translate(-50%, -50%);
  background: repeating-conic-gradient(from 0deg, rgb(255 212 94 / 0.18) 0deg 5deg, transparent 5deg 16deg);
  border-radius: 50%;
  opacity: 0;
  transition: opacity 0.7s ease;
  animation: sc-spin linear infinite;
}
.sc__rays--b {
  background: repeating-conic-gradient(from 0deg, rgb(255 59 71 / 0.14) 0deg 3deg, transparent 3deg 20deg);
  animation-direction: reverse;
}
[data-phase="1"] .sc__rays,
[data-phase="2"] .sc__rays,
[data-phase="3"] .sc__rays,
[data-phase="4"] .sc__rays,
[data-phase="5"] .sc__rays {
  opacity: 1;
}
[data-phase="5"] .sc__rays {
  opacity: 0.4;
}

/* ---------- 摩天轮 ---------- */
.sc__ride {
  position: absolute;
  left: 50%;
  top: 44%;
  width: min(72vw, 520px);
  transform: translate(-50%, -50%);
}
/* 入场用外层缩放（内层负责自转，两层分开才不会互相吃掉 transform） */
.sc__ride-in {
  transform: scale(0.18);
  opacity: 0;
  transition: transform 1.1s cubic-bezier(0.2, 1.35, 0.4, 1), opacity 0.5s ease;
  will-change: transform;
}
[data-phase="1"] .sc__ride-in,
[data-phase="2"] .sc__ride-in,
[data-phase="3"] .sc__ride-in,
[data-phase="4"] .sc__ride-in,
[data-phase="5"] .sc__ride-in {
  transform: scale(1);
  opacity: 1;
}
[data-phase="3"] .sc__ride-in {
  transform: scale(1.12);
}
[data-phase="4"] .sc__ride-in {
  transform: scale(1.04);
}
.sc__wheel {
  width: 100%;
  height: auto;
  display: block;
  filter: none;
}
.sc__spin {
  transform-box: fill-box;
  transform-origin: center;
  animation: sc-spin linear infinite;
  will-change: transform;
}

/* ---------- 彩旗与灯泡 ---------- */
.sc__flags {
  position: absolute;
  left: -14%;
  right: -14%;
  top: -22%;
  display: flex;
  justify-content: space-between;
}
.sc__flags i {
  width: 0;
  height: 0;
  border-left: 12px solid transparent;
  border-right: 12px solid transparent;
  border-top: 22px solid #ff3b47;
  transform-origin: top center;
  animation: sc-sway 1.6s ease-in-out infinite;
  opacity: 0.9;
}
.sc__flags i:nth-child(2n) {
  border-top-color: #ffd45e;
}
.sc__flags i:nth-child(3n) {
  border-top-color: #ff8a3d;
}
.sc__bulbs {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 6%;
  display: flex;
  justify-content: space-around;
}
.sc__bulbs b {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: #fff6d8;
  animation: sc-blink 0.9s ease-in-out infinite;
}

/* ---------- 高潮金环 ---------- */
.sc__pulse {
  position: absolute;
  left: 50%;
  top: 44%;
  width: 30vmin;
  height: 30vmin;
  border-radius: 50%;
  border: 6px solid rgb(255 212 94 / 0.85);
  transform: translate(-50%, -50%);
  animation: sc-pulse 1s ease-out forwards;
}

@keyframes sc-spin {
  to {
    transform: rotate(360deg);
  }
}
/* rays 自带 translate：旋转要包在 translate 之后，否则中心会漂 */
.sc__rays {
  animation-name: sc-spin-rays;
}
.sc__rays--b {
  animation-name: sc-spin-rays;
  animation-direction: reverse;
}
@keyframes sc-spin-rays {
  from {
    transform: translate(-50%, -50%) rotate(0deg);
  }
  to {
    transform: translate(-50%, -50%) rotate(360deg);
  }
}
@keyframes sc-sway {
  0%,
  100% {
    transform: rotate(-6deg);
  }
  50% {
    transform: rotate(6deg);
  }
}
@keyframes sc-blink {
  0%,
  100% {
    opacity: 0.25;
    transform: scale(0.8);
  }
  50% {
    opacity: 1;
    transform: scale(1.25);
  }
}
@keyframes sc-pulse {
  from {
    opacity: 0.9;
    transform: translate(-50%, -50%) scale(0.3);
  }
  to {
    opacity: 0;
    transform: translate(-50%, -50%) scale(3.6);
  }
}
</style>
