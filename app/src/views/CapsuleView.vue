<script setup lang="ts">
// 时间胶囊（阶段33 批次9）：写给未来的自己,选定开启日;未拆封前列表不泄露内容。
import { ref, computed, onMounted } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import type { CapsuleDto } from "../types";
import { useUserStore } from "../stores/userStore";
import { playCorrect } from "../utils/voiceSfx";

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();
const uid = computed(() => userStore.userId ?? 0);

const note = ref("");
const days = ref(7);
const customDate = ref("");
const customOn = ref(false);
const saving = ref(false);
const savedFlash = ref(false);
const capsules = ref<CapsuleDto[]>([]);
const loading = ref(true);

function fmt(sec: number) {
  return new Date(sec * 1000).toLocaleDateString();
}

// 开启日：快捷天数或自定义日期（unix 秒口径,与后端 INTEGER 一致）
function targetOpenAt(): number {
  if (customOn.value && customDate.value) {
    return Math.floor(new Date(`${customDate.value}T00:00:00`).getTime() / 1000);
  }
  return Math.floor(Date.now() / 1000) + days.value * 86400;
}

async function bury() {
  if (!note.value.trim() || saving.value) return;
  saving.value = true;
  try {
    await invoke("create_capsule", {
      userId: uid.value,
      note: note.value.trim(),
      openAt: targetOpenAt(),
    });
    note.value = "";
    savedFlash.value = true;
    playCorrect();
    window.setTimeout(() => (savedFlash.value = false), 2000);
    await load();
  } finally {
    saving.value = false;
  }
}

async function load() {
  loading.value = true;
  try {
    capsules.value = await invoke<CapsuleDto[]>("get_capsules", { userId: uid.value });
  } finally {
    loading.value = false;
  }
}
onMounted(load);

function back() {
  router.back();
}
</script>

<template>
  <div class="min-h-full flex flex-col bg-slate-100">
    <header class="flex items-center justify-between px-4 sm:px-6 py-3 bg-white shadow-sm sticky top-0 z-10">
      <button class="yg-pill" @click="back">← {{ t("common.back") }}</button>
      <h2 class="font-bold text-lg text-slate-800">⏳ {{ t("capsule.title") }}</h2>
      <span class="yg-pill text-sm">{{ capsules.length }}</span>
    </header>

    <main class="flex-1 p-4 sm:p-6 max-w-2xl mx-auto w-full">
      <!-- 埋胶囊 -->
      <section class="yg-card p-5 mb-6">
        <textarea
          v-model="note"
          rows="4"
          class="w-full p-3 rounded-xl border border-slate-300 bg-white resize-y focus:outline-none focus:ring-2 focus:ring-amber-400 text-sm"
          :placeholder="t('capsule.notePh')"
        ></textarea>
        <div class="flex flex-wrap items-center gap-2 mt-3">
          <button
            v-for="d in [7, 30, 90]"
            :key="d"
            class="px-3.5 py-2 rounded-xl border text-sm font-semibold"
            :class="!customOn && days === d ? 'bg-amber-500 text-white border-transparent' : 'bg-white text-slate-600'"
            @click="customOn = false; days = d"
          >{{ t(`capsule.days${d}`) }}</button>
          <button
            class="px-3.5 py-2 rounded-xl border text-sm font-semibold"
            :class="customOn ? 'bg-amber-500 text-white border-transparent' : 'bg-white text-slate-600'"
            @click="customOn = true"
          >📅 {{ t("capsule.custom") }}</button>
          <input
            v-if="customOn"
            v-model="customDate"
            type="date"
            class="px-3 py-2 rounded-xl border border-slate-300 bg-white text-sm"
          />
        </div>
        <button
          class="mt-4 w-full py-3 rounded-xl bg-amber-500 text-white font-bold yg-press disabled:opacity-50"
          :disabled="!note.trim() || saving || (customOn && !customDate)"
          @click="bury"
        >⏳ {{ t("capsule.bury") }}</button>
        <p v-if="savedFlash" class="text-center text-sm text-emerald-600 mt-2 font-semibold">{{ t("capsule.buried") }}</p>
      </section>

      <!-- 胶囊列表：未拆只显开启日,不泄露内容 -->
      <h3 class="font-bold text-slate-700 mb-3">🗃️ {{ t("capsule.list") }}</h3>
      <p v-if="loading" class="text-gray-500 text-center py-6">{{ t("test.loading") }}</p>
      <p v-else-if="!capsules.length" class="text-gray-500 text-center py-6">{{ t("capsule.empty") }}</p>
      <ul v-else class="space-y-3">
        <li v-for="c in capsules" :key="c.id" class="yg-card p-4">
          <div class="text-xs text-slate-500 mb-1.5">
            <span v-if="c.opened">💌 {{ t("capsule.openedCard", { d: fmt(c.openAt) }) }}</span>
            <span v-else>🔒 {{ t("capsule.sealed", { d: fmt(c.openAt) }) }}</span>
          </div>
          <p v-if="c.opened" class="text-sm text-slate-700 whitespace-pre-wrap">{{ c.note }}</p>
          <p v-else class="text-sm text-slate-400 italic">{{ t("capsule.secretHint") }}</p>
        </li>
      </ul>
    </main>
  </div>
</template>
