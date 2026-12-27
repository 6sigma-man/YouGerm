<script setup lang="ts">
import { ref, computed, watch } from "vue";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import type { ContentItem } from "../types";
import { errText } from "../utils/errors";
import { copyText } from "../utils/clipboard";
import { message } from "../utils/notify";
import { crossTable } from "../utils/crossTable";

const props = defineProps<{
  feature: string;
  kind: "module" | "scene";
  /** 直接复用选择器的 modelValue，不再重复渲染子模块/子场景列表 */
  selected: string[];
  mode: "single" | "multi";
}>();
const emit = defineEmits<{
  (e: "modeChange", mode: "single" | "multi"): void;
  (e: "clear"): void;
}>();

const { t } = useI18n();
const keyword = ref("");
const results = ref<ContentItem[]>([]);
const searched = ref(false);
const busy = ref(false);
const error = ref("");
const copiedKey = ref("");
// 请求序号：切换场景/跨表开关后，旧在途响应不得覆盖新结果
let searchSeq = 0;
function invalidateSearch() {
  searchSeq += 1;
  busy.value = false;
  results.value = [];
  searched.value = false;
  copiedKey.value = "";
}

const title = computed(() =>
  props.kind === "module" ? t("entryBrowser.titleModule") : t("entryBrowser.titleScene"),
);
const placeholder = computed(() =>
  props.kind === "module" ? t("entryBrowser.searchModule") : t("entryBrowser.searchScene"),
);
const needSelect = computed(() =>
  props.kind === "module" ? t("entryBrowser.needModule") : t("entryBrowser.needScene"),
);

function lineOf(item: ContentItem): string {
  const bits = [item.germanWord];
  if (item.gender) bits.push(item.gender);
  if (item.phonetic) bits.push(`[${item.phonetic}]`);
  const meaning = [item.meaningZh, item.meaningEn].filter(Boolean).join(" / ");
  if (meaning) bits.push(meaning);
  if (item.module) bits.push(`(${item.module})`);
  return bits.join("  ");
}

/** 第二搜索框：回车重新拉取；拉取后继续输入则实时过滤已取回的词条。 */
const visible = computed(() => {
  const k = keyword.value.trim().toLowerCase();
  if (!k) return results.value;
  return results.value.filter((item) =>
    [item.germanWord, item.meaningZh, item.meaningEn, item.module]
      .filter(Boolean)
      .some((s) => String(s).toLowerCase().includes(k)),
  );
});
const plain = computed(() => visible.value.map(lineOf).join("\n"));

async function runSearch() {
  if (props.selected.length === 0) {
    error.value = needSelect.value;
    message.warning(error.value);
    return;
  }
  const seq = ++searchSeq;
  busy.value = true;
  error.value = "";
  try {
    const items =
      props.kind === "module"
        ? await invoke<ContentItem[]>("list_module_entries", {
            feature: props.feature,
            modules: props.selected,
          })
        : await invoke<ContentItem[]>("list_scene_entries", {
            feature: props.feature,
            sceneIds: props.selected,
            crossTable: crossTable.value,
          });
    if (seq !== searchSeq) return;
    results.value = items;
    searched.value = true;
  } catch (e) {
    if (seq !== searchSeq) return;
    error.value = errText(e);
    message.error(error.value);
  } finally {
    if (seq === searchSeq) busy.value = false;
  }
}

async function copyAll() {
  if (!plain.value) return;
  try {
    await copyText(plain.value);
    copiedKey.value = "all";
    message.success(t("entryBrowser.copied"));
  } catch {
    message.error(t("entryBrowser.copyFailed"));
  }
}

async function copyOne(item: ContentItem, key: string) {
  try {
    await copyText(lineOf(item));
    copiedKey.value = key;
    message.success(t("entryBrowser.copied"));
  } catch {
    message.error(t("entryBrowser.copyFailed"));
  }
}

watch(() => props.selected.join("\u0001"), invalidateSearch);
watch(crossTable, invalidateSearch);
</script>

