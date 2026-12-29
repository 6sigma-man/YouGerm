<script setup lang="ts">
import { ref, computed, onMounted } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { message } from "../utils/notify";
import { errText } from "../utils/errors";
import { useUserStore } from "../stores/userStore";
import { useFeatureStore } from "../stores/featureStore";
import { formatDuration, formatDbTime } from "../utils/time";
import { parseNounForm } from "../utils/nounPlural";
import type { HistoryRecord, DetailItem, ContentItem } from "../types";

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();
const featureStore = useFeatureStore();

const feature = computed(() => featureStore.currentFeature);
const quizType = computed(() => featureStore.meta().quizType);
const history = ref<HistoryRecord[]>([]);
const loading = ref(false);
const openRecord = ref<number | null>(null);
const details = ref<DetailItem[]>([]);
const detailLoading = ref(false);

function fmtDur(rec: HistoryRecord): string {
  // 新数据有毫秒精度→显示 hh:mm:ss.mmm；旧数据（后端回填秒*1000 也算 ms>0）统一走毫秒分支
  return rec.durationMs > 0
    ? formatDuration(rec.durationMs, true)
    : formatDuration(rec.durationSeconds * 1000, true);
}

// 正确答案文本：冠词题=item.gender；复数题=number 组里的复数词形；含义题=item.meaningZh（item 本身即正确词条）
function correctOf(d: DetailItem): string {
  if (quizType.value === "article") return d.item.gender ?? "";
  if (quizType.value === "plural") return pluralFormOf(d.item);
  return d.item.meaningZh ?? "";
}

function pluralFormOf(item: ContentItem): string {
  const raw = item.sections
    .find((s) => s.group === "number")
    ?.entries.find((e) => e.key === "plural_format")?.value;
  return parseNounForm(raw).word || item.germanWord;
}

/** 该题耗时（阶段33）；旧行 0 显 - */
function qTimeText(ms: number): string {
  return ms > 0 ? `${(ms / 1000).toFixed(1)}s` : "-";
}

async function load() {
  loading.value = true;
  try {
    history.value = await invoke<HistoryRecord[]>("get_history", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
    });
  } catch (e) {
    message.error(errText(e));
  } finally {
    loading.value = false;
  }
}

onMounted(load);

let detailSeq = 0;
async function toggleDetail(id: number) {
  if (openRecord.value === id) {
    detailSeq += 1;
    openRecord.value = null;
    return;
  }
  const seq = ++detailSeq;
  openRecord.value = id;
  details.value = [];
  detailLoading.value = true;
  try {
    const list = await invoke<DetailItem[]>("get_record_details", {
      feature: feature.value,
      recordId: id,
    });
    if (seq !== detailSeq) return;
    details.value = list;
  } catch (e) {
    if (seq !== detailSeq) return;
    message.error(errText(e));
    details.value = [];
  } finally {
    if (seq === detailSeq) detailLoading.value = false;
  }
}
</script>

<template>
  <div class="p-6 max-w-2xl mx-auto">
    <div class="flex items-center justify-between mb-6">
      <h1 class="text-xl font-bold">{{ t("profile.title") }}</h1>
      <button class="yg-pill" @click="router.push({ name: 'workspace', params: { feature } })">
        ← {{ t("common.back") }}
      </button>
    </div>

    <div class="yg-card p-4 mb-4 flex items-center justify-between">
      <div>
        <div class="text-sm text-gray-500">{{ t("auth.username") }}</div>
        <div class="font-semibold">{{ userStore.username }}</div>
      </div>
    </div>

    <h2 class="font-semibold mb-3">{{ t("profile.history") }}</h2>
    <p v-if="loading" class="text-gray-500">{{ t("common.loading") }}</p>
    <p v-else-if="history.length === 0" class="text-gray-400 text-center py-10">
      {{ t("common.empty") }}
    </p>

    <div v-else class="flex flex-col gap-3">
      <div v-for="rec in history" :key="rec.id" class="yg-card p-4">
        <button class="w-full flex items-center justify-between text-left" @click="toggleDetail(rec.id)">
          <div class="flex gap-4 text-sm">
            <span>{{ t("test.qCount") }}: {{ rec.questionCount }}</span>
            <span>{{ t("test.correct") }}: {{ rec.correctCount }}</span>
            <span class="font-semibold text-blue-600">
              {{ t("test.accuracy") }}: {{ Math.round(rec.accuracy * 100) }}%
            </span>
            <span class="text-gray-500">{{ t("test.duration") }}: {{ fmtDur(rec) }}</span>
          </div>
          <span class="text-gray-400 text-xs">{{ formatDbTime(rec.createdAt) }}</span>
        </button>

        <div v-if="openRecord === rec.id" class="mt-3 border-t pt-3 flex flex-col gap-2 max-h-80 overflow-auto">
          <p v-if="detailLoading" class="text-gray-500 text-sm">{{ t("common.loading") }}</p>
          <template v-else>
            <div
              v-for="d in details"
              :key="d.item.id"
              class="flex justify-between text-sm border-b pb-1"
            >
              <span>
                <span :class="d.isCorrect ? 'text-emerald-600' : 'text-red-600'">
                  {{ d.isCorrect ? "✓" : "✕" }}
                </span>
                <span class="font-semibold ml-1">{{ d.item.germanWord }}</span>
                <span class="text-gray-400 ml-1">{{ d.item.meaningZh }}</span>
              </span>
              <span class="text-gray-500">{{ d.userAnswer }} / {{ correctOf(d) }} · ⏱ {{ qTimeText(d.answerMs) }}</span>
            </div>
          </template>
        </div>
      </div>
    </div>
  </div>
</template>
