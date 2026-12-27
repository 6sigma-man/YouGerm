<script setup lang="ts">
import { ref, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { message } from "../utils/notify";
import { errText } from "../utils/errors";
import { copyText } from "../utils/clipboard";

interface CompareHit {
  word: string;
  tables: string[];
}

const EXAMPLE_JSON = `{
  "1": "Haus",
  "2": "gehen",
  "3": "schön",
  "4": "Buch"
}`;

const { t } = useI18n();
const router = useRouter();
const fileName = ref("");
const hits = ref<CompareHit[]>([]);
const busy = ref(false);
const error = ref("");
const copied = ref<"in" | "out" | "example" | null>(null);

function markCopied(kind: "in" | "out" | "example") {
  copied.value = kind;
  window.setTimeout(() => {
    if (copied.value === kind) copied.value = null;
  }, 1500);
}

const TABLE_LABEL: Record<string, string> = {
  words: "noun",
  verbs: "verb",
  adjectives: "adjective",
  special_words: "special",
};

const inList = computed(() => hits.value.filter((h) => h.tables.length > 0));
const outList = computed(() => hits.value.filter((h) => h.tables.length === 0));

async function onFile(ev: Event) {
  const input = ev.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  error.value = "";
  hits.value = [];
  fileName.value = file.name;
  busy.value = true;
  try {
    const text = await file.text();
    let obj: unknown;
    try {
      obj = JSON.parse(text);
    } catch {
      throw new Error(t("compare.invalidJson"));
    }
    if (!obj || typeof obj !== "object" || Array.isArray(obj)) {
      throw new Error(t("compare.invalidFormat"));
    }
    const words = Object.values(obj as Record<string, unknown>)
      .filter((v): v is string => typeof v === "string" && v.trim().length > 0)
      .map((v) => v.trim());
    if (words.length === 0) throw new Error(t("compare.emptyWords"));
    hits.value = await invoke<CompareHit[]>("compare_words", { words });
    message.success(t("compare.done", { n: words.length }));
  } catch (e) {
    error.value = errText(e);
    message.error(error.value);
  } finally {
    busy.value = false;
    input.value = "";
  }
}

async function copy(kind: "in" | "out") {
  const list = kind === "in" ? inList.value : outList.value;
  const text = list.map((h) => h.word).join("\n");
  if (!text) return;
  try {
    await copyText(text);
    markCopied(kind);
  } catch {
    message.error(t("compare.copyFailed"));
  }
}

async function copyExample() {
  try {
    await copyText(EXAMPLE_JSON);
    markCopied("example");
  } catch {
    message.error(t("compare.copyFailed"));
  }
}
</script>

<template>
  <div class="min-h-full flex flex-col p-6">
    <div class="w-full max-w-6xl mx-auto">
      <button class="yg-pill mb-4" @click="router.push({ name: 'select' })">
        ← {{ t("common.back") }}
      </button>

      <div class="grid grid-cols-1 lg:grid-cols-2 gap-5 mb-5">
        <section class="yg-card p-6">
          <h1 class="text-2xl font-bold text-slate-800 mb-1">{{ t("compare.title") }}</h1>
          <p class="text-sm text-gray-500 mb-4">{{ t("compare.hint") }}</p>

          <div class="flex flex-wrap items-center gap-3 rounded-xl border border-dashed border-slate-300 bg-slate-50/70 px-4 py-4">
            <label class="inline-flex items-center gap-2 px-4 py-2.5 rounded-xl bg-blue-600 text-white text-sm font-semibold cursor-pointer yg-press">
              📂 {{ t("compare.upload") }}
              <input type="file" accept=".json,application/json" class="hidden" :disabled="busy" @change="onFile" />
            </label>
            <span v-if="fileName" class="px-3 py-1.5 rounded-full bg-white border border-slate-200 text-sm text-gray-600">
              📄 {{ fileName }}
            </span>
          </div>
          <p v-if="busy" class="mt-3 text-sm text-blue-600">{{ t("common.loading") }}</p>
          <p v-if="error" class="mt-3 text-sm text-red-600">{{ error }}</p>
        </section>

        <section class="yg-card p-6 bg-slate-50/70 border-slate-200">
          <div class="flex items-center justify-between gap-3 mb-2">
            <h2 class="text-base font-bold text-slate-800">🧾 {{ t("compare.exampleTitle") }}</h2>
            <button class="yg-pill text-xs" @click="copyExample">
              {{ copied === "example" ? t("compare.copied") : t("compare.copyExample") }}
            </button>
          </div>
          <p class="text-sm text-gray-500 mb-3">{{ t("compare.exampleDesc") }}</p>
          <pre class="overflow-x-auto rounded-xl bg-slate-900 text-slate-100 p-4 text-sm leading-relaxed"><code>{{ EXAMPLE_JSON }}</code></pre>
        </section>
      </div>

      <template v-if="hits.length">
        <!-- 概览条 -->
        <div class="flex flex-wrap gap-3 mb-5">
          <span class="px-4 py-2 rounded-xl bg-slate-100 text-sm">
            {{ t("compare.total") }} <b class="tabular-nums">{{ hits.length }}</b>
          </span>
          <span class="px-4 py-2 rounded-xl bg-emerald-50 text-emerald-700 text-sm">
            {{ t("compare.inLib") }} <b class="tabular-nums">{{ inList.length }}</b>
          </span>
          <span class="px-4 py-2 rounded-xl bg-rose-50 text-rose-700 text-sm">
            {{ t("compare.notInLib") }} <b class="tabular-nums">{{ outList.length }}</b>
          </span>
        </div>

        <div class="grid grid-cols-1 lg:grid-cols-2 gap-5">
          <!-- 已在库 -->
          <section class="yg-card p-5 flex flex-col min-h-[420px]">
            <div class="flex items-center justify-between mb-3">
              <h2 class="text-lg font-bold text-emerald-700">
                ✅ {{ t("compare.inLib") }} <span class="text-sm font-normal">({{ inList.length }})</span>
              </h2>
              <button class="yg-pill text-xs" :disabled="!inList.length" @click="copy('in')">
                {{ copied === 'in' ? t("compare.copied") : t("compare.copy") }}
              </button>
            </div>
            <div class="flex-1 overflow-auto max-h-[60vh] rounded-lg border border-emerald-100 bg-emerald-50/40 p-2">
              <div
                v-for="(h, i) in inList"
                :key="h.word + '-' + i"
                class="flex items-center justify-between gap-2 px-2 py-1.5 border-b border-emerald-100/70 last:border-0"
              >
                <span class="font-medium text-slate-800 break-all">{{ h.word }}</span>
                <span class="flex flex-wrap justify-end gap-1">
                  <span
                    v-for="tbl in h.tables"
                    :key="tbl"
                    class="text-xs px-2 py-0.5 rounded-full bg-emerald-100 text-emerald-700"
                  >
                    {{ t(`feature.${TABLE_LABEL[tbl] ?? 'words'}`) }}
                  </span>
                </span>
              </div>
              <p v-if="!inList.length" class="text-sm text-gray-400 p-3">{{ t("common.empty") }}</p>
            </div>
          </section>

          <!-- 不在库 -->
          <section class="yg-card p-5 flex flex-col min-h-[420px]">
            <div class="flex items-center justify-between mb-3">
              <h2 class="text-lg font-bold text-rose-700">
                ❌ {{ t("compare.notInLib") }} <span class="text-sm font-normal">({{ outList.length }})</span>
              </h2>
              <button class="yg-pill text-xs" :disabled="!outList.length" @click="copy('out')">
                {{ copied === 'out' ? t("compare.copied") : t("compare.copy") }}
              </button>
            </div>
            <div class="flex-1 overflow-auto max-h-[60vh] rounded-lg border border-rose-100 bg-rose-50/40 p-2">
              <div
                v-for="(h, i) in outList"
                :key="h.word + '-' + i"
                class="px-2 py-1.5 border-b border-rose-100/70 last:border-0 font-medium text-slate-800 break-all"
              >
                {{ h.word }}
              </div>
              <p v-if="!outList.length" class="text-sm text-gray-400 p-3">{{ t("common.empty") }}</p>
            </div>
          </section>
        </div>
      </template>
    </div>
  </div>
</template>
