<script setup lang="ts">
// 测试配置（阶段35 对齐学习模式双屏闸门）：第一屏选块（未测试/已测试/错题本）→ 第二屏范围（全部数据库/自选模块）+题量。
// 错题本块（source=test_mistake）始终可点：该模式自身答错的题重玩，隐藏范围选择（仅选题量）。
import { ref, watch, onMounted, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import { dialog, message } from "../utils/notify";
import { errText } from "../utils/errors";
import { useRouter } from "vue-router";
import { useUserStore } from "../stores/userStore";
import { useTestStore } from "../stores/testStore";
import { useFeatureStore } from "../stores/featureStore";
import type { ModuleInfo, Question, SceneMainInfo, WordSource } from "../types";
import ModuleSelect from "../components/ModuleSelect.vue";
import SceneSelect from "../components/SceneSelect.vue";
import MistakeBookButton from "../components/MistakeBookButton.vue";
import { crossTable } from "../utils/crossTable";

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();
const testStore = useTestStore();
const featureStore = useFeatureStore();

const feature = computed(() => featureStore.currentFeature);

type Block = "tested" | "untested" | "mistake";
const view = ref<"block" | "config">("block");
const block = ref<Block>("untested");
const scope = ref<"all" | "modules" | "scenes">("all");
const counts = ref<{ tested: number; untested: number; mistake: number }>({ tested: 0, untested: 0, mistake: 0 });
// 提交给后端的 source：错题本块=test_mistake；否则=第一屏所选块
const source = computed<WordSource>(() => (block.value === "mistake" ? "test_mistake" : block.value));
const scopeBlockLabel = computed(() =>
  block.value === "tested"
    ? t("test.sourceTested")
    : block.value === "mistake"
      ? t("test.sourceMistake")
      : t("test.sourceUntested"),
);
// 未勾选范围时给出明确提示，避免底部显示「本范围共 0 词」与上方卡片词数冲突
const scopeHint = computed(() => {
  if (block.value === "mistake") return "";
  if (scope.value === "modules" && selectedModules.value.length === 0) return t("test.needModule");
  if (scope.value === "scenes" && selectedScenes.value.length === 0) return t("scene.needScene");
  return "";
});

const countOptions = [10, 20, 30, 50, 100, "all"] as const;
const count = ref<number | "all">(10);
const wordCount = ref<number>(0);
const scopeTotal = ref<number>(0);
const loading = ref(false);
const error = ref("");

// 自选模块/场景：可用列表（含词数）+ 已选 id（多选）
const modulesAvailable = ref<ModuleInfo[]>([]);
const selectedModules = ref<string[]>([]);
const scenesAvailable = ref<SceneMainInfo[]>([]);
const selectedScenes = ref<string[]>([]);

async function loadModules() {
  try {
    modulesAvailable.value = await invoke<ModuleInfo[]>("list_modules", { feature: feature.value });
  } catch (e) {
    error.value = errText(e);
  }
}

let scenesSeq = 0;
async function loadScenes() {
  const seq = ++scenesSeq;
  try {
    const list = await invoke<SceneMainInfo[]>("list_scenes", {
      feature: feature.value,
      crossTable: crossTable.value,
    });
    if (seq === scenesSeq) scenesAvailable.value = list;
  } catch (e) {
    if (seq === scenesSeq) error.value = errText(e);
  }
}

function toggleModule(name: string) {
  const i = selectedModules.value.indexOf(name);
  if (i >= 0) selectedModules.value.splice(i, 1);
  else selectedModules.value.push(name);
}

function toggleScene(id: string) {
  const i = selectedScenes.value.indexOf(id);
  if (i >= 0) selectedScenes.value.splice(i, 1);
  else selectedScenes.value.push(id);
}

function replaceModules(ids: string[]) {
  selectedModules.value = [...ids];
}

function replaceScenes(ids: string[]) {
  selectedScenes.value = [...ids];
}

// 第一屏三档词数预览（不叠加模块）
async function loadCounts() {
  error.value = "";
  try {
    const [tested, untested, mistake] = await Promise.all(
      (["tested", "untested", "test_mistake"] as const).map((s) =>
        invoke<number>("get_word_count", { feature: feature.value, source: s, userId: userStore.userId }),
      ),
    );
    counts.value = { tested, untested, mistake };
  } catch (e) {
    error.value = errText(e);
  }
}

function pickBlock(b: Block) {
  block.value = b;
  if (b === "mistake") scope.value = "all";
  view.value = "config";
  if (scope.value === "modules") loadModules();
  if (scope.value === "scenes") loadScenes();
  refreshCount();
}

// 一键重置（非破坏）：写下当前功能的已测试基线→已测试→0、未测试→全部；不删测试历史/排行榜。
function askResetTest() {
  dialog.warning({
    title: t("scope.resetTitle"),
    content: t("scope.resetConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("reset_test_scope", { feature: feature.value, userId: userStore.userId ?? 0 });
        await loadCounts();
        message.success(t("scope.resetDone"));
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}

// 错题本一键重置：仅清当前功能、测试模式的错题标记，保留测试历史/排行榜与 SRS。
function askResetMistake() {
  dialog.warning({
    title: t("scope.resetMistakeTitle"),
    content: t("scope.resetMistakeConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("reset_mistake_book", {
          feature: feature.value,
          mode: "test",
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

// 返回换块：清空范围选择，重新拉两档词数
function backToBlock() {
  view.value = "block";
  scope.value = "all";
  selectedModules.value = [];
  selectedScenes.value = [];
  loadCounts();
}

let countSeq = 0;
async function refreshCount() {
  const seq = ++countSeq;
  error.value = "";
  // 自选模块但未勾选任何模块：不查询，直接计 0，等用户选
  if (
    block.value !== "mistake" &&
    ((scope.value === "modules" && selectedModules.value.length === 0) ||
      (scope.value === "scenes" && selectedScenes.value.length === 0))
  ) {
    wordCount.value = 0;
    scopeTotal.value = 0;
    return;
  }
  try {
    const mods = block.value !== "mistake" && scope.value === "modules" ? selectedModules.value : null;
    const scs = block.value !== "mistake" && scope.value === "scenes" ? selectedScenes.value : null;
    // 同时取本范围总数，便于与单个模块/场景卡片上的总词数对齐
    const [n, total] = await Promise.all([
      invoke<number>("get_word_count", {
        feature: feature.value,
        source: source.value,
        userId: userStore.userId,
        modules: mods,
        scenes: scs,
        crossTable: crossTable.value,
      }),
      block.value !== "mistake"
        ? invoke<number>("get_word_count", {
            feature: feature.value,
            source: "db",
            userId: userStore.userId,
            modules: mods,
            scenes: scs,
            crossTable: crossTable.value,
          })
        : Promise.resolve(0),
    ]);
    if (seq === countSeq) {
      wordCount.value = n;
      scopeTotal.value = block.value !== "mistake" ? total : n;
    }
  } catch (e) {
    if (seq !== countSeq) return;
    wordCount.value = 0;
    scopeTotal.value = 0;
    error.value = errText(e);
  }
}

onMounted(() => {
  if (view.value === "block") loadCounts();
  else refreshCount();
});
watch(scope, (s) => {
  if (s === "modules") loadModules();
  if (s === "scenes") loadScenes();
  refreshCount();
});
watch(selectedModules, refreshCount, { deep: true });
watch(selectedScenes, refreshCount, { deep: true });
watch(crossTable, () => {
  if (scope.value === "scenes") loadScenes();
  refreshCount();
});

async function start() {
  error.value = "";
  if (block.value !== "mistake" && scope.value === "modules" && selectedModules.value.length === 0) {
    error.value = t("test.needModule");
    return;
  }
  if (block.value !== "mistake" && scope.value === "scenes" && selectedScenes.value.length === 0) {
    error.value = t("scene.needScene");
    return;
  }
  if (block.value === "mistake" && wordCount.value === 0) {
    message.warning(t("common.noMistakes"));
    return;
  }
  loading.value = true;
  try {
    const questions = await invoke<Question[]>("fetch_test_words", {
      feature: feature.value,
      userId: userStore.userId,
      source: source.value,
      count: count.value === "all" ? null : count.value,
      modules: block.value !== "mistake" && scope.value === "modules" ? selectedModules.value : null,
      scenes: block.value !== "mistake" && scope.value === "scenes" ? selectedScenes.value : null,
      crossTable: crossTable.value,
    });
    testStore.setTest(feature.value, questions, source.value);
    router.push({ name: "test-run", params: { feature: feature.value } });
  } catch (e) {
    error.value = errText(e);
  } finally {
    loading.value = false;
  }
}
</script>

<template>
  <div class="p-6 max-w-2xl mx-auto">
    <div class="flex items-center justify-between mb-6">
      <h1 class="text-xl font-bold">{{ t("test.config") }}</h1>
      <button class="yg-pill" @click="router.push({ name: 'workspace', params: { feature } })">
        ← {{ t("common.back") }}
      </button>
    </div>

    <!-- 第一屏：选块 未测试 / 已测试（与学习模式选块同构） -->
    <template v-if="view === 'block'">
      <p class="text-center text-gray-500 mb-6">{{ t("test.pickBlock") }}</p>
      <div class="grid grid-cols-1 sm:grid-cols-3 gap-4">
        <button
          class="yg-card p-6 text-left yg-press border-2 border-transparent hover:border-blue-300"
          @click="pickBlock('untested')"
        >
          <div class="text-2xl font-bold text-blue-600">{{ counts.untested }}</div>
          <div class="mt-1 font-semibold text-gray-700">🆕 {{ t("test.sourceUntested") }}</div>
        </button>
        <button
          class="yg-card p-6 text-left yg-press border-2 border-transparent hover:border-emerald-300"
          @click="pickBlock('tested')"
        >
          <div class="text-2xl font-bold text-emerald-600">{{ counts.tested }}</div>
          <div class="mt-1 font-semibold text-gray-700">✅ {{ t("test.sourceTested") }}</div>
        </button>
        <div class="relative">
          <button
            class="yg-card p-6 pr-20 text-left yg-press border-2 border-transparent hover:border-violet-300 w-full h-full"
            @click="pickBlock('mistake')"
          >
            <div class="text-2xl font-bold text-violet-500">{{ counts.mistake }}</div>
            <div class="mt-1 font-semibold text-gray-700">📕 {{ t("test.sourceMistake") }}</div>
          </button>
          <MistakeBookButton
            class="absolute top-2 right-2"
            :feature="feature"
            mode="test"
            :label="t('test.sourceMistake')"
            :count="counts.mistake"
          />
        </div>
      </div>
      <div class="flex justify-center gap-3 mt-4">
        <button class="yg-pill text-sm" @click="askResetTest">↺ {{ t("scope.reset") }}</button>
        <button class="yg-pill text-sm" @click="askResetMistake">↺ {{ t("scope.resetMistake") }}</button>
      </div>
    </template>

    <!-- 第二屏：范围（全部数据库/自选模块）+ 题量 + 开始；错题本块隐藏范围选择（仅选题量） -->
    <div v-else class="yg-card p-6 flex flex-col gap-6">
      <!-- 当前块 + 换块回退（错题本块也保留，便于退回换块） -->
      <div class="flex items-center justify-between mb-2">
        <span class="text-sm text-gray-500">
          {{ block === "tested" ? t("test.sourceTested") : block === "mistake" ? t("test.sourceMistake") : t("test.sourceUntested") }}
        </span>
        <button class="yg-pill text-sm" @click="backToBlock">↺ {{ t("scope.change") }}</button>
      </div>
      <div v-if="block !== 'mistake'">
        <div class="grid grid-cols-3 gap-3">
          <button
            class="px-3 py-3 rounded-lg border w-full text-center font-semibold yg-press"
            :class="scope === 'all' ? 'bg-blue-600 text-white border-blue-600' : 'bg-white'"
            @click="scope = 'all'"
          >
            {{ t("test.sourceAll") }}
          </button>
          <button
            class="px-3 py-3 rounded-lg border w-full text-center font-semibold yg-press"
            :class="scope === 'modules' ? 'bg-blue-600 text-white border-blue-600' : 'bg-white'"
            @click="scope = 'modules'"
          >
            {{ t("test.sourceModules") }}
          </button>
          <button
            class="px-3 py-3 rounded-lg border w-full text-center font-semibold yg-press"
            :class="scope === 'scenes' ? 'bg-blue-600 text-white border-blue-600' : 'bg-white'"
            @click="scope = 'scenes'"
          >
            {{ t("scene.select") }}
          </button>
        </div>

        <!-- 自选模块：关键词检索 + 多选胶囊（组件实时接收父级查询的模块列表） -->
        <ModuleSelect
          v-if="scope === 'modules'"
          :modules="modulesAvailable"
          :model-value="selectedModules"
          :feature="feature"
          enable-entry-search
          class="mt-4"
          @toggle="toggleModule"
          @replace="replaceModules"
        />

        <SceneSelect
          v-if="scope === 'scenes'"
          :mains="scenesAvailable"
          :model-value="selectedScenes"
          :feature="feature"
          enable-entry-search
          class="mt-4"
          @toggle="toggleScene"
          @replace="replaceScenes"
        />
      </div>

      <div v-if="scopeHint" class="text-sm text-amber-600 font-semibold">
        {{ scopeHint }}
      </div>
      <div v-else class="text-sm text-gray-600">
        {{ t("scope.rangeSummary", { total: scopeTotal, block: scopeBlockLabel, n: wordCount }) }}
      </div>

      <div>
        <div class="text-sm text-gray-500 mb-2">{{ t("test.count") }}</div>
        <div class="grid grid-cols-3 gap-2 sm:grid-cols-6">
          <button
            v-for="c in countOptions"
            :key="String(c)"
            class="px-4 py-2 rounded-lg border w-full text-center"
            :class="count === c ? 'bg-blue-600 text-white border-blue-600' : 'bg-white'"
            @click="count = c"
          >
            {{ c === "all" ? t("test.all") : c }}
          </button>
        </div>
      </div>

      <p v-if="error" class="text-red-600 text-sm">{{ error }}</p>

      <button
        class="yg-press rounded-lg bg-emerald-600 text-white py-3 font-semibold disabled:opacity-50"
        :disabled="loading || wordCount === 0"
        @click="start"
      >
        {{ loading ? t("test.loading") : t("test.start") }}
      </button>
    </div>
  </div>
</template>
