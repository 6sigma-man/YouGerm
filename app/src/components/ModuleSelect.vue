<script setup lang="ts">
import { ref, computed } from "vue";
import { useI18n } from "vue-i18n";
import type { ModuleInfo } from "../types";
import { moduleCellLabel, moduleGroup, moduleShort } from "../utils/moduleLabel";
import ScopeEntryBrowser from "./ScopeEntryBrowser.vue";

const props = defineProps<{
  /** 当前功能下可用的模块列表（含词数），由父组件实时查询传入 */
  modules: ModuleInfo[];
  /** 已选模块名（多选） */
  modelValue: string[];
  /** 传入后在原搜索框下嵌入“查看模块词条”检索面板 */
  feature?: string;
  enableEntrySearch?: boolean;
}>();
const emit = defineEmits<{
  (e: "toggle", name: string): void;
  (e: "replace", names: string[]): void;
}>();

const { t } = useI18n();
const keyword = ref("");
const entryMode = ref<"single" | "multi">("multi");

function onCellClick(name: string) {
  if (props.enableEntrySearch && entryMode.value === "single") emit("replace", [name]);
  else emit("toggle", name);
}

function clearEntrySelection() {
  emit("replace", []);
}

/** 自然排序：把 name 里的数字段按数值比较（lesson-2 排在 lesson-10 前），其余按文本。 */
function naturalCompare(a: string, b: string): number {
  const ax = a.match(/\d+|\D+/g) ?? [a];
  const bx = b.match(/\d+|\D+/g) ?? [b];
  for (let i = 0; i < Math.max(ax.length, bx.length); i++) {
    const x = ax[i];
    const y = bx[i];
    if (x === undefined) return -1;
    if (y === undefined) return 1;
    const xn = /^\d+$/.test(x);
    const yn = /^\d+$/.test(y);
    if (xn && yn) {
      const d = Number(x) - Number(y);
      if (d !== 0) return d;
    } else if (x !== y) {
      return x.localeCompare(y);
    }
  }
  return 0;
}

const filtered = computed(() => {
  const k = keyword.value.trim().toLowerCase();
  const list = k ? props.modules.filter((m) => m.name.toLowerCase().includes(k)) : props.modules;
  return [...list].sort((a, b) => naturalCompare(a.name, b.name));
});

/** 按课程前缀分组，组内已自然排序；组顺序也自然排序（A1,A2,B1,G1…）。 */
const groups = computed(() => {
  const map = new Map<string, ModuleInfo[]>();
  for (const m of filtered.value) {
    const g = moduleGroup(m.name);
    if (!map.has(g)) map.set(g, []);
    map.get(g)!.push(m);
  }
  return [...map.entries()]
    .sort((a, b) => naturalCompare(a[0], b[0]))
    .map(([name, items]) => ({ name, items }));
});

/** 每 4 课一栏：1–4 / 5–8 / 9–12 / 13–16，给视线一个明确的区段锚点。 */
function bands(items: ModuleInfo[]): { label: string; items: ModuleInfo[] }[] {
  const out: { label: string; items: ModuleInfo[] }[] = [];
  for (let i = 0; i < items.length; i += 4) {
    const chunk = items.slice(i, i + 4);
    const nums = chunk.map((m) => moduleCellLabel(m.name)).filter((s) => /^\d+$/.test(s)).map(Number);
    const label = nums.length >= 2
      ? `${Math.min(...nums)}–${Math.max(...nums)}`
      : (chunk[0] ? moduleCellLabel(chunk[0].name) : "");
    out.push({ label, items: chunk });
  }
  return out;
}

/** 各课程主题色（沿用 tailwind 静态类，确保构建产出）。 */
const TINT: Record<string, string> = {
  A1: "bg-emerald-50 text-emerald-700 border-emerald-200",
  A2: "bg-blue-50 text-blue-700 border-blue-200",
  B1: "bg-amber-50 text-amber-700 border-amber-200",
  B2: "bg-violet-50 text-violet-700 border-violet-200",
  G1: "bg-rose-50 text-rose-700 border-rose-200",
};
const tintOf = (g: string) => TINT[g] ?? "bg-slate-50 text-slate-700 border-slate-200";
</script>

