<script setup lang="ts">
import type { Gender } from "../stores/testStore";

const props = defineProps<{
  selected: Gender | null;
  correct: Gender;
  revealed: boolean; // 是否已显示对错
}>();
const emit = defineEmits<{ (e: "choose", g: Gender): void }>();

const options: Gender[] = ["der", "die", "das"];

function baseClass(g: Gender) {
  return {
    der: "yg-gender-der",
    die: "yg-gender-die",
    das: "yg-gender-das",
  }[g];
}

function stateClass(g: Gender) {
  if (!props.revealed) return "";
  if (g === props.correct) return "ring-4 ring-offset-2 ring-emerald-500";
  if (g === props.selected && g !== props.correct)
    return "ring-4 ring-offset-2 ring-red-500 opacity-70";
  return "opacity-40";
}
</script>

<template>
  <div class="grid grid-cols-3 gap-3 mt-4" role="group" aria-label="der die das">
    <button
      v-for="(g, i) in options"
      :key="g"
      class="yg-press h-20 rounded-xl text-white text-xl font-bold shadow transition relative"
      :class="[baseClass(g), stateClass(g)]"
      :disabled="revealed"
      :aria-pressed="selected === g"
      @click="emit('choose', g)"
    >
      <kbd class="yg-kbd absolute top-1.5 left-2">{{ i + 1 }}</kbd>
      {{ g }}
    </button>
  </div>
</template>
