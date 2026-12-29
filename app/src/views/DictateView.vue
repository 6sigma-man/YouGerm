<script setup lang="ts">
// 听写模式（阶段33 批次3）：角色念词,键盘敲拼写;可反复听 + 🐢慢速再听;快捷条补变音字符（含 é）。
// 判分只比单词本体(归一化+变音等价+冠词前缀剥离,utils/dictate.ts);适用 4 功能,gender 不加。
// 用户 2026-10-21：双屏闸门仿学习/测试模式——先选块（未听过/已听过）再选范围（全部数据库/自选模块/听写错题本）。
// 用户 2026-12-25：提交后拼写正确短暂提示(1.2s)自动下一题；拼写错误停留本题，手动点「下一题」前进；
// 新增「上一题」回看已作答单词的正确答案（只读，不重复计分/上报）。
import { ref, computed, watch, nextTick, onUnmounted } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { message } from "../utils/notify";
import VoiceQuestion from "../components/VoiceQuestion.vue";
import ListenScopePicker from "../components/ListenScopePicker.vue";
import RoundWordList from "../components/RoundWordList.vue";
import type { Question } from "../types";
import { useUserStore } from "../stores/userStore";
import { soundOn, toggleSound } from "../utils/soundPref";
import { speakGermanFile, audioKeyOf } from "../utils/tts";
import { playCorrect, playWrong, playNext } from "../utils/voiceSfx";
import { checkDictation } from "../utils/dictate";
import { crossTable } from "../utils/crossTable";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const userStore = useUserStore();

const feature = computed(() => String(route.params.feature ?? "noun"));
const questions = ref<Question[]>([]);
const idx = ref(0);
const results = ref<(boolean | undefined)[]>([]);
const inputs = ref<(string | undefined)[]>([]);
const typed = ref("");
const inputEl = ref<HTMLInputElement | null>(null);
const loading = ref(false);
const finished = ref(false);
// 双屏选围闸门（用户 2026-10-21,对齐学习/测试模式）：pick 选块→scope 选范围,选定后才组卷开始
const phase = ref<"pick" | "run" | "done">("pick");
const scope = ref<{ source: string; modules: string[] | null; scenes: string[] | null }>({
  source: "db",
  modules: null,
  scenes: null,
});

const question = computed(() => questions.value[idx.value]);
const item = computed(() => question.value!.item);
const revealed = computed(() => results.value[idx.value] !== undefined);
const correctCount = computed(() => results.value.filter((x) => x === true).length);
const roundCount = ref<number>(30);
const roundWords = computed(() => questions.value.map((q) => q.item.germanWord));

// 进题 0.8s 自动朗读;揭晓后每次切题聚焦输入框
let speakTimer = 0;
let advanceTimer = 0;
function clearAdvance() {
  window.clearTimeout(advanceTimer);
  advanceTimer = 0;
}
function scheduleSpeak() {
  window.clearTimeout(speakTimer);
  if (phase.value !== "run" || !item.value?.germanWord) return;
  speakTimer = window.setTimeout(() => {
    if (phase.value !== "run" || !soundOn.value || !item.value?.germanWord) return;
    speakGermanFile(item.value.germanWord, audioKeyOf(item.value.feature, item.value.id));
  }, 800);
}
watch(idx, () => {
  // 回看上一题时恢复当时输入（revealed 态只读），新题则为空
  typed.value = inputs.value[idx.value] ?? "";
  scheduleSpeak();
  if (phase.value === "run" && !revealed.value) nextTick(() => inputEl.value?.focus());
});

async function load() {
  clearAdvance();
  window.clearTimeout(speakTimer);
  loading.value = true;
  finished.value = false;
  idx.value = 0;
  results.value = [];
  inputs.value = [];
  typed.value = "";
  try {
    // 按所选范围组卷(选项不用,只听词);每组 10/20/30 词可选
    questions.value = await invoke<Question[]>("fetch_test_words", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
      source: scope.value.source,
      count: roundCount.value,
      modules: scope.value.modules,
      scenes: scope.value.scenes,
      crossTable: crossTable.value,
    });
    if (!questions.value.length) {
      // 范围空（如错题本无题）→ 退回选围页（重走选块）；错题本空时提示。
      if (scope.value.source.endsWith("_mistake")) message.warning(t("common.noMistakes"));
      phase.value = "pick";
      return;
    }
    phase.value = "run";
    results.value = new Array(questions.value.length).fill(undefined);
    inputs.value = new Array(questions.value.length).fill(undefined);
  } finally {
    loading.value = false;
    if (questions.value.length) {
      scheduleSpeak();
      nextTick(() => inputEl.value?.focus());
    }
  }
}

