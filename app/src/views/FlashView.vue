<script setup lang="ts">
// 听力闪卡（第④项）：三玩法(听德/听英/听中)播对应语言发音,卡片先隐藏答案、可翻面;
// 每题固定倒计时(默认 2s,用户可调),倒计时内点「下一题」= 已闪过,超时未点 = 失败入闪卡错题本。
// 双屏选块闸门复用 ListenScopePicker(mode=flash,未闪过/已闪过/闪卡错题本)。作答记录仿听力:已闪过+错题本+SRS。
// 每组词数可选 10/20/30（默认 30，与听力/听写一致）；完成后生成编号单词清单供一键复制。
import { ref, computed, watch, onUnmounted } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { message } from "../utils/notify";
import ListenScopePicker from "../components/ListenScopePicker.vue";
import RoundWordList from "../components/RoundWordList.vue";
import GenderGuideButton from "../components/GenderGuideButton.vue";
import type { ContentItem, Question } from "../types";
import { useUserStore } from "../stores/userStore";
import { soundOn, toggleSound } from "../utils/soundPref";
import { speakGermanFile, speakText, audioKeyOf } from "../utils/tts";
import { playCorrect, playWrong, playNext } from "../utils/voiceSfx";
import { crossTable } from "../utils/crossTable";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const userStore = useUserStore();

const feature = computed(() => String(route.params.feature ?? "noun"));
const questions = ref<Question[]>([]);
const idx = ref(0);
const results = ref<(boolean | undefined)[]>([]);
const loading = ref(false);
const finished = ref(false);
const phase = ref<"pick" | "run" | "done">("pick");
const scope = ref<{ source: string; modules: string[] | null; scenes: string[] | null }>({
  source: "db",
  modules: null,
  scenes: null,
});
const flipped = ref(false);

const question = computed(() => questions.value[idx.value]);
const item = computed<ContentItem | undefined>(() => question.value?.item);
const correctCount = computed(() => results.value.filter((x) => x === true).length);
const roundCount = ref<number>(30);
const roundWords = computed(() => questions.value.map((q) => q.item.germanWord));

// —— 玩法（听德/听英/听中）持久化 ——
type PlayMode = "de" | "en" | "zh";
const PLAYMODE_KEY = "yg_flash_playmode";
const playmode = ref<PlayMode>((() => {
  const v = localStorage.getItem(PLAYMODE_KEY);
  return v === "en" || v === "zh" ? v : "de";
})());
function setPlaymode(m: PlayMode) {
  playmode.value = m;
  localStorage.setItem(PLAYMODE_KEY, m);
  // 切玩法后立即重播当前卡（若已在答题且未结算）
  if (phase.value === "run" && !finished.value) scheduleSpeak();
}

// —— 倒计时(默认 2s,用户可调 1~10s) ——
const TIMEOUT_KEY = "yg_flash_timeout_ms";
const timeoutMs = ref<number>((() => {
  const v = Number.parseInt(localStorage.getItem(TIMEOUT_KEY) ?? "2000", 10);
  return Number.isFinite(v) && v >= 1000 && v <= 10000 ? v : 2000;
})());
function setTimeoutSec(sec: number) {
  const v = Math.min(10, Math.max(1, Math.trunc(sec)));
  timeoutMs.value = v * 1000;
  localStorage.setItem(TIMEOUT_KEY, String(v * 1000));
}
const remaining = ref(0);
const timePct = computed(() => (timeoutMs.value ? Math.round((remaining.value / timeoutMs.value) * 100) : 0));

let tickTimer = 0;
let speakTimer = 0;
let advanceTimer = 0;
function stopTick() {
  if (tickTimer) {
    window.clearInterval(tickTimer);
    tickTimer = 0;
  }
}
function startTick() {
  stopTick();
  remaining.value = timeoutMs.value;
  const t0 = Date.now();
  tickTimer = window.setInterval(() => {
    const left = timeoutMs.value - (Date.now() - t0);
    remaining.value = Math.max(0, left);
    if (left <= 0) {
      stopTick();
      resolve(false); // 超时未点 → 失败
    }
  }, 50);
}

// 进题 0.8s 自动朗读所选玩法语言（只读音不给含义;受全局声音开关控制）
function playAudio(it: ContentItem) {
  const key = audioKeyOf(it.feature, it.id);
  if (!soundOn.value) return;
  if (playmode.value === "en" && it.meaningEn) speakText("en", it.meaningEn, key);
  else if (playmode.value === "zh" && it.meaningZh) speakText("zh", it.meaningZh, key);
  else speakGermanFile(it.germanWord, key); // 听德,或该玩法缺义时回落德语
}
function scheduleSpeak() {
  window.clearTimeout(speakTimer);
  speakTimer = window.setTimeout(() => {
    if (item.value) playAudio(item.value);
  }, 800);
}
function replay() {
  if (item.value) playAudio(item.value);
}

