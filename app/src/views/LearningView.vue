<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { dialog, message } from "../utils/notify";
import { errText } from "../utils/errors";
import { useUserStore } from "../stores/userStore";
import { useFeatureStore } from "../stores/featureStore";
import type { Gender, Answered } from "../stores/testStore";
import type { LearningCounts, ModuleInfo, Question, QuizOption, SceneMainInfo } from "../types";
import { speakGermanFile, audioKeyOf, shouldWarnNoVoice } from "../utils/tts";
import { soundOn, toggleSound } from "../utils/soundPref";
import { useHotkeys, type HotkeyMap } from "../utils/hotkeys";
import { hotkeysOn } from "../utils/keyPref";
import { playCorrect, playWrong, playNext } from "../utils/voiceSfx";
import ContentCard from "../components/ContentCard.vue";
import GenderOptions from "../components/GenderOptions.vue";
import PluralOptions from "../components/PluralOptions.vue";
import MeaningOptions from "../components/MeaningOptions.vue";
import ModuleSelect from "../components/ModuleSelect.vue";
import SceneSelect from "../components/SceneSelect.vue";
import MistakeBookButton from "../components/MistakeBookButton.vue";
import FxStage from "../components/FxStage.vue";
import { LEARN_FX } from "../utils/fx/tiers";
import { shouldPlayFx } from "../utils/fx/fxPref";
import { crossTable } from "../utils/crossTable";

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();
const featureStore = useFeatureStore();

const feature = computed(() => featureStore.currentFeature);
const quizType = computed(() => featureStore.meta().quizType);

type StudyStatus = "learned" | "unlearned" | "mistake";
type Scope = "all" | "modules" | "scenes";

// 三段式：block（已学/未学/错题本）→ scope（全部/自选模块）→ study（逐词学习）
// 错题本块（mode=learn）始终可点、不叠模块范围：答错入本、答对毕业清错。
const view = ref<"block" | "scope" | "study">("block");
const status = ref<StudyStatus>("unlearned");
const scope = ref<Scope>("all");
const counts = ref<LearningCounts>({ learned: 0, unlearned: 0, mistake: 0 });
const scopeCounts = ref<LearningCounts>({ learned: 0, unlearned: 0, mistake: 0 });

// 自选模块 / 自选场景
const modulesAvailable = ref<ModuleInfo[]>([]);
const selectedModules = ref<string[]>([]);
const scenesAvailable = ref<SceneMainInfo[]>([]);
const selectedScenes = ref<string[]>([]);

const questions = ref<Question[]>([]);
const idx = ref(0);
// 逐题答案按 idx 存档（支持「上一题/下一题」回看已答卡的所选与对错；重进/重来时清空）
const answersByIndex = ref<(Answered | null)[]>([]);
const answered = computed<Answered | null>(() => answersByIndex.value[idx.value] ?? null);
const loading = ref(false);
const addedToBook = ref(false);

const question = computed(() => questions.value[idx.value]);
const item = computed(() => question.value?.item);
const revealed = computed(() => answered.value !== null);
const isCorrect = computed(() => answered.value?.correct === true);
const correctText = computed(() => {
  const q = question.value;
  if (!q) return "";
  if (q.options.length === 0) return q.item.gender ?? "";
  return q.options.find((o) => o.correct)?.textZh ?? q.item.meaningZh ?? "";
});
const selectedGender = computed<Gender | null>(() =>
  quizType.value === "article" && answered.value ? (answered.value.chosenText as Gender) : null,
);
const selectedIndex = computed<number | null>(() => {
  if (quizType.value === "article" || !answered.value || !question.value) return null;
  const i = question.value.options.findIndex((o) => o.textZh === answered.value!.chosenText);
  return i >= 0 ? i : 0;
});
const correctGender = computed<Gender>(() => (item.value?.gender as Gender) ?? "der");
// 答案行：冠词/含义题拼上题干单词，复数题的答案本身已是完整词形，不再拼
const answerText = computed(() => {
  const word = item.value?.germanWord ?? "";
  if (!correctText.value) return word;
  return quizType.value === "plural" ? correctText.value : `${correctText.value} ${word}`;
});
const scopeCount = computed(() =>
  status.value === "learned" ? scopeCounts.value.learned : scopeCounts.value.unlearned,
);
// 单个模块/场景卡片显示总词数；底部同时给出本范围总数与当前学习块词数，避免口径看起来矛盾
const scopeTotal = computed(() => scopeCounts.value.learned + scopeCounts.value.unlearned);
const scopeBlockLabel = computed(() => t(status.value === "learned" ? "learning.learned" : "learning.unlearned"));
// 未勾选范围时给出明确提示，避免底部显示「本范围共 0 词」与上方卡片词数冲突
const scopeHint = computed(() => {
  if (scope.value === "modules" && selectedModules.value.length === 0) return t("test.needModule");
  if (scope.value === "scenes" && selectedScenes.value.length === 0) return t("scene.needScene");
  return "";
});

