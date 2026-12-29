<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted, h } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { dialog, message } from "../utils/notify";
import { errText, rawErrorText } from "../utils/errors";
import { formatDbTime } from "../utils/time";
import AsyncState from "../components/AsyncState.vue";
import type {
  Feature,
  ImportStats,
  ImportHistoryRow,
  ImportSceneIssueReport,
} from "../types";
import { useUserStore } from "../stores/userStore";
import { useFeatureStore, FEATURE_LIST } from "../stores/featureStore";

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();
const featureStore = useFeatureStore();

// 导入目标功能：默认取当前工作区功能，可在 5 个词表间切换。
// plural 与 noun 同属 words 表，不单列为导入目标（避免同一张表两个入口）；
// 在复数识别工作区进入时回落到 noun。
const target = ref<Feature>(featureStore.currentFeature === "plural" ? "noun" : featureStore.currentFeature);
const features = FEATURE_LIST.filter((f) => f.feature !== "plural");

const busy = ref(false);
// 导入前单词去重（默认开）：关掉后不查库内已有词，同拼写一律新增一条
const dedupe = ref(true);
const stage = ref("");
const processed = ref(0);
const total = ref(0);
const stats = ref<ImportStats | null>(null);
const error = ref("");
const historyError = ref<string | null>(null);
// NO_SCENE_MATCH 结构化明细：后端一次列全问题词，前端用表格展示而非吞成通用错误码
const sceneIssues = ref<ImportSceneIssueReport | null>(null);

// 历史上传记录面板
const showHistory = ref(false);
const history = ref<ImportHistoryRow[]>([]);
const historyLoading = ref(false);

let unlisten: UnlistenFn | null = null;

onMounted(async () => {
  // 双重防御：非管理员直连导入页一律退回当前工作区
  if (!userStore.isAdmin) {
    message.warning(t("admin.noPermission"));
    router.replace({ name: "workspace", params: { feature: featureStore.currentFeature } });
    return;
  }
  unlisten = await listen<{ stage: string; processed: number; total: number }>(
    "import-progress",
    (e) => {
      stage.value = e.payload.stage;
      processed.value = e.payload.processed;
      total.value = e.payload.total;
    },
  );
});

onUnmounted(() => {
  if (unlisten) unlisten();
});

const percent = () => (total.value > 0 ? Math.round((processed.value / total.value) * 100) : 0);
const stageLabel = () => {
  if (stage.value === "parsing") return t("admin.parsing");
  if (stage.value === "validating") return t("admin.validating");
  if (stage.value === "writing") return t("admin.writing");
  return "";
};
const targetMeta = computed(() => featureStore.meta(target.value));

const NO_SCENE_MATCH_PREFIX = "NO_SCENE_MATCH:";
const SCENE_TABLE_KEYS: Record<string, string> = {
  words: "admin.sceneTableWords",
  verbs: "admin.sceneTableVerbs",
  adjectives: "admin.sceneTableAdjs",
  special_words: "admin.sceneTableSpecials",
};

function parseSceneIssues(raw: string): ImportSceneIssueReport | null {
  if (!raw.startsWith(NO_SCENE_MATCH_PREFIX)) return null;
  try {
    const parsed = JSON.parse(raw.slice(NO_SCENE_MATCH_PREFIX.length));
    if (!parsed || !Array.isArray(parsed.issues)) return null;
    return parsed as ImportSceneIssueReport;
  } catch {
    return null;
  }
}

function sceneTableLabel(table: string): string {
  const key = SCENE_TABLE_KEYS[table];
  return key ? t(key) : table;
}

/** 导入历史里的结构化错误转人类可读文本，供详情弹窗展示。 */
function formatImportErrorMessage(msg: string | null | undefined): string {
  if (!msg) return "";
  const report = parseSceneIssues(msg);
  if (!report) return msg;
  const lines = [t("admin.sceneMatchTitle", { n: report.count })];
  for (const issue of report.issues) {
    lines.push(
      `${issue.index}. [${sceneTableLabel(issue.table)}] ${issue.germanWord} | ` +
        `${t("admin.sceneThZh")}: ${issue.meaningZh || "-"} | ` +
        `${t("admin.sceneThEn")}: ${issue.meaningEn || "-"} | ${issue.reason}`,
    );
  }
  return lines.join("\n");
}

