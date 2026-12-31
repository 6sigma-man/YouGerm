<script setup lang="ts">
// 单词审查（阶段51）：模仿学习模式三屏架构（选块 → 选范围 → 逐词审查）。
// 四块台账：未审查 / 已审查 / 发音错题本 / 书写错题本（listen_progress mode=audit|audit_voice|audit_write，
// PK 含 word_id → 错题本天然按词去重；两本各自「查看错题+一键复制」与单独重置）。
// 判题：底部两组胶囊（发音正确/错误、书写正确/错误），点任意胶囊即记为已审查并自动进入下一题；
// 判「错误」入对应错题本，判「正确」把该词移出对应错题本（按维度分离，毕业）。
// 已审查块进范围屏后可选子范围：全部已审查 / 发音错题本 / 书写错题本——后两者即逐词重审该本单词。
import { ref, computed, onMounted, onUnmounted, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { dialog, message } from "../utils/notify";
import { errText } from "../utils/errors";
import { useUserStore } from "../stores/userStore";
import { useFeatureStore } from "../stores/featureStore";
import type { AuditCounts, ModuleInfo, Question, SceneMainInfo } from "../types";
import { speakGermanFile, audioKeyOf, shouldWarnNoVoice } from "../utils/tts";
import { soundOn, toggleSound } from "../utils/soundPref";
import { useHotkeys, type HotkeyMap } from "../utils/hotkeys";
import { playCorrect, playWrong, playNext } from "../utils/voiceSfx";
import ContentCard from "../components/ContentCard.vue";
import ModuleSelect from "../components/ModuleSelect.vue";
import SceneSelect from "../components/SceneSelect.vue";
import MistakeBookButton from "../components/MistakeBookButton.vue";
import { crossTable } from "../utils/crossTable";

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();
const featureStore = useFeatureStore();

const feature = computed(() => featureStore.currentFeature);
const quizType = computed(() => featureStore.meta().quizType);

type StudyStatus = "unreviewed" | "reviewed";
type Scope = "all" | "modules" | "scenes";
type Aspect = "voice" | "write";
interface Judgement {
  aspect: Aspect;
  ok: boolean;
}

const view = ref<"block" | "scope" | "study">("block");
const status = ref<StudyStatus>("unreviewed");
const scope = ref<Scope>("all");
// 已审查块内的子集：all=全部已审查 / voice=发音错题本 / write=书写错题本（后两者逐词重审，判对即移本）
const bookFilter = ref<"all" | "voice" | "write">("all");
const emptyCounts: AuditCounts = { reviewed: 0, unreviewed: 0, voiceWrong: 0, writeWrong: 0 };
const counts = ref<AuditCounts>({ ...emptyCounts });
const scopeCounts = ref<AuditCounts>({ ...emptyCounts });

// 自选模块 / 自选场景（选词范围与学习模式一致）
const modulesAvailable = ref<ModuleInfo[]>([]);
const selectedModules = ref<string[]>([]);
const scenesAvailable = ref<SceneMainInfo[]>([]);
const selectedScenes = ref<string[]>([]);

const questions = ref<Question[]>([]);
const idx = ref(0);
// 逐题判定存档（回看时高亮已选胶囊、允许重判覆盖；重进/重来时清空）
const judgments = ref<(Judgement | null)[]>([]);
const loading = ref(false);

const question = computed(() => questions.value[idx.value]);
const item = computed(() => question.value?.item);
const currentJudge = computed(() => judgments.value[idx.value] ?? null);
const scopeCount = computed(() => {
  if (status.value !== "reviewed") return scopeCounts.value.unreviewed;
  if (bookFilter.value === "voice") return scopeCounts.value.voiceWrong;
  if (bookFilter.value === "write") return scopeCounts.value.writeWrong;
  return scopeCounts.value.reviewed;
});
const scopeTotal = computed(() => scopeCounts.value.reviewed + scopeCounts.value.unreviewed);
const scopeBlockLabel = computed(() => {
  if (status.value !== "reviewed") return t("audit.unreviewed");
  if (bookFilter.value === "voice") return t("audit.voiceBook");
  if (bookFilter.value === "write") return t("audit.writeBook");
  return t("audit.reviewedAll");
});
const scopeHint = computed(() => {
  if (scope.value === "modules" && selectedModules.value.length === 0) return t("test.needModule");
  if (scope.value === "scenes" && selectedScenes.value.length === 0) return t("scene.needScene");
  return "";
});

async function loadCounts() {
  try {
    counts.value = await invoke<AuditCounts>("get_audit_counts", {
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
async function doRefreshScopeCount() {
  const seq = ++scopeCountSeq;
  if (
    (scope.value === "modules" && selectedModules.value.length === 0) ||
    (scope.value === "scenes" && selectedScenes.value.length === 0)
  ) {
    scopeCounts.value = { ...emptyCounts };
    return;
  }
  try {
    const c = await invoke<AuditCounts>("get_audit_counts", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
      scope: scope.value,
      modules: scope.value === "modules" ? selectedModules.value : null,
      scenes: scope.value === "scenes" ? selectedScenes.value : null,
      crossTable: crossTable.value,
    });
    if (seq === scopeCountSeq) scopeCounts.value = c;
  } catch (e) {
    if (seq !== scopeCountSeq) return;
    scopeCounts.value = { ...emptyCounts };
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
    const list = await invoke<Question[]>("fetch_audit_words", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
      status: status.value,
      book: status.value === "reviewed" ? bookFilter.value : "all",
      scope: scope.value,
      modules: scope.value === "modules" ? selectedModules.value : null,
      scenes: scope.value === "scenes" ? selectedScenes.value : null,
      crossTable: crossTable.value,
    });
    if (seq !== wordsSeq) return; // 慢响应晚到不得覆盖新范围的题集（审计修复·前端竞态）
    questions.value = list;
    idx.value = 0;
    judgments.value = questions.value.map(() => null);
    if (advanceTimer !== null) {
      window.clearTimeout(advanceTimer);
      advanceTimer = null;
    }
    if (questions.value.length === 0) {
      message.warning(t("learning.emptyInBlock"));
      view.value = "block";
      loadCounts();
      return;
    }
    scheduleSpeak(); // 进卡 0.8s 后自动朗读（发音判定要听发音）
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

function pickBlock(s: StudyStatus) {
  status.value = s;
  scope.value = "all";
  bookFilter.value = "all";
  selectedModules.value = [];
  selectedScenes.value = [];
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

// 已审查台账重置：清空当前功能的审查台账（已审查→0、未审查→全部），不动两本错题/学习/SRS/测试。
function askResetLedger() {
  dialog.warning({
    title: t("audit.resetLedgerTitle"),
    content: t("audit.resetLedgerConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("reset_mode_progress", { feature: feature.value, mode: "audit", userId: userStore.userId ?? 0 });
        await loadCounts();
        message.success(t("audit.resetLedgerDone"));
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}

// 错题本单独重置：清空当前功能、指定错题本（发音/书写）的错题标记，保留已审查台账与另一本。
function askResetBook(book: "audit_voice" | "audit_write") {
  dialog.warning({
    title: t("scope.resetMistakeTitle"),
    content: t(book === "audit_voice" ? "audit.resetVoiceConfirm" : "audit.resetWriteConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("reset_mistake_book", {
          feature: feature.value,
          mode: book,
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

// 判题：点任意胶囊 → 记已审查（幂等，重判覆盖）；判「错误」同时入对应错题本（只增不自动毕业）；0.2s 后自动下一题。
function judge(aspect: Aspect, ok: boolean) {
  const it = item.value;
  if (!it) return;
  ok ? playCorrect() : playWrong();
  judgments.value[idx.value] = { aspect, ok };
  const uid = userStore.userId ?? 0;
  // 跨表模式下按题目原生 feature 记账，防四表 id 撞号串账（审计修复·高危1）
  invoke("record_mode_answer", {
    feature: it.feature,
    userId: uid,
    wordId: it.id,
    mode: "audit",
    wrongText: "",
  }).catch((e) => message.error(errText(e)));
  // 错题本按维度分离：判「错误」入本（last_wrong=词形），判「正确」移本（last_wrong='' → 计数按非空过滤即毕业）。
  invoke("record_mode_answer", {
    feature: it.feature,
    userId: uid,
    wordId: it.id,
    mode: aspect === "voice" ? "audit_voice" : "audit_write",
    wrongText: ok ? "" : it.germanWord,
  }).catch((e) => message.error(errText(e)));
  if (advanceTimer !== null) window.clearTimeout(advanceTimer);
  advanceTimer = window.setTimeout(() => {
    advanceTimer = null;
    next();
  }, 200);
}

function next() {
  if (idx.value < questions.value.length - 1) {
    if (advanceTimer !== null) {
      window.clearTimeout(advanceTimer);
      advanceTimer = null;
    }
    playNext();
    idx.value++;
    scheduleSpeak();
  }
}

function prev() {
  if (idx.value > 0) {
    if (advanceTimer !== null) {
      window.clearTimeout(advanceTimer);
      advanceTimer = null;
    }
    playNext();
    idx.value--;
    scheduleSpeak();
  }
}

function restart() {
  loadWords();
}

// ---- 声音：进卡/切题 0.8s 后自动朗读（发音判定依据）；与学习模式同口径 ----
let speakTimer: number | null = null;
let advanceTimer: number | null = null;

function scheduleSpeak() {
  if (speakTimer !== null) window.clearTimeout(speakTimer);
  if (view.value !== "study" || !item.value?.germanWord) return;
  speakTimer = window.setTimeout(() => {
    speakTimer = null;
    if (view.value !== "study") return;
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

// ---- 快捷键：1 发音正确 / 2 发音错误 / 3 书写正确 / 4 书写错误；←/→ 切题；空格发音；Esc 换范围 ----
useHotkeys((): HotkeyMap => {
  if (view.value === "scope") return { Escape: () => changeRange() };
  if (view.value !== "study" || !question.value) return {};
  const map: HotkeyMap = { " ": () => speakCurrentWord(), Escape: () => changeRange() };
  map["1"] = () => judge("voice", true);
  map["2"] = () => judge("voice", false);
  map["3"] = () => judge("write", true);
  map["4"] = () => judge("write", false);
  map.ArrowRight = () => next();
  map.ArrowLeft = () => prev();
  return map;
});

/** 胶囊类名：选中态实心高亮，未选态浅底 */
function pillCls(aspect: Aspect, ok: boolean): string {
  const j = currentJudge.value;
  const chosen = j && j.aspect === aspect && j.ok === ok;
  if (chosen) return ok ? "bg-emerald-600 text-white border-emerald-600" : "bg-rose-600 text-white border-rose-600";
  return ok ? "bg-emerald-50 text-emerald-700 border-emerald-200" : "bg-rose-50 text-rose-700 border-rose-200";
}
</script>

<template>
  <div class="min-h-full flex flex-col">
    <header class="flex items-center justify-between px-6 py-3 bg-white shadow-sm">
      <h1 class="font-semibold">{{ t("audit.title") }}</h1>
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

    <!-- 第一屏：选块 未审查 / 已审查 / 发音错题本 / 书写错题本 -->
    <main v-if="view === 'block'" class="flex-1 p-6 max-w-2xl mx-auto w-full">
      <p class="text-center text-gray-500 mb-6">{{ t("audit.pickBlock") }}</p>
      <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
        <button
          class="yg-card p-6 text-left yg-press border-2 border-transparent hover:border-blue-300"
          @click="pickBlock('unreviewed')"
        >
          <div class="text-2xl font-bold text-blue-600">{{ counts.unreviewed }}</div>
          <div class="mt-1 font-semibold text-gray-700">🆕 {{ t("audit.unreviewed") }}</div>
        </button>
        <button
          class="yg-card p-6 text-left yg-press border-2 border-transparent hover:border-emerald-300"
          @click="pickBlock('reviewed')"
        >
          <div class="text-2xl font-bold text-emerald-600">{{ counts.reviewed }}</div>
          <div class="mt-1 font-semibold text-gray-700">✅ {{ t("audit.reviewed") }}</div>
        </button>
        <div class="yg-card relative p-6 pt-5">
          <div class="text-2xl font-bold text-rose-500">{{ counts.voiceWrong }}</div>
          <div class="mt-1 mb-2 font-semibold text-gray-700">🗣️ {{ t("audit.voiceBook") }}</div>
          <div class="flex items-center gap-2">
            <MistakeBookButton
              :feature="feature"
              mode="audit_voice"
              :label="t('audit.voiceBook')"
              :count="counts.voiceWrong"
            />
            <button class="yg-pill text-xs" @click="askResetBook('audit_voice')">
              ↺ {{ t("scope.resetMistake") }}
            </button>
          </div>
        </div>
        <div class="yg-card relative p-6 pt-5">
          <div class="text-2xl font-bold text-amber-500">{{ counts.writeWrong }}</div>
          <div class="mt-1 mb-2 font-semibold text-gray-700">✍️ {{ t("audit.writeBook") }}</div>
          <div class="flex items-center gap-2">
            <MistakeBookButton
              :feature="feature"
              mode="audit_write"
              :label="t('audit.writeBook')"
              :count="counts.writeWrong"
            />
            <button class="yg-pill text-xs" @click="askResetBook('audit_write')">
              ↺ {{ t("scope.resetMistake") }}
            </button>
          </div>
        </div>
      </div>
      <div class="flex justify-center gap-3 mt-4">
        <button class="yg-pill text-sm" @click="askResetLedger">↺ {{ t("audit.resetLedger") }}</button>
      </div>
    </main>

    <!-- 第二屏：选范围 全部数据库 / 自选模块 / 自选场景（与学习模式一致） -->
    <main v-else-if="view === 'scope'" class="flex-1 p-6 max-w-2xl mx-auto w-full">
      <p class="text-center text-gray-500 mb-1">{{ t("learning.pickScope") }}</p>
      <p class="text-center text-sm text-gray-400 mb-5">{{ scopeBlockLabel }}</p>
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

      <!-- 已审查块内子范围：全部已审查 / 发音错题本 / 书写错题本（后两者逐词重审，判对移本） -->
      <div v-if="status === 'reviewed'" class="mb-5">
        <p class="text-center text-sm text-gray-400 mb-2">{{ t("audit.pickSubScope") }}</p>
        <div class="grid grid-cols-3 gap-3">
          <button
            class="px-3 py-2.5 rounded-lg border w-full text-center font-semibold yg-press"
            :class="bookFilter === 'all' ? 'bg-emerald-600 text-white border-emerald-600' : 'bg-white'"
            @click="bookFilter = 'all'"
          >
            ✅ {{ t("audit.reviewedAll") }}
            <span class="block text-xs font-normal opacity-80">{{ scopeCounts.reviewed }}</span>
          </button>
          <button
            class="px-3 py-2.5 rounded-lg border w-full text-center font-semibold yg-press"
            :class="bookFilter === 'voice' ? 'bg-rose-500 text-white border-rose-500' : 'bg-white'"
            @click="bookFilter = 'voice'"
          >
            🗣️ {{ t("audit.voiceBook") }}
            <span class="block text-xs font-normal opacity-80">{{ scopeCounts.voiceWrong }}</span>
          </button>
          <button
            class="px-3 py-2.5 rounded-lg border w-full text-center font-semibold yg-press"
            :class="bookFilter === 'write' ? 'bg-amber-500 text-white border-amber-500' : 'bg-white'"
            @click="bookFilter = 'write'"
          >
            ✍️ {{ t("audit.writeBook") }}
            <span class="block text-xs font-normal opacity-80">{{ scopeCounts.writeWrong }}</span>
          </button>
        </div>
      </div>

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
          {{ t("audit.title") }} →
        </button>
      </div>
    </main>

    <!-- 第三屏：逐词审查（正常显示单词卡 + 底部两组胶囊） -->
    <main v-else class="flex-1 p-3 sm:p-4 mx-auto w-full flex flex-col overflow-y-auto" :class="feature === 'verb' ? 'max-w-5xl' : 'max-w-4xl'">
      <p v-if="loading" class="text-gray-500 text-center">{{ t("common.loading") }}</p>
      <div v-else-if="questions.length === 0" class="text-center py-10">
        <p class="text-gray-400 mb-4">{{ t("learning.emptyInBlock") }}</p>
        <button class="yg-pill" @click="changeRange">↺ {{ t("learning.changeRange") }}</button>
      </div>

      <template v-else-if="question && item">
        <ContentCard :item="item" :quiz-type="quizType" :show-all="true" :two-col="feature === 'verb'" />
        <p class="text-center text-gray-400 text-sm mt-2">{{ t("audit.hint") }}</p>

        <!-- 两组胶囊：发音 正确/错误、书写 正确/错误；点任意一个即记已审查并跳下一题 -->
        <div class="grid grid-cols-1 sm:grid-cols-2 gap-3 mt-3">
          <div class="yg-card p-3">
            <div class="text-[11px] font-bold uppercase tracking-wide text-gray-400 mb-2">
              🗣️ {{ t("audit.voiceGroup") }}
            </div>
            <div class="flex gap-2">
              <button
                class="flex-1 px-3 py-3 rounded-xl border-2 font-bold yg-press"
                :class="pillCls('voice', true)"
                @click="judge('voice', true)"
              >
                ✓ {{ t("audit.voiceOk") }}
              </button>
              <button
                class="flex-1 px-3 py-3 rounded-xl border-2 font-bold yg-press"
                :class="pillCls('voice', false)"
                @click="judge('voice', false)"
              >
                ✗ {{ t("audit.voiceBad") }}
              </button>
            </div>
          </div>
          <div class="yg-card p-3">
            <div class="text-[11px] font-bold uppercase tracking-wide text-gray-400 mb-2">
              ✍️ {{ t("audit.writeGroup") }}
            </div>
            <div class="flex gap-2">
              <button
                class="flex-1 px-3 py-3 rounded-xl border-2 font-bold yg-press"
                :class="pillCls('write', true)"
                @click="judge('write', true)"
              >
                ✓ {{ t("audit.writeOk") }}
              </button>
              <button
                class="flex-1 px-3 py-3 rounded-xl border-2 font-bold yg-press"
                :class="pillCls('write', false)"
                @click="judge('write', false)"
              >
                ✗ {{ t("audit.writeBad") }}
              </button>
            </div>
          </div>
        </div>

        <!-- 最底部：上一题 / 下一题（回看已判卡并支持重判）；末题显示「重来」 -->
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
            class="w-56 py-3.5 rounded-xl bg-blue-600 text-white font-semibold text-lg yg-press"
            @click="next"
          >
            {{ t("common.next") }} →
          </button>
        </div>
      </template>
    </main>
  </div>
</template>