// ---- 学完特效（阶段45）：本组最后一题作答后播 10 秒「魔音一号」（学习模式固定，不看正确率）----
const finished = ref(false);
const fxLine = computed(() => t("fx.learnLine", { n: questions.value.length }));
/** 一次学程只放一次：放完后 prev/next 回看末题不再触发 */
let fxPlayed = false;

async function loadCounts() {
  try {
    counts.value = await invoke<LearningCounts>("get_learning_counts", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
      scope: "all",
      modules: null,
      scenes: null,
    });
  } catch (e) {
    message.error(errText(e));
  }
}

async function loadModules() {
  try {
    modulesAvailable.value = await invoke<ModuleInfo[]>("list_modules", { feature: feature.value });
  } catch (e) {
    message.error(errText(e));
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
    if (seq === scenesSeq) scenesAvailable.value = list;
  } catch (e) {
    if (seq === scenesSeq) message.error(errText(e));
  }
}

let scopeCountSeq = 0;
// 当前块 + 当前范围（含选中模块/场景）的词数，用于 scope 屏提示
async function doRefreshScopeCount() {
  const seq = ++scopeCountSeq;
  if (
    (scope.value === "modules" && selectedModules.value.length === 0) ||
    (scope.value === "scenes" && selectedScenes.value.length === 0)
  ) {
    scopeCounts.value = { learned: 0, unlearned: 0, mistake: 0 };
    return;
  }
  try {
    const counts = await invoke<LearningCounts>("get_learning_counts", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
      scope: scope.value,
      modules: scope.value === "modules" ? selectedModules.value : null,
      scenes: scope.value === "scenes" ? selectedScenes.value : null,
      crossTable: crossTable.value,
    });
    if (seq === scopeCountSeq) scopeCounts.value = counts;
  } catch (e) {
    if (seq !== scopeCountSeq) return;
    scopeCounts.value = { learned: 0, unlearned: 0, mistake: 0 };
    message.error(errText(e));
  }
}
// 连点勾选只发一次全量统计（审计修复·前端冗余请求）
let scopeCountTimer: number | null = null;
function refreshScopeCount() {
  if (scopeCountTimer !== null) window.clearTimeout(scopeCountTimer);
  scopeCountTimer = window.setTimeout(() => {
    scopeCountTimer = null;
    void doRefreshScopeCount();
  }, 200);
}

let wordsSeq = 0;
async function loadWords() {
  const seq = ++wordsSeq;
  loading.value = true;
  try {
    const list = await invoke<Question[]>("fetch_learning_words", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
      status: status.value,
      scope: scope.value,
      modules: scope.value === "modules" ? selectedModules.value : null,
      scenes: scope.value === "scenes" ? selectedScenes.value : null,
      crossTable: crossTable.value,
    });
    if (seq !== wordsSeq) return; // 慢响应晚到不得覆盖新范围的题集（审计修复·前端竞态）
    questions.value = list;
    idx.value = 0;
    answersByIndex.value = questions.value.map(() => null);
    addedToBook.value = false;
    finished.value = false;
    fxPlayed = false;
    if (advanceTimer !== null) {
      window.clearTimeout(advanceTimer);
      advanceTimer = null;
    }
    // 错题本块空：提示「暂无错题」并退回选块页
    if (status.value === "mistake" && questions.value.length === 0) {
      message.warning(t("common.noMistakes"));
      view.value = "block";
      loadCounts();
      return;
    }
    scheduleSpeak(); // 进卡 0.8s 后自动朗读（阶段32）
  } catch (e) {
    if (seq === wordsSeq) message.error(errText(e));
  } finally {
    if (seq === wordsSeq) loading.value = false;
  }
}

