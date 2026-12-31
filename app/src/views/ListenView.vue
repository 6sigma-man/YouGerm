<script setup lang="ts">
// 听力模式（阶段33 批次3）：角色念词,三选一选含义;词形/音标在盲听阶段均隐藏防透题,揭晓显完整词与音标。
// 适用 noun/verb/adjective/special 四功能(gender 不加)。作答同学习模式记录:已学+错题本+SRS。
// 用户 2026-10-21：双屏闸门仿学习/测试模式——先选块（未听过/已听过）再选范围（全部数据库/自选模块/听力错题本）。
import { ref, computed, watch, onUnmounted } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { message } from "../utils/notify";
import VoiceQuestion from "../components/VoiceQuestion.vue";
import MeaningOptions from "../components/MeaningOptions.vue";
import ListenScopePicker from "../components/ListenScopePicker.vue";
import RoundWordList from "../components/RoundWordList.vue";
import type { Question, QuizOption } from "../types";
import { useUserStore } from "../stores/userStore";
import { soundOn, toggleSound } from "../utils/soundPref";
import { speakGermanFile, audioKeyOf } from "../utils/tts";
import { playCorrect, playWrong, playNext } from "../utils/voiceSfx";
import { useHotkeys, type HotkeyMap } from "../utils/hotkeys";
import { crossTable } from "../utils/crossTable";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const userStore = useUserStore();

const feature = computed(() => String(route.params.feature ?? "noun"));
const questions = ref<Question[]>([]);
const idx = ref(0);
const results = ref<(boolean | undefined)[]>([]);
// 每题选中项下标(揭示绿/红标注用)
const picked = ref<(number | undefined)[]>([]);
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

// 进题 0.8s 自动朗读(只读词不给含义提示);受全局声音开关控制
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
watch(idx, scheduleSpeak);

