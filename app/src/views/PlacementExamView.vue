<script setup lang="ts">
// 分级考试（CEFR A1-C1）：选级 → 20 分钟倒计时内完成 5 大题 75 题 → 自动交卷评分 →
// 原题全部题解与错题专项题解一键复制；错题按「功能+模式」写入现有错题本。
import { computed, onMounted, onUnmounted, ref, watch, nextTick } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { invoke } from "@tauri-apps/api/core";
import { dialog, message } from "../utils/notify";
import { errText } from "../utils/errors";
import { copyText } from "../utils/clipboard";
import { formatDbTime } from "../utils/time";
import { useUserStore } from "../stores/userStore";
import { useFeatureStore } from "../stores/featureStore";
import type { Gender } from "../stores/testStore";
import type { ContentItem, QuizOption } from "../types";
import { speakGermanFile, audioKeyOf, shouldWarnNoVoice } from "../utils/tts";
import { soundOn } from "../utils/soundPref";
import { playCorrect, playNext } from "../utils/voiceSfx";
import ContentCard from "../components/ContentCard.vue";
import GenderOptions from "../components/GenderOptions.vue";
import PluralOptions from "../components/PluralOptions.vue";
import MeaningOptions from "../components/MeaningOptions.vue";
import VoiceQuestion from "../components/VoiceQuestion.vue";
import LangPicker from "../components/LangPicker.vue";
import UsageChip from "../components/UsageChip.vue";

interface ExamQuestion {
  index: number;
  section: number;
  sectionKey: string;
  feature: string;
  tableName: string;
  wordId: number;
  germanWord: string;
  item: ContentItem;
  options: QuizOption[];
  points: number;
}
interface ExamConfig {
  recommendedSeconds: number;
  levels: string[];
  questionCount: number;
  maxScore: number;
}
interface ExamAnswer {
  sectionKey: string;
  feature: string;
  tableName: string;
  wordId: number;
  userAnswer: string;
}
interface ExamDetail {
  id: number;
  recordId: number;
  sectionKey: string;
  feature: string;
  tableName: string;
  wordId: number;
  germanWord: string;
  meaningZh: string | null;
  correctAnswer: string;
  userAnswer: string;
  points: number;
  earned: number;
}
interface ExamRecord {
  id: number;
  userId: number;
  level: string;
  score: number;
  maxScore: number;
  questionCount: number;
  correctCount: number;
  grade: string;
  durationSeconds: number;
  timedOut: boolean;
  createdAt: string;
}
interface ExamResult extends ExamRecord {
  details: ExamDetail[];
}

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();
const featureStore = useFeatureStore();

const LEVELS = ["A1", "A2", "B1", "B2", "C1"] as const;
const SECTIONS = [1, 2, 3, 4, 5] as const;
const UMLAUTS = ["ä", "ö", "ü", "ß", "é"] as const;
const FALLBACK_SECONDS = 20 * 60;

const phase = ref<"select" | "running" | "result">("select");
const config = ref<ExamConfig | null>(null);
const level = ref<string>("");
const history = ref<ExamRecord[]>([]);
const paper = ref<ExamQuestion[]>([]);
const answers = ref<(string | undefined)[]>([]);
const idx = ref(0);
const remaining = ref(FALLBACK_SECONDS);
const submitting = ref(false);
const loading = ref(false);
const timedOut = ref(false);
const result = ref<ExamResult | null>(null);
const copiedKind = ref<"all" | "wrong" | "">("");
const dictateEl = ref<HTMLInputElement | null>(null);

const recommendedSeconds = computed(() => config.value?.recommendedSeconds ?? FALLBACK_SECONDS);
const question = computed(() => paper.value[idx.value] ?? null);
const answeredCount = computed(() => answers.value.filter((a) => a !== undefined && a !== "").length);
const sectionRanges = computed(() =>
  SECTIONS.map((s) => {
    const list = paper.value.filter((q) => q.section === s);
    return {
      section: s,
      start: list.length ? list[0].index - 1 : 0,
      count: list.length,
      done: list.filter((q) => {
        const a = answers.value[q.index - 1];
        return a !== undefined && a !== "";
      }).length,
    };
  }),
);

