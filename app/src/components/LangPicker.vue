<script setup lang="ts">
// 语言切换器：内联三段徽标（中/EN/DE），点击即切换。
// 弃用下拉菜单版：弹出层过宽遮挡鲸鱼 hero，且弹层交互在 WebView 下不可靠；
// 中文红 / 英语蓝 / 德语金徽标方案保留（国旗 emoji 在 Windows 渲染成字母方块，勿用）
import { useI18n } from "vue-i18n";
import { availableLocales, setLocale, type AppLocale } from "../i18n";

const BADGES: Record<AppLocale, { text: string; bg: string }> = {
  "zh-CN": { text: "中", bg: "var(--t-lang-zh)" },
  en: { text: "EN", bg: "var(--t-lang-en)" },
  de: { text: "DE", bg: "var(--t-lang-de)" },
};

const { locale } = useI18n();
</script>

<template>
  <div class="yg-lang-bar">
    <button
      v-for="l in availableLocales"
      :key="l.value"
      type="button"
      class="yg-lang-seg"
      :class="l.value === locale ? 'yg-lang-seg--on' : ''"
      :style="l.value === locale ? { background: BADGES[l.value].bg } : {}"
      :title="l.label"
      :aria-label="l.label"
      :aria-pressed="l.value === locale"
      @click="setLocale(l.value)"
    >
      {{ BADGES[l.value].text }}
    </button>
  </div>
</template>

<style scoped>
/* 胶囊容器：与 yg-pill 同款外观，但更窄（总宽约 100px） */
.yg-lang-bar {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 4px 8px;
  border-radius: 9999px;
  background: var(--t-pill-bg);
  border: 1px solid var(--t-pill-bd);
  box-shadow: 0 1px 2px rgba(15, 23, 42, 0.06);
  flex: none;
}
.yg-lang-seg {
  display: inline-grid;
  place-items: center;
  min-width: 26px;
  height: 24px;
  padding: 0 4px;
  border-radius: 8px;
  font-size: 12px;
  font-weight: 700;
  line-height: 1;
  letter-spacing: -0.02em;
  color: var(--t-faint);
  cursor: pointer;
  transition:
    background 0.15s ease,
    color 0.15s ease;
}
.yg-lang-seg:hover {
  background: var(--t-soft);
  color: var(--t-body2);
}
/* 当前语言：彩色底白字（background 由行内 style 提供，hover 不会盖掉） */
.yg-lang-seg--on {
  color: #fff;
  box-shadow: 0 1px 4px rgba(15, 23, 42, 0.25);
}
</style>
