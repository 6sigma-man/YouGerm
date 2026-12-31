<script setup lang="ts">
import { ref, computed } from "vue";
import { useI18n } from "vue-i18n";
import type { SceneMainInfo } from "../types";
import { crossTable, toggleCrossTable } from "../utils/crossTable";
import ScopeEntryBrowser from "./ScopeEntryBrowser.vue";

const props = defineProps<{
  /** 当前功能下可用的场景主类（含子类词数），由父组件实时查询传入 */
  mains: SceneMainInfo[];
  /** 已选子场景 id（多选） */
  modelValue: string[];
  /** 传入后在原搜索框下嵌入“查看场景词条”检索面板 */
  feature?: string;
  enableEntrySearch?: boolean;
}>();
const emit = defineEmits<{
  (e: "toggle", id: string): void;
  (e: "replace", ids: string[]): void;
}>();

const { t, locale } = useI18n();
const keyword = ref("");
const entryMode = ref<"single" | "multi">("multi");

function onCellClick(id: string) {
  if (props.enableEntrySearch && entryMode.value === "single") emit("replace", [id]);
  else emit("toggle", id);
}

function clearEntrySelection() {
  emit("replace", []);
}

function nameOf(obj: { nameZh: string; nameEn: string; nameDe: string }): string {
  if (locale.value.startsWith("zh")) return obj.nameZh;
  if (locale.value.startsWith("de")) return obj.nameDe;
  return obj.nameEn;
}

const filtered = computed(() => {
  const k = keyword.value.trim().toLowerCase();
  if (!k) return props.mains;
  return props.mains
    .map((m) => ({
      ...m,
      subs: m.subs.filter((s) =>
        [s.nameZh, s.nameEn, s.nameDe].some((n) => n.toLowerCase().includes(k)),
      ),
    }))
    .filter((m) =>
      [m.nameZh, m.nameEn, m.nameDe].some((n) => n.toLowerCase().includes(k)) || m.subs.length > 0,
    );
});

const selectedCount = computed(() => props.modelValue.length);
</script>

<template>
  <div class="scene-select">
    <div class="yg-search-card">
      <div class="yg-search-card__head">
        <span class="yg-search-card__title">{{ t("scene.select") }}</span>
        <div class="yg-search-card__head-right">
          <span v-if="selectedCount" class="text-xs text-blue-600">
            {{ t("common.selected", { n: selectedCount }) }}
          </span>
          <button
            v-if="feature !== 'plural' && feature !== 'gender'"
            type="button"
            class="yg-cross-btn"
            :class="crossTable ? 'yg-cross-btn--on' : ''"
            :aria-pressed="crossTable"
            :title="t('scene.crossTableHint')"
            @click="toggleCrossTable"
          >
            <span class="yg-cross-btn__dot"></span>
            {{ crossTable ? t("scene.crossTableOn") : t("scene.crossTableOff") }}
          </button>
        </div>
      </div>
      <p class="yg-search-card__hint">
        {{ t("scene.selectHint") }}
        <span v-if="crossTable && feature !== 'plural' && feature !== 'gender'" class="yg-cross-note">{{ t("scene.crossTableNote") }}</span>
      </p>
      <input
        v-model="keyword"
        type="text"
        class="yg-search-card__input"
        :placeholder="t('scene.search')"
      />
    </div>

    <ScopeEntryBrowser
      v-if="enableEntrySearch && feature"
      :feature="feature"
      kind="scene"
      :selected="modelValue"
      :mode="entryMode"
      @mode-change="entryMode = $event"
      @clear="clearEntrySelection"
    />

    <p v-if="mains.length === 0" class="text-gray-400 text-sm">{{ t("common.empty") }}</p>
    <p v-else-if="filtered.length === 0" class="text-gray-400 text-sm">
      {{ t("scene.noMatch") }}
    </p>

    <div v-else class="space-y-3">
      <section
        v-for="(m, mi) in filtered"
        :key="m.id"
        class="rounded-xl border border-slate-200 bg-white/70 p-3"
      >
        <div class="flex items-center gap-2 mb-2">
          <span class="scene-main__idx">{{ mi + 1 }}.</span>
          <span class="text-sm font-bold text-slate-700">{{ nameOf(m) }}</span>
          <span class="text-xs text-gray-400">{{ t("scene.mainCount", { n: m.count }) }}</span>
          <span class="flex-1 h-px bg-slate-200"></span>
        </div>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="(s, si) in m.subs"
            :key="s.id"
            class="scene-cell"
            :class="modelValue.includes(s.id) ? 'scene-cell--on' : 'scene-cell--off'"
            :aria-pressed="modelValue.includes(s.id)"
            :title="[s.nameZh, s.nameEn, s.nameDe].join(' / ')"
            @click="onCellClick(s.id)"
          >
            <span class="scene-cell__idx">{{ si + 1 }}.</span>
            <span class="scene-cell__name">{{ nameOf(s) }}</span>
            <span class="scene-cell__count">{{ s.count }}</span>
          </button>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.yg-search-card__head-right {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  flex: none;
}
.yg-cross-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 9px;
  border: 1px solid #cbd5e1;
  border-radius: 999px;
  background: #f8fafc;
  color: #475569;
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
  transition: background-color 0.15s, border-color 0.15s, color 0.15s;
}
.yg-cross-btn:hover {
  border-color: #93c5fd;
}
.yg-cross-btn__dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: #94a3b8;
}
.yg-cross-btn--on {
  background: #eef2ff;
  border-color: #818cf8;
  color: #4338ca;
}
.yg-cross-btn--on .yg-cross-btn__dot {
  background: #4f46e5;
}
.yg-cross-note {
  color: #4338ca;
  font-weight: 600;
}
.scene-cell {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 100%;
  min-height: 32px;
  padding: 5px 10px;
  border: 1px solid #e2e8f0;
  border-radius: 999px;
  background: #fff;
  color: #334155;
  font-size: 13px;
  transition: background-color 0.15s, border-color 0.15s, color 0.15s;
}
.scene-cell:hover {
  border-color: #93c5fd;
}
.scene-cell--on {
  background: #2563eb;
  border-color: #2563eb;
  color: #fff;
}
.scene-main__idx {
  flex: none;
  min-width: 20px;
  font-size: 12px;
  font-weight: 700;
  color: #64748b;
  font-variant-numeric: tabular-nums;
}
.scene-cell__idx {
  flex: none;
  font-size: 11px;
  font-weight: 700;
  opacity: 0.65;
  font-variant-numeric: tabular-nums;
}
.scene-cell--on .scene-cell__idx {
  opacity: 0.9;
}
.scene-cell__name {
  overflow-wrap: anywhere;
}
.scene-cell__count {
  font-size: 10px;
  opacity: 0.7;
  font-variant-numeric: tabular-nums;
}
</style>
