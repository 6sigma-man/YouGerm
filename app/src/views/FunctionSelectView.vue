<script setup lang="ts">
import { computed, ref, onMounted, onBeforeUnmount } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { dialog, message } from "../utils/notify";
import BrandMark from "../components/BrandMark.vue";
import UsageChip from "../components/UsageChip.vue";
import CapsuleModal from "../components/CapsuleModal.vue";
import HomeWhale from "../components/HomeWhale.vue";
import WordBubble from "../components/WordBubble.vue";
import { speakGermanFile, audioKeyOf, shouldWarnNoVoice } from "../utils/tts";
import LangPicker from "../components/LangPicker.vue";
import { useUserStore } from "../stores/userStore";
import { FEATURE_LIST } from "../stores/featureStore";
import { useGrowthStore } from "../stores/growthStore";
import type { CapsuleDto, RandomWordDto } from "../types";

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();

// SRS 到期红点（阶段33）：一条 GROUP BY 拿回全部功能到期数
const dueMap = ref<Record<string, number>>({});
const growth = useGrowthStore();
// 到期胶囊（阶段33 批次9）：登录后落到选择页时检查,有则弹拆封庆祝
const dueCapsules = ref<CapsuleDto[]>([]);
onMounted(async () => {
  // 成长档案兜底（阶段33 批次6）：刷新/直链不经首页时也能拿到鲸鱼形态
  if (!growth.loaded) growth.load(userStore.userId ?? 0);
  try {
    dueCapsules.value = await invoke<CapsuleDto[]>("get_due_capsules", { userId: userStore.userId ?? 0 });
  } catch {
    dueCapsules.value = [];
  }
  try {
    const list = await invoke<{ feature: string; count: number }[]>("srs_due_counts", {
      userId: userStore.userId ?? 0,
    });
    dueMap.value = Object.fromEntries(list.map((x) => [x.feature, x.count]));
  } catch {
    dueMap.value = {};
  }
});

function open(feature: string) {
  router.push({ name: "workspace", params: { feature } });
}

// 额外功能卡：单词管理（阶段31,仅管理员）+ 配置（阶段35,全员——发音体系是机器级偏好）
// tint 取 --color-*，随主题重映射（阶段39 玻璃磁贴）
const extraCards = computed(() => [
  { key: "placementExam", nameKey: "nav.placementExam", descKey: "placementExam.cardDesc", icon: "🎓", tint: "var(--color-violet-600)", routeName: "placement-exam" },
  { key: "about", nameKey: "nav.about", descKey: "about.cardDesc", icon: "📘", tint: "var(--color-indigo-500)", routeName: "about" },
  { key: "genderGuide", nameKey: "genderGuide.title", descKey: "genderGuide.cardDesc", icon: "🧭", tint: "var(--color-emerald-600)", routeName: "gender-guide" },
  { key: "compare", nameKey: "nav.compare", descKey: "compare.cardDesc", icon: "🔍", tint: "var(--color-lime-600)", routeName: "compare" },
  ...(userStore.isAdmin
    ? [{ key: "word", nameKey: "nav.word", descKey: "word.manageDesc", icon: "🗂️", tint: "var(--color-rose-600)", routeName: "word-manage" }]
    : []),
  { key: "voicetest", nameKey: "nav.voiceTest", descKey: "voice.testDesc", icon: "🎧", tint: "var(--color-violet-500)", routeName: "voice-test" },
  { key: "settings", nameKey: "nav.settings", descKey: "settings.cardDesc", icon: "⚙️", tint: "var(--color-slate-700)", routeName: "settings" },
]);

function openExtra(routeName: string) {
  router.push({ name: routeName });
}

function logout() {
  dialog.warning({
    title: t("common.logoutConfirmTitle"),
    content: t("common.logoutConfirm"),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => {
      void userStore.logout();
      router.replace({ name: "login" });
    },
  });
}

// 首页鲸鱼泡泡（阶段34）：点击随机吐词 → 0.8s 朗读 → 4s 后缓缓消散（用户裁定节奏）。
// 连点纠偏：每次点击先清旧计时器并用 seq 守卫,避免上一泡的淡出/朗读串到新泡上。
const bubble = ref<RandomWordDto | null>(null);
const bubbleOut = ref(false);
const bubbleSeq = ref(0);
const speakingWord = ref(false);
const blowing = ref(false);
const timers: number[] = [];
function later(ms: number, fn: () => void) {
  timers.push(window.setTimeout(fn, ms));
}
function clearBubbleTimers() {
  timers.forEach((id) => window.clearTimeout(id));
  timers.length = 0;
}
async function blow() {
  try {
    const w = await invoke<RandomWordDto>("get_random_word");
    clearBubbleTimers();
    speakingWord.value = false;
    bubble.value = w;
    bubbleSeq.value += 1;
    const mySeq = bubbleSeq.value;
    bubbleOut.value = false;
    blowing.value = true;
    later(500, () => (blowing.value = false));
    // 出泡 0.8s 后朗读该词（阶段35：优先本地音频包,缺音降级系统语音）
    later(800, () => {
      const r = speakGermanFile(w.germanWord, audioKeyOf(w.feature, w.id), {
        onStart: () => {
          if (bubbleSeq.value === mySeq) speakingWord.value = true;
        },
        onEnd: () => {
          if (bubbleSeq.value === mySeq) speakingWord.value = false;
        },
      });
      if (r !== "ok") {
        speakingWord.value = false;
        if ((r === "no-voice" || r === "unsupported") && shouldWarnNoVoice()) message.warning(t("tts.noVoice"));
      }
    });
    // 4s 后开始淡出（0.8s 过渡）,过渡结束移除 DOM
    later(4000, () => (bubbleOut.value = true));
    later(4800, () => {
      bubble.value = null;
      bubbleOut.value = false;
    });
  } catch {
    /* 取词失败静默（如库异常）,不打扰首页 */
  }
}
onBeforeUnmount(clearBubbleTimers);
</script>