onMounted(() => {
  loadCounts();
  loadModules();
  loadScenes();
});
watch(crossTable, () => {
  loadScenes();
  if (view.value === "scope") refreshScopeCount();
});
onUnmounted(() => {
  if (speakTimer !== null) window.clearTimeout(speakTimer);
  if (advanceTimer !== null) window.clearTimeout(advanceTimer);
  if (scopeCountTimer !== null) window.clearTimeout(scopeCountTimer);
});

// 选块（已学/未学/错题本）→ 错题本直连学习屏（不叠模块范围），其余进入范围选择屏
function pickBlock(s: StudyStatus) {
  status.value = s;
  scope.value = "all";
  selectedModules.value = [];
  selectedScenes.value = [];
  if (s === "mistake") {
    view.value = "study";
    loadWords();
    return;
  }
  view.value = "scope";
  refreshScopeCount();
}

function setScope(sc: Scope) {
  scope.value = sc;
  // 切到自选范围时重新实时拉取列表（导入后即时反映最新数据）
  if (sc === "modules") loadModules();
  if (sc === "scenes") loadScenes();
  refreshScopeCount();
}

function toggleModule(name: string) {
  const i = selectedModules.value.indexOf(name);
  if (i >= 0) selectedModules.value.splice(i, 1);
  else selectedModules.value.push(name);
  refreshScopeCount();
}

function toggleScene(id: string) {
  const i = selectedScenes.value.indexOf(id);
  if (i >= 0) selectedScenes.value.splice(i, 1);
  else selectedScenes.value.push(id);
  refreshScopeCount();
}

function replaceModules(ids: string[]) {
  selectedModules.value = [...ids];
  refreshScopeCount();
}

function replaceScenes(ids: string[]) {
  selectedScenes.value = [...ids];
  refreshScopeCount();
}

function startStudy() {
  if (scope.value === "modules" && selectedModules.value.length === 0) {
    message.warning(t("test.needModule"));
    return;
  }
  if (scope.value === "scenes" && selectedScenes.value.length === 0) {
    message.warning(t("scene.needScene"));
    return;
  }
  view.value = "study";
  loadWords();
}

function changeRange() {
  view.value = "block";
  loadCounts();
}

