<script setup lang="ts">
import { ref, computed, onMounted, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { dialog, message } from "../utils/notify";
import { errText } from "../utils/errors";
import { useFeatureStore } from "../stores/featureStore";
import ModuleSelect from "../components/ModuleSelect.vue";
import SceneSelect from "../components/SceneSelect.vue";
import { crossTable } from "../utils/crossTable";
import type { Feature, ModuleInfo, SceneMainInfo } from "../types";

interface ExportResult {
  count: number;
  path: string;
}

type Scope = "all" | "modules" | "scenes";

const { t } = useI18n();
const router = useRouter();
const featureStore = useFeatureStore();

const feature = computed<Feature>(() => featureStore.currentFeature as Feature);
const meta = computed(() => featureStore.meta());

// 仅 noun/verb/adjective/special 四类开放（gender/plural 与 noun 同源，不单列）
const ALLOWED: Feature[] = ["noun", "verb", "adjective", "special"];

const scope = ref<Scope>("all");
const modules = ref<ModuleInfo[]>([]);
const selectedModules = ref<string[]>([]);
const scenes = ref<SceneMainInfo[]>([]);
const selectedScenes = ref<string[]>([]);
const count = ref<number | null>(null);
const loading = ref(false);
const exporting = ref(false);
const lastPath = ref("");

const canExport = computed(
  () =>
    count.value !== null &&
    !loading.value &&
    !exporting.value &&
    (scope.value === "all" ||
      (scope.value === "modules" && selectedModules.value.length > 0) ||
      (scope.value === "scenes" && selectedScenes.value.length > 0)),
);
const allSelected = computed(
  () => modules.value.length > 0 && selectedModules.value.length === modules.value.length,
);

onMounted(async () => {
  if (!ALLOWED.includes(feature.value)) {
    router.replace({ name: "workspace", params: { feature: feature.value } });
    return;
  }
  await loadModules();
  await loadScenes();
  await refreshCount();
});

watch(
  [scope, selectedModules, selectedScenes, crossTable],
  () => {
    lastPath.value = "";
    if (scope.value === "scenes") void loadScenes();
    void refreshCount();
  },
  { deep: true },
);

async function loadModules() {
  try {
    modules.value = await invoke<ModuleInfo[]>("list_modules", { feature: feature.value });
  } catch (e) {
    message.error(errText(e));
    modules.value = [];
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
    if (seq === scenesSeq) scenes.value = list;
  } catch (e) {
    if (seq !== scenesSeq) return;
    message.error(errText(e));
    scenes.value = [];
  }
}

let countSeq = 0;
async function refreshCount() {
  const seq = ++countSeq;
  loading.value = true;
  try {
    if (
      (scope.value === "modules" && selectedModules.value.length === 0) ||
      (scope.value === "scenes" && selectedScenes.value.length === 0)
    ) {
      count.value = null;
      return;
    }
    const n = await invoke<number>("get_word_count", {
      feature: feature.value,
      source: scope.value === "modules" ? "modules" : scope.value === "scenes" ? "scenes" : "db",
      userId: null,
      modules: scope.value === "modules" ? selectedModules.value : null,
      scenes: scope.value === "scenes" ? selectedScenes.value : null,
      crossTable: crossTable.value,
    });
    if (seq === countSeq) count.value = n;
  } catch (e) {
    if (seq !== countSeq) return;
    message.error(errText(e));
    count.value = null;
  } finally {
    if (seq === countSeq) loading.value = false;
  }
}

function setScope(next: Scope) {
  scope.value = next;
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

function selectAll() {
  selectedModules.value = modules.value.map((m) => m.name);
}

function clearModules() {
  selectedModules.value = [];
}

function doExport() {
  if (!canExport.value || count.value === null) return;
  const n = count.value;
  dialog.warning({
    title: t("export.confirmTitle"),
    content: t("export.confirmContent", { n, name: t(meta.value.nameKey) }),
    positiveText: t("export.confirmYes"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => void runExport(),
  });
}

async function runExport() {
  exporting.value = true;
  try {
    const res = await invoke<ExportResult>("export_words", {
      feature: feature.value,
      modules: scope.value === "modules" ? selectedModules.value : null,
      scenes: scope.value === "scenes" ? selectedScenes.value : null,
      crossTable: crossTable.value,
    });
    lastPath.value = res.path;
    message.success(t("export.success", { n: res.count }));
  } catch (e) {
    message.error(errText(e));
  } finally {
    exporting.value = false;
  }
}

async function openFile() {
  if (!lastPath.value) return;
  try {
    await openPath(lastPath.value);
    return;
  } catch (e) {
    // .json 在部分 Windows 机器没有默认程序；继续尝试在资源管理器中定位。
    console.warn("[YouGerm] openPath 失败，尝试在资源管理器中定位:", e);
  }
  try {
    await revealItemInDir(lastPath.value);
    message.info(t("export.openRevealed"));
  } catch (e) {
    console.warn("[YouGerm] revealItemInDir 失败:", e);
    message.error(t("export.openFailed"));
  }
}
</script>

<template>
  <div class="min-h-full flex flex-col items-center p-6">
    <div class="w-full max-w-3xl">
      <button class="yg-pill mb-5" @click="router.push({ name: 'workspace', params: { feature } })">
        ← {{ t("common.back") }}
      </button>

      <div class="yg-card p-6">
        <div class="flex items-center gap-3 mb-5">
          <span
            class="grid place-items-center w-12 h-12 rounded-2xl text-2xl text-white shadow"
            :style="{ background: meta.tint }"
            >{{ meta.icon }}</span
          >
          <div>
            <h1 class="text-xl font-bold text-slate-800">{{ t("export.title") }}</h1>
            <p class="text-sm text-gray-500">{{ t(meta.nameKey) }}</p>
          </div>
        </div>

        <!-- 范围选择：两张清晰的模式卡，沿用工作区磁贴的视觉语言 -->
        <p class="text-sm font-semibold text-slate-700 mb-2">{{ t("export.scopeLabel") }}</p>
        <div class="grid grid-cols-1 sm:grid-cols-3 gap-3 mb-5">
          <button
            class="yg-press flex items-center gap-3 p-4 rounded-2xl border text-left transition"
            :class="scope === 'all'
              ? 'border-blue-500 bg-blue-50 shadow-sm'
              : 'border-slate-200 bg-white hover:border-blue-300'"
            @click="setScope('all')"
          >
            <span class="grid place-items-center w-10 h-10 rounded-xl bg-blue-100 text-xl">🌍</span>
            <span class="min-w-0">
              <span class="block font-bold text-slate-800">{{ t("export.scopeAll") }}</span>
              <span class="block text-xs text-slate-500 mt-0.5">{{ t("export.scopeAllHint") }}</span>
            </span>
            <span v-if="scope === 'all'" class="ml-auto text-blue-600 font-bold">✓</span>
          </button>
          <button
            class="yg-press flex items-center gap-3 p-4 rounded-2xl border text-left transition"
            :class="scope === 'modules'
              ? 'border-emerald-500 bg-emerald-50 shadow-sm'
              : 'border-slate-200 bg-white hover:border-emerald-300'"
            @click="setScope('modules')"
          >
            <span class="grid place-items-center w-10 h-10 rounded-xl bg-emerald-100 text-xl">🧩</span>
            <span class="min-w-0">
              <span class="block font-bold text-slate-800">{{ t("export.scopeModules") }}</span>
              <span class="block text-xs text-slate-500 mt-0.5">{{ t("export.scopeModulesHint") }}</span>
            </span>
            <span v-if="scope === 'modules'" class="ml-auto text-emerald-600 font-bold">✓</span>
          </button>
          <button
            class="yg-press flex items-center gap-3 p-4 rounded-2xl border text-left transition"
            :class="scope === 'scenes'
              ? 'border-violet-500 bg-violet-50 shadow-sm'
              : 'border-slate-200 bg-white hover:border-violet-300'"
            @click="setScope('scenes')"
          >
            <span class="grid place-items-center w-10 h-10 rounded-xl bg-violet-100 text-xl">🧭</span>
            <span class="min-w-0">
              <span class="block font-bold text-slate-800">{{ t("scene.select") }}</span>
              <span class="block text-xs text-slate-500 mt-0.5">{{ t("scene.hint") }}</span>
            </span>
            <span v-if="scope === 'scenes'" class="ml-auto text-violet-600 font-bold">✓</span>
          </button>
        </div>

        <!-- 模块多选：直接复用学习/测试里的成熟分组卡片 -->
        <section
          v-if="scope === 'modules'"
          class="rounded-2xl border border-slate-200 bg-white/70 p-4 mb-5"
        >
          <div class="flex flex-wrap items-center justify-between gap-2 mb-3">
            <div>
              <p class="font-bold text-slate-800">{{ t("export.moduleSectionTitle") }}</p>
              <p class="text-xs text-slate-500 mt-0.5">
                {{ t("export.selectedModules", { n: selectedModules.length, total: modules.length }) }}
              </p>
            </div>
            <div class="flex gap-2">
              <button class="yg-pill" :disabled="allSelected" @click="selectAll">
                ✓ {{ t("export.selectAll") }}
              </button>
              <button class="yg-pill" :disabled="!selectedModules.length" @click="clearModules">
                ✕ {{ t("export.clearModules") }}
              </button>
            </div>
          </div>

          <ModuleSelect
            :modules="modules"
            :model-value="selectedModules"
            :feature="feature"
            enable-entry-search
            @toggle="toggleModule"
            @replace="replaceModules"
          />

          <p v-if="!selectedModules.length" class="text-sm text-amber-600 font-semibold mt-3">
            {{ t("export.needModule") }}
          </p>
        </section>

        <section
          v-if="scope === 'scenes'"
          class="rounded-2xl border border-slate-200 bg-white/70 p-4 mb-5"
        >
          <SceneSelect
            :mains="scenes"
            :model-value="selectedScenes"
            :feature="feature"
            enable-entry-search
            @toggle="toggleScene"
            @replace="replaceScenes"
          />

          <p v-if="!selectedScenes.length" class="text-sm text-amber-600 font-semibold mt-3">
            {{ t("scene.needScene") }}
          </p>
        </section>

        <div class="rounded-xl border border-slate-200 bg-slate-50 p-5 mb-5">
          <p class="text-sm text-gray-600 mb-1">
            {{ scope === 'modules' ? t("export.countLabelModules") : t("export.countLabel") }}
          </p>
          <p class="text-3xl font-bold tabular-nums text-blue-700">
            {{ loading ? "…" : (count ?? "—") }}
          </p>
          <p class="text-xs text-gray-400 mt-2">{{ t("export.formatHint") }}</p>
          <p v-if="crossTable && scope === 'scenes'" class="text-xs text-blue-600 mt-1">
            {{ t("export.crossFormatHint") }}
          </p>
        </div>

        <div class="flex gap-3">
          <button class="yg-action flex-1" :disabled="!canExport" @click="doExport">
            {{ exporting ? t("common.loading") : t("export.doExport") }}
          </button>
          <button v-if="lastPath" class="yg-action flex-1" @click="openFile">
            {{ t("export.openFile") }}
          </button>
        </div>

        <p v-if="lastPath" class="mt-3 text-xs text-gray-400 break-all">📄 {{ lastPath }}</p>
      </div>
    </div>
  </div>
</template>
