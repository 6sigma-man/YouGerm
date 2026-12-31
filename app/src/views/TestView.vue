<script setup lang="ts">
import { computed, onMounted, onUnmounted, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { dialog, message } from "../utils/notify";
import { errText } from "../utils/errors";
import { useTestStore, type Gender } from "../stores/testStore";
import { useUserStore } from "../stores/userStore";
import { useFeatureStore } from "../stores/featureStore";
import type { QuizOption } from "../types";
import { soundOn, toggleSound } from "../utils/soundPref";
import { playCorrect, playWrong, playNext } from "../utils/voiceSfx";
import { speakGermanFile, audioKeyOf, shouldWarnNoVoice } from "../utils/tts";
import { useHotkeys, type HotkeyMap } from "../utils/hotkeys";
import ContentCard from "../components/ContentCard.vue";
import GenderOptions from "../components/GenderOptions.vue";
import PluralOptions from "../components/PluralOptions.vue";
import MeaningOptions from "../components/MeaningOptions.vue";
import Timer from "../components/Timer.vue";

const { t } = useI18n();
const router = useRouter();
const store = useTestStore();
const userStore = useUserStore();
const featureStore = useFeatureStore();

const feature = computed(() => featureStore.currentFeature);
const quizType = computed(() => featureStore.meta(store.feature).quizType);
const question = computed(() => store.questions[store.current]);
const item = computed(() => question.value?.item);

// 当前题已答内容（answer.chosenText）：冠词题→冠词串；含义题→所选下标由 answers 记录
const selectedGender = computed<Gender | null>(() => {
  if (quizType.value !== "article") return null;
  const a = store.answers[store.current];
  return a ? (a.chosenText as Gender) : null;
});
const selectedIndex = computed<number | null>(() => {
  if (quizType.value === "article" || !question.value) return null;
  const a = store.answers[store.current];
  if (!a) return null;
  const i = question.value.options.findIndex((o) => o.textZh === a.chosenText);
  return i >= 0 ? i : 0;
});
const revealed = computed(() => store.answers[store.current] !== null);
// 空串 gender 也兜底（后端已禁 gender 跨表，此为纵深防御，防无正确答案必判错）
const correctGender = computed<Gender>(() => ((item.value?.gender || null) as Gender | null) ?? "der");

onMounted(() => {
  // 残留上一功能的未完成测试不得续考（feature 不一致直接回组卷页，审计修复·前端）
  if (store.questions.length === 0 || store.feature !== feature.value) {
    router.replace({ name: "test-config", params: { feature: feature.value } });
  }
});

// 自动发音（阶段32）：进入/切换题目后延迟 0.8s 朗读德语单词（只读单词，不透含义）
let speakTimer: number | null = null;
let advanceTimer: number | null = null;
function clearAdvance() {
  if (advanceTimer !== null) window.clearTimeout(advanceTimer);
  advanceTimer = null;
}
function scheduleSpeak() {
  if (speakTimer !== null) window.clearTimeout(speakTimer);
  if (!question.value?.item.germanWord) return;
  speakTimer = window.setTimeout(() => {
    speakTimer = null;
    if (!question.value?.item.germanWord) return;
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
watch(() => store.current, () => scheduleSpeak(), { immediate: true });
onUnmounted(() => {
  if (speakTimer !== null) window.clearTimeout(speakTimer);
  clearAdvance();
});

function advance() {
  if (store.current >= store.total - 1) return;
  const at = store.current;
  clearAdvance();
  advanceTimer = window.setTimeout(() => {
    advanceTimer = null;
    if (store.current !== at) return; // 手动切题/离开后旧回调不再跳题
    playNext();
    store.next();
  }, 200);
}

function onChooseGender(g: Gender) {
  if (revealed.value) return;
  const ok = store.chooseArticle(store.current, g);
  ok ? playCorrect() : playWrong(); // 答对海豚/答错青蛙（阶段32）
  advance();
}

function onChooseOption(opt: QuizOption, _i: number) {
  if (revealed.value) return;
  const ok = store.chooseOption(store.current, opt);
  ok ? playCorrect() : playWrong();
  advance();
}

// 手动回看/前进：同样有小鸭音（发音由 current 监听触发）
function navPrev() { clearAdvance(); playNext(); store.prev(); }
function navNext() { clearAdvance(); playNext(); store.next(); }

// ---- 快捷键（阶段38）：1/2/3 选项、←/→ 切题、空格发音、Enter 下一题 ----
const HOTKEY_GENDERS: Gender[] = ["der", "die", "das"];
useHotkeys((): HotkeyMap => {
  const q = question.value;
  if (!q) return {};
  const map: HotkeyMap = {
    " ": () => speakCurrentWord(),
    ArrowLeft: () => navPrev(),
    ArrowRight: () => navNext(),
  };
  for (let i = 0; i < 3; i++) {
    map[String(i + 1)] = () => {
      if (quizType.value === "article") onChooseGender(HOTKEY_GENDERS[i]);
      else if (q.options[i]) onChooseOption(q.options[i], i);
    };
  }
  // 已作答且非末题：回车直接下一题
  if (revealed.value && store.current < store.total - 1) map.Enter = () => navNext();
  return map;
});

function finish() {
  dialog.warning({
    title: t("test.finish"),
    content: t("test.finishConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await store.submit(userStore.userId ?? 0, store.total);
        router.replace({ name: "test-result", params: { feature: feature.value } });
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}
</script>

<template>
  <div v-if="question && item" class="min-h-full flex flex-col">
    <header class="flex items-center justify-between px-6 py-3 bg-white shadow-sm">
      <!-- 正计时到毫秒；点击「结束测试」并确认后 store.finishedAt 置位，计时冻结 -->
      <Timer :start-at="store.startedAt" :stop-at="store.finishedAt" />
      <div class="text-sm text-gray-600">
        {{ t("test.progress", { cur: store.current + 1, total: store.total }) }}
      </div>
      <div class="flex items-center gap-2.5">
        <!-- 声音总开关（动物音效+自动发音） -->
        <button class="yg-pill" :class="soundOn ? '' : 'opacity-50'" :title="t('tts.auto')" @click="toggleSound">
          {{ soundOn ? "🔊" : "🔇" }} {{ t("tts.auto") }}
        </button>
        <!-- 答题中退出入口放顶部（底部留给上一题/下一题，避免重叠） -->
        <button class="yg-pill" @click="router.push({ name: 'workspace', params: { feature } })">
          ⌂ {{ t("common.backHome") }}
        </button>
        <button class="yg-pill yg-pill--danger yg-press" @click="finish">{{ t("test.finish") }}</button>
      </div>
    </header>

    <!-- 进度条 -->
    <div class="h-1 bg-gray-200">
      <div
        class="h-1 bg-blue-600 transition-all"
        :style="{ width: ((store.current + 1) / store.total) * 100 + '%' }"
      ></div>
    </div>

    <main class="flex-1 p-3 sm:p-4 max-w-4xl mx-auto w-full flex flex-col justify-center overflow-y-auto">
      <ContentCard :item="item" :quiz-type="quizType" :revealed="revealed" />

      <GenderOptions
        v-if="quizType === 'article'"
        :selected="selectedGender"
        :correct="correctGender"
        :revealed="revealed"
        @choose="onChooseGender"
      />
      <PluralOptions
        v-else-if="quizType === 'plural'"
        :options="question.options"
        :selected="selectedIndex"
        :revealed="revealed"
        @choose="onChooseOption"
      />
      <MeaningOptions
        v-else
        :options="question.options"
        :selected="selectedIndex"
        :revealed="revealed"
        @choose="onChooseOption"
      />

      <!-- 上一题/下一题：居中紧凑按钮，紧跟答题区（答对错后会自动跳下一题，此处供回看） -->
      <div class="flex justify-center items-center gap-4 mt-4">
        <button
          class="px-6 py-2.5 rounded-xl border bg-white font-semibold yg-press disabled:opacity-40"
          :disabled="store.current === 0"
          @click="navPrev"
        >
          ← {{ t("common.prev") }}
        </button>
        <button
          class="w-56 py-3 rounded-xl bg-blue-600 text-white font-semibold text-lg yg-press disabled:opacity-40"
          :disabled="store.current >= store.total - 1"
          @click="navNext"
        >
          {{ t("common.next") }} →
        </button>
      </div>
    </main>
  </div>
</template>