watch(idx, () => {
  // 仅答题中(phase=run)才对新卡起朗读+计时;重练/换范围时 load() 先置 idx=0 但新词表未加载完,
  // 此处 phase 仍为 done/pick,直接跳过,避免对旧卡误起倒计时/朗读(尤其慢查询下会误触发超时)。
  if (phase.value !== "run") return;
  flipped.value = false;
  scheduleSpeak();
  startTick();
});

async function load() {
  loading.value = true;
  finished.value = false;
  idx.value = 0;
  results.value = [];
  flipped.value = false;
  stopTick();
  try {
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
      if (scope.value.source.endsWith("_mistake")) message.warning(t("common.noMistakes"));
      phase.value = "pick";
      return;
    }
    phase.value = "run";
    results.value = new Array(questions.value.length).fill(undefined);
    scheduleSpeak();
    startTick();
  } finally {
    loading.value = false;
  }
}

function onStart(source: string, modules: string[] | null, scenes: string[] | null, count: number) {
  scope.value = { source, modules, scenes };
  roundCount.value = count;
  load();
}

const settling = ref(false);
/** 结算当前卡：correct=是否在倒计时内点了「下一题」（超时传 false）。 */
function resolve(correct: boolean) {
  if (settling.value || phase.value !== "run" || !question.value) return;
  settling.value = true;
  stopTick();
  window.clearTimeout(speakTimer);
  results.value[idx.value] = correct;
  flipped.value = true; // 结算即揭示答案
  correct ? playCorrect() : playWrong();
  const it = question.value.item;
  const uid = userStore.userId ?? 0;
  const played =
    playmode.value === "en" ? it.meaningEn ?? it.germanWord : playmode.value === "zh" ? it.meaningZh ?? it.germanWord : it.germanWord;
  invoke("mark_word_learned", { feature: feature.value, userId: uid, wordId: it.id }).catch(() => {});
  invoke("srs_on_answer", { feature: feature.value, userId: uid, wordId: it.id, correct }).catch(() => {});
  // 闪卡台账(mode=flash)：及时点=已闪过(清错标记),超时=未闪过→即本模式错题本（listen_progress mode=flash）
  invoke("record_mode_answer", {
    feature: feature.value,
    userId: uid,
    wordId: it.id,
    mode: "flash",
    wrongText: correct ? "" : played,
  }).catch(() => {});
  advanceTimer = window.setTimeout(() => {
    settling.value = false;
    if (idx.value < questions.value.length - 1) {
      playNext();
      idx.value += 1;
    } else {
      finished.value = true;
      phase.value = "done";
    }
  }, 1100);
}

// 倒计时内点「下一题」= 通过（本函数只会被主动点击触发,超时走 resolve(false)）
function next() {
  resolve(true);
}

function backHome() {
  router.push({ name: "workspace", params: { feature: feature.value } });
}
function changeScope() {
  stopTick();
  window.clearTimeout(speakTimer);
  window.clearTimeout(advanceTimer);
  settling.value = false;
  phase.value = "pick";
}

onUnmounted(() => {
  stopTick();
  window.clearTimeout(speakTimer);
  window.clearTimeout(advanceTimer);
});
</script>

