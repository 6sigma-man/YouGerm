<script setup lang="ts">
// 卡牌对战（阶段33 批次7）：10 关制闯关,答对=出牌攻击、答错=被反击掉血。
// 怪兽 HP = 本关题数-2（普通关 3~5、BOSS 关 8,给容错）;玩家 HP 3,归零或题尽未杀 = 战败。
// 每题实时 SRS;答错入错题本;胜利存档 battle_progress（win 累计计入鲸鱼成长）。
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
import { useGrowthStore } from "../stores/growthStore";
import { soundOn } from "../utils/soundPref";
import { speakGermanFile, audioKeyOf } from "../utils/tts";
import { playCorrect, playWrong, playNext } from "../utils/voiceSfx";
import { useHotkeys, type HotkeyMap } from "../utils/hotkeys";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const userStore = useUserStore();
const featureStore = useFeatureStore();
const growth = useGrowthStore();

const feature = computed(() => String(route.params.feature ?? "gender"));
const uid = computed(() => userStore.userId ?? 0);

type Phase = "select" | "fight" | "result";
const phase = ref<Phase>("select");
const won = ref(false);

// 进度：已通关最高关卡（0=还没赢过）;可挑战 = maxCleared+1
const maxCleared = ref(0);
const loading = ref(false);

async function loadProgress() {
  try {
    maxCleared.value = (await invoke<number | null>("get_battle_progress", {
      feature: feature.value,
      userId: uid.value,
    })) ?? 0;
  } catch {
    maxCleared.value = 0;
  }
}

// 战斗状态
const questions = ref<Question[]>([]);
const idx = ref(0);
const results = ref<boolean[]>([]);
const monsterHp = ref(0);
const playerHp = ref(3);
const level = ref(1);
const hits = ref(0); // 受击计数：key 重放怪兽抖动动画
const isBoss = computed(() => level.value === 5 || level.value === 10);

const question = computed<Question | undefined>(() => questions.value[idx.value]);
const item = computed(() => question.value!.item);
// 题型以功能元数据为准：复数识别与阴阳识别同源 words 表，item 同样带 gender，
// 不能再用「有 gender → 冠词题」推断。
const quizType = computed(() => featureStore.meta(feature.value as Feature).quizType);
const revealed = computed(() => results.value[idx.value] !== undefined);
const wrongs = computed(() => results.value.filter((x) => x === false).length);

async function start(lvl: number) {
  if (lvl > maxCleared.value + 1 || lvl > 10) return;
  clearAdvance();
  window.clearTimeout(speakTimer);
  loading.value = true;
  try {
    questions.value = await invoke<Question[]>("fetch_battle_words", {
      feature: feature.value,
      level: lvl,
    });
    level.value = lvl;
    idx.value = 0;
    results.value = [];
    hits.value = 0;
    // 怪兽 HP=题数-2（下限 3）：全对有奖励感,留 2 题容错
    monsterHp.value = Math.max(questions.value.length - 2, 3);
    playerHp.value = 3;
    phase.value = "fight";
    scheduleSpeak();
  } finally {
    loading.value = false;
  }
}

// 自动发音（进题 0.8s 后读词,与复习/测试同参数）
let speakTimer = 0;
let advanceTimer = 0;
function clearAdvance() {
  window.clearTimeout(advanceTimer);
  advanceTimer = 0;
}
function scheduleSpeak() {
  window.clearTimeout(speakTimer);
  if (phase.value !== "fight" || loading.value || !question.value?.item.germanWord) return;
  speakTimer = window.setTimeout(() => {
    if (phase.value !== "fight" || !soundOn.value) return;
    const qi = question.value?.item;
    if (qi?.germanWord) speakGermanFile(qi.germanWord, audioKeyOf(qi.feature, qi.id));
  }, 800);
}
watch(idx, () => scheduleSpeak());
onMounted(loadProgress);
onUnmounted(() => {
  window.clearTimeout(speakTimer);
  clearAdvance();
});