function onStart(source: string, modules: string[] | null, scenes: string[] | null, count: number) {
  scope.value = { source, modules, scenes };
  roundCount.value = count;
  load();
}
onUnmounted(() => {
  window.clearTimeout(speakTimer);
  clearAdvance();
});

/** 快捷条：在光标处插入字符(追加到末尾即可,输入框常为尾部输入) */
function insert(ch: string) {
  if (revealed.value) return;
  typed.value += ch;
  nextTick(() => inputEl.value?.focus());
}

function submit() {
  if (revealed.value || !question.value) return;
  const wordId = question.value.item.id;
  const uid = userStore.userId ?? 0;
  const correct = checkDictation(typed.value, item.value.germanWord);
  results.value[idx.value] = correct;
  inputs.value[idx.value] = typed.value;
  correct ? playCorrect() : playWrong();
  // 记录规则与学习模式一致：已学 + 答错入错题本 + SRS
  invoke("mark_word_learned", { feature: feature.value, userId: uid, wordId }).catch(() => {});
  invoke("srs_on_answer", { feature: feature.value, userId: uid, wordId, correct }).catch(() => {});
  // 选围台账（用户 2026-10-20）：标听过;答对清错标记,答错记错误拼写→即本模式错题本（listen_progress mode=dictate）
  invoke("record_mode_answer", {
    feature: feature.value,
    userId: uid,
    wordId,
    mode: "dictate",
    wrongText: correct ? "" : typed.value,
  }).catch(() => {});
  const at = idx.value;
  clearAdvance();
  if (correct) {
    // 拼写正确：提示「拼写正确」后自动进入下一题（1.2s）
    advanceTimer = window.setTimeout(() => {
      advanceTimer = 0;
      if (phase.value !== "run" || idx.value !== at) return;
      advance();
    }, 1200);
  }
  // 拼写错误：不自动跳转，停留本题，由用户手动点「下一题」或「上一题」
}

/** 手动或自动前进：末题结算，其余切下一题 */
function advance() {
  clearAdvance();
  if (phase.value !== "run") return;
  if (idx.value < questions.value.length - 1) {
    playNext();
    idx.value += 1;
  } else {
    finished.value = true;
    phase.value = "done";
  }
}

/** 回看上一题：恢复该题已提交的拼写与答案（只读，不重复上报 SRS/错题本） */
function prev() {
  clearAdvance();
  if (phase.value !== "run" || idx.value <= 0) return;
  playNext();
  idx.value -= 1;
}

function backHome() {
  router.push({ name: "workspace", params: { feature: feature.value } });
}
function changeScope() {
  window.clearTimeout(speakTimer);
  clearAdvance();
  phase.value = "pick";
}
</script>