<template>
  <section class="yg-search-card entry-browser">
    <div class="yg-search-card__head">
      <div class="min-w-0">
        <span class="yg-search-card__title">{{ title }}</span>
        <p class="yg-search-card__hint">{{ t("entryBrowser.hint") }}</p>
      </div>
      <div class="entry-browser__tools">
        <div class="entry-browser__mode" role="group" :aria-label="t('entryBrowser.modeLabel')">
          <button
            type="button"
            class="entry-browser__mode-btn"
            :class="mode === 'single' ? 'is-on' : ''"
            :aria-pressed="mode === 'single'"
            @click="emit('modeChange', 'single')"
          >
            {{ t("entryBrowser.single") }}
          </button>
          <button
            type="button"
            class="entry-browser__mode-btn"
            :class="mode === 'multi' ? 'is-on' : ''"
            :aria-pressed="mode === 'multi'"
            @click="emit('modeChange', 'multi')"
          >
            {{ t("entryBrowser.multi") }}
          </button>
        </div>
        <button
          v-if="selected.length"
          type="button"
          class="entry-browser__link"
          @click="emit('clear')"
        >
          {{ t("entryBrowser.clear") }}
        </button>
      </div>
    </div>

    <div class="yg-search-card__toolbar">
      <input
        v-model="keyword"
        type="text"
        class="yg-search-card__input"
        :placeholder="placeholder"
        @keydown.enter="runSearch"
      />
      <button type="button" class="yg-search-card__btn" :disabled="busy" @click="runSearch">
        {{ busy ? t("common.loading") : t("entryBrowser.search") }}
      </button>
    </div>

    <div class="entry-browser__chosen">
      <span class="text-xs text-slate-500">
        {{ t("common.selected", { n: selected.length }) }}
      </span>
      <span v-if="searched" class="text-xs text-slate-500">
        {{ t("entryBrowser.count", { n: visible.length }) }}
      </span>
    </div>

    <p v-if="error" class="entry-browser__error">{{ error }}</p>

    <div v-if="searched" class="entry-browser__results">
      <div class="entry-browser__results-head">
        <span class="text-sm font-semibold text-slate-700">{{ t("entryBrowser.resultTitle") }}</span>
        <button
          v-if="visible.length"
          type="button"
          class="yg-search-card__btn entry-browser__btn--small"
          @click="copyAll"
        >
          {{ copiedKey === "all" ? t("entryBrowser.copied") : t("entryBrowser.copyAll") }}
        </button>
      </div>

      <p v-if="!visible.length" class="entry-browser__empty">{{ t("entryBrowser.noResult") }}</p>
      <div v-else class="entry-browser__list">
        <article v-for="(item, i) in visible" :key="`${item.id}-${i}`" class="entry-card">
          <div class="entry-card__top">
            <div class="flex items-baseline gap-2 min-w-0">
              <span class="entry-card__word">{{ item.germanWord }}</span>
              <span v-if="item.gender" class="entry-card__gender">{{ item.gender }}</span>
              <span v-if="item.phonetic" class="entry-card__phonetic">{{ item.phonetic }}</span>
            </div>
            <button
              type="button"
              class="entry-card__copy"
              :title="t('entryBrowser.copyOne')"
              @click="copyOne(item, `${item.id}-${i}`)"
            >
              {{ copiedKey === `${item.id}-${i}` ? "✓" : "⧉" }}
            </button>
          </div>
          <div class="entry-card__meanings">
            <span v-if="item.meaningZh" class="entry-card__zh">{{ item.meaningZh }}</span>
            <span v-if="item.meaningEn" class="entry-card__en">{{ item.meaningEn }}</span>
          </div>
          <div v-if="item.module" class="entry-card__meta">{{ item.module }}</div>
        </article>
      </div>

      <div v-if="visible.length" class="entry-browser__plain">
        <div class="text-xs text-slate-500 mb-1">{{ t("entryBrowser.plain") }}</div>
        <textarea :value="plain" readonly rows="4" class="entry-browser__textarea"></textarea>
      </div>
    </div>
  </section>
</template>

<style scoped>
.entry-browser__tools {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
}
.entry-browser__mode {
  display: inline-flex;
  padding: 2px;
  border: 1px solid #e2e8f0;
  border-radius: 999px;
  background: #fff;
}
.entry-browser__mode-btn {
  padding: 3px 9px;
  font-size: 11px;
  border-radius: 999px;
  color: #64748b;
}
.entry-browser__mode-btn.is-on {
  background: #2563eb;
  color: #fff;
}
.entry-browser__link {
  font-size: 11px;
  color: #2563eb;
  text-decoration: underline;
}
.entry-browser__btn--small {
  padding: 4px 9px;
  font-size: 11px;
  background: #0f766e;
}
.entry-browser__chosen {
  display: flex;
  justify-content: space-between;
  margin-top: 7px;
}
.entry-browser__error {
  margin-top: 7px;
  font-size: 11px;
  color: #dc2626;
}
.entry-browser__results {
  margin-top: 9px;
  padding-top: 9px;
  border-top: 1px dashed #cbd5e1;
}
.entry-browser__results-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 8px;
}
.entry-browser__list {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  gap: 7px;
  max-height: 280px;
  overflow: auto;
}
.entry-card {
  padding: 9px 10px;
  border: 1px solid #e2e8f0;
  border-radius: 10px;
  background: #fff;
}
.entry-card__top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 5px;
}
.entry-card__word {
  font-size: 14px;
  font-weight: 700;
  color: #0f172a;
  overflow-wrap: anywhere;
}
.entry-card__gender {
  padding: 0 5px;
  border-radius: 5px;
  background: #dbeafe;
  color: #1d4ed8;
  font-size: 10px;
  font-weight: 600;
}
.entry-card__phonetic {
  font-size: 10px;
  color: #94a3b8;
}
.entry-card__copy {
  flex: none;
  width: 22px;
  height: 22px;
  border-radius: 6px;
  color: #64748b;
  font-size: 12px;
}
.entry-card__copy:hover {
  background: #eff6ff;
  color: #2563eb;
}
.entry-card__meanings {
  display: flex;
  flex-wrap: wrap;
  gap: 3px 7px;
  margin-top: 5px;
  font-size: 11px;
}
.entry-card__zh {
  color: #334155;
}
.entry-card__en {
  color: #64748b;
}
.entry-card__meta {
  margin-top: 5px;
  font-size: 10px;
  color: #94a3b8;
}
.entry-browser__plain {
  margin-top: 8px;
}
.entry-browser__textarea {
  width: 100%;
  padding: 7px 9px;
  border: 1px solid #e2e8f0;
  border-radius: 9px;
  background: #f8fafc;
  font-size: 11px;
  line-height: 1.6;
  resize: vertical;
}
.entry-browser__empty {
  padding: 8px 0;
  font-size: 12px;
  color: #94a3b8;
}
</style>
