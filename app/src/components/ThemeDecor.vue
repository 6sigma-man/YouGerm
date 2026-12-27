<script setup lang="ts">
/**
 * 主题宏大背景层分发器（new_theme.md §三.1）。
 * - whale（原版基线）不渲染——由 App.vue 条件挂载,基线走原 AnimalDecor 线稿。
 * - 7 新主题各挂一个 ThemeDecorXxx.vue（电影级 matte painting：三层纵深 + 巨型地标 + ≥3 类流动元素 + hero scrim）。
 * - 本层负责统一的 fixed / inset-0 / z-index:-1 / pointer-events:none / overflow:hidden 夹取容器;
 *   子组件在容器内以 absolute 全幅铺自己各层。页面根仍不铺实底（各层半透叠加于 #f7fafd）。
 */
import { computed, defineAsyncComponent } from "vue";
import type { Component } from "vue";
import { useThemeStore } from "../stores/themeStore";
import type { ThemeId } from "../themes/themeConfigs";

// 7 个 Decor 均为“电影级 matte painting”重组件(含 SVG + 动效 + decor.ts 公共件)。
// 一次只渲染当前主题那一枚——改异步组件后,它们离开首屏同步模块图(不再拖慢 FCP),
// 且只按需加载当前主题那一块;底色/内容先绘,装饰层随后淡入。
const REGISTRY: Partial<Record<ThemeId, Component>> = {
  fish: defineAsyncComponent(() => import("./decor/DecorFish.vue")),
  moon: defineAsyncComponent(() => import("./decor/DecorMoon.vue")),
  castle: defineAsyncComponent(() => import("./decor/DecorCastle.vue")),
  wind: defineAsyncComponent(() => import("./decor/DecorWind.vue")),
  name: defineAsyncComponent(() => import("./decor/DecorName.vue")),
  dream: defineAsyncComponent(() => import("./decor/DecorDream.vue")),
  spider: defineAsyncComponent(() => import("./decor/DecorSpider.vue")),
};

const themeStore = useThemeStore();
const comp = computed(() => REGISTRY[themeStore.theme]);
</script>

<template>
  <div v-if="comp" class="yg-td" aria-hidden="true">
    <component :is="comp" />
  </div>
</template>

<style scoped>
.yg-td {
  position: fixed;
  inset: 0;
  z-index: -1;
  pointer-events: none;
  overflow: hidden;
}
</style>
