<script setup lang="ts">
// 消消乐·词义配对（阶段33 批次4）：随机 8 词 = 词形卡×8 + 含义卡×8,4×4 翻牌配对。
// 首次翻牌开始计时;配对成功发光+鸭子声,失败青蛙声扣回;通关存档进「娱乐」榜(用时口径)。
// 配对失败过的词按“答错”上报错题本（listen_progress mode=learn）+ SRS(计划批次4口径)。
import { ref, computed, onMounted, onUnmounted } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import type { ContentItem } from "../types";
import GenderGuideButton from "../components/GenderGuideButton.vue";
import { useUserStore } from "../stores/userStore";
import { playCorrect, playWrong, playNext } from "../utils/voiceSfx";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const userStore = useUserStore();

const feature = computed(() => String(route.params.feature ?? "noun"));
const PAIRS = 8;

interface MemCard {
  idx: number;
  wordId: number;
  kind: "word" | "meaning";
  text: string;
  gender: string;
}

const cards = ref<MemCard[]>([]);
const flipped = ref<number[]>([]); // 当前翻开待比对的卡 idx(最多 2)
const matchedWords = ref<Set<number>>(new Set()); // 已配对 wordId
const wrongIdx = ref<number[]>([]); // 失败闪烁中的卡 idx
// 配对失败涉及过的词:wordId → 错配对象文本(通关时统一上报)
const failedWords = ref<Map<number, string>>(new Map());
const loading = ref(true);
const finished = ref(false);
const newBest = ref(false);
const bestSec = ref<number | null>(null);

// 计时:首次翻牌启动,interval 刷新显示(常显防漂移口径:差值取自 startAt)
const startAt = ref(0);
const nowTick = ref(Date.now());
let tickTimer = 0;
let flipBackTimer = 0;
const elapsedSec = computed(() =>
  startAt.value === 0 ? 0 : Math.floor((nowTick.value - startAt.value) / 1000),
);
const timeText = computed(() => {
  const s = elapsedSec.value;
  return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
});