<template>
  <div class="min-h-full flex flex-col bg-slate-100">
    <header class="flex items-center justify-between px-4 sm:px-6 py-3 bg-white shadow-sm">
      <button class="yg-pill" @click="backHome">← {{ t("common.back") }}</button>
      <h2 class="font-bold text-lg text-slate-800">🃏 {{ t("flash.title") }}</h2>
      <button class="yg-pill" :class="soundOn ? '' : 'opacity-50'" :title="t('tts.auto')" @click="toggleSound">
        {{ soundOn ? "🔊" : "🔇" }} {{ t("tts.auto") }}
      </button>
    </header>

    <!-- 控制条：玩法切换 + 倒计时秒数（全程可用） -->
    <div class="px-4 sm:px-6 py-2 bg-white/70 border-b border-slate-200/60 flex flex-wrap items-center gap-x-4 gap-y-2 text-sm">
      <div class="flex items-center gap-1.5">
        <span class="text-slate-500">{{ t("flash.playmode") }}</span>
        <button
          v-for="m in (['de', 'en', 'zh'] as PlayMode[])"
          :key="m"
          class="px-2.5 py-1 rounded-full text-xs font-semibold yg-press"
          :class="playmode === m ? 'bg-teal-600 text-white' : 'bg-slate-100 text-slate-600'"
          @click="setPlaymode(m)"
        >{{ t(`flash.mode.${m}`) }}</button>
      </div>
      <div class="flex items-center gap-1.5">
        <span class="text-slate-500">⏱️ {{ t("flash.timeout") }}</span>
        <button class="w-7 h-7 rounded-full bg-slate-100 text-slate-700 font-bold yg-press" :disabled="timeoutMs <= 1000" @click="setTimeoutSec(timeoutMs / 1000 - 1)">−</button>
        <span class="w-12 text-center font-semibold tabular-nums text-slate-700">{{ (timeoutMs / 1000).toFixed(0) }}s</span>
        <button class="w-7 h-7 rounded-full bg-slate-100 text-slate-700 font-bold yg-press" :disabled="timeoutMs >= 10000" @click="setTimeoutSec(timeoutMs / 1000 + 1)">+</button>
      </div>
    </div>

    <!-- 闸门：选块(未闪过/已闪过) → 范围 -->
    <main v-if="phase === 'pick'" class="flex-1 p-4 sm:p-6 flex items-start justify-center overflow-y-auto">
      <ListenScopePicker
        :feature="feature"
        mode="flash"
        :mistake-label="t('scope.mistakeFlash')"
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
        <button class="px-6 py-3 rounded-xl border bg-white font-semibold yg-press" @click="changeScope">🔧 {{ t("scope.change") }}</button>
        <button class="px-6 py-3 rounded-xl border bg-white font-semibold yg-press" @click="backHome">⌂ {{ t("common.backHome") }}</button>
        <button class="px-6 py-3 rounded-xl bg-teal-600 text-white font-semibold yg-press" @click="load">🔁 {{ t("review.again") }}</button>
      </div>
    </main>

    <!-- 答题主体：先隐藏答案,可翻面;倒计时内点下一题 -->
    <main v-else-if="item" class="flex-1 p-3 sm:p-4 max-w-2xl mx-auto w-full flex flex-col justify-center overflow-y-auto">
      <div class="h-1 bg-gray-200 rounded mb-3">
        <div class="h-1 bg-teal-500 transition-all rounded" :style="{ width: ((idx + 1) / questions.length) * 100 + '%' }"></div>
      </div>
      <!-- 倒计时条 -->
      <div class="h-2 bg-slate-200 rounded-full overflow-hidden mb-4">
        <div
          class="h-full transition-all duration-75 ease-linear rounded-full"
          :class="timePct > 50 ? 'bg-green-500' : timePct > 20 ? 'bg-amber-400' : 'bg-red-500'"
          :style="{ width: timePct + '%' }"
        ></div>
      </div>

      <div class="yg-card p-6 text-center flex flex-col items-center gap-3 min-h-52 justify-center">
        <div class="flex w-full justify-end"><GenderGuideButton compact /></div>
        <button class="w-16 h-16 rounded-full bg-teal-600 text-white text-2xl grid place-items-center yg-press shadow" @click="replay">🔊</button>
        <p class="text-sm text-slate-500">{{ t("flash.listenHint") }}</p>

        <!-- 答案：未翻面且未结算 → 隐藏 -->
        <div v-if="!flipped" class="text-4xl tracking-widest text-slate-300 select-none">❓ ❓ ❓</div>
        <div v-else class="flex flex-col items-center gap-1">
          <div class="text-2xl font-bold text-slate-800">{{ item.germanWord }}</div>
          <div v-if="item.phonetic" class="text-sm text-slate-400">[{{ item.phonetic }}]</div>
          <div v-if="item.meaningZh" class="text-base text-slate-600">{{ item.meaningZh }}</div>
          <div v-if="item.meaningEn" class="text-sm text-slate-400">{{ item.meaningEn }}</div>
        </div>

        <button
          v-if="!flipped"
          class="mt-2 px-5 py-2 rounded-xl bg-slate-700 text-white font-semibold yg-press"
          @click="flipped = true"
        >🔄 {{ t("flash.flip") }}</button>
      </div>

      <!-- 结算反馈 -->
      <p
        v-if="results[idx] !== undefined"
        class="text-center font-bold mt-3"
        :class="results[idx] ? 'text-green-600' : 'text-red-500'"
      >{{ results[idx] ? t("flash.passed") : t("flash.failed") }}</p>

      <button
        class="mt-4 w-full py-3 rounded-xl font-bold text-white yg-press disabled:opacity-40"
        :class="results[idx] === undefined ? 'bg-teal-600' : 'bg-slate-300'"
        :disabled="results[idx] !== undefined"
        @click="next"
      >{{ t("flash.next") }} →</button>

      <p class="text-center text-sm text-gray-500 mt-3 tabular-nums">{{ idx + 1 }} / {{ questions.length }}</p>
    </main>
  </div>
</template>