let loadSeq = 0;
async function load() {
  const seq = ++loadSeq;
  clearAdvance();
  window.clearTimeout(speakTimer);
  loading.value = true;
  finished.value = false;
  idx.value = 0;
  results.value = [];
  picked.value = [];
  try {
    // 按所选范围组卷:随机抽 roundCount 题含义三选一（10/20/30，默认 30）
    const list = await invoke<Question[]>("fetch_test_words", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
      source: scope.value.source,
      count: roundCount.value,
      modules: scope.value.modules,
      scenes: scope.value.scenes,
      crossTable: crossTable.value,
    });
    if (seq !== loadSeq) return; // 慢响应晚到不得覆盖新开局（审计修复·前端竞态）
    questions.value = list;
    if (!questions.value.length) {
      // 范围空（如错题本无题）→ 退回选围页（重走选块）；错题本空时提示。
      if (scope.value.source.endsWith("_mistake")) message.warning(t("common.noMistakes"));
      phase.value = "pick";
      return;
    }
    phase.value = "run";
    results.value = new Array(questions.value.length).fill(undefined);
    picked.value = new Array(questions.value.length).fill(undefined);
  } finally {
    if (seq === loadSeq) {
      loading.value = false;
      if (questions.value.length) scheduleSpeak();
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

function record(optIndex: number, correct: boolean) {
  if (revealed.value || !question.value) return;
  results.value[idx.value] = correct;
  picked.value[idx.value] = optIndex;
  correct ? playCorrect() : playWrong();
  const wordId = question.value.item.id;
  const uid = userStore.userId ?? 0;
  // 跨表模式下按题目原生 feature 记账，防四表 id 撞号串账（审计修复·高危1）
  const itemFeat = question.value.item.feature;
  // 记录规则与学习模式一致（计划批次3）：已学标记 + 答错入错题本 + SRS 驱动
  invoke("mark_word_learned", { feature: itemFeat, userId: uid, wordId }).catch(() => {});
  invoke("srs_on_answer", { feature: itemFeat, userId: uid, wordId, correct }).catch(() => {});
  // 选围台账（用户 2026-10-20）：标听过;答对清错标记,答错记当前错项→即本模式错题本（listen_progress mode=listen）
  invoke("record_mode_answer", {
    feature: itemFeat,
    userId: uid,
    wordId,
    mode: "listen",
    wrongText: correct ? "" : (question.value.options[optIndex]?.textZh ?? ""),
  }).catch(() => {});
  const at = idx.value;
  clearAdvance();
  advanceTimer = window.setTimeout(() => {
    advanceTimer = 0;
    // 换范围/重来/卸载后旧回调不得推进新一局
    if (phase.value !== "run" || idx.value !== at) return;
    if (idx.value < questions.value.length - 1) {
      playNext();
      idx.value += 1;
    } else {
      finished.value = true;
      phase.value = "done";
    }
  }, 1800);
}

function chooseOption(opt: QuizOption, index: number) {
  record(index, opt.correct);
}

function backHome() {
  router.push({ name: "workspace", params: { feature: feature.value } });
}
function changeScope() {
  window.clearTimeout(speakTimer);
  clearAdvance();
  phase.value = "pick";
}

// ---- 快捷键（与学习/测试/复习页复用 useHotkeys）：1/2/3 选含义、空格重听、Esc 返回 ----
function replayWord() {
  if (!soundOn.value) return;
  const it = question.value?.item;
  if (it?.germanWord) speakGermanFile(it.germanWord, audioKeyOf(it.feature, it.id));
}
useHotkeys((): HotkeyMap => {
  if (phase.value !== "run" || loading.value || !question.value) return {};
  const q = question.value;
  const map: HotkeyMap = { " ": () => replayWord(), Escape: () => backHome() };
  if (!revealed.value) {
    // 未作答：数字键选第 i 个含义选项（MeaningOptions 已印 1/2/3 键帽）
    for (let i = 0; i < 3; i++) {
      if (q.options[i]) map[String(i + 1)] = () => chooseOption(q.options[i], i);
    }
  }
  return map;
});
</script>

<template>
  <div class="min-h-full flex flex-col bg-slate-100">
    <header class="flex items-center justify-between px-4 sm:px-6 py-3 bg-white shadow-sm">
      <button class="yg-pill" @click="backHome">← {{ t("common.back") }}</button>
      <h2 class="font-bold text-lg text-slate-800">🎧 {{ t("listen.title") }}</h2>
      <button class="yg-pill" :class="soundOn ? '' : 'opacity-50'" :title="t('tts.auto')" @click="toggleSound">
        {{ soundOn ? "🔊" : "🔇" }} {{ t("tts.auto") }}
      </button>
    </header>

    <!-- 闸门：先选块（未听过/已听过）再选范围（用户 2026-10-21 改双屏） -->
    <main v-if="phase === 'pick'" class="flex-1 p-4 sm:p-6 flex items-start justify-center overflow-y-auto">
      <ListenScopePicker
        :feature="feature"
        mode="listen"
        :mistake-label="t('scope.mistakeListen')"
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

    <!-- 答题主体：词形隐藏,只听到声音 -->
    <main v-else-if="question" class="flex-1 p-3 sm:p-4 max-w-4xl mx-auto w-full flex flex-col justify-center overflow-y-auto">
      <div class="h-1 bg-gray-200 rounded mb-4">
        <div class="h-1 bg-teal-500 transition-all rounded" :style="{ width: ((idx + 1) / questions.length) * 100 + '%' }"></div>
      </div>

      <VoiceQuestion
        class="mb-5"
        :word="item.germanWord"
        :audio-key="audioKeyOf(item.feature, item.id)"
        :ipa="item.phonetic ?? undefined"
        :meaning="item.meaningZh ?? undefined"
        :revealed="revealed"
      />

      <MeaningOptions
        :options="question.options"
        :selected="revealed ? (picked[idx] ?? null) : null"
        :revealed="revealed"
        @choose="chooseOption"
      />

      <p class="text-center text-sm text-gray-500 mt-4 tabular-nums">{{ idx + 1 }} / {{ questions.length }}</p>
    </main>
  </div>
</template>
