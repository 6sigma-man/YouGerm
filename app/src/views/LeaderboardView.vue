<script setup lang="ts">
import { ref, computed, onMounted, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { message } from "../utils/notify";
import { errText } from "../utils/errors";
import { useFeatureStore } from "../stores/featureStore";
import type { LeaderboardEntry, MemoryEntry } from "../types";
import { formatDuration, formatDbDate } from "../utils/time";

const { t } = useI18n();
const router = useRouter();
const featureStore = useFeatureStore();

const feature = computed(() => featureStore.currentFeature);

// 分区 Tab（阶段33 批次4）：🏆测试主榜 / 🎮娱乐(消消乐)；gender 无消消乐,不显娱乐 Tab
const boardMode = ref<"test" | "memory">("test");
const showCasual = computed(() => feature.value !== "gender");

const counts = [10, 20, 30, 50, 100];
const active = ref(10);
const rows = ref<LeaderboardEntry[]>([]);
const memRows = ref<MemoryEntry[]>([]);
const loading = ref(false);

async function load() {
  loading.value = true;
  try {
    if (boardMode.value === "memory") {
      memRows.value = await invoke<MemoryEntry[]>("get_memory_leaderboard", { feature: feature.value });
    } else {
      rows.value = await invoke<LeaderboardEntry[]>("get_leaderboard", {
        feature: feature.value,
        questionCount: active.value,
      });
    }
  } catch (e) {
    message.error(errText(e));
  } finally {
    loading.value = false;
  }
}

onMounted(load);
watch(active, load);
watch(boardMode, load);
watch(feature, () => {
  if (feature.value === "gender") boardMode.value = "test";
  load();
});

const medal: Record<number, string> = { 1: "🥇", 2: "🥈", 3: "🥉" };
function secText(s: number) {
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
</script>

<template>
  <div class="p-6 max-w-2xl mx-auto">
    <div class="flex items-center justify-between mb-6">
      <h1 class="text-xl font-bold">{{ t("leaderboard.title") }}</h1>
      <button class="yg-pill" @click="router.push({ name: 'workspace', params: { feature } })">
        ← {{ t("common.back") }}
      </button>
    </div>

    <!-- 分区 Tab：主榜/娱乐（阶段33 批次4） -->
    <div v-if="showCasual" class="flex gap-2 mb-5">
      <button
        class="px-4 py-2 rounded-lg border text-sm font-semibold"
        :class="boardMode === 'test' ? 'bg-blue-600 text-white border-blue-600' : 'bg-white'"
        @click="boardMode = 'test'"
      >
        🏆 {{ t("leaderboard.main") }}
      </button>
      <button
        class="px-4 py-2 rounded-lg border text-sm font-semibold"
        :class="boardMode === 'memory' ? 'bg-pink-500 text-white border-pink-500' : 'bg-white'"
        @click="boardMode = 'memory'"
      >
        🎮 {{ t("leaderboard.casual") }}
      </button>
    </div>

    <!-- 题量维度 Tabs（仅主榜） -->
    <div v-if="boardMode === 'test'" class="flex gap-2 mb-6">
      <button
        v-for="c in counts"
        :key="c"
        class="px-4 py-2 rounded-lg border text-sm"
        :class="active === c ? 'bg-blue-600 text-white border-blue-600' : 'bg-white'"
        @click="active = c"
      >
        {{ t("test.count") }} {{ c }}
      </button>
    </div>

    <!-- 主榜表格 -->
    <div v-if="boardMode === 'test'" class="yg-card overflow-hidden">
      <div class="grid grid-cols-[3rem_1fr_5rem_7.5rem_5rem] gap-2 px-4 py-2 bg-gray-50 text-xs font-semibold text-gray-500 border-b">
        <span>{{ t("leaderboard.rank") }}</span>
        <span>{{ t("leaderboard.username") }}</span>
        <span class="text-right">{{ t("leaderboard.accuracy") }}</span>
        <span class="text-right">{{ t("leaderboard.duration") }}</span>
        <span class="text-right">{{ t("leaderboard.date") }}</span>
      </div>

      <p v-if="loading" class="text-gray-500 text-center py-8">{{ t("common.loading") }}</p>
      <p v-else-if="rows.length === 0" class="text-gray-400 text-center py-8">
        {{ t("common.empty") }}
      </p>

      <div
        v-else
        v-for="r in rows"
        :key="r.rank"
        class="grid grid-cols-[3rem_1fr_5rem_7.5rem_5rem] gap-2 px-4 py-3 text-sm border-b last:border-b-0 items-center"
      >
        <span class="font-semibold">{{ medal[r.rank] || r.rank }}</span>
        <span class="truncate">{{ r.username }}</span>
        <span class="text-right font-semibold text-blue-600">{{ Math.round(r.accuracy * 100) }}%</span>
        <span class="text-right text-gray-600 tabular-nums">{{ formatDuration(r.durationMs, true) }}</span>
        <span class="text-right text-gray-400 text-xs">{{ formatDbDate(r.createdAt) }}</span>
      </div>
    </div>

    <!-- 娱乐榜（消消乐：每用户最快通关,用时升序） -->
    <div v-else class="yg-card overflow-hidden">
      <div class="grid grid-cols-[3rem_1fr_7.5rem_5rem] gap-2 px-4 py-2 bg-gray-50 text-xs font-semibold text-gray-500 border-b">
        <span>{{ t("leaderboard.rank") }}</span>
        <span>{{ t("leaderboard.username") }}</span>
        <span class="text-right">{{ t("memory.elapsed") }}</span>
        <span class="text-right">{{ t("leaderboard.date") }}</span>
      </div>
      <p v-if="loading" class="text-gray-500 text-center py-8">{{ t("common.loading") }}</p>
      <p v-else-if="memRows.length === 0" class="text-gray-400 text-center py-8">
        {{ t("common.empty") }}
      </p>
      <div
        v-else
        v-for="r in memRows"
        :key="r.rank"
        class="grid grid-cols-[3rem_1fr_7.5rem_5rem] gap-2 px-4 py-3 text-sm border-b last:border-b-0 items-center"
      >
        <span class="font-semibold">{{ medal[r.rank] || r.rank }}</span>
        <span class="truncate">{{ r.username }}</span>
        <span class="text-right font-semibold text-pink-600 tabular-nums">{{ secText(r.elapsedSec) }}</span>
        <span class="text-right text-gray-400 text-xs">{{ formatDbDate(r.createdAt) }}</span>
      </div>
    </div>
  </div>
</template>