const selectedGender = computed<Gender | null>(() => {
  const q = question.value;
  if (!q || q.sectionKey !== "gender") return null;
  return (answers.value[idx.value] as Gender | undefined) ?? null;
});
const selectedIndex = computed<number | null>(() => {
  const q = question.value;
  if (!q || !["plural", "meaning", "listen"].includes(q.sectionKey)) return null;
  const a = answers.value[idx.value];
  if (!a) return null;
  const i = q.options.findIndex((o) => o.textZh === a);
  return i >= 0 ? i : null;
});
const dictateText = computed({
  get: () => answers.value[idx.value] ?? "",
  set: (v: string) => {
    answers.value[idx.value] = v;
  },
});

function gradeKey(grade: string) {
  return grade === "excellent" ? "gradeExcellent" : grade === "pass" ? "gradePass" : "gradeFail";
}
function gradeClass(grade: string) {
  return grade === "excellent"
    ? "bg-emerald-500 text-white"
    : grade === "pass"
      ? "bg-sky-600 text-white"
      : "bg-rose-500 text-white";
}
function mmss(sec: number) {
  const v = Math.max(0, Math.round(sec));
  return `${String(Math.floor(v / 60)).padStart(2, "0")}:${String(v % 60).padStart(2, "0")}`;
}

// ---- 倒计时与自动交卷 ----
let ticker = 0;
let clockStart = 0;
function stopClock() {
  if (ticker) window.clearInterval(ticker);
  ticker = 0;
}
function startClock() {
  stopClock();
  clockStart = Date.now();
  remaining.value = recommendedSeconds.value;
  ticker = window.setInterval(() => {
    const elapsed = Math.floor((Date.now() - clockStart) / 1000);
    remaining.value = Math.max(0, recommendedSeconds.value - elapsed);
    if (remaining.value <= 0 && phase.value === "running" && !submitting.value) {
      void submitExam(true);
    }
  }, 250);
}

// ---- 听力/听写自动朗读（盲听不显示音标） ----
let speakTimer = 0;
function speakCurrent() {
  const q = question.value;
  if (!q || !soundOn.value) return;
  const r = speakGermanFile(q.item.germanWord, audioKeyOf(q.item.feature, q.item.id));
  if (r !== "ok" && shouldWarnNoVoice()) message.warning(t("tts.noVoice"));
}
function scheduleSpeak() {
  window.clearTimeout(speakTimer);
  if (phase.value !== "running" || !question.value) return;
  if (question.value.section !== 4 && question.value.section !== 5) return;
  speakTimer = window.setTimeout(speakCurrent, 800);
}
watch(idx, () => {
  scheduleSpeak();
  const q = question.value;
  if (q?.sectionKey === "dictate") nextTick(() => dictateEl.value?.focus());
});

async function loadMeta() {
  try {
    config.value = await invoke<ExamConfig>("get_placement_exam_config");
  } catch {
    config.value = null;
  }
  await loadHistory();
}
async function loadHistory() {
  try {
    history.value = await invoke<ExamRecord[]>("get_placement_exam_history", {
      userId: userStore.userId ?? 0,
    });
  } catch {
    history.value = [];
  }
}
onMounted(loadMeta);
onUnmounted(() => {
  stopClock();
  window.clearTimeout(speakTimer);
});

async function startExam(lv: string) {
  loading.value = true;
  level.value = lv;
  timedOut.value = false;
  result.value = null;
  try {
    paper.value = await invoke<ExamQuestion[]>("generate_placement_exam", { level: lv });
    answers.value = new Array(paper.value.length).fill(undefined);
    idx.value = 0;
    phase.value = "running";
    startClock();
    scheduleSpeak();
  } catch (e) {
    message.error(errText(e));
  } finally {
    loading.value = false;
  }
}

function setAnswer(val: string) {
  answers.value[idx.value] = val;
}
function chooseGender(g: Gender) {
  if (answers.value[idx.value] !== undefined) return;
  playCorrect();
  setAnswer(g);
  go(1);
}
function chooseOption(opt: QuizOption) {
  if (answers.value[idx.value] !== undefined) return;
  playCorrect();
  setAnswer(opt.textZh);
  go(1);
}
function go(delta: number) {
  const next = idx.value + delta;
  if (next < 0 || next >= paper.value.length) return;
  playNext();
  idx.value = next;
}
function jumpTo(i: number) {
  if (i < 0 || i >= paper.value.length) return;
  idx.value = i;
}

