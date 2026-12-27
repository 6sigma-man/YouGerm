<script setup lang="ts">
import { ref, computed, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { useTestStore } from "../stores/testStore";
import { useFeatureStore } from "../stores/featureStore";
import FxStage from "../components/FxStage.vue";
import GenderGuideButton from "../components/GenderGuideButton.vue";
import { formatDuration, formatSeconds } from "../utils/time";
import { testFxSequence, type FxId } from "../utils/fx/tiers";
import { shouldPlayFx } from "../utils/fx/fxPref";

const { t } = useI18n();
const router = useRouter();
const store = useTestStore();
const featureStore = useFeatureStore();

// 结果页必须跟「这次测的是哪个功能」对齐（store.feature），不能用全局 currentFeature：
// 否则在 A 功能测完后直接访问 B 功能的 /test/result，题型与逐题答案文案会错位渲染。
const feature = computed(() => store.feature);
const quizType = computed(() => featureStore.meta(store.feature).quizType);
const showAll = ref(false);
const showMistakes = ref(false);

// 冠词题答案按词性配色（der 红 / die 蓝 / das 绿），含义题用默认色
const genderColor: Record<string, string> = {
  der: "#e5484d",
  die: "#3b82f6",
  das: "#22a06b",
};
function answerStyle(txt: string) {
  return quizType.value === "article" && genderColor[txt] ? { color: genderColor[txt] } : {};
}

const result = computed(() => store.result);
const rows = computed(() => store.allRows);

// ---- 结算特效（阶段45）：测试结束**先放 10 秒跑车**，再按正确率放第二段 10 秒，两段都让位后才露结果页 ----
// 正确率档位（用户 2026-10-28 裁定）：100% = 美年华、95–99% = 私人飞机、<95% = 邮轮。
// 取四舍五入后的百分数（与结果页显示的 acc 同口径），避免“显示 95% 却落到 94 档”的错位。
const mistakeCount = computed(() => (result.value ? Math.max(0, result.value.questionCount - result.value.correctCount) : 0));
const accPct = computed(() => (result.value ? Math.round(result.value.accuracy * 100) : 0));
/** 本次测试的特效序列：[跑车, 正确率档] */
const fxSeq = computed<FxId[]>(() => (result.value ? testFxSequence(accPct.value) : []));
const fxIndex = ref(0);
const curFx = computed<FxId | undefined>(() => fxSeq.value[fxIndex.value]);
/** 数据行只在第二段（正确率特效）给：第一段是“冲刺开场”，不剧透分数 */
const fxLine = computed(() =>
  fxIndex.value > 0 && result.value ? t("fx.testLine", { acc: accPct.value, mistakes: mistakeCount.value }) : "",
);
/** 同一次测试只放一次：router.back 重回结果页不该再来 20 秒 */
const FX_RUN_KEY = "yougerm.fxPlayed";
const fxRunKey = `${store.feature}:${store.startedAt}`;
const playFx = shouldPlayFx() && !!store.result && sessionStorage.getItem(FX_RUN_KEY) !== fxRunKey;
if (playFx) sessionStorage.setItem(FX_RUN_KEY, fxRunKey);
/** 特效让位给结果页的时机（关闭特效 / 已放过时直接呈结果，不经舞台） */
const showResult = ref(!playFx);
/** 两段之间先卸载舞台 300ms 再挂第二段：粒子引擎与音频总线全部重建，上一段的尾音/残粒子不会渗进来 */
const stageOn = ref(playFx);

function onFxDone(): void {
  if (fxIndex.value + 1 < fxSeq.value.length) {
    stageOn.value = false;
    fxIndex.value += 1;
    window.setTimeout(() => (stageOn.value = true), 300);
    return;
  }
  showResult.value = true;
}

/** 最终完成时间：用后端已入库的 durationMs（跨刷新也存在），无则回退整秒 */
const finalTimeText = computed(() => {
  const ms = result.value?.durationMs ?? 0;
  return ms > 0 ? formatDuration(ms, true) : formatSeconds(result.value?.durationSeconds ?? 0);
});

/** 该题耗时文本（阶段33 逐题回顾）；旧数据/未答无值显 - */
function qTimeText(ms?: number): string {
  return ms && ms > 0 ? `${(ms / 1000).toFixed(1)}s` : "-";
}

onMounted(() => {
  if (!store.result) router.replace({ name: "test-config", params: { feature: feature.value } });
});

function again() {
  store.reset();
  router.replace({ name: "test-config", params: { feature: feature.value } });
}
</script>

<template>
  <!-- 特效舞台：满屏 overlay，两段都播完才渲染结果（粒子 + 长列表不同时吃帧）；:key 让每段重新挂载 -->
  <FxStage v-if="curFx && !showResult && stageOn" :key="curFx" :fx="curFx" :line="fxLine" @done="onFxDone" />

  <div v-if="result && showResult" class="p-6 max-w-2xl mx-auto">
    <div class="flex items-center justify-between mb-4">
      <h1 class="text-xl font-bold">{{ t("result.title") }}</h1>
      <button class="yg-pill" @click="router.push({ name: 'workspace', params: { feature } })">
        ← {{ t("common.back") }}
      </button>
    </div>

    <div class="yg-card p-6 grid grid-cols-2 gap-4 text-center mb-6">
      <div>
        <div class="text-3xl font-bold text-blue-600">
          {{ Math.round(result.accuracy * 100) }}%
        </div>
        <div class="text-sm text-gray-500">{{ t("test.accuracy") }}</div>
      </div>
      <div>
        <div class="text-2xl font-bold tabular-nums">{{ finalTimeText }}</div>
        <div class="text-sm text-gray-500">{{ t("test.duration") }}</div>
      </div>
      <div class="text-sm text-gray-600">
        {{ t("test.qCount") }}: {{ result.questionCount }}
      </div>
      <div class="text-sm text-gray-600">
        {{ t("test.correct") }}: {{ result.correctCount }}
      </div>
    </div>

    <div class="flex gap-3 mb-6">
      <button class="px-4 py-2 rounded-lg bg-violet-500 text-white yg-press" @click="showMistakes = !showMistakes">
        {{ t("result.viewMistakes") }} ({{ mistakeCount }})
      </button>
      <button class="px-4 py-2 rounded-lg bg-indigo-500 text-white yg-press" @click="showAll = !showAll">
        {{ t("result.viewAll") }}
      </button>
    </div>

    <div v-if="showAll || showMistakes" class="yg-card p-4 mb-6 flex flex-col gap-2 max-h-96 overflow-auto">
      <template v-for="r in rows" :key="r.item.id">
        <div v-if="!showMistakes || !r.correct" class="border-b pb-2 text-sm">
          <div class="flex justify-between">
            <span class="font-semibold">{{ r.item.germanWord }}</span>
            <GenderGuideButton compact />
            <span class="text-gray-400 text-xs tabular-nums">⏱ {{ qTimeText(r.answer?.ms) }}</span>
            <span :class="r.correct ? 'text-emerald-600' : 'text-red-600'">
              {{ r.correct ? "✓" : "✗" }}
            </span>
          </div>
          <!-- 正确答案 + 曾选错答（未答则提示未作答） -->
          <div class="flex flex-wrap gap-2 mt-1">
            <span class="yg-chip yg-chip--ok">
              <b class="yg-chip-mark">✓</b>
              <span class="text-gray-500">{{ t("mistake.correctAnswer") }}</span>
              <b :style="answerStyle(r.correctText)">{{ r.correctText }}</b>
            </span>
            <span v-if="r.answered && !r.correct" class="yg-chip yg-chip--bad">
              <b class="yg-chip-mark">✗</b>
              <span class="text-gray-500">{{ t("mistake.yourAnswer") }}</span>
              <b :style="answerStyle(r.answer?.chosenText ?? '')">{{ r.answer?.chosenText }}</b>
            </span>
            <span v-else-if="!r.answered" class="text-gray-400 self-center">{{ t("result.unanswered") }}</span>
          </div>
          <div class="text-gray-500">{{ r.item.meaningZh }} · {{ r.item.phonetic }}</div>
          <div
            v-if="r.item.example?.de || r.item.example?.zh"
            class="text-xs text-gray-400 mt-0.5 border-l-2 border-amber-200 pl-2"
          >
            <span class="text-amber-600">{{ t("word.example") }}:</span>
            <span v-if="r.item.example?.de">{{ r.item.example.de }}</span>
            <span v-if="r.item.example?.zh" class="text-gray-400"> {{ r.item.example.zh }}</span>
          </div>
        </div>
      </template>
      <p v-if="showMistakes && mistakeCount === 0" class="text-gray-400">{{ t("common.empty") }}</p>
    </div>

    <div class="flex gap-3">
      <button class="flex-1 px-4 py-3 rounded-lg bg-emerald-600 text-white font-semibold yg-press" @click="again">
        {{ t("result.again") }}
      </button>
      <button
        class="flex-1 px-4 py-3 rounded-lg border bg-white yg-press"
        @click="router.replace({ name: 'workspace', params: { feature } })"
      >
        {{ t("result.backHome") }}
      </button>
    </div>
  </div>
</template>