function finish(victory: boolean) {
  won.value = victory;
  phase.value = "result";
  if (victory) {
    playCorrect();
    invoke("save_battle_progress", {
      feature: feature.value,
      userId: uid.value,
      level: level.value,
      win: true,
    })
      .then(loadProgress)
      .catch(() => {});
    // 胜场计入鲸鱼成长：后台刷新档案（进化庆祝留给首页弹窗）
    growth.load(uid.value);
  } else {
    playWrong();
  }
}

function record(correct: boolean, wrongText: string) {
  if (revealed.value || !question.value) return;
  results.value[idx.value] = correct;
  const wordId = question.value.item.id;
  if (correct) {
    playCorrect();
    hits.value += 1;
    monsterHp.value -= 1;
  } else {
    playWrong();
    playerHp.value -= 1;
  }
  // 实时 SRS（与复习/听力同口径）
  invoke("srs_on_answer", { feature: feature.value, userId: uid.value, wordId, correct }).catch(() => {});
  // 答错并入学习模块错题本（listen_progress mode=learn，与复习页一致；文件头注释声明“答错入错题本”此前未落地）
  if (!correct) {
    invoke("record_mode_answer", {
      feature: feature.value,
      userId: uid.value,
      wordId,
      mode: "learn",
      wrongText,
    }).catch(() => {});
  }

  const at = idx.value;
  clearAdvance();
  advanceTimer = window.setTimeout(() => {
    advanceTimer = 0;
    // 退出关卡/重开后旧回调不得误结算或推进新关卡
    if (phase.value !== "fight" || idx.value !== at) return;
    if (monsterHp.value <= 0) return finish(true);
    if (playerHp.value <= 0) return finish(false);
    if (idx.value >= questions.value.length - 1) {
      // 题尽怪兽未倒：挑战失败,可重打
      return finish(false);
    }
    playNext();
    idx.value += 1;
  }, correct ? 1000 : 1400);
}

function chooseGender(gender: Gender) {
  record(gender === (item.value.gender ?? ""), gender);
}
function chooseOption(opt: QuizOption) {
  record(opt.correct, opt.textZh ?? "");
}

function backToSelect() {
  clearAdvance();
  window.clearTimeout(speakTimer);
  phase.value = "select";
  loadProgress();
}
function nextLevel() {
  if (level.value < 10 && level.value <= maxCleared.value) start(level.value + 1);
}

// ---- 快捷键（与学习/测试/复习页复用 useHotkeys）：1/2/3 出牌（选答案）、空格发音、Esc 退出 ----
function speakCurrent() {
  const qi = question.value?.item;
  if (soundOn.value && qi?.germanWord) speakGermanFile(qi.germanWord, audioKeyOf(qi.feature, qi.id));
}
const HOTKEY_GENDERS: Gender[] = ["der", "die", "das"];
useHotkeys((): HotkeyMap => {
  // 选关/结算/加载阶段不劫持按键（对战自动前进，无手动上/下题）
  if (loading.value || phase.value !== "fight" || !question.value) return {};
  const q = question.value;
  const map: HotkeyMap = { " ": () => speakCurrent(), Escape: () => router.back() };
  if (!revealed.value) {
    // 未出牌：数字键选选项（冠词题固定 der/die/das，复数/含义题取第 i 项）
    for (let i = 0; i < 3; i++) {
      map[String(i + 1)] = () => {
        if (quizType.value === "article") chooseGender(HOTKEY_GENDERS[i]);
        else if (q.options[i]) chooseOption(q.options[i]);
      };
    }
  }
  return map;
});

// 怪兽外观：每关配色/体型不同,BOSS 戴冠放大
const FOE_COLORS = ["#a78bfa", "#34d399", "#f59e0b", "#ec4899", "#06b6d4", "#f97316", "#84cc16", "#8b5cf6", "#14b8a6", "#e11d48"];
const foeColor = computed(() => FOE_COLORS[(level.value - 1) % FOE_COLORS.length]);
const foeSize = computed(() => (isBoss.value ? 150 : 108 + level.value * 4));
</script>

