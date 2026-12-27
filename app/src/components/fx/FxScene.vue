<script setup lang="ts">
// 结算特效场景分发壳（阶段45）：按特效 id 选择场景子组件，与 ThemeDecor 同构。
// 每个场景只吃两个输入：phase（四段式阶段 1–5）与 beat（该特效的一拍毫秒），各自决定位移与动画时长。
// 未登记的特效回退庆典场景，保证新增档位不破图。
import { computed } from "vue";
import type { Component } from "vue";
import type { FxId } from "../../utils/fx/tiers";
import CarnivalScene from "./CarnivalScene.vue";
import MagicScene from "./MagicScene.vue";
import JetScene from "./JetScene.vue";
import CarScene from "./CarScene.vue";
import CruiseScene from "./CruiseScene.vue";

const REGISTRY: Record<FxId, Component> = {
  carnival: CarnivalScene,
  magic: MagicScene,
  jet: JetScene,
  car: CarScene,
  cruise: CruiseScene,
};

const props = defineProps<{ fx: FxId; phase: number; beat: number }>();
const sceneComp = computed<Component>(() => REGISTRY[props.fx] ?? CarnivalScene);
</script>

<template>
  <component :is="sceneComp" :phase="props.phase" :beat="props.beat" />
</template>
