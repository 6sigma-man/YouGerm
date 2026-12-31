<script setup lang="ts">
// SRS 间隔复习（阶段33）：到期错题重练。不计时、不计分、不进排行榜;
// 每题作答实时上报 srs_on_answer(答错重置明天/答对推进间隔/过 15 天档毕业)。
import { ref, computed, watch, onMounted, onUnmounted } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import ContentCard from "../components/ContentCard.vue";
import GenderOptions from "../components/GenderOptions.vue";
import PluralOptions from "../components/PluralOptions.vue";
import MeaningOptions from "../components/MeaningOptions.vue";
import type { Feature, Question, QuizOption } from "../types";
import type { Gender } from "../stores/testStore";
import { useUserStore } from "../stores/userStore";
import { useFeatureStore } from "../stores/featureStore";
import { soundOn, toggleSound } from "../utils/soundPref";
import { speakGermanFile, audioKeyOf } from "../utils/tts";
import { playCorrect, playWrong, playNext } from "../utils/voiceSfx";
import { useHotkeys, type HotkeyMap } from "../utils/hotkeys";
import { dialog, message } from "../utils/notify";
import { errText } from "../utils/errors";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const userStore = useUserStore();
const featureStore = useFeatureStore();

const feature = computed(() => String(route.params.feature ?? "gender"));
const questions = ref<Question[]>([]);
const idx = ref(0);
// 逐题作答记录(correct),用于小结;revealedByIndex 控制当题揭示
const results = ref<boolean[]>([]);
const loading = ref(true);
const finished = ref(false);

const question = computed<Question | undefined>(() => questions.value[idx.value]);
// 答题主体渲染时 question 必存在(v-else 分支已保证进度合法)
const item = computed(() => question.value!.item);
// 题型以功能元数据为准：不能再用「item.gender 存在→冠词题」推断，
// 因为复数识别与阴阳识别同源 words 表，item 同样带 gender。
const quizType = computed(() => featureStore.meta(feature.value as Feature).quizType);
const revealed = computed(() => results.value[idx.value] !== undefined);
const correctCount = computed(() => results.value.filter(Boolean).length);

// 自动发音（进题 0.8s 后只读德语单词；受全局声音开关控制,与学习/测试同参数）
let speakTimer = 0;
let advanceTimer = 0;
function clearAdvance() {
  window.clearTimeout(advanceTimer);
  advanceTimer = 0;
}
function speakCurrentWord() {
  if (!soundOn.value) return;
  const it = item.value;
  if (it.germanWord) speakGermanFile(it.germanWord, audioKeyOf(it.feature, it.id));
}
function scheduleSpeak() {
  window.clearTimeout(speakTimer);
  if (loading.value || finished.value || !question.value?.item.germanWord) return;
  speakTimer = window.setTimeout(() => {
    if (loading.value || finished.value) return;
    speakCurrentWord();
  }, 800);
}
watch(idx, () => scheduleSpeak());

let loadSeq = 0;
async function load() {
  const seq = ++loadSeq;
  clearAdvance();
  window.clearTimeout(speakTimer);
  loading.value = true;
  finished.value = false;
  idx.value = 0;
  results.value = [];
  try {
    const list = await invoke<Question[]>("fetch_srs_words", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
    });
    if (seq !== loadSeq) return; // 重置/重来连点时旧结果不得覆盖（审计修复·前端竞态）
    questions.value = list;
    results.value = new Array(questions.value.length).fill(undefined);
  } finally {
    if (seq === loadSeq) {
      loading.value = false;
      if (questions.value.length) scheduleSpeak();
    }
  }
}

onMounted(load);

onUnmounted(() => {
  window.clearTimeout(speakTimer);
  clearAdvance();
});

