<script setup lang="ts">
// 点读角色壳（阶段32 + theme_role 改版）：坐在单词卡上的吉祥物,点击整个身体朗读单词。
// 图形按主题经 ThemeCharacter 分发（whale=原蓝鲸,其余主题=各自动画角色）；
// 本壳保留：发音体系（audioKey 优先本地音频,缺音降级)、成长体型/阶段注入、尺寸与 hover/active 契约。
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { message } from "../utils/notify";
import { speakGermanFile, shouldWarnNoVoice } from "../utils/tts";
import { useGrowthStore } from "../stores/growthStore";
import ThemeCharacter from "./ThemeCharacter.vue";

const props = defineProps<{ word: string; audioKey?: string | null }>();

const { t } = useI18n();
const speaking = ref(false);

const growth = useGrowthStore();
const stage = computed(() => growth.stage);

// 体型加成→宽度经 CSS 变量传入（保留 640px 断点的两档基准宽）
const whaleStyle = computed(() => ({
  "--yg-whale-w": `${Math.round(160 * (1 + growth.sizeBonus))}px`,
  "--yg-whale-w-sm": `${Math.round(184 * (1 + growth.sizeBonus))}px`,
}));

function speak() {
  const r = speakGermanFile(props.word, props.audioKey, {
    onStart: () => (speaking.value = true),
    onEnd: () => (speaking.value = false),
  });
  if (r !== "ok") {
    speaking.value = false;
    if (r === "no-voice" && shouldWarnNoVoice()) message.warning(t("tts.noVoice"));
    if (r === "unsupported") message.warning(t("tts.noVoice"));
  }
}
</script>

<template>
  <ThemeCharacter
    size="speaker"
    :speaking="speaking"
    :stage="stage"
    class="yg-whale shrink-0 select-none"
    :style="whaleStyle"
    role="button"
    :aria-label="t('tts.speakHint')"
    :title="t('tts.speakHint')"
    @click="speak"
  />
</template>

<style scoped>
/* 全身可点：整体 hover/active 反馈；基准宽 160px,常规屏 184px,成长加成经 CSS 变量放大
   （规则作用于 ThemeCharacter 穿透后的角色根 svg：子组件根节点携带父 scoped 属性） */
.yg-whale {
  width: var(--yg-whale-w, 160px);
  height: auto;
  cursor: pointer;
  transition: transform 0.15s ease;
}
.yg-whale:hover {
  transform: scale(1.03);
}
.yg-whale:active {
  transform: scale(0.96);
}
@media (min-width: 640px) {
  .yg-whale {
    width: var(--yg-whale-w-sm, 184px);
  }
}
</style>