<template>
  <div class="min-h-full flex flex-col">
    <header class="flex items-center justify-between px-6 py-3 bg-white/80 backdrop-blur border-b border-slate-200/70 shadow-sm">
      <h1 class="flex items-center gap-2.5 text-lg font-bold text-slate-800" :aria-label="t('app.title')">
        <BrandMark :size="34" dots />
        <span class="yg-brand">{{ t("app.title") }}</span>
      </h1>
      <div class="flex items-center gap-2.5">
        <UsageChip />
        <LangPicker />
        <span class="yg-pill">
          <span class="grid place-items-center w-6 h-6 rounded-full bg-blue-100 text-blue-700 text-xs font-bold">
            {{ userStore.username.charAt(0).toUpperCase() }}
          </span>
          <span class="text-sm text-slate-700">{{ userStore.username }}</span>
        </span>
        <button class="yg-pill yg-press" @click="logout">⏻ {{ t("common.logout") }}</button>
      </div>
    </header>

    <main class="relative flex-1 flex flex-col items-center justify-center p-6">
      <!-- 主题环境光：两团柔光铺在功能卡区下方（色相随主题，纯装饰） -->
      <div class="yg-aura" aria-hidden="true"></div>
      <!-- 大鲸鱼 hero（阶段34）：点菜单首页不再显示标题/问候文案，鲸鱼顶到标题位；点击吐出单词泡泡 -->
      <div class="relative flex justify-center w-full max-w-3xl mb-2">
        <WordBubble
          v-if="bubble"
          :key="bubbleSeq"
          :word="bubble"
          :leaving="bubbleOut"
          class="absolute left-0 bottom-[36px] z-10"
        />
        <HomeWhale :speaking="speakingWord" :blowing="blowing" @blow="blow" />
      </div>
      <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3.5 w-full max-w-3xl">
        <!-- 玻璃磁贴（阶段39）：图标块是唯一实色，卡片本身透光；--mod 染色随主题换色相 -->
        <button
          v-for="(f, i) in FEATURE_LIST"
          :key="f.feature"
          class="yg-tile flex items-center gap-3.5 px-4 py-4 text-left relative"
          :style="{ '--mod': f.tint, '--i': i }"
          @click="open(f.feature)"
        >
          <span
            v-if="dueMap[f.feature]"
            class="absolute -top-1.5 -right-1.5 z-10 min-w-6 h-6 px-1.5 grid place-items-center rounded-full bg-red-500 text-white text-xs font-bold shadow"
          >{{ dueMap[f.feature] > 99 ? "99+" : dueMap[f.feature] }}</span>
          <span class="yg-tile__icon w-14 h-14 text-3xl">{{ f.icon }}</span>
          <span class="min-w-0 flex-1 block">
            <span class="yg-tile__label block text-base font-semibold leading-tight">{{ t(f.nameKey) }}</span>
            <span class="yg-tile__sub block text-xs leading-snug mt-1">{{ t(f.descKey) }}</span>
          </span>
        </button>
        <button
          v-for="(c, i) in extraCards"
          :key="c.key"
          class="yg-tile flex items-center gap-3.5 px-4 py-4 text-left"
          :style="{ '--mod': c.tint, '--i': FEATURE_LIST.length + i }"
          @click="openExtra(c.routeName)"
        >
          <span class="yg-tile__icon w-14 h-14 text-3xl">{{ c.icon }}</span>
          <span class="min-w-0 flex-1 block">
            <span class="yg-tile__label block text-base font-semibold leading-tight">{{ t(c.nameKey) }}</span>
            <span class="yg-tile__sub block text-xs leading-snug mt-1">{{ t(c.descKey) }}</span>
          </span>
        </button>
      </div>
      <!-- 词库地图入口（阶段33 批次5）：登录用户全局可见 -->
      <button
        class="mt-5 px-5 py-2.5 rounded-full bg-white border border-slate-200 shadow-sm text-sm font-semibold text-slate-700 yg-press"
        @click="router.push({ name: 'word-map' })"
      >
        🗺️ {{ t("nav.map") }}
      </button>

      <!-- 到期胶囊拆封庆祝（阶段33 批次9） -->
      <CapsuleModal
        v-if="dueCapsules.length"
        :capsules="dueCapsules"
        :user-id="userStore.userId ?? 0"
        @cleared="dueCapsules = []"
      />
    </main>
  </div>
</template>
