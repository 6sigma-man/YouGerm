<script setup lang="ts">
// 全局装饰层：可爱动物线稿（鲸鱼/飞鸟/小鱼/云朵/爱心/星星/瓢虫）+ 季节叠层（阶段33 批次8）
// 纯定位 fixed + pointer-events:none，位于内容之下，不干扰任何交互。
import SeasonDecor from "./SeasonDecor.vue";
</script>

<template>
  <div class="yg-animals" aria-hidden="true">
    <!-- 月份主题皮肤：落叶/飘雪/彩蛋/气泡（10月当前可见落叶） -->
    <SeasonDecor />
    <!-- 鲸鱼：左下角主视觉 -->
    <svg class="yg-an yg-an--whale" viewBox="0 0 120 80" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
      <path d="M16 54C16 32 34 20 56 22c20 2 32 14 32 28 0 8-8 12-18 12H30c-9 0-13-4-14-8Z" />
      <path d="M88 50c8-8 16-8 20-14-8-4-16 0-22 8" />
      <path d="M50 16c-2-6 0-10 2-13M62 16c2-6 0-10-2-13M56 14V4" />
      <circle cx="34" cy="42" r="1.8" fill="currentColor" stroke="none" />
      <path d="M28 52c4 3 9 3 14 1" />
    </svg>

    <!-- 飞鸟：右上两只 -->
    <svg class="yg-an yg-an--bird1" viewBox="0 0 44 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round">
      <path d="M2 20C10 6 18 8 22 16 26 8 34 6 42 20" />
    </svg>
    <svg class="yg-an yg-an--bird2" viewBox="0 0 44 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round">
      <path d="M2 20C10 6 18 8 22 16 26 8 34 6 42 20" />
    </svg>

    <!-- 小鱼：左上 -->
    <svg class="yg-an yg-an--fish" viewBox="0 0 56 40" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
      <path d="M4 20c8-12 26-12 34 0-8 12-26 12-34 0Z" />
      <path d="M38 20 50 11v18L38 20Z" />
      <circle cx="14" cy="18" r="1.8" fill="currentColor" stroke="none" />
      <path d="M24 14c3 3 3 9 0 12" />
    </svg>

    <!-- 云朵：右下 -->
    <svg class="yg-an yg-an--cloud" viewBox="0 0 56 36" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
      <path d="M12 30c-7 0-9-8-3-11-2-8 8-12 13-7 4-7 15-5 15 3 7 0 9 8 3 12-4 2-20 3-25 0Z" />
    </svg>

    <!-- 爱心：左上角 -->
    <svg class="yg-an yg-an--heart" viewBox="0 0 40 40" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
      <path d="M20 34C8 26 4 18 8 12c4-5 11-3 12 3 1-6 8-8 12-3 4 6 0 14-12 22Z" />
    </svg>

    <!-- 星星：底部 -->
    <svg class="yg-an yg-an--star" viewBox="0 0 40 40" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linejoin="round">
      <path d="M20 4 24 14l11 1-9 7 3 11-9-6-9 6 3-11-9-7 11-1Z" />
    </svg>

    <!-- 瓢虫：右下角 -->
    <svg class="yg-an yg-an--ladybug" viewBox="0 0 44 48" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
      <circle cx="22" cy="30" r="14" />
      <path d="M22 16v28" />
      <circle cx="15" cy="26" r="2" fill="currentColor" stroke="none" />
      <circle cx="29" cy="26" r="2" fill="currentColor" stroke="none" />
      <circle cx="15" cy="36" r="2" fill="currentColor" stroke="none" />
      <circle cx="29" cy="36" r="2" fill="currentColor" stroke="none" />
      <circle cx="22" cy="11" r="6" />
      <path d="M18 6 14 2M26 6l4-4" />
    </svg>
  </div>
</template>

<style scoped>
.yg-animals {
  position: fixed;
  inset: 0;
  z-index: -1;
  pointer-events: none;
  overflow: hidden;
}
.yg-an {
  position: absolute;
  opacity: 0.16;
}
.yg-an--whale {
  left: 3%;
  bottom: 5%;
  width: 168px;
  color: var(--t-an-whale);
  animation: yg-drift 9s ease-in-out infinite alternate;
}
.yg-an--fish {
  left: 6%;
  top: 26%;
  width: 76px;
  color: var(--t-an-fish);
  animation: yg-drift 7s ease-in-out infinite alternate;
}
.yg-an--bird1 {
  right: 18%;
  top: 8%;
  width: 86px;
  color: var(--t-an-bird1);
  animation: yg-fly 5s ease-in-out infinite alternate;
}
.yg-an--bird2 {
  right: 7%;
  top: 17%;
  width: 54px;
  color: var(--t-an-bird2);
  animation: yg-fly 6.5s ease-in-out infinite alternate-reverse;
}
.yg-an--cloud {
  right: 5%;
  bottom: 12%;
  width: 120px;
  color: var(--t-an-cloud);
  animation: yg-drift 11s ease-in-out infinite alternate;
}
.yg-an--heart {
  left: 4%;
  top: 11%;
  width: 44px;
  color: var(--t-an-heart);
}
.yg-an--star {
  left: 24%;
  bottom: 6%;
  width: 38px;
  color: var(--t-an-star);
}
.yg-an--ladybug {
  right: 26%;
  bottom: 4%;
  width: 52px;
  color: var(--t-an-ladybug);
}

@keyframes yg-drift {
  from {
    transform: translateY(-6px);
  }
  to {
    transform: translateY(8px);
  }
}
@keyframes yg-fly {
  from {
    transform: translate(-8px, 4px);
  }
  to {
    transform: translate(10px, -6px);
  }
}

@media (prefers-reduced-motion: reduce) {
  .yg-an {
    animation: none;
  }
}
</style>