function shuffle<T>(arr: T[]): T[] {
  const a = [...arr];
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

async function load() {
  loading.value = true;
  finished.value = false;
  newBest.value = false;
  flipped.value = [];
  wrongIdx.value = [];
  matchedWords.value = new Set();
  failedWords.value = new Map();
  startAt.value = 0;
  try {
    const words = await invoke<ContentItem[]>("fetch_memory_words", {
      feature: feature.value,
      count: PAIRS,
    });
    const flat: MemCard[] = [];
    words.forEach((w) => {
      flat.push({ idx: 0, wordId: w.id, kind: "word", text: w.germanWord, gender: w.gender ?? "" });
      flat.push({ idx: 0, wordId: w.id, kind: "meaning", text: w.meaningZh ?? "", gender: "" });
    });
    cards.value = shuffle(flat).map((c, i) => ({ ...c, idx: i }));
    // 个人最佳(通关时对比)
    bestSec.value = await invoke<number | null>("get_memory_best", {
      feature: feature.value,
      userId: userStore.userId ?? 0,
    });
  } finally {
    loading.value = false;
  }
}

onMounted(() => {
  load();
  tickTimer = window.setInterval(() => (nowTick.value = Date.now()), 250);
});
onUnmounted(() => {
  window.clearInterval(tickTimer);
  window.clearTimeout(flipBackTimer);
});

function isOpen(idx: number) {
  return flipped.value.includes(idx) || matchedWords.value.has(cards.value[idx]!.wordId);
}

function flip(idx: number) {
  if (loading.value || finished.value) return;
  if (flipped.value.length >= 2 || wrongIdx.value.length) return;
  if (isOpen(idx)) return;
  if (startAt.value === 0) startAt.value = Date.now(); // 首翻启动计时
  flipped.value.push(idx);
  if (flipped.value.length === 2) compare();
}

function compare() {
  const [a, b] = flipped.value.map((i) => cards.value[i]!);
  if (a.wordId === b.wordId && a.kind !== b.kind) {
    // 配对成功：保留翻开+绿光,鸭子声
    matchedWords.value = new Set([...matchedWords.value, a.wordId]);
    playNext();
    flipped.value = [];
    if (matchedWords.value.size === PAIRS) settle();
    return;
  }
  // 失败：青蛙声,短暂展示后扣回;两词记入失败清单(上报用)
  playWrong();
  wrongIdx.value = [...flipped.value];
  flipped.value = [];
  for (const c of [a, b]) {
    const other = c === a ? b : a;
    if (!failedWords.value.has(c.wordId)) failedWords.value.set(c.wordId, other.text);
  }
  window.clearTimeout(flipBackTimer);
  flipBackTimer = window.setTimeout(() => (wrongIdx.value = []), 750);
}

/** 通关：存档 + 失败词上报(错题本+SRS“答错”) */
async function settle() {
  finished.value = true;
  const sec = elapsedSec.value;
  playCorrect();
  const uid = userStore.userId ?? 0;
  const feat = feature.value;
  try {
    await invoke("save_memory_record", { feature: feat, userId: uid, elapsedSec: sec, pairs: PAIRS });
    newBest.value = bestSec.value === null || sec < bestSec.value;
  } catch {
    /* 存档失败不打断庆祝 */
  }
  for (const [wordId, wrongText] of failedWords.value) {
    invoke("srs_on_answer", { feature: feat, userId: uid, wordId, correct: false }).catch(() => {});
    // 与复习页/对战页同口径：答错并入学习模块错题本（listen_progress mode=learn）
    invoke("record_mode_answer", {
      feature: feat,
      userId: uid,
      wordId,
      mode: "learn",
      wrongText,
    }).catch(() => {});
  }
}

/** 词性文字色：沿用全局主题令牌 --der-fg/--die-fg/--das-fg（der红/die蓝/das绿），不写死 Tailwind 色。 */
function wordColor(gender: string) {
  return ["der", "die", "das"].includes(gender) ? `yg-mcard__text--${gender}` : "";
}

function backHome() {
  router.push({ name: "workspace", params: { feature: feature.value } });
}
</script>

<template>
  <div class="min-h-full flex flex-col bg-slate-100">
    <header class="flex items-center justify-between px-4 sm:px-6 py-3 bg-white shadow-sm">
      <button class="yg-pill" @click="backHome">← {{ t("common.back") }}</button>
      <h2 class="font-bold text-lg text-slate-800">🧩 {{ t("memory.title") }}</h2>
      <GenderGuideButton compact />
      <!-- 计时常显 -->
      <span class="yg-pill tabular-nums font-semibold text-slate-700">⏱ {{ timeText }}</span>
    </header>

    <main class="flex-1 flex flex-col items-center justify-center p-4 overflow-y-auto">
      <p v-if="loading" class="text-gray-500">{{ t("test.loading") }}</p>

      <!-- 通关庆祝 -->
      <div v-else-if="finished" class="text-center">
        <div class="text-6xl mb-3">🏆</div>
        <p class="text-2xl font-bold text-slate-800 mb-1">{{ t("memory.done") }}</p>
        <p class="text-lg text-gray-600 mb-1">⏱ {{ timeText }} · {{ t("memory.pairsDone", { n: PAIRS }) }}</p>
        <p v-if="newBest" class="text-amber-600 font-semibold mb-3">🎖 {{ t("memory.newBest") }}</p>
        <p v-else-if="bestSec !== null" class="text-gray-500 mb-3">{{ t("memory.best") }}: {{ bestSec }}s</p>
        <div class="flex gap-3 justify-center">
          <button class="px-6 py-3 rounded-xl border bg-white font-semibold yg-press" @click="backHome">
            ⌂ {{ t("common.backHome") }}
          </button>
          <button class="px-6 py-3 rounded-xl bg-pink-500 text-white font-semibold yg-press" @click="load">
            🔀 {{ t("memory.restart") }}
          </button>
        </div>
      </div>

      <template v-else>
        <p class="text-sm text-gray-500 mb-3">{{ t("memory.hint") }} · {{ matchedWords.size }}/{{ PAIRS }}</p>
        <!-- 个人最佳提示 -->
        <p v-if="bestSec !== null" class="text-xs text-gray-400 mb-2 tabular-nums">{{ t("memory.best") }}: {{ bestSec }}s</p>

        <!-- 4×4 牌面 -->
        <div class="grid grid-cols-4 gap-2.5 sm:gap-3 w-full max-w-xl">
          <button
            v-for="c in cards"
            :key="c.idx"
            class="yg-mcard"
            :class="{
              'yg-mcard--open': isOpen(c.idx),
              'yg-mcard--wrong': wrongIdx.includes(c.idx),
              'yg-mcard--matched': matchedWords.has(c.wordId),
            }"
            @click="flip(c.idx)"
          >
            <div class="yg-mcard__inner">
              <div class="yg-mcard__face yg-mcard__face--front">?</div>
              <div class="yg-mcard__face yg-mcard__face--back">
                <span class="yg-mcard__kind">{{ c.kind === "word" ? t("memory.cardWord") : t("memory.cardMeaning") }}</span>
                <span
                  class="yg-mcard__text"
                  :class="c.kind === 'word' ? wordColor(c.gender) : 'yg-mcard__text--meaning'"
                >{{ c.text }}</span>
              </div>
            </div>
          </button>
        </div>
      </template>
    </main>
  </div>