<template>
  <div class="module-select">
    <div class="yg-search-card">
      <div class="yg-search-card__head">
        <span class="yg-search-card__title">{{ t("test.selectModules") }}</span>
        <span v-if="modelValue.length" class="text-xs text-blue-600">
          {{ t("common.selected", { n: modelValue.length }) }}
        </span>
      </div>
      <p class="yg-search-card__hint">{{ t("test.selectModulesHint") }}</p>
      <input
        v-model="keyword"
        type="text"
        class="yg-search-card__input"
        :placeholder="t('test.searchModules')"
      />
    </div>

    <ScopeEntryBrowser
      v-if="enableEntrySearch && feature"
      :feature="feature"
      kind="module"
      :selected="modelValue"
      :mode="entryMode"
      @mode-change="entryMode = $event"
      @clear="clearEntrySelection"
    />

    <p v-if="modules.length === 0" class="text-gray-400 text-sm">{{ t("common.empty") }}</p>
    <p v-else-if="filtered.length === 0" class="text-gray-400 text-sm">
      {{ t("test.noModuleMatch") }}
    </p>

    <div v-else class="space-y-4">
      <section v-for="g in groups" :key="g.name" class="module-group">
        <!-- 课程标题条 -->
        <div class="flex items-center gap-2 mb-2">
          <span
            class="inline-flex items-center justify-center min-w-10 px-2 py-0.5 rounded-md text-xs font-bold border"
            :class="tintOf(g.name)"
            >{{ g.name }}</span
          >
          <span class="text-xs text-gray-400">{{ g.items.length }} {{ t("common.modules") }}</span>
          <span class="flex-1 h-px bg-gray-200"></span>
        </div>

        <!-- 区段：每 4 课一栏，带区间标签与浅底边界 -->
        <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
          <div
            v-for="(band, i) in bands(g.items)"
            :key="g.name + '-' + i"
            class="module-band"
          >
            <div class="module-band__label">{{ band.label }}</div>
            <div class="grid grid-cols-4 gap-1.5">
              <button
                v-for="m in band.items"
                :key="m.name"
                class="module-cell"
                :class="modelValue.includes(m.name) ? 'module-cell--on' : 'module-cell--off'"
                :title="moduleShort(m.name)"
                :aria-pressed="modelValue.includes(m.name)"
                @click="onCellClick(m.name)"
              >
                <span class="module-cell__lesson">{{ moduleCellLabel(m.name) }}</span>
                <span class="module-cell__count">{{ m.count }}</span>
              </button>
            </div>
          </div>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.module-band {
  padding: 8px 10px 10px;
  border: 1px solid #e2e8f0;
  border-radius: 12px;
  background: rgba(248, 250, 252, 0.7);
}
.module-band__label {
  font-size: 11px;
  font-weight: 700;
  color: #94a3b8;
  letter-spacing: 0.05em;
  margin-bottom: 6px;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
}
.module-cell {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 2px;
  min-width: 0;
  min-height: 52px;
  padding: 4px 2px;
  border: 1px solid #e2e8f0;
  border-radius: 9px;
  background: #fff;
  color: #334155;
  transition: background-color 0.15s, border-color 0.15s, color 0.15s, transform 0.1s;
}
.module-cell:hover {
  border-color: #93c5fd;
  transform: translateY(-1px);
}
.module-cell:active {
  transform: translateY(0);
}
.module-cell--on {
  background: #2563eb;
  border-color: #2563eb;
  color: #fff;
  box-shadow: 0 1px 2px rgba(37, 99, 235, 0.25);
}
.module-cell__lesson {
  max-width: 100%;
  font-size: 17px;
  font-weight: 700;
  line-height: 1.1;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
}
.module-cell__count {
  font-size: 10px;
  line-height: 1;
  color: #94a3b8;
  font-variant-numeric: tabular-nums;
}
.module-cell--on .module-cell__count {
  color: rgba(255, 255, 255, 0.85);
}
</style>