function showHistoryError(row: ImportHistoryRow) {
  dialog.info({
    title: t("admin.errorDetailTitle"),
    content: () =>
      h(
        "pre",
        { class: "whitespace-pre-wrap max-h-96 overflow-auto text-left text-xs leading-relaxed" },
        formatImportErrorMessage(row.errorMsg),
      ),
    positiveText: t("common.confirm"),
  });
}

// 上传成功后弹窗：本次上传 / 比对去重 / 实际录入 / 去重开关
function showResult(s: ImportStats) {
  dialog.info({
    title: t("admin.resultTitle"),
    content: () =>
      h("div", { class: "flex flex-col gap-1.5 py-1" }, [
        h("p", {}, t("admin.resTotal", { n: s.total })),
        h("p", { class: "text-gray-500" }, t("admin.resSkipped", { n: s.skipped })),
        h("p", { class: "font-semibold text-emerald-600" }, t("admin.resInserted", { n: s.inserted })),
        h(
          "p",
          { class: dedupe.value ? "text-xs text-gray-400" : "text-xs text-amber-700" },
          t("admin.resDedupe", { mode: dedupe.value ? t("admin.dedupeOn") : t("admin.dedupeOff") }),
        ),
      ]),
    positiveText: t("common.confirm"),
  });
}

async function onFile(ev: Event) {
  const input = ev.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  error.value = "";
  stats.value = null;
  sceneIssues.value = null;
  busy.value = true;
  stage.value = "parsing";
  processed.value = 0;
  total.value = 0;
  try {
    const text = await file.text();
    stats.value = await invoke<ImportStats>("import_json", {
      userId: userStore.userId,
      feature: target.value,
      fileName: file.name,
      dedupe: dedupe.value,
      autoMatch: false,
      json: text,
    });
    showResult(stats.value);
    // 导入已落一条历史；若面板打开则同步刷新
    if (showHistory.value) await loadHistory();
  } catch (e) {
    const raw = rawErrorText(e);
    sceneIssues.value = parseSceneIssues(raw);
    error.value = sceneIssues.value
      ? t("admin.sceneMatchTitle", { n: sceneIssues.value.count })
      : errText(e);
    message.error(error.value);
    if (showHistory.value) await loadHistory();
  } finally {
    busy.value = false;
    input.value = ""; // 允许重复选择同一文件
  }
}

async function loadHistory() {
  historyLoading.value = true;
  historyError.value = null;
  try {
    history.value = await invoke<ImportHistoryRow[]>("list_import_history", {
      userId: userStore.userId,
    });
    showHistory.value = true;
  } catch (e) {
    history.value = [];
    historyError.value = errText(e);
  } finally {
    historyLoading.value = false;
  }
}

function toggleHistory() {
  if (showHistory.value) {
    showHistory.value = false;
  } else {
    loadHistory();
  }
}

/** feature 键 → 当前语言的功能名（复用 5 功能 meta） */
function featureLabel(f: string): string {
  const hit = features.find((x) => x.feature === f);
  return hit ? t(hit.nameKey) : f;
}
</script>