// 一键重置：清空当前功能的学习标记（已学→0、未学→全部）,重载选块计数;不动 SRS/错题本。
function askResetLearn() {
  dialog.warning({
    title: t("scope.resetTitle"),
    content: t("scope.resetConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("reset_mode_progress", { feature: feature.value, mode: "learn", userId: userStore.userId ?? 0 });
        await loadCounts();
        message.success(t("scope.resetDone"));
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}

// 错题本一键重置：仅清当前功能、学习模式的错题标记，保留已学标记与 SRS/测试历史。
function askResetMistake() {
  dialog.warning({
    title: t("scope.resetMistakeTitle"),
    content: t("scope.resetMistakeConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("reset_mistake_book", {
          feature: feature.value,
          mode: "learn",
          userId: userStore.userId ?? 0,
        });
        await loadCounts();
        message.success(t("scope.resetMistakeDone"));
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}

// 作答统一入口：标记已学（幂等）+ 答错即时记错题本
async function registerAnswer(chosenText: string, correct: boolean) {
  if (revealed.value || !item.value) return;
  correct ? playCorrect() : playWrong(); // 答对海豚/答错青蛙（阶段32）
  answersByIndex.value[idx.value] = { chosenText, correct };
  const at = idx.value;
  // 同步置位：0.2s 后自动跳题会清空该标记，若等后端回调才置位提示会丢失
  if (!correct) addedToBook.value = true;
  // 点 3选1 作答后自动进入下一题（选完 0.2s 跳转）；「上一题/下一题」按钮仍保留供回看前后题。
  // 单词切换/新词朗读逻辑不变；已答卡回看时 revealed 守卫阻止重复计分。
  if (advanceTimer !== null) window.clearTimeout(advanceTimer);
  advanceTimer = window.setTimeout(() => {
    advanceTimer = null;
    next();
  }, 200);
  const wordId = item.value.id;
  // 跨表模式下 item.feature 可能是其它表原生功能，记账必须按题目原生 feature，防 id 撞号串账（审计修复·高危1）
  const itemFeat = item.value.feature;
  invoke("mark_word_learned", {
    feature: itemFeat,
    userId: userStore.userId ?? 0,
    wordId,
  }).catch((e) => message.error(errText(e)));
  // SRS（阶段33）：学习作答同步驱动复习计划（答错入档/答对推进，Rust 端自行判断）
  invoke("srs_on_answer", { feature: itemFeat, userId: userStore.userId ?? 0, wordId, correct }).catch(() => {});
  // 学习错题本（listen_progress mode=learn）：答错入本、答对传空串毕业清错（与听力一致）
  invoke("record_mode_answer", {
    feature: itemFeat,
    userId: userStore.userId ?? 0,
    wordId,
    mode: "learn",
    wrongText: correct ? "" : chosenText,
  })
    .then(() => {
      // 晚到的成功回调只更新当前同一题，避免污染已跳转的下一题
      if (!correct && idx.value === at) addedToBook.value = true;
    })
    .catch((e) => {
      if (idx.value === at) addedToBook.value = false;
      message.error(errText(e));
    });
}

function chooseGender(g: Gender) {
  registerAnswer(g, g === (item.value?.gender ?? ""));
}

function chooseOption(opt: QuizOption, _i: number) {
  registerAnswer(opt.textZh, opt.correct);
}

function next() {
  if (idx.value < questions.value.length - 1) {
    if (advanceTimer !== null) {
      window.clearTimeout(advanceTimer);
      advanceTimer = null;
    }
    playNext(); // 下一题小鸭嘎嘎（阶段32）
    idx.value++;
    addedToBook.value = false;
    scheduleSpeak(); // 下一题 0.8s 后自动朗读（阶段32）
    return;
  }
  // 已在末题：本组学完 → 放飞舞台（特效关闭时保持原行为，停在末题卡面）
  if (questions.value.length > 0 && !fxPlayed && shouldPlayFx()) {
    fxPlayed = true;
    // 进舞台前掐掉待发的自动朗读：否则 0.8s 后的单词朗读会盖在燃曲上
    if (speakTimer !== null) {
      window.clearTimeout(speakTimer);
      speakTimer = null;
    }
    finished.value = true;
  }
}

/** 特效播完：退回选块屏并刷新已学/未学/错题计数（本组已清空，留在末题无意义） */
function afterFx() {
  finished.value = false;
  view.value = "block";
  loadCounts();
}

// 上一题回看：仅切 idx（答案按 idx 存档，回看自动显示所选与对错）；同清理待跳转定时器避免竞态
function prev() {
  if (idx.value > 0) {
    if (advanceTimer !== null) {
      window.clearTimeout(advanceTimer);
      advanceTimer = null;
    }
    playNext();
    idx.value--;
    addedToBook.value = false;
    scheduleSpeak();
  }
}

// ---- 声音（阶段32）：动物音效+自动发音共用总开关（soundPref 持久化）；进卡/下一题朗读德语单词（只读单词，不透答案） ----
let speakTimer: number | null = null;
// 作答后自动跳转下一题的延时器（0.2s,与测试模式一致；重开/卸载时清理）
let advanceTimer: number | null = null;

/** 切卡后延迟 0.8s 再朗读（给用户反应时间）；期间再切卡则取消旧定时器，只读最新卡 */
function scheduleSpeak() {
  if (speakTimer !== null) window.clearTimeout(speakTimer);
  if (view.value !== "study" || finished.value || !item.value?.germanWord) return;
  speakTimer = window.setTimeout(() => {
    speakTimer = null;
    if (view.value !== "study" || finished.value) return;
    speakCurrentWord();
  }, 800);
}

function speakCurrentWord() {
  if (!soundOn.value) return;
  const it = item.value;
  if (!it?.germanWord) return;
  const r = speakGermanFile(it.germanWord, audioKeyOf(it.feature, it.id));
  if (r === "no-voice" && shouldWarnNoVoice()) message.warning(t("tts.noVoice"));
}

function restart() {
  loadWords();
}

// ---- 快捷键（阶段38）：1/2/3 作答、Enter/→ 下一题、← 上一题、空格发音、Esc 退出 ----
const HOTKEY_GENDERS: Gender[] = ["der", "die", "das"];
useHotkeys((): HotkeyMap => {
  // 特效期间整页已被舞台盖住但 window 监听仍生效：Esc/空格会换范围、念单词，← 会回看并重启朗读定时器
  if (finished.value) return {};
  const q = question.value;
  if (view.value === "scope") return { Escape: () => changeRange() };
  if (view.value !== "study" || !q) return {};
  const map: HotkeyMap = { " ": () => speakCurrentWord(), Escape: () => changeRange() };
  if (!answered.value) {
    // 未作答：数字键直接选项（冠词题固定 der/die/das，含义题取第 i 个选项）
    for (let i = 0; i < 3; i++) {
      map[String(i + 1)] = () => {
        if (quizType.value === "article") chooseGender(HOTKEY_GENDERS[i]);
        else if (q.options[i]) chooseOption(q.options[i], i);
      };
    }
  } else {
    // 已作答：回车/右方向进下一题，左方向回上一题
    map.Enter = () => next();
    map.ArrowRight = () => next();
    map.ArrowLeft = () => prev();
  }
  return map;
});

// 首次进入学习屏提示一次键位（localStorage 去重，只提醒一次）
watch(view, (v) => {
  if (v !== "study" || !hotkeysOn.value) return;
  if (localStorage.getItem("yougerm.hotkeysHint") === "1") return;
  localStorage.setItem("yougerm.hotkeysHint", "1");
  message.info(t("learning.keyHint"));
});
</script>

<template>
  <!-- 特效期间整页 display:none：底下 bg-white 头部、带 backdrop-filter 的磁贴与卡面仍在参与合成与绘制，
       既抢舞台的帧预算，又从半透幕布后透出一块白。跳过/播完后再亮回来。 -->
  <FxStage v-if="finished" :fx="LEARN_FX" :line="fxLine" @done="afterFx" />
  <div v-show="!finished" class="min-h-full flex flex-col">
    <header class="flex items-center justify-between px-6 py-3 bg-white shadow-sm">
      <h1 class="font-semibold">{{ t("learning.title") }}</h1>
      <div v-if="view === 'study'" class="flex items-center gap-2.5">
        <span class="text-sm text-gray-600">
          {{ t("test.progress", { cur: Math.min(idx + 1, questions.length), total: questions.length }) }}
        </span>
        <button
          class="yg-pill"
          :class="soundOn ? '' : 'opacity-50'"
          :title="t('tts.auto')"
          @click="toggleSound"
        >
          {{ soundOn ? "🔊" : "🔇" }} {{ t("tts.auto") }}
        </button>
        <button class="yg-pill" @click="changeRange">↺ {{ t("learning.changeRange") }}</button>
      </div>
      <button class="yg-pill" @click="router.push({ name: 'workspace', params: { feature } })">
        ← {{ t("common.back") }}
      </button>
    </header>

    <!-- 第一屏：选块 已学过 / 未学过 -->
    <main v-if="view === 'block'" class="flex-1 p-6 max-w-2xl mx-auto w-full">
      <p class="text-center text-gray-500 mb-6">{{ t("learning.pickBlock") }}</p>
      <div class="grid grid-cols-1 sm:grid-cols-3 gap-4">
        <button
          class="yg-card p-6 text-left yg-press border-2 border-transparent hover:border-blue-300"
          @click="pickBlock('unlearned')"
        >
          <div class="text-2xl font-bold text-blue-600">{{ counts.unlearned }}</div>
          <div class="mt-1 font-semibold text-gray-700">🆕 {{ t("learning.unlearned") }}</div>
        </button>
        <button
          class="yg-card p-6 text-left yg-press border-2 border-transparent hover:border-emerald-300"
          @click="pickBlock('learned')"
        >
          <div class="text-2xl font-bold text-emerald-600">{{ counts.learned }}</div>
          <div class="mt-1 font-semibold text-gray-700">✅ {{ t("learning.learned") }}</div>
        </button>
        <div class="relative">
          <button
            class="yg-card p-6 pr-20 text-left yg-press border-2 border-transparent hover:border-violet-300 w-full h-full"
            @click="pickBlock('mistake')"
          >
            <div class="text-2xl font-bold text-violet-500">{{ counts.mistake }}</div>
            <div class="mt-1 font-semibold text-gray-700">📕 {{ t("learning.mistakeBook") }}</div>
          </button>
          <MistakeBookButton
            class="absolute top-2 right-2"
            :feature="feature"
            mode="learn"
            :label="t('learning.mistakeBook')"
            :count="counts.mistake"
          />
        </div>
      </div>
      <div class="flex justify-center gap-3 mt-4">
        <button class="yg-pill text-sm" @click="askResetLearn">↺ {{ t("scope.reset") }}</button>
        <button class="yg-pill text-sm" @click="askResetMistake">↺ {{ t("scope.resetMistake") }}</button>
      </div>
    </main>

    <!-- 第二屏：选范围 全部数据库 / 自选模块（多选） -->
    <main v-else-if="view === 'scope'" class="flex-1 p-6 max-w-2xl mx-auto w-full">
      <p class="text-center text-gray-500 mb-1">{{ t("learning.pickScope") }}</p>
      <p class="text-center text-sm text-gray-400 mb-5">
        {{ status === "learned" ? t("learning.learned") : t("learning.unlearned") }}
      </p>
      <div class="grid grid-cols-3 gap-3 mb-5">
        <button
          class="px-3 py-3 rounded-lg border w-full text-center font-semibold yg-press"
          :class="scope === 'all' ? 'bg-blue-600 text-white border-blue-600' : 'bg-white'"
          @click="setScope('all')"
        >
          {{ t("learning.scopeAll") }}
        </button>
        <button
          class="px-3 py-3 rounded-lg border w-full text-center font-semibold yg-press"
          :class="scope === 'modules' ? 'bg-blue-600 text-white border-blue-600' : 'bg-white'"
          @click="setScope('modules')"
        >
          {{ t("learning.scopeModules") }}
        </button>
        <button
          class="px-3 py-3 rounded-lg border w-full text-center font-semibold yg-press"
          :class="scope === 'scenes' ? 'bg-blue-600 text-white border-blue-600' : 'bg-white'"
          @click="setScope('scenes')"
        >
          {{ t("scene.select") }}
        </button>
      </div>

      <!-- 自选模块：关键词检索 + 多选（组件实时接收父级查询的模块列表） -->
      <ModuleSelect
        v-if="scope === 'modules'"
        :modules="modulesAvailable"
        :model-value="selectedModules"
        :feature="feature"
        enable-entry-search
        class="mb-5"
        @toggle="toggleModule"
        @replace="replaceModules"
      />

      <!-- 自选场景：同义词/近义词/反义词可落在同一子场景 -->
      <SceneSelect
        v-if="scope === 'scenes'"
        :mains="scenesAvailable"
        :model-value="selectedScenes"
        :feature="feature"
        enable-entry-search
        class="mb-5"
        @toggle="toggleScene"
        @replace="replaceScenes"
      />

      <p v-if="scopeHint" class="text-center text-sm text-amber-600 font-semibold mb-4">
        {{ scopeHint }}
      </p>
      <p v-else class="text-center text-gray-600 mb-4">
        {{ t("scope.rangeSummary", { total: scopeTotal, block: scopeBlockLabel, n: scopeCount }) }}
      </p>

      <div class="flex gap-3">
        <button class="yg-pill flex-1 justify-center" @click="view = 'block'">
          ← {{ t("common.back") }}
        </button>
        <button
          class="flex-1 px-4 py-3 rounded-lg bg-emerald-600 text-white font-semibold yg-press disabled:opacity-40"
          :disabled="scopeCount === 0"
          @click="startStudy"
        >
          {{ t("learning.title") }} →
        </button>
      </div>
    </main>

    <!-- 第三屏：逐词学习 -->
    <main v-else class="flex-1 p-3 sm:p-4 mx-auto w-full flex flex-col overflow-y-auto" :class="feature === 'verb' ? 'max-w-5xl' : 'max-w-4xl'">
      <p v-if="loading" class="text-gray-500 text-center">{{ t("common.loading") }}</p>
      <div v-else-if="questions.length === 0" class="text-center py-10">
        <p class="text-gray-400 mb-4">{{ t("learning.emptyInBlock") }}</p>
        <button class="yg-pill" @click="changeRange">↺ {{ t("learning.changeRange") }}</button>
      </div>

      <template v-else-if="question && item">
        <!-- 学习模式：答题前即展示单词全部字段，便于对照学习；动词用左右分栏减少纵向堆叠 -->
        <ContentCard :item="item" :quiz-type="quizType" :show-all="true" :two-col="feature === 'verb'" />
        <p v-if="!revealed" class="text-center text-gray-400 text-sm mt-2">
          {{ t("learning.reveal") }}
        </p>
        <GenderOptions
          v-if="quizType === 'article'"
          :selected="selectedGender"
          :correct="correctGender"
          :revealed="revealed"
          @choose="chooseGender"
        />
        <PluralOptions
          v-else-if="quizType === 'plural'"
          :options="question.options"
          :selected="selectedIndex"
          :revealed="revealed"
          @choose="chooseOption"
        />
        <MeaningOptions
          v-else
          :options="question.options"
          :selected="selectedIndex"
          :revealed="revealed"
          @choose="chooseOption"
        />

        <!-- 揭晓后展示解析与结果反馈 -->
        <div v-if="revealed" class="yg-card p-3 mt-3">
          <div
            class="font-semibold mb-2"
            :class="isCorrect ? 'text-emerald-600' : 'text-red-600'"
          >
            {{ isCorrect ? t("learning.correct") : t("learning.wrong") }}
            <span class="text-gray-600 font-normal">
              · {{ t("learning.answer") }}: {{ answerText }}
            </span>
          </div>
          <p v-if="!isCorrect && addedToBook" class="text-xs text-gray-500 mt-1">
            ➕ {{ t("learning.addedMistake") }}
          </p>
        </div>

        <!-- 上一题/下一题保留（便于查看前后题目）；点 3选1 后会自动进入下一题。末题显示「重来」。 -->
        <div class="flex justify-center items-center gap-4 mt-4">
          <button
            class="px-6 py-2.5 rounded-xl border bg-white font-semibold yg-press disabled:opacity-40"
            :disabled="idx === 0"
            @click="prev"
          >
            ← {{ t("common.prev") }}
          </button>
          <button
            v-if="idx >= questions.length - 1"
            class="w-56 py-3.5 rounded-xl bg-indigo-500 text-white font-semibold text-lg yg-press"
            @click="restart"
          >
            {{ t("common.retry") }}
          </button>
          <button
            v-else
            class="w-56 py-3.5 rounded-xl bg-blue-600 text-white font-semibold text-lg yg-press disabled:opacity-40"
            :disabled="!revealed"
            @click="next"
          >
            {{ t("common.next") }} →
          </button>
        </div>
      </template>
    </main>
  </div>
</template>