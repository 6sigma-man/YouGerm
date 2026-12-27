<script setup lang="ts">
import type { QuizOption } from "../types";

const props = defineProps<{
  options: QuizOption[];
  /** 已选选项下标（null 表示未答） */
  selected: number | null;
  revealed: boolean;
}>();
const emit = defineEmits<{ (e: "choose", opt: QuizOption, index: number): void }>();

function stateClass(i: number) {
  if (!props.revealed) return "";
  const opt = props.options[i];
  if (opt.correct) return "ring-4 ring-offset-2 ring-emerald-500";
  if (i === props.selected) return "ring-4 ring-offset-2 ring-red-500 opacity-70";
  return "opacity-40";
}
</script>

<template>
  <div class="grid grid-cols-1 sm:grid-cols-3 gap-3 mt-4" role="group" aria-label="options">
    <button
      v-for="(opt, i) in options"
      :key="i"
      class="yg-press relative rounded-xl p-3 text-left bg-white border-2 border-slate-200 shadow transition min-h-16 flex flex-col items-center justify-center gap-1"
      :class="stateClass(i)"
      :disabled="revealed"
      :aria-pressed="selected === i"
      @click="emit('choose', opt, i)"
    >
      <kbd class="yg-kbd absolute top-1.5 left-2">{{ i + 1 }}</kbd>
      <span class="text-base font-bold text-slate-800">{{ opt.textEn }}</span>
      <span class="text-xs text-blue-700">{{ opt.textZh }}</span>
    </button>
  </div>
</template>
