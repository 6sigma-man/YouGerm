<script setup lang="ts">
/**
 * 复数识别选项（阶段42）：三张卡展示「复数词形」（不含冠词/音标）。
 * 德语复数冠词几乎恒为 die，带冠词既无区分度又会泄露答案，
 * 因此选项只给词形；干扰项由后端按「共同词尾 + 共同词干」挑形似复数。
 */
import { useI18n } from "vue-i18n";
import type { QuizOption } from "../types";

const props = defineProps<{
  options: QuizOption[];
  /** 已选选项下标（null 表示未答） */
  selected: number | null;
  revealed: boolean;
}>();
const emit = defineEmits<{ (e: "choose", opt: QuizOption, index: number): void }>();
const { t } = useI18n();

function stateClass(i: number) {
  if (!props.revealed) return "";
  const opt = props.options[i];
  if (opt.correct) return "ring-4 ring-offset-2 ring-emerald-500";
  if (i === props.selected) return "ring-4 ring-offset-2 ring-red-500 opacity-70";
  return "opacity-40";
}
</script>

<template>
  <div>
    <p class="text-center text-xs text-gray-400 mt-3">{{ t("plural.hint") }}</p>
    <div class="grid grid-cols-1 sm:grid-cols-3 gap-3 mt-2" role="group" aria-label="plural options">
      <button
        v-for="(opt, i) in options"
        :key="i"
        class="yg-press relative h-20 overflow-hidden rounded-xl px-2 py-2 bg-white border-2 border-slate-200 shadow transition flex items-center justify-center"
        :class="stateClass(i)"
        :disabled="revealed"
        :aria-pressed="selected === i"
        @click="emit('choose', opt, i)"
      >
        <kbd class="yg-kbd absolute top-1.5 left-2">{{ i + 1 }}</kbd>
        <span class="text-lg sm:text-xl font-extrabold text-slate-800 break-all text-center leading-tight">
          {{ opt.textZh }}
        </span>
      </button>
    </div>
  </div>
</template>
