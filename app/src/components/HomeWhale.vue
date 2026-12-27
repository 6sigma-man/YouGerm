<script setup lang="ts">
// 首页大角色壳（阶段34 + theme_role 改版）：菜单页吉祥物,点击吐出单词泡泡（交互由父组件驱动）。
// 图形经 ThemeCharacter 按主题分发;本壳保留 240px 尺寸、漂浮/鼓身动画、hover 暂停与点击契约。
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useGrowthStore } from "../stores/growthStore";
import ThemeCharacter from "./ThemeCharacter.vue";

const props = defineProps<{ speaking?: boolean; blowing?: boolean }>();
defineEmits<{ blow: [] }>();

const { t } = useI18n();
const growth = useGrowthStore();
const stage = computed(() => growth.stage);
</script>

<template>
  <ThemeCharacter
    size="home"
    :speaking="props.speaking"
    :blowing="props.blowing"
    :stage="stage"
    class="yg-hwhale select-none"
    :class="{ 'yg-hwhale--blow': props.blowing }"
    role="button"
    :aria-label="t('select.whaleHint')"
    :title="t('select.whaleHint')"
    @click="$emit('blow')"
  />
</template>

<style scoped>
/* 首页大角色：明显大于卡片区点读,轻轻漂浮待击（规则作用于穿透后的角色根 svg） */
.yg-hwhale {
  width: 240px;
  height: auto;
  cursor: pointer;
  filter: drop-shadow(0 10px 18px var(--w-hwhale-shadow));
  animation: yg-hwhale-idle 3.4s ease-in-out infinite;
  transition: transform 0.15s ease;
}
.yg-hwhale:hover {
  animation-play-state: paused;
  transform: scale(1.04);
}
/* 无黑色矩形焦点框：不以 tabindex 接入键盘，点击/聚焦均不画 outline */
.yg-hwhale,
.yg-hwhale:focus,
.yg-hwhale:focus-visible {
  outline: none;
}
/* 吐泡泡瞬间：鼓一下劲 */
.yg-hwhale--blow {
  animation: yg-hwhale-blow 0.5s ease;
}
@keyframes yg-hwhale-idle {
  0%, 100% { transform: translateY(0); }
  50% { transform: translateY(-5px); }
}
@keyframes yg-hwhale-blow {
  0% { transform: scale(1); }
  40% { transform: scale(1.08) translateY(-4px); }
  100% { transform: scale(1); }
}
</style>
