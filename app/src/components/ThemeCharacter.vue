<script setup lang="ts">
// 主题角色分发壳（theme_role.md §3.1）：按 themeStore.id 选择角色 SVG 子组件，whale 走原鲸鱼。
// class/style/role/aria/title/@click 全部属性穿透到角色子组件的根 svg（各角色为单根元素组件）,
// 使原 .yg-whale/.yg-hwhale 尺寸与 hover/active 规则、theme.css 逐主题缓动选择器原样命中——交互契约零改动。
import { computed } from "vue";
import type { Component } from "vue";
import { useThemeStore } from "../stores/themeStore";
import type { ThemeId } from "../themes/themeConfigs";
import WhaleChar from "./characters/WhaleChar.vue";
import FishChar from "./characters/FishChar.vue";
import MoonChar from "./characters/MoonChar.vue";
import CastleChar from "./characters/CastleChar.vue";
import WindChar from "./characters/WindChar.vue";
import NameChar from "./characters/NameChar.vue";
import DreamChar from "./characters/DreamChar.vue";
import SpiderChar from "./characters/SpiderChar.vue";

// B2~B8 逐个角色完成后在此登记（未登记主题回退 WhaleChar,保证渐进式实施不破图）
const REGISTRY: Partial<Record<ThemeId, Component>> = {
  whale: WhaleChar,
  fish: FishChar,
  moon: MoonChar,
  castle: CastleChar,
  wind: WindChar,
  name: NameChar,
  dream: DreamChar,
  spider: SpiderChar,
};

const props = defineProps<{
  size: "speaker" | "home" | "bubble";
  speaking?: boolean;
  blowing?: boolean;
  stage?: number;
}>();

const themeStore = useThemeStore();
const charComp = computed(() => REGISTRY[themeStore.theme] ?? WhaleChar);
</script>

<template>
  <component
    :is="charComp"
    :size="props.size"
    :speaking="props.speaking"
    :blowing="props.blowing"
    :stage="props.stage ?? 0"
  />
</template>