<template>
  <div class="min-h-full flex flex-col bg-slate-100">
    <header class="flex items-center justify-between px-4 sm:px-6 py-3 bg-white shadow-sm sticky top-0 z-10">
      <button class="yg-pill" @click="router.back()">← {{ t("common.back") }}</button>
      <h2 class="font-bold text-lg text-slate-800">🎮 {{ t("battle.title") }}</h2>
      <span class="yg-pill tabular-nums text-sm">{{ t("battle.progress", { n: maxCleared }) }}</span>
    </header>

    <main class="flex-1 p-4 sm:p-6 max-w-2xl mx-auto w-full">
      <!-- 选关地图 -->
      <section v-if="phase === 'select'">
        <p class="text-sm text-slate-500 mb-4">{{ t("battle.hint") }}</p>
        <div class="grid grid-cols-5 gap-3">
          <button
            v-for="lvl in 10"
            :key="lvl"
            class="yg-card yg-press aspect-square flex flex-col items-center justify-center gap-1 relative"
            :class="lvl <= maxCleared + 1 ? 'cursor-pointer' : 'opacity-45 cursor-not-allowed'"
            :disabled="lvl > maxCleared + 1 || loading"
            @click="start(lvl)"
          >
            <span v-if="lvl === 5 || lvl === 10" class="text-2xl leading-none">👑</span>
            <span v-else class="text-2xl leading-none">🎴</span>
            <span class="text-sm font-bold text-slate-700">{{ lvl }}</span>
            <span v-if="lvl <= maxCleared" class="absolute top-1 right-1.5 text-emerald-500 font-bold">✓</span>
            <span v-else-if="lvl === maxCleared + 1" class="absolute top-1 right-1.5 text-amber-500 text-xs">●</span>
            <span v-else class="absolute top-1 right-1.5 text-slate-400 text-xs">🔒</span>
            <span v-if="lvl === 5 || lvl === 10" class="text-[10px] text-rose-500 font-semibold">BOSS</span>
          </button>
        </div>
      </section>

      <!-- 战斗 -->
      <section v-else-if="phase === 'fight' && question">
        <!-- 战场：怪兽 + 双方血量 -->
        <div class="yg-card p-4 mb-4 flex items-center justify-between gap-3">
          <!-- 玩家 HP -->
          <div class="text-center">
            <div class="text-xl tracking-wider">{{ "❤️".repeat(playerHp) }}{{ "🖤".repeat(3 - playerHp) }}</div>
            <div class="text-xs text-slate-500 mt-1">{{ t("battle.yourHp") }}</div>
          </div>
          <!-- 怪兽（受击抖动重放：key=hits） -->
          <div class="flex-1 flex flex-col items-center">
            <svg
              :key="hits"
              class="yg-foe"
              :class="{ 'yg-foe--hurt': hits > 0 }"
              :width="foeSize"
              height="100"
              viewBox="0 0 120 100"
            >
              <text v-if="isBoss" x="38" y="16" font-size="18">👑</text>
              <path d="M30 28 L38 12 L44 26 Z" :fill="foeColor" />
              <path d="M76 26 L82 12 L90 28 Z" :fill="foeColor" />
              <ellipse cx="60" cy="56" rx="42" ry="36" :fill="foeColor" stroke="#334155" stroke-width="3" />
              <circle cx="46" cy="50" r="6" fill="#fff" />
              <circle cx="74" cy="50" r="6" fill="#fff" />
              <circle cx="47" cy="51" r="2.6" fill="#1e293b" />
              <circle cx="73" cy="51" r="2.6" fill="#1e293b" />
              <path d="M42 68 Q60 80 78 68" fill="none" stroke="#1e293b" stroke-width="2.6" stroke-linecap="round" />
              <path d="M50 70 L54 75 L58 70 L62 75 L66 70 L70 75 L74 70" fill="none" stroke="#fff" stroke-width="2" />
            </svg>
            <div class="w-40 h-2 bg-slate-200 rounded-full mt-1 overflow-hidden">
              <div
                class="h-full rounded-full transition-all duration-500"
                :style="{ width: Math.max(monsterHp, 0) / Math.max(questions.length - 2, 3) * 100 + '%', background: foeColor }"
              ></div>
            </div>
            <div class="text-xs text-slate-500 mt-1 tabular-nums">{{ t("battle.foeHp", { n: Math.max(monsterHp, 0) }) }}</div>
          </div>
          <!-- 关卡与题号 -->
          <div class="text-center text-sm text-slate-600">
            <div class="font-bold">{{ t("battle.level", { n: level }) }}</div>
            <div class="tabular-nums">{{ idx + 1 }}/{{ questions.length }}</div>
          </div>
        </div>

        <!-- 出牌（答题）区 -->
        <div class="h-1 bg-gray-200 rounded mb-4">
          <div class="h-1 bg-fuchsia-500 transition-all rounded" :style="{ width: ((idx + 1) / questions.length) * 100 + '%' }"></div>
        </div>
        <ContentCard :item="item" :quiz-type="quizType" :revealed="revealed" />
        <GenderOptions
          v-if="quizType === 'article'"
          :selected="null"
          :correct="item.gender as Gender"
          :revealed="revealed"
          @choose="chooseGender"
        />
        <PluralOptions
          v-else-if="quizType === 'plural'"
          :options="question.options"
          :selected="null"
          :revealed="revealed"
          @choose="chooseOption"
        />
        <MeaningOptions
          v-else
          :options="question.options"
          :selected="null"
          :revealed="revealed"
          @choose="chooseOption"
        />
      </section>

      <!-- 结算 -->
      <section v-else-if="phase === 'result'" class="yg-card p-8 text-center">
        <div class="text-6xl mb-3">{{ won ? (level === 10 ? "🏆" : "🎉") : "💥" }}</div>
        <h3 class="text-xl font-bold text-slate-800">
          {{ won ? (level === 10 ? t("battle.clearedAll") : t("battle.win")) : t("battle.lose") }}
        </h3>
        <p class="text-sm text-slate-500 mt-2">{{ t("battle.wrongs", { n: wrongs }) }}</p>
        <div class="flex flex-wrap justify-center gap-3 mt-6">
          <button
            v-if="won && level < 10 && level <= maxCleared"
            class="px-5 py-2.5 rounded-xl bg-fuchsia-600 text-white font-semibold yg-press"
            @click="nextLevel"
          >➡️ {{ t("battle.next") }}</button>
          <button
            v-if="!won"
            class="px-5 py-2.5 rounded-xl bg-fuchsia-600 text-white font-semibold yg-press"
            @click="start(level)"
          >🔄 {{ t("battle.retry") }}</button>
          <button class="px-5 py-2.5 rounded-xl border bg-white font-semibold yg-press" @click="backToSelect">
            🗺️ {{ t("battle.backLevels") }}
          </button>
        </div>
      </section>
    </main>
  </div>
</template>

<style scoped>
/* 怪兽受击：抖动+闪白（hits 变化经 key 重放入场动画） */
.yg-foe--hurt {
  animation: yg-foe-hurt 0.45s ease;
}
@keyframes yg-foe-hurt {
  0% {
    transform: translateX(0);
    filter: brightness(2.2) saturate(0);
  }
  25% {
    transform: translateX(-7px);
  }
  50% {
    transform: translateX(6px);
    filter: brightness(1.4);
  }
  75% {
    transform: translateX(-3px);
  }
  100% {
    transform: translateX(0);
    filter: brightness(1);
  }
}
</style>