<template>
  <div class="min-h-full flex flex-col bg-slate-100">
    <header class="flex items-center justify-between px-4 sm:px-6 py-3 bg-white shadow-sm">
      <button class="yg-pill" @click="backHome">← {{ t("common.back") }}</button>
      <h2 class="font-bold text-lg text-slate-800">✍️ {{ t("dictate.title") }}</h2>
      <button class="yg-pill" :class="soundOn ? '' : 'opacity-50'" :title="t('tts.auto')" @click="toggleSound">
        {{ soundOn ? "🔊" : "🔇" }} {{ t("tts.auto") }}
      </button>
    </header>

    <!-- 闸门：先选块（未听过/已听过）再选范围（用户 2026-10-21 改双屏） -->
    <main v-if="phase === 'pick'" class="flex-1 p-4 sm:p-6 flex items-start justify-center overflow-y-auto">
      <ListenScopePicker
        :feature="feature"
        mode="dictate"
        :mistake-label="t('scope.mistakeDictate')"
        @start="onStart"
      />
    </main>

    <div v-else-if="loading" class="flex-1 grid place-items-center">
      <p class="text-gray-500">{{ t("test.loading") }}</p>
    </div>

    <!-- 完成小结 -->
    <main v-else-if="finished" class="flex-1 flex flex-col items-center justify-center p-6 text-center">
      <div class="text-6xl mb-4">🎉</div>
      <p class="text-2xl font-bold text-slate-800 mb-2">{{ t("review.doneTitle") }}</p>
      <p class="text-lg text-gray-600 mb-6">
        {{ t("review.doneSummary", { correct: correctCount, total: questions.length }) }}
      </p>
      <RoundWordList :words="roundWords" />
      <div class="flex gap-3">
        <button class="px-6 py-3 rounded-xl border bg-white font-semibold yg-press" @click="changeScope">
          🔧 {{ t("scope.change") }}
        </button>
        <button class="px-6 py-3 rounded-xl border bg-white font-semibold yg-press" @click="backHome">
          ⌂ {{ t("common.backHome") }}
        </button>
        <button class="px-6 py-3 rounded-xl bg-blue-600 text-white font-semibold yg-press" @click="load">
          🔁 {{ t("review.again") }}
        </button>
      </div>
    </main>

    <!-- 听写主体 -->
    <main v-else-if="question" class="flex-1 p-3 sm:p-4 max-w-4xl mx-auto w-full flex flex-col justify-center overflow-y-auto">
      <div class="h-1 bg-gray-200 rounded mb-4">
        <div class="h-1 bg-orange-400 transition-all rounded" :style="{ width: ((idx + 1) / questions.length) * 100 + '%' }"></div>
      </div>

      <VoiceQuestion
        class="mb-5"
        :word="item.germanWord"
        :audio-key="audioKeyOf(item.feature, item.id)"
        :ipa="item.phonetic ?? undefined"
        :meaning="item.meaningZh ?? undefined"
        :revealed="revealed"
        show-slow
      />

      <!-- 输入 + 快捷条 -->
      <div class="max-w-xl mx-auto w-full flex flex-col gap-2.5">
        <div class="flex gap-2">
          <input
            ref="inputEl"
            v-model="typed"
            type="text"
            class="yg-input flex-1 px-4 py-3 rounded-xl border border-slate-300 bg-white text-lg focus:outline-none focus:ring-2 focus:ring-orange-400 disabled:bg-slate-50"
            :placeholder="t('dictate.placeholder')"
            :disabled="revealed"
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
            @keyup.enter="submit"
          />
          <button
            class="px-6 py-3 rounded-xl bg-orange-500 text-white font-semibold yg-press disabled:opacity-40"
            :disabled="revealed || !typed.trim()"
            @click="submit"
          >
            {{ t("dictate.submit") }}
          </button>
        </div>
        <div class="flex items-center justify-center gap-2">
          <button
            v-for="ch in ['ä', 'ö', 'ü', 'ß', 'é']"
            :key="ch"
            class="w-10 h-10 rounded-xl border bg-white text-lg font-semibold text-slate-700 yg-press disabled:opacity-40"
            :disabled="revealed"
            @click="insert(ch)"
          >{{ ch }}</button>
        </div>

        <!-- 揭晓对比：你的输入 vs 正确拼写 -->
        <div v-if="revealed" class="text-center rounded-2xl bg-white/90 border border-slate-200 shadow-sm px-4 py-3">
          <span v-if="results[idx]" class="text-emerald-600 font-bold">✓ {{ t("dictate.right") }}</span>
          <template v-else>
            <span class="text-red-500 font-bold">✗ {{ t("dictate.wrong") }}</span>
            <span class="text-sm text-gray-500 ml-3">{{ t("dictate.yours") }}: “{{ inputs[idx] }}”</span>
          </template>
        </div>

        <!-- 回看上一题 / 错答后手动下一题 -->
        <div class="flex items-center justify-center gap-3 mt-1">
          <button class="yg-pill yg-press" :disabled="idx <= 0" @click="prev">
            ← {{ t("common.prev") }}
          </button>
          <button
            v-if="revealed"
            class="yg-pill yg-press bg-orange-500 text-white font-semibold"
            @click="advance"
          >
            {{ t("common.next") }} →
          </button>
        </div>
      </div>

      <p class="text-center text-sm text-gray-500 mt-4 tabular-nums">{{ idx + 1 }} / {{ questions.length }}</p>
    </main>
  </div>
</template>
