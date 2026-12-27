<script setup lang="ts">
import { ref, computed, watchEffect, onUnmounted } from "vue";
import { useI18n } from "vue-i18n";
import { formatDuration } from "../utils/time";

const { t } = useI18n();

const props = defineProps<{
  /** 起始时刻（Date.now() ms）；0 表示尚未开始，显示 00:00:00.000 */
  startAt: number;
  /** 结束时刻（提交确认时冻结）；>0 时停止走动并显示最终用时 */
  stopAt?: number;
}>();

// 逐帧刷新的当前时刻：毫秒读数需要高频更新
const now = ref(Date.now());
let raf = 0;

const stopped = computed(() => (props.stopAt ?? 0) > 0);

const elapsed = computed(() => {
  if (!props.startAt) return 0;
  const end = stopped.value ? (props.stopAt as number) : now.value;
  return Math.max(0, end - props.startAt);
});

const display = computed(() => formatDuration(elapsed.value, true));

// 运行中才跑动画帧；冻结或卸载时自动停止，避免无谓重绘
watchEffect((onCleanup) => {
  if (stopped.value) return;
  let alive = true;
  const loop = () => {
    if (!alive) return;
    now.value = Date.now();
    raf = requestAnimationFrame(loop);
  };
  raf = requestAnimationFrame(loop);
  const resync = () => {
    now.value = Date.now();
  };
  // WebView2 后台会节流：回到前台立即补一次读数
  document.addEventListener("visibilitychange", resync);
  onCleanup(() => {
    alive = false;
    cancelAnimationFrame(raf);
    document.removeEventListener("visibilitychange", resync);
  });
});

onUnmounted(() => cancelAnimationFrame(raf));
</script>

<template>
  <!-- 计时胶囊：呼吸圆点 + hh:mm:ss.mmm（正计时，提交确认后冻结） -->
  <span class="yg-timer" :class="{ 'yg-timer--stopped': stopped }" :title="display">
    <span class="yg-timer-dot" aria-hidden="true"></span>
    <span class="yg-timer-text">⏱ {{ display }}</span>
    <span v-if="stopped" class="yg-timer-tag">✔ {{ t("test.stopped") }}</span>
  </span>
</template>

<style scoped>
/* 外观在此组件内自持；呼吸动画复用 style.css 全局的 .yg-timer-dot + @keyframes yg-pulse */
.yg-timer {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 5px 14px;
  border-radius: 9999px;
  background: var(--t-timer-bg);
  border: 1.5px solid var(--t-timer-bd);
  color: var(--t-timer-fg);
  box-shadow: 0 3px 10px rgba(37, 99, 235, 0.12);
}
/* 等宽数字 + 固定最小宽度：读数跳动时胶囊宽度不变 */
.yg-timer-text {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-variant-numeric: tabular-nums;
  font-size: 1rem;
  font-weight: 800;
  letter-spacing: 0.02em;
  min-width: 12ch;
  text-align: center;
}
.yg-timer-tag {
  font-size: 0.72rem;
  font-weight: 700;
  color: var(--t-green2);
  white-space: nowrap;
}
/* 提交确认后：停止呼吸动画并转为中性静态样式，明确表示计时已结束 */
.yg-timer--stopped {
  background: var(--t-timer-stopped-bg);
  border-color: var(--t-faint2);
  color: var(--t-heading2);
  box-shadow: none;
}
.yg-timer--stopped .yg-timer-dot {
  animation: none;
  background: var(--t-muted);
  box-shadow: none;
}
</style>
