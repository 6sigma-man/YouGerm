<script setup lang="ts">
// 听力/听写/闪卡选围闸门（双屏，对齐学习/测试模式三段式）：
// 第一屏选块（未听过/已听过——闪卡为未闪过/已闪过）→ 第二屏范围（全部/自选模块,+该模式错题本）→ 开始。
// 计数来自 listen_progress 台账（mode 区分）;块口径可叠加自选模块限定。
import { ref, computed, onMounted, watch } from "vue";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { dialog, message } from "../utils/notify";
import { errText } from "../utils/errors";
import ModuleSelect from "./ModuleSelect.vue";
import SceneSelect from "./SceneSelect.vue";
import MistakeBookButton from "./MistakeBookButton.vue";
import type { ModuleInfo, SceneMainInfo } from "../types";
import { useUserStore } from "../stores/userStore";
import { crossTable } from "../utils/crossTable";

const props = defineProps<{
  feature: string;
  mode: "listen" | "dictate" | "flash";
  /** 错题本按钮文案（听力错题本/听写错题本/闪卡错题本） */
  mistakeLabel: string;
}>();
const emit = defineEmits<{ start: [source: string, modules: string[] | null, scenes: string[] | null, count: number] }>();

const { t } = useI18n();
const userStore = useUserStore();

// 文案随模式变（闪卡用“闪过”语义）。
const isFlash = computed(() => props.mode === "flash");
const titleText = computed(() =>
  props.mode === "flash" ? t("scope.titleFlash") : props.mode === "listen" ? t("scope.titleListen") : t("scope.titleDictate"),
);
const listenedLabel = computed(() => (isFlash.value ? t("scope.flashed") : t("scope.listened")));
const unlistenedLabel = computed(() => (isFlash.value ? t("scope.unflashed") : t("scope.unlistened")));
const startColor = computed(() => (props.mode === "dictate" ? "bg-orange-500" : "bg-teal-600"));

// —— 每组词数（10/20/30，默认 30，跨模式持久化） ——
const ROUND_SIZES = [10, 20, 30] as const;
const ROUND_SIZE_KEY = "yg_round_size";
const roundSize = ref<number>((() => {
  const v = Number.parseInt(localStorage.getItem(ROUND_SIZE_KEY) ?? "30", 10);
  return (ROUND_SIZES as readonly number[]).includes(v) ? v : 30;
})());
function setRoundSize(n: number) {
  roundSize.value = n;
  localStorage.setItem(ROUND_SIZE_KEY, String(n));
}

type Block = "listened" | "unlistened";
type Scope = "all" | "modules" | "scenes";
const view = ref<"block" | "scope">("block");
const block = ref<Block>("unlistened");
const scope = ref<Scope>("all");

const counts = ref<Record<"all" | "listened" | "unlistened" | "mistake", number | null>>({
  all: null,
  listened: null,
  unlistened: null,
  mistake: null,
});
const scopeTotal = ref<number | null>(null);
const loading = ref(true);
const error = ref("");

async function countOf(
  source: string,
  modules: string[] | null = null,
  scenes: string[] | null = null,
) {
  return invoke<number>("get_word_count", {
    feature: props.feature,
    source,
    userId: userStore.userId ?? 0,
    modules,
    scenes,
    crossTable: crossTable.value,
  });
}

let countsSeq = 0;
async function loadCounts() {
  const seq = ++countsSeq;
  const m = props.mode;
  loading.value = true;
  try {
    const [all, listened, unlistened, mistake] = await Promise.all([
      countOf("db"),
      countOf(`${m}_listened`),
      countOf(`${m}_unlistened`),
      countOf(`${m}_mistake`),
    ]);
    if (seq !== countsSeq) return;
    counts.value = { all, listened, unlistened, mistake };
    // 重置/重载时只更新当前生效范围的总数，避免把已选场景/模块的总数覆盖成全库词数
    if (scope.value === "all") scopeTotal.value = all;
    else if (scope.value === "modules") refreshModulesCount();
    else if (scope.value === "scenes") refreshScenesCount();
  } finally {
    if (seq === countsSeq) loading.value = false;
  }
}

onMounted(loadCounts);
watch(crossTable, () => {
  if (scope.value === "scenes") {
    loadScenes();
    refreshScenesCount();
  } else if (scope.value === "modules") {
    refreshModulesCount();
  }
});

