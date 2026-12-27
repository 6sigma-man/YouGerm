<script setup lang="ts">
/** 四类词义功能共用的批量删除弹窗：粘贴 JSON 字符串数组，结果就地展示。 */
import { onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import { dialog } from "../utils/notify";
import { errText } from "../utils/errors";
import { useUserStore } from "../stores/userStore";
import type { Feature } from "../types";

const props = defineProps<{ feature: Feature }>();
const emit = defineEmits<{ close: [] }>();

interface BatchDeleteResult {
  deleted: string[];
  missing: string[];
  progress_cleared: number;
  audio_cleared: number;
}

const { t } = useI18n();
const userStore = useUserStore();
const raw = ref("");
const busy = ref(false);
const error = ref("");
const result = ref<BatchDeleteResult | null>(null);
const previousOverflow = ref("");

function parseWords(): string[] | null {
  try {
    const parsed: unknown = JSON.parse(raw.value);
    if (!Array.isArray(parsed) || !parsed.every((x) => typeof x === "string")) {
      error.value = t("batchDelete.invalidJson");
      return null;
    }
    const words = (parsed as string[]).map((w) => w.trim()).filter(Boolean);
    if (words.length === 0) {
      error.value = t("batchDelete.empty");
      return null;
    }
    return words;
  } catch {
    error.value = t("batchDelete.invalidJson");
    return null;
  }
}

async function runDelete(words: string[]) {
  busy.value = true;
  try {
    result.value = await invoke<BatchDeleteResult>("batch_delete_words", {
      userId: userStore.userId ?? 0,
      feature: props.feature,
      words,
    });
  } catch (e) {
    error.value = errText(e);
  } finally {
    busy.value = false;
  }
}

function submit() {
  error.value = "";
  result.value = null;
  const words = parseWords();
  if (!words) return;

  dialog.warning({
    title: t("batchDelete.confirmTitle"),
    content: t("batchDelete.confirmBody", { n: words.length }),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => {
      void runDelete(words);
    },
  });
}

function onKeydown(e: KeyboardEvent) {
  if (e.key === "Escape") emit("close");
}

onMounted(() => {
  previousOverflow.value = document.body.style.overflow;
  document.body.style.overflow = "hidden";
  window.addEventListener("keydown", onKeydown);
});
onUnmounted(() => {
  window.removeEventListener("keydown", onKeydown);
  document.body.style.overflow = previousOverflow.value;
});
</script>

<template>
  <Teleport to="body">
    <div class="fixed inset-0 z-[100] flex items-center justify-center bg-slate-950/55 p-3 sm:p-6" @click.self="emit('close')">
      <div class="yg-card flex flex-col w-full max-w-2xl max-h-[88vh] overflow-hidden" role="dialog" aria-modal="true" :aria-label="t('batchDelete.title')">
        <header class="flex items-center justify-between gap-3 px-4 sm:px-5 py-3 border-b border-slate-200/80">
          <h2 class="font-bold text-base sm:text-lg text-slate-800">🗑️ {{ t("batchDelete.title") }}</h2>
          <button class="yg-pill yg-press shrink-0" @click="emit('close')">✕ {{ t("common.close") }}</button>
        </header>

        <div class="overflow-y-auto p-4 sm:p-5 space-y-4">
          <p class="text-sm text-slate-600 leading-relaxed">{{ t("batchDelete.desc") }}</p>

          <label class="block">
            <span class="sr-only">{{ t("batchDelete.title") }}</span>
            <textarea
              v-model="raw"
              rows="5"
              spellcheck="false"
              class="w-full rounded-xl border border-slate-300 bg-white/90 px-3 py-2 text-sm font-mono text-slate-800 outline-none focus:ring-2 focus:ring-emerald-300"
              :placeholder="t('batchDelete.placeholder')"
              @input="error = ''"
            ></textarea>
          </label>

          <p v-if="error" class="text-sm text-rose-600 font-semibold">{{ error }}</p>

          <section v-if="result" class="rounded-xl border border-emerald-200 bg-emerald-50/70 p-4 space-y-2">
            <p class="font-bold text-emerald-800">{{ t("batchDelete.deleted", { n: result.deleted.length }) }}</p>
            <p class="text-xs text-slate-600">
              {{ t("batchDelete.progressCleared", { n: result.progress_cleared }) }} ·
              {{ t("batchDelete.audioCleared", { n: result.audio_cleared }) }}
            </p>
            <div v-if="result.missing.length">
              <p class="text-sm font-semibold text-amber-800 mt-2">{{ t("batchDelete.missingTitle") }}</p>
              <div class="flex flex-wrap gap-1.5 mt-1.5">
                <span v-for="w in result.missing" :key="w" class="yg-pill text-xs bg-amber-100 text-amber-800 border border-amber-200">{{ w }}</span>
              </div>
            </div>
            <p v-else class="text-xs text-emerald-700 mt-2">{{ t("batchDelete.noneMissing") }}</p>
          </section>
        </div>

        <footer class="flex justify-end gap-2 px-4 sm:px-5 py-3 border-t border-slate-200/80">
          <button class="yg-pill yg-press" @click="emit('close')">{{ t("common.cancel") }}</button>
          <button class="yg-pill yg-press bg-rose-600 text-white border-rose-600 hover:bg-rose-700" :disabled="busy" @click="submit">
            {{ busy ? t("common.loading") : t("batchDelete.submit") }}
          </button>
        </footer>
      </div>
    </div>
  </Teleport>
</template>