</template>

<style scoped>
/* 翻牌 3D 卡片：默认背面,open/matched 转 180° 显词面 */
.yg-mcard {
  aspect-ratio: 3 / 4;
  perspective: 700px;
  cursor: pointer;
  background: transparent;
  border: none;
  padding: 0;
}
.yg-mcard__inner {
  position: relative;
  width: 100%;
  height: 100%;
  transform-style: preserve-3d;
  transition: transform 0.35s ease;
}
.yg-mcard--open .yg-mcard__inner {
  transform: rotateY(180deg);
}
.yg-mcard__face {
  position: absolute;
  inset: 0;
  backface-visibility: hidden;
  border-radius: 1rem;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 2px;
  padding: 4px;
  box-shadow: 0 2px 6px rgb(15 23 42 / 0.08);
}
.yg-mcard__face--front {
  background: linear-gradient(145deg, #f1f5f9, #e2e8f0);
  border: 1.5px solid #cbd5e1;
  color: #94a3b8;
  font-size: 1.6rem;
  font-weight: 700;
}
.yg-mcard__face--back {
  transform: rotateY(180deg);
  background: #fff;
  border: 1.5px solid #bae6fd;
}
.yg-mcard__kind {
  font-size: 0.6rem;
  color: #94a3b8;
  letter-spacing: 0.05em;
}
.yg-mcard__text {
  font-weight: 700;
  font-size: 0.85rem;
  line-height: 1.2;
  text-align: center;
  color: var(--t-heading);
  display: -webkit-box;
  -webkit-line-clamp: 3;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.yg-mcard__text--der { color: var(--der-fg); }
.yg-mcard__text--die { color: var(--die-fg); }
.yg-mcard__text--das { color: var(--das-fg); }
.yg-mcard__text--meaning { color: var(--t-ok-deep); }
@media (min-width: 640px) {
  .yg-mcard__text {
    font-size: 1rem;
  }
}
/* 配对成功：绿光晕停留 */
.yg-mcard--matched .yg-mcard__face--back {
  border-color: #34d399;
  background: #ecfdf5;
  box-shadow: 0 0 0 3px rgb(52 211 153 / 0.35), 0 4px 14px rgb(16 185 129 / 0.25);
}
/* 失败：左右抖动提示 */
.yg-mcard--wrong .yg-mcard__inner {
  animation: yg-mcard-shake 0.45s ease;
}
@keyframes yg-mcard-shake {
  0%, 100% { transform: rotateY(180deg) translateX(0); }
  25% { transform: rotateY(180deg) translateX(-5px); }
  50% { transform: rotateY(180deg) translateX(5px); }
  75% { transform: rotateY(180deg) translateX(-4px); }
}
</style>