// —— 第一屏：选块（未听过/已听过/错题本） → 第二屏：选范围 ——
function pickBlock(b: Block) {
  block.value = b;
  view.value = "scope";
  error.value = "";
  if (scope.value === "modules") refreshModulesCount();
  if (scope.value === "scenes") refreshScenesCount();
}

function backToBlock() {
  view.value = "block";
  scope.value = "all";
  picked.value = [];
  pickedScenes.value = [];
}

// 第二屏当前生效词数：块 × 范围（全部/模块叠加）
const liveCount = computed(() => {
  if (scope.value === "modules") return modulesCount.value ?? 0;
  if (scope.value === "scenes") return scenesCount.value ?? 0;
  return (block.value === "listened" ? counts.value.listened : counts.value.unlistened) ?? 0;
});
// 本范围总词数（块口径之外的全集），与单个模块/场景卡片总词数对齐
const liveTotal = computed(() => scopeTotal.value ?? 0);
const liveBlockLabel = computed(() => (block.value === "listened" ? listenedLabel.value : unlistenedLabel.value));
// 尚未勾选范围时给出明确提示，不再把空选渲染成「本范围共 0 词，当前「X」0 词」
const rangeHint = computed(() => {
  if (scope.value === "modules") {
    if (!picked.value.length) return t("test.needModule");
    if (modulesCount.value === null) return t("common.loading");
  }
  if (scope.value === "scenes") {
    if (!pickedScenes.value.length) return t("scene.needScene");
    if (scenesCount.value === null) return t("common.loading");
  }
  return "";
});

function setScope(s: Scope) {
  scope.value = s;
  error.value = "";
  if (s === "all") scopeTotal.value = counts.value.all;
  if (s === "modules") {
    if (!modulesList.value.length) loadModules();
    refreshModulesCount();
  }
  if (s === "scenes") {
    if (!scenesList.value.length) loadScenes();
    refreshScenesCount();
  }
}

// —— 自选模块（第二屏内联展开,计数按 块×模块 叠加口径实时刷新） ——
const modulesList = ref<ModuleInfo[]>([]);
const picked = ref<string[]>([]);
const modulesCount = ref<number | null>(null);

async function loadModules() {
  modulesList.value = await invoke<ModuleInfo[]>("list_modules", { feature: props.feature });
}

let modulesCountSeq = 0;
function refreshModulesCount() {
  const seq = ++modulesCountSeq;
  if (picked.value.length === 0) {
    modulesCount.value = 0;
    scopeTotal.value = 0;
    return;
  }
  Promise.all([
    countOf(`${props.mode}_${block.value}`, picked.value),
    countOf("db", picked.value),
  ])
    .then(([n, total]) => {
      if (seq === modulesCountSeq) {
        modulesCount.value = n;
        scopeTotal.value = total;
      }
    })
    .catch((e) => {
      if (seq !== modulesCountSeq) return;
      modulesCount.value = null;
      scopeTotal.value = null;
      message.error(errText(e));
    });
}

function toggleModule(name: string) {
  picked.value = picked.value.includes(name)
    ? picked.value.filter((x) => x !== name)
    : [...picked.value, name];
  refreshModulesCount();
}

// —— 自选场景（第二屏内联展开,计数按 块×场景 叠加口径实时刷新） ——
const scenesList = ref<SceneMainInfo[]>([]);
const pickedScenes = ref<string[]>([]);
const scenesCount = ref<number | null>(null);

let scenesSeq = 0;
async function loadScenes() {
  const seq = ++scenesSeq;
  const list = await invoke<SceneMainInfo[]>("list_scenes", {
    feature: props.feature,
    crossTable: crossTable.value,
  });
  if (seq === scenesSeq) scenesList.value = list;
}

let scenesCountSeq = 0;
function refreshScenesCount() {
  const seq = ++scenesCountSeq;
  if (pickedScenes.value.length === 0) {
    scenesCount.value = 0;
    scopeTotal.value = 0;
    return;
  }
  Promise.all([
    countOf(`${props.mode}_${block.value}`, null, pickedScenes.value),
    countOf("db", null, pickedScenes.value),
  ])
    .then(([n, total]) => {
      if (seq === scenesCountSeq) {
        scenesCount.value = n;
        scopeTotal.value = total;
      }
    })
    .catch((e) => {
      if (seq !== scenesCountSeq) return;
      scenesCount.value = null;
      scopeTotal.value = null;
      message.error(errText(e));
    });
}