function confirmSubmit(timeout: boolean) {
  if (submitting.value || phase.value !== "running") return;
  const unanswered = paper.value.length - answeredCount.value;
  const run = () => void doSubmit(timeout);
  if (!timeout && unanswered > 0) {
    dialog.warning({
      title: t("placementExam.submit"),
      content: t("placementExam.skipConfirm", { n: unanswered }),
      positiveText: t("common.confirm"),
      negativeText: t("common.cancel"),
      onPositiveClick: run,
    });
  } else {
    run();
  }
}
function submitExam(timeout: boolean) {
  if (timeout) {
    timedOut.value = true;
    void doSubmit(true);
    return;
  }
  confirmSubmit(false);
}
async function doSubmit(timeout: boolean) {
  if (submitting.value || !paper.value.length) return;
  submitting.value = true;
  stopClock();
  const payload: ExamAnswer[] = paper.value.map((q, i) => ({
    sectionKey: q.sectionKey,
    feature: q.feature,
    tableName: q.tableName,
    wordId: q.wordId,
    userAnswer: answers.value[i] ?? "",
  }));
  try {
    result.value = await invoke<ExamResult>("submit_placement_exam", {
      userId: userStore.userId ?? 0,
      level: level.value,
      durationSeconds: Math.max(0, Math.round((Date.now() - clockStart) / 1000)),
      timedOut: timeout,
      answers: payload,
    });
    phase.value = "result";
    await loadHistory();
  } catch (e) {
    message.error(errText(e));
    if (!timeout && phase.value === "running") startClock();
  } finally {
    submitting.value = false;
  }
}

async function viewRecord(rec: ExamRecord) {
  try {
    const details = await invoke<ExamDetail[]>("get_placement_exam_details", {
      userId: userStore.userId ?? 0,
      recordId: rec.id,
    });
    result.value = { ...rec, details };
    phase.value = "result";
  } catch (e) {
    message.error(errText(e));
  }
}

function formatSolution(d: ExamDetail, no: number): string {
  const sec = t(`placementExam.sectionNames.${d.sectionKey}`);
  const answer = d.correctAnswer || "—";
  const wrong = d.earned >= d.points ? "" : t("placementExam.wrongSuffix", { user: d.userAnswer || "—" });
  return t("placementExam.solutionLine", { no, section: sec, word: d.germanWord, answer }) + wrong;
}
const allSolutions = computed(() =>
  (result.value?.details ?? []).map((d, i) => formatSolution(d, i + 1)).join("\n"),
);
const wrongSolutions = computed(() =>
  (result.value?.details ?? [])
    .map((d, i) => ({ d, no: i + 1 }))
    .filter((x) => x.d.earned < x.d.points)
    .map((x) => formatSolution(x.d, x.no))
    .join("\n"),
);
const wrongCount = computed(() => (result.value?.details ?? []).filter((d) => d.earned < d.points).length);

async function copySolutions(kind: "all" | "wrong") {
  const text = kind === "all" ? allSolutions.value : wrongSolutions.value;
  if (!text) return;
  try {
    await copyText(text);
    copiedKind.value = kind;
    message.success(t("placementExam.copied"));
    window.setTimeout(() => {
      if (copiedKind.value === kind) copiedKind.value = "";
    }, 2000);
  } catch {
    message.error(t("placementExam.copyFailed"));
  }
}
function insertUmlaut(ch: string) {
  dictateEl.value?.focus();
  dictateText.value += ch;
}
function backToSelect() {
  stopClock();
  window.clearTimeout(speakTimer);
  result.value = null;
  phase.value = "select";
  void loadHistory();
}
function returnToHomeMenu() {
  const leave = () => {
    stopClock();
    window.clearTimeout(speakTimer);
    result.value = null;
    router.push({ name: "workspace", params: { feature: featureStore.currentFeature } });
  };
  if (phase.value === "running") {
    dialog.warning({
      title: t("placementExam.backHomeMenu"),
      content: t("placementExam.leaveConfirm"),
      positiveText: t("common.confirm"),
      negativeText: t("common.cancel"),
      onPositiveClick: leave,
    });
  } else {
    leave();
  }
}
</script>

