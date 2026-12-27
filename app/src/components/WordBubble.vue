<script setup lang="ts">
// 单词泡泡（阶段34）：鲸鱼吐出的大泡泡卡片,整词主胶囊+音标/词性/含义胶囊;名词追加 gender 胶囊。
// theme_role §C：尾泡链按当前主题发声出口 spoutAnchor 分三档（上/中/下）指向出口竖直位置。
import { computed } from "vue";
import type { RandomWordDto } from "../types";
import { useThemeStore } from "../stores/themeStore";
import { THEME_CONFIGS } from "../themes/themeConfigs";

const props = defineProps<{ word: RandomWordDto; leaving: boolean }>();

// 泡泡高 ≈140px（padding 14.4+16 + 主胶囊 ~52 + 行距 10 + 信息胶囊行 ~30）;档位偏移为 viewBox y 的粗略像素映射
const BUBBLE_H = 140;
const tailStyle = computed(() => {
  const y = THEME_CONFIGS[useThemeStore().theme].character.spoutAnchor.y;
  const tier = y <= 45 ? "up" : y <= 105 ? "mid" : "down";
  // 首泡距泡泡底沿：下档贴底(现款 -10),中档按出口高度映射,上档升至泡泡顶;min() 防长内容穿顶
  const t1 = tier === "down" ? "-10px" : tier === "mid" ? `min(${y - 80}px, ${BUBBLE_H - 12}px)` : `${BUBBLE_H - 20}px`;
  const t2 = tier === "down" ? "-20px" : tier === "mid" ? `min(${y - 68}px, ${BUBBLE_H - 6}px)` : `${BUBBLE_H - 8}px`;
  return { "--tail-ref-1": t1, "--tail-ref-2": t2 };
});

// gender 实心三色（与选冠词/学习卡同色系）;非名词不显示
const genderCls = computed(() => {
  const g = props.word.gender;
  return g && ["der", "die", "das"].includes(g) ? `yg-gender-${g}` : null;
});
</script>

<template>
  <div class="yg-bubble" :class="{ 'yg-bubble--out': leaving }" :style="tailStyle" role="status">
    <!-- 整词主胶囊 -->
    <div class="flex justify-center">
      <span class="yg-bubble__word">{{ word.germanWord }}</span>
    </div>
    <!-- 信息胶囊行：音标 / 词性 / (名词)gender / 中英含义 -->
    <div class="mt-2.5 flex flex-wrap justify-center gap-1.5">
      <span v-if="word.phonetic" class="yg-bubble__pill bg-indigo-50 text-indigo-700 font-semibold tabular-nums">
        {{ word.phonetic }}
      </span>
      <span v-if="word.wordClass" class="yg-bubble__pill bg-violet-50 text-violet-700 font-bold">
        {{ word.wordClass }}
      </span>
      <span v-if="genderCls" class="yg-bubble__pill text-white font-extrabold" :class="genderCls">
        {{ word.gender }}
      </span>
      <span v-if="word.meaningZh" class="yg-bubble__pill bg-blue-50 text-blue-800 font-bold">
        {{ word.meaningZh }}
      </span>
      <span v-if="word.meaningEn" class="yg-bubble__pill bg-cyan-50 text-cyan-800 font-semibold">
        {{ word.meaningEn }}
      </span>
    </div>
    <!-- 泡泡尾：朝鲸鱼喷口的两串小泡 -->
    <span class="yg-bubble__tail yg-bubble__tail--1" />
    <span class="yg-bubble__tail yg-bubble__tail--2" />
  </div>
</template>

<style scoped>
/* 大泡泡：半透明白+天蓝描边,弹性冒出后轻轻漂浮；限宽 280 保证紧贴鲸鱼左侧时不超出最左模块 */
.yg-bubble {
  position: relative;
  width: 280px;
  padding: 0.9rem 1.1rem 1rem;
  border-radius: 2rem;
  background: var(--t-bubble-bg);
  border: 2px solid var(--t-bubble-bd);
  box-shadow: 0 10px 30px var(--t-bubble-glow), inset 0 0 22px var(--t-bubble-inner);
  animation: yg-bubble-in 0.45s cubic-bezier(0.34, 1.56, 0.64, 1) both,
    yg-bubble-bob 2.6s ease-in-out 0.5s infinite;
  transition: opacity 0.8s ease, transform 0.8s ease;
}
/* 泡泡高光点（左上角一抹白弧） */
.yg-bubble::before {
  content: "";
  position: absolute;
  left: 16px;
  top: 10px;
  width: 26px;
  height: 10px;
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.9);
  transform: rotate(-18deg);
  pointer-events: none;
}
/* 4 秒后慢慢消失：上浮淡出 */
.yg-bubble--out {
  opacity: 0;
  transform: translateY(-26px) scale(0.92);
  animation-play-state: paused;
}
.yg-bubble__word {
  display: inline-block;
  padding: 0.35rem 1rem;
  border-radius: 1rem;
  background: var(--t-bubble-word-grad);
  color: #fff;
  font-weight: 800;
  font-size: 1.4rem;
  line-height: 1.35;
  letter-spacing: 0.02em;
  text-align: center;
  box-shadow: 0 3px 10px var(--t-bubble-word-shadow);
  overflow-wrap: anywhere;
}
.yg-bubble__pill {
  display: inline-flex;
  align-items: center;
  padding: 0.2rem 0.7rem;
  border-radius: 9999px;
  font-size: 0.85rem;
  line-height: 1.3;
}
/* 泡泡尾串（布在右侧,指向左侧角色的发声出口;竖直位置由 --tail-ref-* 按主题三档给定,
   下档 = 原鲸鱼水位线（bottom -10/-20 → top calc(100%+…)）像素一致 */
.yg-bubble__tail {
  position: absolute;
  border-radius: 50%;
  background: var(--t-bubble-tail);
  border: 1.5px solid var(--t-bubble-bd);
}
.yg-bubble__tail--1 {
  width: 14px;
  height: 14px;
  right: 26px;
  top: calc(100% + var(--tail-ref-1, -10px));
}
.yg-bubble__tail--2 {
  width: 8px;
  height: 8px;
  right: 10px;
  top: calc(100% + var(--tail-ref-2, -20px));
}
@keyframes yg-bubble-in {
  from {
    opacity: 0;
    transform: translateY(34px) scale(0.2);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}
@keyframes yg-bubble-bob {
  0%,
  100% {
    transform: translateY(0);
  }
  50% {
    transform: translateY(-6px);
  }
}
</style>