function toggleScene(id: string) {
  pickedScenes.value = pickedScenes.value.includes(id)
    ? pickedScenes.value.filter((x) => x !== id)
    : [...pickedScenes.value, id];
  refreshScenesCount();
}

function replaceModules(ids: string[]) {
  picked.value = [...ids];
  refreshModulesCount();
}

function replaceScenes(ids: string[]) {
  pickedScenes.value = [...ids];
  refreshScenesCount();
}

// 一键重置：清空当前功能+当前模式的选块台账（已听完→0、未听完→全部）,重载两屏计数。
function askReset() {
  dialog.warning({
    title: t("scope.resetTitle"),
    content: t("scope.resetConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("reset_mode_progress", {
          feature: props.feature,
          mode: props.mode,
          userId: userStore.userId ?? 0,
        });
        await loadCounts();
        view.value = "block";
        message.success(t("scope.resetDone"));
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}

// 错题本一键重置：仅清当前功能、当前模式的错题标记，保留已听/未听台账与 SRS/测试历史。
function askResetMistake() {
  dialog.warning({
    title: t("scope.resetMistakeTitle"),
    content: t("scope.resetMistakeConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("reset_mistake_book", {
          feature: props.feature,
          mode: props.mode,
          userId: userStore.userId ?? 0,
        });
        await loadCounts();
        message.success(t("scope.resetMistakeDone"));
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}

// 错题本块：第一屏直接开玩该模式错题本（source=${mode}_mistake），始终可点。
// 若本模式暂无错题，父级取词为空后退回选块页并提示。
function startMistake() {
  emit("start", `${props.mode}_mistake`, null, null, roundSize.value);
}

function start() {
  if (scope.value === "modules") {
    if (!picked.value.length) {
      error.value = t("test.needModule");
      return;
    }
    emit("start", `${props.mode}_${block.value}`, picked.value, null, roundSize.value);
  } else if (scope.value === "scenes") {
    if (!pickedScenes.value.length) {
      error.value = t("scene.needScene");
      return;
    }
    emit("start", `${props.mode}_${block.value}`, null, pickedScenes.value, roundSize.value);
  } else {
    emit("start", `${props.mode}_${block.value}`, null, null, roundSize.value);
  }
}
</script>

<template>
  <div class="w-full max-w-2xl mx-auto">
    <h3 class="text-xl font-bold text-slate-800 text-center mb-1">
      {{ titleText }}
    </h3>
    <p class="text-sm text-gray-500 text-center mb-5">{{ t("scope.hint") }}</p>

    <div v-if="loading" class="text-center text-gray-500 py-8">{{ t("test.loading") }}</div>

    <!-- 第一屏：选块 未听过 / 已听过 / 错题本（错题本始终可点）,底部附一键重置 -->
    <div v-else-if="view === 'block'" class="flex flex-col gap-4">
      <div class="grid grid-cols-1 sm:grid-cols-3 gap-4">
        <button
          class="yg-scope border-2 hover:border-teal-300"
          :disabled="!counts.unlistened"
          @click="pickBlock('unlistened')"
        >
          <span class="yg-scope-icon">🆕</span>
          <span class="flex flex-col">
            <span class="text-2xl font-bold text-teal-600">{{ counts.unlistened ?? "-" }}</span>
            <span class="font-semibold text-gray-700">{{ unlistenedLabel }}</span>
          </span>
        </button>
        <button
          class="yg-scope border-2 hover:border-emerald-300"
          :disabled="!counts.listened"
          @click="pickBlock('listened')"
        >
          <span class="yg-scope-icon">✅</span>
          <span class="flex flex-col">
            <span class="text-2xl font-bold text-emerald-600">{{ counts.listened ?? "-" }}</span>
            <span class="font-semibold text-gray-700">{{ listenedLabel }}</span>
          </span>
        </button>
        <div class="relative">
          <button class="yg-scope border-2 hover:border-violet-300 pr-24 h-full" @click="startMistake">
            <span class="yg-scope-icon">📕</span>
            <span class="flex flex-col">
              <span class="text-2xl font-bold text-violet-500">{{ counts.mistake ?? "-" }}</span>
              <span class="font-semibold text-gray-700">{{ mistakeLabel }}</span>
            </span>
          </button>
          <MistakeBookButton
            class="absolute top-2 right-2"
            :feature="feature"
            :mode="props.mode"
            :label="mistakeLabel"
            :count="counts.mistake"
          />
        </div>
      </div>
      <div class="flex justify-center gap-3">
        <button class="yg-pill text-sm" @click="askReset">↺ {{ t("scope.reset") }}</button>
        <button class="yg-pill text-sm" @click="askResetMistake">↺ {{ t("scope.resetMistake") }}</button>
      </div>
    </div>

    <!-- 第二屏：范围 全部数据库 / 自选模块（+已听过块的该模式错题本） -->
    <div v-else class="yg-card p-5 flex flex-col gap-4">
      <div class="flex items-center justify-between">
        <span class="text-sm text-gray-500">
          {{ block === "listened" ? listenedLabel : unlistenedLabel }}
        </span>
        <button class="yg-pill text-sm" @click="backToBlock">↺ {{ t("scope.change") }}</button>
      </div>

      <!-- 每组词数：10 / 20 / 30（三模式共享并记忆上次选择） -->
      <div class="flex items-center justify-center gap-2 flex-wrap">
        <span class="text-sm text-gray-500">{{ t("scope.roundSize") }}</span>
        <button
          v-for="n in ROUND_SIZES"
          :key="n"
          type="button"
          class="px-3 py-1 rounded-full text-sm font-semibold yg-press border"
          :class="roundSize === n ? 'bg-teal-600 text-white border-teal-600' : 'bg-white text-slate-600 border-slate-200'"
          @click="setRoundSize(n)"
        >{{ n }}</button>
      </div>

      <div class="grid grid-cols-3 gap-3">
        <button
          class="px-3 py-3 rounded-lg border w-full text-center font-semibold yg-press"
          :class="scope === 'all' ? 'bg-slate-700 text-white border-slate-700' : 'bg-white'"
          @click="setScope('all')"
        >
          {{ t("scope.all") }}
        </button>
        <button
          class="px-3 py-3 rounded-lg border w-full text-center font-semibold yg-press"
          :class="scope === 'modules' ? 'bg-slate-700 text-white border-slate-700' : 'bg-white'"
          @click="setScope('modules')"
        >
          {{ t("scope.modules") }}
        </button>
        <button
          class="px-3 py-3 rounded-lg border w-full text-center font-semibold yg-press"
          :class="scope === 'scenes' ? 'bg-slate-700 text-white border-slate-700' : 'bg-white'"
          @click="setScope('scenes')"
        >
          {{ t("scene.select") }}
        </button>
      </div>

      <!-- 自选模块：关键词检索 + 多选（块 × 模块叠加计数） -->
      <ModuleSelect
        v-if="scope === 'modules'"
        :modules="modulesList"
        :model-value="picked"
        :feature="props.feature"
        enable-entry-search
        @toggle="toggleModule"
        @replace="replaceModules"
      />

      <SceneSelect
        v-if="scope === 'scenes'"
        :mains="scenesList"
        :model-value="pickedScenes"
        :feature="props.feature"
        enable-entry-search
        @toggle="toggleScene"
        @replace="replaceScenes"
      />

      <p v-if="rangeHint" class="text-sm text-amber-600 font-semibold">{{ rangeHint }}</p>
      <p v-else class="text-sm text-gray-600">
        {{ t("scope.rangeSummary", { total: liveTotal, block: liveBlockLabel, n: liveCount }) }}
      </p>
      <p v-if="error" class="text-red-600 text-sm">{{ error }}</p>

      <button
        class="w-full py-3 rounded-xl font-bold text-white yg-press disabled:opacity-40"
        :class="startColor"
        :disabled="!liveCount"
        @click="start"
      >
        ▶️ {{ t("scope.startWithModules") }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.yg-scope {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  width: 100%;
  padding: 1rem 1.25rem;
  border-radius: 1rem;
  background: rgba(255, 255, 255, 0.92);
  border: 1px solid #e2e8f0;
  box-shadow: 0 1px 3px rgba(15, 23, 42, 0.06);
  color: #1e293b;
  text-align: left;
  cursor: pointer;
  transition:
    transform 0.12s ease,
    box-shadow 0.12s ease;
}
.yg-scope:hover:not(:disabled) {
  transform: translateY(-2px);
  box-shadow: 0 6px 16px rgba(15, 23, 42, 0.1);
}
.yg-scope:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.yg-scope-icon {
  font-size: 1.6rem;
}
</style>