<template>
  <div class="min-h-full flex flex-col">
    <header class="flex items-center justify-between px-6 py-3 bg-white/80 backdrop-blur border-b border-slate-200/70 shadow-sm">
      <div class="flex items-center gap-2 font-bold text-slate-800">
        <span class="text-xl">🎓</span> {{ t("placementExam.title") }}
      </div>
      <div class="flex items-center gap-2.5">
        <button class="yg-pill yg-press font-semibold" @click="returnToHomeMenu">
          ⌂ {{ t("placementExam.backHomeMenu") }}
        </button>
        <UsageChip />
        <LangPicker />
        <span class="yg-pill text-sm font-semibold text-slate-700">{{ userStore.username }}</span>
      </div>
    </header>

    <!-- 选级页 -->
    <main v-if="phase === 'select'" class="flex-1 w-full max-w-5xl mx-auto p-5 sm:p-8">
      <div class="text-center mb-8">
        <div class="inline-flex items-center justify-center w-14 h-14 rounded-2xl bg-violet-600 text-white text-3xl shadow-lg mb-3">🎓</div>
        <h1 class="text-2xl sm:text-3xl font-extrabold text-slate-800">{{ t("placementExam.title") }}</h1>
        <p class="text-sm text-slate-500 mt-2">{{ t("placementExam.subtitle") }}</p>
      </div>

      <div class="grid grid-cols-1 lg:grid-cols-5 gap-5">
        <section class="lg:col-span-3 yg-card p-5 sm:p-6">
          <h2 class="text-base font-bold text-slate-800 flex items-center gap-2 mb-1">
            <span>🎯</span> {{ t("placementExam.selectLevel") }}
          </h2>
          <p class="text-xs text-slate-500 mb-4">{{ t("placementExam.levelDesc") }}</p>
          <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <button
              v-for="(lv, i) in LEVELS"
              :key="lv"
              class="yg-tile flex items-center gap-3 px-4 py-4 text-left"
              :style="{ '--mod': `var(--color-${['emerald-600','sky-600','amber-500','violet-600','rose-600'][i]})`, '--i': i }"
              :disabled="loading"
              @click="startExam(lv)"
            >
              <span class="yg-tile__icon text-lg font-extrabold">{{ lv }}</span>
              <span class="flex-1">
                <span class="block text-sm font-bold text-slate-800">{{ t("placementExam.levelTaken", { level: lv }) }}</span>
                <span class="block text-xs text-slate-500">{{ t("placementExam.questionCount") }} · {{ t("placementExam.recommended") }}</span>
              </span>
              <span class="text-violet-600 font-bold">→</span>
            </button>
          </div>

          <div class="mt-6 pt-4 border-t border-slate-200/70 grid grid-cols-1 sm:grid-cols-2 gap-4 text-xs text-slate-600">
            <div>
              <div class="font-bold text-slate-800 mb-1.5">{{ t("placementExam.sections") }}</div>
              <ul class="space-y-1">
                <li v-for="s in SECTIONS" :key="s" class="flex justify-between gap-2">
                  <span>{{ t(`placementExam.sec${s}`) }}</span>
                  <span class="text-slate-500">{{ t(`placementExam.rule${s}`) }}</span>
                </li>
              </ul>
            </div>
            <div>
              <div class="font-bold text-slate-800 mb-1.5">{{ t("placementExam.scoring") }}</div>
              <p class="leading-5">{{ t("placementExam.scoreRule") }}</p>
              <div class="flex flex-wrap gap-1.5 mt-2">
                <span class="px-2 py-0.5 rounded-full bg-emerald-100 text-emerald-700 font-semibold">{{ t("placementExam.gradeExcellent") }}</span>
                <span class="px-2 py-0.5 rounded-full bg-sky-100 text-sky-700 font-semibold">{{ t("placementExam.gradePass") }}</span>
                <span class="px-2 py-0.5 rounded-full bg-rose-100 text-rose-700 font-semibold">{{ t("placementExam.gradeFail") }}</span>
              </div>
            </div>
          </div>
        </section>

        <section class="lg:col-span-2 yg-card p-5 sm:p-6 flex flex-col">
          <h2 class="text-base font-bold text-slate-800 flex items-center gap-2 mb-3">
            <span>🗂️</span> {{ t("placementExam.history") }}
          </h2>
          <div v-if="!history.length" class="text-sm text-slate-400 py-8 text-center">
            {{ t("placementExam.noHistory") }}
          </div>
          <ul v-else class="space-y-2 overflow-y-auto max-h-[420px] pr-1">
            <li v-for="rec in history" :key="rec.id">
              <button class="w-full text-left rounded-xl border border-slate-200 bg-white/80 hover:border-violet-400 hover:shadow-sm transition px-3 py-2.5" @click="viewRecord(rec)">
                <div class="flex items-center justify-between gap-2">
                  <span class="text-sm font-bold text-slate-800">{{ rec.level }}</span>
                  <span class="text-sm font-extrabold" :class="rec.score >= 95 ? 'text-emerald-600' : rec.score >= 80 ? 'text-sky-600' : 'text-rose-600'">
                    {{ rec.score }} / {{ rec.maxScore }}
                  </span>
                </div>
                <div class="text-xs text-slate-500 mt-1.5 flex flex-wrap items-center gap-1.5">
                  <span class="px-2 py-0.5 rounded-full bg-slate-100 text-slate-600">{{ t(gradeKey(rec.grade)) }}</span>
                  <span class="px-2 py-0.5 rounded-full bg-violet-50 text-violet-700 font-semibold">
                    ⏱ {{ t("placementExam.durationPill", { time: mmss(rec.durationSeconds) }) }}
                  </span>
                  <span class="ml-auto text-slate-400">{{ formatDbTime(rec.createdAt) }}</span>
                </div>
              </button>
            </li>
          </ul>
        </section>
      </div>
    </main>

    <!-- 答题页 -->
    <main v-else-if="phase === 'running' && question" class="flex-1 flex flex-col">
      <header class="px-4 sm:px-6 py-2.5 bg-white/90 backdrop-blur border-b border-slate-200/70">
        <div class="max-w-4xl mx-auto flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2.5">
            <span class="px-2.5 py-1 rounded-lg bg-violet-600 text-white text-xs font-bold">{{ level }}</span>
            <span class="text-sm font-bold text-slate-700">{{ t(`placementExam.sec${question.section}`) }}</span>
            <span class="text-xs text-slate-500">{{ t("placementExam.progress", { cur: idx + 1, total: paper.length }) }}</span>
          </div>
          <div class="flex items-center gap-2.5">
            <span
              class="px-3 py-1 rounded-full text-sm font-extrabold tabular-nums"
              :class="remaining <= 0 ? 'bg-rose-600 text-white animate-pulse' : remaining <= 180 ? 'bg-amber-100 text-amber-700' : 'bg-slate-100 text-slate-700'"
              :title="t('placementExam.timer')"
            >⏱ {{ mmss(remaining) }}</span>
            <button class="yg-pill yg-press text-sm font-semibold" @click="returnToHomeMenu">
              ⌂ {{ t("placementExam.backHomeMenu") }}
            </button>
            <button class="yg-pill yg-pill--danger yg-press text-sm" :disabled="submitting" @click="submitExam(false)">
              ✓ {{ t("placementExam.submit") }}
            </button>
          </div>
        </div>
        <p v-if="remaining <= 0" class="max-w-4xl mx-auto text-center text-xs font-bold text-rose-600 mt-1">
          {{ t("placementExam.overtime") }}
        </p>
      </header>

      <div class="h-1 bg-slate-200">
        <div class="h-1 bg-violet-600 transition-all" :style="{ width: ((idx + 1) / paper.length) * 100 + '%' }"></div>
      </div>

      <!-- 答题卡：5 大题分组，已答/未答/当前一眼可见，可点击跳题 -->
      <div class="max-w-4xl w-full mx-auto px-4 pt-3">
        <div class="yg-card px-3 py-2 flex flex-wrap gap-x-4 gap-y-1.5 justify-center">
          <div v-for="r in sectionRanges" :key="r.section" class="flex items-center gap-1">
            <span class="text-[11px] font-bold text-slate-500 mr-0.5">{{ r.section }}.</span>
            <button
              v-for="k in r.count"
              :key="k"
              class="w-5 h-5 rounded text-[10px] font-bold transition"
              :class="[
                idx === r.start + k - 1 ? 'bg-violet-600 text-white ring-2 ring-violet-300' : answers[r.start + k - 1] ? 'bg-emerald-100 text-emerald-700' : 'bg-slate-100 text-slate-400 hover:bg-slate-200',
              ]"
              @click="jumpTo(r.start + k - 1)"
            >{{ r.start + k }}</button>
            <span class="text-[10px] text-slate-400 ml-0.5">{{ r.done }}/{{ r.count }}</span>
          </div>
        </div>
      </div>

      <div class="flex-1 flex flex-col items-center justify-center p-4 max-w-3xl w-full mx-auto">
        <div class="w-full yg-card p-5 sm:p-6">
          <div class="flex items-center justify-between text-xs text-slate-500 mb-3">
            <span class="font-semibold text-violet-700">{{ t(`placementExam.sec${question.section}`) }}</span>
            <span>{{ t("placementExam.points", { n: question.points }) }}</span>
          </div>

          <!-- 1 阴阳识别 -->
          <template v-if="question.sectionKey === 'gender'">
            <ContentCard :item="question.item" quiz-type="article" :revealed="false" />
            <p class="text-xs text-slate-400 text-center mt-2">{{ t("placementExam.hintGender") }}</p>
            <GenderOptions :selected="selectedGender" :correct="(question.item.gender as Gender) ?? 'der'" :revealed="false" @choose="chooseGender" />
          </template>

          <!-- 2 复数识别 -->
          <template v-else-if="question.sectionKey === 'plural'">
            <ContentCard :item="question.item" quiz-type="plural" :revealed="false" />
            <PluralOptions :options="question.options" :selected="selectedIndex" :revealed="false" @choose="chooseOption" />
          </template>

          <!-- 3 词义测试 -->
          <template v-else-if="question.sectionKey === 'meaning'">
            <ContentCard :item="question.item" quiz-type="meaning" :revealed="false" />
            <MeaningOptions :options="question.options" :selected="selectedIndex" :revealed="false" @choose="chooseOption" />
          </template>

          <!-- 4 听力：点角色图标反复听，不给音标 -->
          <template v-else-if="question.sectionKey === 'listen'">
            <p class="text-center text-xs text-slate-500 mb-3">{{ t("placementExam.hintListen") }}</p>
            <VoiceQuestion
              :word="question.item.germanWord"
              :audio-key="audioKeyOf(question.item.feature, question.item.id)"
              :revealed="false"
            />
            <MeaningOptions :options="question.options" :selected="selectedIndex" :revealed="false" @choose="chooseOption" />
          </template>

          <!-- 5 听写：听音拼写，可选慢速与变音字符 -->
          <template v-else>
            <p class="text-center text-xs text-slate-500 mb-3">{{ t("placementExam.hintDictate") }}</p>
            <VoiceQuestion
              :word="question.item.germanWord"
              :audio-key="audioKeyOf(question.item.feature, question.item.id)"
              :revealed="false"
              show-slow
            />
            <div class="mt-4 flex gap-2">
              <input
                ref="dictateEl"
                v-model="dictateText"
                type="text"
                autocomplete="off"
                spellcheck="false"
                class="flex-1 rounded-xl border-2 border-slate-200 bg-white px-4 py-3 text-lg font-bold text-slate-800 focus:border-violet-500 focus:outline-none"
                :placeholder="t('placementExam.inputPlaceholder')"
                @keyup.enter="go(1)"
              />
              <button class="yg-pill yg-press text-sm font-bold" @click="go(1)">{{ t("placementExam.next") }} →</button>
            </div>
            <div class="flex flex-wrap justify-center gap-1.5 mt-2.5">
              <button
                v-for="ch in UMLAUTS"
                :key="ch"
                class="w-9 h-8 rounded-lg bg-slate-100 hover:bg-violet-100 text-slate-700 font-bold yg-press"
                @click="insertUmlaut(ch)"
              >{{ ch }}</button>
            </div>
          </template>
        </div>

        <div class="flex items-center justify-between w-full mt-3 px-1">
          <button class="yg-pill yg-press text-sm" :disabled="idx === 0" @click="go(-1)">← {{ t("placementExam.prev") }}</button>
          <span class="text-xs text-slate-500">{{ t("placementExam.answerSaved") }} {{ answeredCount }} / {{ paper.length }}</span>
          <button class="yg-pill yg-press text-sm" :disabled="idx >= paper.length - 1" @click="go(1)">{{ t("placementExam.next") }} →</button>
        </div>
      </div>
    </main>

    <!-- 结果页 -->
    <main v-else-if="phase === 'result' && result" class="flex-1 w-full max-w-4xl mx-auto p-5 sm:p-8">
      <div class="yg-card p-6 text-center mb-5">
        <div class="text-4xl mb-2">{{ result.score >= 95 ? "🏆" : result.score >= 80 ? "🎉" : "💪" }}</div>
        <h1 class="text-xl font-extrabold text-slate-800">{{ t("placementExam.resultTitle") }} · {{ result.level }}</h1>
        <div class="text-4xl font-black text-slate-800 mt-3">{{ t("placementExam.score", { score: result.score, max: result.maxScore }) }}</div>
        <div class="flex flex-wrap items-center justify-center gap-2 mt-3">
          <span class="px-3 py-1 rounded-full text-sm font-bold" :class="gradeClass(result.grade)">
            {{ t(gradeKey(result.grade)) }}
          </span>
          <span class="px-3 py-1 rounded-full bg-slate-100 text-slate-600 text-xs font-semibold">
            {{ t("placementExam.correctCount", { n: result.correctCount, total: result.questionCount }) }}
          </span>
          <span class="px-3 py-1 rounded-full bg-slate-100 text-slate-600 text-xs font-semibold">
            {{ t("placementExam.durationPill", { time: mmss(result.durationSeconds) }) }}
          </span>
          <span v-if="result.timedOut" class="px-3 py-1 rounded-full bg-amber-100 text-amber-700 text-xs font-semibold">
            {{ t("placementExam.timedOutTag") }}
          </span>
        </div>
        <p class="text-xs text-slate-400 mt-2">{{ t("placementExam.gradeHint") }}</p>
        <div class="flex flex-wrap justify-center gap-2 mt-4">
          <button class="yg-pill yg-press bg-violet-600 text-white font-bold" @click="backToSelect">↻ {{ t("placementExam.backToLevels") }}</button>
          <button class="yg-pill yg-press font-semibold" @click="returnToHomeMenu">⌂ {{ t("placementExam.backHomeMenu") }}</button>
        </div>
      </div>

      <!-- 原题全部题解 -->
      <section class="yg-card p-5 mb-4 text-left">
        <div class="flex items-center justify-between gap-2 mb-2">
          <h2 class="text-sm font-bold text-slate-800">{{ t("placementExam.allSolutions") }} ({{ result.details.length }})</h2>
          <button class="yg-pill text-xs font-bold" @click="copySolutions('all')">
            {{ copiedKind === "all" ? t("placementExam.copied") : t("placementExam.copyAll") }}
          </button>
        </div>
        <textarea
          readonly
          class="w-full rounded-xl border border-slate-200 bg-slate-50 p-3 text-xs text-slate-700 leading-5 font-mono resize-none"
          :rows="10"
          :value="allSolutions"
        ></textarea>
      </section>

      <!-- 错题专项题解 -->
      <section class="yg-card p-5 text-left">
        <div class="flex items-center justify-between gap-2 mb-2">
          <h2 class="text-sm font-bold text-slate-800">{{ t("placementExam.wrongSolutions") }} ({{ wrongCount }})</h2>
          <button class="yg-pill text-xs font-bold" :disabled="!wrongSolutions" @click="copySolutions('wrong')">
            {{ copiedKind === "wrong" ? t("placementExam.copied") : t("placementExam.copyWrong") }}
          </button>
        </div>
        <p v-if="!wrongSolutions" class="text-sm text-emerald-600 py-4 text-center">{{ t("placementExam.noWrong") }}</p>
        <textarea
          v-else
          readonly
          class="w-full rounded-xl border border-rose-200 bg-rose-50/40 p-3 text-xs text-slate-700 leading-5 font-mono resize-none"
          :rows="Math.min(wrongCount, 10)"
          :value="wrongSolutions"
        ></textarea>
      </section>
    </main>
  </div>
</template>
