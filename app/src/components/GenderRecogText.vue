<script setup lang="ts">
/** 单词卡联想句：高亮「当前词」与「性别×场景映射词」，其余保持普通文本。 */
import { computed } from "vue";
import { splitGenderRecog } from "../utils/genderGuide";

const props = withDefaults(
  defineProps<{ text: string; word?: string | null; gender?: string | null }>(),
  { word: "", gender: null },
);

const segments = computed(() => splitGenderRecog(props.text, props.word, props.gender));

const sceneClass = computed(() => {
  switch (props.gender) {
    case "der":
      return "bg-red-100 text-red-700 ring-red-200";
    case "die":
      return "bg-blue-100 text-blue-700 ring-blue-200";
    case "das":
      return "bg-emerald-100 text-emerald-700 ring-emerald-200";
    default:
      return "bg-amber-100 text-amber-800 ring-amber-200";
  }
});
</script>

<template>
  <span class="leading-relaxed">
    <template v-for="(seg, i) in segments" :key="i">
      <mark
        v-if="seg.kind === 'word'"
        class="rounded px-1 py-0.5 bg-indigo-50 text-indigo-700 font-extrabold underline decoration-indigo-400 decoration-2 underline-offset-2"
      >{{ seg.text }}</mark>
      <mark
        v-else-if="seg.kind === 'scene'"
        class="rounded-full px-1.5 py-0.5 font-extrabold ring-1"
        :class="sceneClass"
      >{{ seg.text }}</mark>
      <span v-else>{{ seg.text }}</span>
    </template>
  </span>
</template>