// 复习一键重置：清空当前功能全部 SRS 复习计划，待复习到期数归零；保留毕业记录与测试历史。
function askResetReview() {
  dialog.warning({
    title: t("review.resetTitle"),
    content: t("review.resetConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("reset_srs_progress", { feature: feature.value, userId: userStore.userId ?? 0 });
        await load();
        message.success(t("review.resetDone"));
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}

function record(correct: boolean, wrongText: string) {
  if (revealed.value || !question.value) return;
  results.value[idx.value] = correct;
  correct ? playCorrect() : playWrong();
  // 实时上报 SRS（fire-and-forget；失败不打扰用户,不阻塞答题）
  invoke("srs_on_answer", {
    feature: feature.value,
    userId: userStore.userId ?? 0,
    wordId: question.value.item.id,
    correct,
  }).catch(() => {});
  // 复习答错 → 并入学习模块错题本（listen_progress mode=learn，与学习页同一台账）；
  // 答对不写该台账，避免误清学习页遗留的错标记/误标已练。
  if (!correct) {
    invoke("record_mode_answer", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
      wordId: question.value.item.id,
      mode: "learn",
      wrongText,
    }).catch(() => {});
  }
  // 短暂揭示正确卡后自动前进（重开/手动切题/卸载时取消旧回调）
  const at = idx.value;
  clearAdvance();
  advanceTimer = window.setTimeout(() => {
    advanceTimer = 0;
    if (finished.value || loading.value || idx.value !== at) return;
    if (idx.value < questions.value.length - 1) {
      playNext();
      idx.value += 1;
    } else {
      finished.value = true;
    }
  }, 1600);
}

function chooseGender(gender: Gender) {
  record(gender === (item.value.gender ?? ""), gender);
}

function chooseOption(opt: QuizOption) {
  record(opt.correct, opt.textZh);
}

// 回顾式前进/后退（复用 revealed 态,已答卡直接展示答案）
function goPrev() {
  if (idx.value <= 0) return;
  clearAdvance();
  playNext();
  idx.value -= 1;
}
function goNext() {
  if (idx.value >= questions.value.length - 1) return;
  clearAdvance();
  playNext();
  idx.value += 1;
}

function restart() {
  // 重拉一次到期词（本轮刚答对的已推进档期,自然过滤）
  load();
}

function backHome() {
  router.push({ name: "workspace", params: { feature: feature.value } });
}

// ---- 快捷键（与学习/测试页复用 useHotkeys）：1/2/3 作答、空格发音、←/→ 回看、Esc 返回 ----
const HOTKEY_GENDERS: Gender[] = ["der", "die", "das"];
useHotkeys((): HotkeyMap => {
  // 加载/小结/无题阶段不劫持按键
  if (loading.value || finished.value || !question.value) return {};
  const q = question.value;
  const map: HotkeyMap = { " ": () => speakCurrentWord(), Escape: () => backHome() };
  if (!revealed.value) {
    // 未作答：数字键选选项（冠词题固定 der/die/das，复数/含义题取第 i 个选项）
    for (let i = 0; i < 3; i++) {
      map[String(i + 1)] = () => {
        if (quizType.value === "article") chooseGender(HOTKEY_GENDERS[i]);
        else if (q.options[i]) chooseOption(q.options[i]);
      };
    }
  } else {
    // 已作答（揭示~自动前进窗口）：←/→ 回看前后题
    map.ArrowRight = () => goNext();
    map.ArrowLeft = () => goPrev();
  }
  return map;
});
</script>

<template>
  <div class="min-h-full flex flex-col bg-slate-100">
    <!-- 顶部：返回 + 标题 + 声音开关 -->
    <header class="flex items-center justify-between px-4 sm:px-6 py-3 bg-white shadow-sm">
      <button class="yg-pill" @click="backHome">← {{ t("common.back") }}</button>
      <h2 class="font-bold text-lg text-slate-800">🔁 {{ t("review.title") }}</h2>
      <div class="flex items-center gap-2">
        <button class="yg-pill text-sm" @click="askResetReview">↺ {{ t("review.reset") }}</button>
        <button class="yg-pill" :class="soundOn ? '' : 'opacity-50'" :title="t('tts.auto')" @click="toggleSound">
          {{ soundOn ? "🔊" : "🔇" }} {{ t("tts.auto") }}
        </button>
      </div>
    </header>

    <!-- 加载骨架 -->
    <div v-if="loading" class="flex-1 grid place-items-center">
      <p class="text-gray-500">{{ t("test.loading") }}</p>
    </div>

    <!-- 今日无到期词 -->
    <main v-else-if="!questions.length" class="flex-1 flex flex-col items-center justify-center p-6 text-center">
      <div class="text-6xl mb-4">🌤️</div>
      <p class="text-xl font-bold text-slate-800 mb-1">{{ t("review.emptyTitle") }}</p>
      <p class="text-gray-500 mb-6">{{ t("review.emptyHint") }}</p>
      <button class="px-8 py-3 rounded-xl bg-blue-600 text-white font-semibold yg-press" @click="backHome">
        ⌂ {{ t("common.backHome") }}
      </button>
    </main>

    <!-- 复习完成小结 -->
    <main v-else-if="finished" class="flex-1 flex flex-col items-center justify-center p-6 text-center">
      <div class="text-6xl mb-4">🎉</div>
      <p class="text-2xl font-bold text-slate-800 mb-2">{{ t("review.doneTitle") }}</p>
      <p class="text-lg text-gray-600 mb-6">
        {{ t("review.doneSummary", { correct: correctCount, total: questions.length }) }}
      </p>
      <div class="flex gap-3">
        <button class="px-6 py-3 rounded-xl border bg-white font-semibold yg-press" @click="backHome">
          ⌂ {{ t("common.backHome") }}
        </button>
        <button class="px-6 py-3 rounded-xl bg-blue-600 text-white font-semibold yg-press" @click="restart">
          🔁 {{ t("review.again") }}
        </button>
      </div>
    </main>

    <!-- 答题主体（复用测试页组件与节奏） -->
    <main v-else class="flex-1 p-3 sm:p-4 max-w-4xl mx-auto w-full flex flex-col justify-center overflow-y-auto">
      <!-- 进度条 -->
      <div class="h-1 bg-gray-200 rounded mb-4">
        <div class="h-1 bg-cyan-500 transition-all rounded" :style="{ width: ((idx + 1) / questions.length) * 100 + '%' }"></div>
      </div>

      <ContentCard :item="item" :quiz-type="quizType" :revealed="revealed" />

      <GenderOptions
        v-if="quizType === 'article' && question"
        :selected="null"
        :correct="item.gender as Gender"
        :revealed="revealed"
        @choose="chooseGender"
      />
      <PluralOptions
        v-else-if="quizType === 'plural' && question"
        :options="question.options"
        :selected="null"
        :revealed="revealed"
        @choose="chooseOption"
      />
      <MeaningOptions
        v-else-if="question"
        :options="question.options"
        :selected="null"
        :revealed="revealed"
        @choose="chooseOption"
      />

      <!-- 回看导航 -->
      <div class="flex justify-center items-center gap-4 mt-4">
        <button
          class="px-6 py-2.5 rounded-xl border bg-white font-semibold yg-press disabled:opacity-40"
          :disabled="idx === 0"
          @click="goPrev"
        >
          ← {{ t("common.prev") }}
        </button>
        <span class="text-sm text-gray-500 tabular-nums">{{ idx + 1 }} / {{ questions.length }}</span>
        <button
          class="px-6 py-2.5 rounded-xl border bg-white font-semibold yg-press disabled:opacity-40"
          :disabled="idx >= questions.length - 1"
          @click="goNext"
        >
          {{ t("common.next") }} →
        </button>
      </div>
    </main>
  </div>
</template>
