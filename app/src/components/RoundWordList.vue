<script setup lang="ts">
// 每组完成后生成的编号单词清单（带一键复制），供听力/听写/闪卡结算屏共用。
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { copyText } from "../utils/clipboard";
import { message } from "../utils/notify";

const props = defineProps<{ words: string[] }>();
const { t } = useI18n();
const copied = ref(false);
let resetTimer = 0;

const plain = computed(() => props.words.map((w, i) => `${i + 1}. ${w}`).join("\n"));

async function copyAll() {
  if (!plain.value) return;
  try {
    await copyText(plain.value);
    copied.value = true;
    message.success(t("entryBrowser.copied"));
    window.clearTimeout(resetTimer);
    resetTimer = window.setTimeout(() => { copied.value = false; }, 2000);
  } catch {
    message.error(t("entryBrowser.copyFailed"));
  }
}
</script>

<template>
  <section v-if="words.length" class="w-full max-w-lg mx-auto text-left bg-white/90 rounded-xl border border-slate-200 p-4 mb-5">
    <div class="flex items-center justify-between gap-2 mb-2">
      <span class="text-sm font-bold text-slate-700">{{ t("scope.roundWords", { n: words.length }) }}</span>
      <button type="button" class="yg-pill text-xs" @click="copyAll">
        {{ copied ? t("entryBrowser.copied") : t("entryBrowser.copyAll") }}
      </button>
    </div>
    <textarea
      class="w-full rounded-lg border border-slate-200 bg-slate-50 p-2 text-sm text-slate-700 leading-6 resize-none font-mono"
      readonly
      :rows="Math.min(words.length, 10)"
      :value="plain"
    ></textarea>
  </section>
</template>