<template>
  <div class="p-6 max-w-2xl mx-auto">
    <div class="flex items-center justify-between mb-6">
      <h1 class="text-xl font-bold">{{ t("admin.title") }}</h1>
      <button class="yg-pill" @click="router.push({ name: 'workspace', params: { feature: target } })">
        ← {{ t("common.back") }}
      </button>
    </div>

    <div class="yg-card p-6 flex flex-col gap-6">
      <!-- 选择目标功能（5 选 1） -->
      <div>
        <div class="text-sm text-gray-500 mb-2">{{ t("admin.targetFeature") }}</div>
        <div class="grid grid-cols-3 sm:grid-cols-5 gap-2">
          <button
            v-for="f in features"
            :key="f.feature"
            class="px-2 py-2 rounded-lg border w-full text-center text-sm yg-press flex flex-col items-center gap-1"
            :class="target === f.feature ? 'bg-blue-600 text-white border-blue-600' : 'bg-white'"
            @click="target = f.feature"
          >
            <span class="text-lg leading-none">{{ f.icon }}</span>
            <span class="text-xs">{{ t(f.nameKey) }}</span>
          </button>
        </div>
        <p class="text-xs text-gray-400 mt-2">{{ t("admin.formatHint") }}：{{ t(targetMeta.descKey) }}</p>
      </div>

      <!-- 导入前去重开关（默认开）：关闭后不比对库内已有词，同拼写一律新增 -->
      <div
        class="flex items-start justify-between gap-3 rounded-xl border px-3 py-2.5"
        :class="dedupe ? 'border-emerald-200 bg-emerald-50/60' : 'border-amber-300 bg-amber-50'"
      >
        <div class="min-w-0">
          <div class="text-sm font-semibold text-gray-800">{{ t("admin.dedupeTitle") }}</div>
          <p class="text-xs mt-0.5" :class="dedupe ? 'text-gray-500' : 'text-amber-800'">
            {{ dedupe ? t("admin.dedupeHintOn") : t("admin.dedupeHintOff") }}
          </p>
        </div>
        <button
          class="yg-pill yg-press shrink-0"
          role="switch"
          :aria-checked="dedupe"
          :disabled="busy"
          :class="dedupe ? 'bg-emerald-500 text-white' : 'bg-amber-500 text-white'"
          @click="dedupe = !dedupe"
        >
          {{ dedupe ? t("admin.dedupeOn") : t("admin.dedupeOff") }}
        </button>
      </div>

      <label class="flex flex-col gap-2">
        <span class="text-sm text-gray-500">{{ t("admin.upload") }}</span>
        <input
          type="file"
          accept="application/json,.json"
          :disabled="busy"
          @change="onFile"
          class="border rounded-lg p-2 text-sm bg-white file:mr-3 file:rounded file:border-0 file:bg-blue-600 file:text-white file:px-3 file:py-1 file:text-sm"
        />
      </label>

      <!-- 进度条 -->
      <div v-if="busy || stats">
        <div class="flex justify-between text-sm mb-1">
          <span>{{ stageLabel() || t("common.loading") }}</span>
          <span class="text-gray-500">{{ processed }} / {{ total }}</span>
        </div>
        <div class="h-2 bg-gray-200 rounded overflow-hidden">
          <div
            class="h-2 bg-emerald-500 transition-all"
            :style="{ width: (stats ? 100 : percent()) + '%' }"
          ></div>
        </div>
      </div>

      <p v-if="error" class="text-red-600 text-sm">{{ error }}</p>

      <!-- 语义场景未命中：一次列全问题词，避免逐个修复反复导入 -->
      <div v-if="sceneIssues" class="rounded-lg border border-red-200 bg-red-50/50 p-3">
        <p class="text-sm font-semibold text-red-700 mb-1">
          {{ t("admin.sceneMatchTitle", { n: sceneIssues.count }) }}
        </p>
        <p class="text-xs text-red-600 mb-2">{{ t("admin.sceneMatchRollback") }}</p>
        <div class="overflow-auto max-h-72">
          <table class="w-full text-xs border-collapse text-left">
            <thead class="sticky top-0 bg-red-50 text-red-700">
              <tr>
                <th class="py-1.5 pr-2 font-medium whitespace-nowrap">{{ t("admin.sceneThIndex") }}</th>
                <th class="py-1.5 pr-2 font-medium whitespace-nowrap">{{ t("admin.sceneThTable") }}</th>
                <th class="py-1.5 pr-2 font-medium whitespace-nowrap">{{ t("admin.sceneThWord") }}</th>
                <th class="py-1.5 pr-2 font-medium whitespace-nowrap">{{ t("admin.sceneThZh") }}</th>
                <th class="py-1.5 pr-2 font-medium whitespace-nowrap">{{ t("admin.sceneThEn") }}</th>
                <th class="py-1.5 font-medium whitespace-nowrap">{{ t("admin.sceneThReason") }}</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="issue in sceneIssues.issues"
                :key="issue.index"
                class="border-t border-red-100 align-top text-gray-700"
              >
                <td class="py-1.5 pr-2 tabular-nums">{{ issue.index }}</td>
                <td class="py-1.5 pr-2 whitespace-nowrap">{{ sceneTableLabel(issue.table) }}</td>
                <td class="py-1.5 pr-2 font-medium">{{ issue.germanWord }}</td>
                <td class="py-1.5 pr-2">{{ issue.meaningZh || "-" }}</td>
                <td class="py-1.5 pr-2">{{ issue.meaningEn || "-" }}</td>
                <td class="py-1.5 break-all" :title="issue.reason">{{ issue.reason }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div v-if="stats" class="text-sm text-gray-700 bg-emerald-50 rounded-lg p-3">
        {{ t("admin.done", { inserted: stats.inserted, skipped: stats.skipped, total: stats.total }) }}
      </div>

      <!-- 历史上传记录 -->
      <div class="flex justify-center">
        <button class="yg-pill yg-press" :disabled="busy" @click="toggleHistory">
          {{ t("admin.historyBtn") }} {{ showHistory ? "▴" : "▾" }}
        </button>
      </div>
      <div v-if="showHistory" class="border rounded-xl bg-white overflow-x-auto">
        <AsyncState
          :loading="historyLoading"
          :error="historyError"
          :empty="history.length === 0"
          :empty-text="t('admin.historyEmpty')"
          :skeleton="2"
          @retry="loadHistory"
        >
        <table class="w-full text-sm border-collapse">
          <thead>
            <tr class="text-left text-xs text-gray-500 border-b bg-gray-50">
              <th class="py-2 px-2 font-medium">{{ t("admin.thTime") }}</th>
              <th class="py-2 px-2 font-medium">{{ t("admin.thUser") }}</th>
              <th class="py-2 px-2 font-medium">{{ t("admin.thFeature") }}</th>
              <th class="py-2 px-2 font-medium">{{ t("admin.thFile") }}</th>
              <th class="py-2 px-2 font-medium">{{ t("admin.thStatus") }}</th>
              <th class="py-2 px-1 font-medium text-center">{{ t("admin.thDedupe") }}</th>
              <th class="py-2 px-1 font-medium text-right">{{ t("admin.thTotal") }}</th>
              <th class="py-2 px-1 font-medium text-right">{{ t("admin.thSkipped") }}</th>
              <th class="py-2 px-1 font-medium text-right">{{ t("admin.thInserted") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="h in history" :key="h.id" class="border-b last:border-0">
              <td class="py-2 px-2 whitespace-nowrap text-gray-600">{{ formatDbTime(h.createdAt) }}</td>
              <td class="py-2 px-2">{{ h.username }}</td>
              <td class="py-2 px-2 whitespace-nowrap">{{ featureLabel(h.feature) }}</td>
              <td class="py-2 px-2 max-w-40 truncate" :title="h.fileName">{{ h.fileName }}</td>
              <td class="py-2 px-2">
                <span v-if="h.status === 'success'" class="text-emerald-600 font-medium">{{ t("admin.stSuccess") }}</span>
                <template v-else>
                  <span class="text-red-600 font-medium">{{ t("admin.stFailed") }}</span>
                  <button
                    v-if="h.errorMsg"
                    class="block mt-1 text-xs text-blue-600 underline"
                    @click="showHistoryError(h)"
                  >
                    {{ t("admin.errorDetail") }}
                  </button>
                </template>
              </td>
              <td class="py-2 px-1 text-center">
                <span :class="h.dedupe ? 'text-gray-400' : 'text-amber-700 font-semibold'">
                  {{ h.dedupe ? t("admin.dedupeOn") : t("admin.dedupeOff") }}
                </span>
              </td>
              <td class="py-2 px-1 text-right">{{ h.total }}</td>
              <td class="py-2 px-1 text-right text-gray-500">{{ h.skipped }}</td>
              <td class="py-2 px-1 text-right font-semibold">{{ h.inserted }}</td>
            </tr>
          </tbody>
        </table>
        </AsyncState>
      </div>
    </div>
  </div>
</template>
