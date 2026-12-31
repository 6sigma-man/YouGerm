<script setup lang="ts">
import { computed, ref, onMounted } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { dialog } from "../utils/notify";
import BrandMark from "../components/BrandMark.vue";
import UsageChip from "../components/UsageChip.vue";
import AquariumStrip from "../components/AquariumStrip.vue";
import WhaleSpeaker from "../components/WhaleSpeaker.vue";
import LangPicker from "../components/LangPicker.vue";
import BatchDeletePanel from "../components/BatchDeletePanel.vue";
import { useUserStore } from "../stores/userStore";
import { useFeatureStore } from "../stores/featureStore";
import type { Feature } from "../types";
import { useGrowthStore } from "../stores/growthStore";
import { playCorrect } from "../utils/voiceSfx";

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();
const featureStore = useFeatureStore();
const batchDeleteOpen = ref(false);

interface ModuleItem {
  name: string;
  titleKey: string;
  routeName: string;
  /** 模块色（CSS 颜色表达式）：取 --color-* 令牌，随主题重映射色相；
   *  阶段39 起不再用实心底色（
   *  实心色块拼在一起像“墙”），只作玻璃磁贴的柔光与图标块用色。 */
  tint: string;
  icon: string;
  adminOnly?: boolean;
  /** 全局路由（不带 :feature 参数），如单词管理 */
  global?: boolean;
  /** 仅部分功能适用（听力/听写类玩法依赖「听音/拼写/词义配对」，名词形态类功能不适用） */
  excludeFeatures?: Feature[];
}

const allModules: ModuleItem[] = [
  { name: "test", titleKey: "nav.test", routeName: "test-config", tint: "var(--color-blue-600)", icon: "📝" },
  { name: "learning", titleKey: "nav.learning", routeName: "learning", tint: "var(--color-emerald-600)", icon: "📖" },
  // 单词审查（阶段51）：发音/书写双错题本；阴阳/复数与名词同源不开
  { name: "audit", titleKey: "nav.audit", routeName: "audit", tint: "var(--color-violet-500)", icon: "🔎", excludeFeatures: ["gender", "plural"] },
  // SRS 间隔复习（阶段33）：到期错题重练,卡片带红点角标
  { name: "review", titleKey: "nav.review", routeName: "review", tint: "var(--color-cyan-600)", icon: "🔁" },
  // 听力/听写（阶段33 批次3）：角色念词；阴阳识别与复数识别（名词形态题）不适用
  { name: "listen", titleKey: "nav.listen", routeName: "listen", tint: "var(--color-teal-600)", icon: "🎧", excludeFeatures: ["gender", "plural"] },
  { name: "dictate", titleKey: "nav.dictate", routeName: "dictate", tint: "var(--color-orange-500)", icon: "✍️", excludeFeatures: ["gender", "plural"] },
  // 听力闪卡（第④项）：三玩法播德/英/中发音 + 限时翻卡刷卡，名词形态题不开
  { name: "flash", titleKey: "nav.flash", routeName: "flash", tint: "var(--color-cyan-500)", icon: "🃏", excludeFeatures: ["gender", "plural"] },
  // 消消乐词义配对（阶段33 批次4）：词义玩法，名词形态题不开
  { name: "memory", titleKey: "nav.memory", routeName: "memory", tint: "var(--color-pink-500)", icon: "🧩", excludeFeatures: ["gender", "plural"] },
  // 卡牌对战（阶段33 批次7）：10 关闯关,gender 也开（冠词牌）
  { name: "battle", titleKey: "nav.battle", routeName: "battle", tint: "var(--color-fuchsia-600)", icon: "🎮" },
  { name: "leaderboard", titleKey: "nav.leaderboard", routeName: "leaderboard", tint: "var(--color-amber-500)", icon: "🏆" },
  { name: "profile", titleKey: "nav.profile", routeName: "profile", tint: "var(--color-indigo-500)", icon: "👤" },
  // 单词导出（阶段49）：四类词义功能各自导出一个 JSON（id→拼写）；阴阳/复数与名词同源不单列
  { name: "export", titleKey: "nav.export", routeName: "export", tint: "var(--color-lime-600)", icon: "📤", excludeFeatures: ["gender", "plural"] },
  // 批量删除（四类词义功能各限单表；弹窗不走路由，gender/plural 与名词同源故排除）
  { name: "batchDelete", titleKey: "batchDelete.title", routeName: "", tint: "var(--color-rose-600)", icon: "🗑️", adminOnly: true, excludeFeatures: ["gender", "plural"] },
  // 词库地图（阶段33 批次5）：全局页,跨功能查看学习进度
  { name: "map", titleKey: "nav.map", routeName: "word-map", tint: "var(--color-sky-600)", icon: "🗺️", global: true },
  // 分级考试（CEFR A1-C1）：全局页，5 大题 75 题 100 分
  { name: "placementExam", titleKey: "nav.placementExam", routeName: "placement-exam", tint: "var(--color-violet-600)", icon: "🎓", global: true },
  // 项目介绍（全局只读页）：分类展示全部功能与更新变动说明
  { name: "about", titleKey: "nav.about", routeName: "about", tint: "var(--color-indigo-500)", icon: "📘", global: true },
  // 时间胶囊（阶段33 批次9）：写给未来的自己
  { name: "capsule", titleKey: "nav.capsule", routeName: "capsules", tint: "var(--color-amber-600)", icon: "⏳", global: true },
  // 数据导入：仅管理员可见
  { name: "admin", titleKey: "nav.admin", routeName: "admin", tint: "var(--color-slate-700)", icon: "📥", adminOnly: true },
  // 单词管理（阶段31）：全局页，写操作仅管理员
  { name: "word", titleKey: "nav.word", routeName: "word-manage", tint: "var(--color-rose-600)", icon: "🗂️", adminOnly: true, global: true },
];

// 非管理员过滤掉 adminOnly 模块；名词形态类功能（阴阳/复数）隐藏听力/听写/闪卡/消消乐
const modules = computed(() =>
  allModules.filter(
    (m) =>
      (!m.adminOnly || userStore.isAdmin) &&
      !m.excludeFeatures?.includes(featureStore.currentFeature),
  ),
);

const featureMeta = computed(() => featureStore.meta());

// 今日到期复习数（红点）：进工作区时拉一次;从复习页返回重新 mount 自动刷新
const dueCount = ref(0);
// 鲸鱼成长（阶段33 批次6）：进首页拉档案+检查形态进化,庆祝弹窗仅新进化时弹一次
const growth = useGrowthStore();
const evolvedStage = ref(0);
onMounted(async () => {
  try {
    dueCount.value = await invoke<number>("srs_due_count", {
      feature: featureStore.currentFeature,
      userId: userStore.userId ?? 0,
    });
  } catch {
    dueCount.value = 0;
  }
  await growth.load(userStore.userId ?? 0);
  const st = await growth.checkEvolution(userStore.userId ?? 0);
  if (st !== null) {
    evolvedStage.value = st;
    playCorrect();
  }
});

function open(m: ModuleItem) {
  if (m.name === "batchDelete") {
    batchDeleteOpen.value = true;
    return;
  }
  if (m.global) {
    router.push({ name: m.routeName });
    return;
  }
  router.push({ name: m.routeName, params: { feature: featureStore.currentFeature } });
}

function switchFeature() {
  router.push({ name: "select" });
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
</script>

<template>
  <div class="min-h-full flex flex-col">
    <header class="flex items-center justify-between px-6 py-3 bg-white/80 backdrop-blur border-b border-slate-200/70 shadow-sm">
      <h1 class="flex items-center gap-2.5 text-lg font-bold text-slate-800" :aria-label="t('app.title')">
        <BrandMark :size="34" />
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
      <!-- 主题环境光：两团柔光铺在菜单区下方（色相随主题，纯装饰） -->
      <div class="yg-aura" aria-hidden="true"></div>
      <!-- 当前功能横幅 + 切换功能入口 -->
      <div class="w-full max-w-lg mb-6 flex items-center justify-between gap-3">
        <div class="flex items-center gap-3">
          <span
            class="grid place-items-center w-11 h-11 rounded-2xl text-2xl text-white shadow"
            :style="{ background: featureMeta.tint }"
          >
            {{ featureMeta.icon }}
          </span>
          <div>
            <div class="text-lg font-bold text-slate-800">{{ t(featureMeta.nameKey) }}</div>
            <div class="text-sm text-gray-500">{{ t("home.welcome", { name: userStore.username }) }}</div>
          </div>
        </div>
        <button class="yg-pill yg-press" @click="switchFeature">🎯 {{ t("select.switch") }}</button>
      </div>

      <!-- 阶段39 视觉通透化：模块卡由「实心色块墙」改为玻璃磁贴（图标块 + 标签横排），
           模块色只作柔光与图标底色，错峰入场；功能与跳转不变。 -->
      <div class="grid grid-cols-2 sm:grid-cols-3 gap-3 w-full max-w-lg">
        <button
          v-for="(m, i) in modules"
          :key="m.name"
          class="yg-tile flex items-center gap-3 px-3.5 py-3 text-left relative"
          :style="{ '--mod': m.tint, '--i': i }"
          @click="open(m)"
        >
          <span
            v-if="m.name === 'review' && dueCount > 0"
            class="absolute -top-1.5 -right-1.5 z-10 min-w-5 h-5 px-1 grid place-items-center rounded-full bg-red-500 text-white text-xs font-bold shadow"
          >{{ dueCount > 99 ? "99+" : dueCount }}</span>
          <span class="yg-tile__icon">{{ m.icon }}</span>
          <span class="yg-tile__label text-sm font-semibold leading-tight">{{ t(m.titleKey) }}</span>
        </button>
      </div>

      <!-- 水族缸：掌握词数解锁的小动物,不挡交互 -->
      <AquariumStrip />
    </main>

    <BatchDeletePanel
      v-if="batchDeleteOpen"
      :feature="featureStore.currentFeature"
      @close="batchDeleteOpen = false"
    />

    <!-- 鲸鱼进化庆祝（阶段33 批次6）：弹窗即写档,不重复弹 -->
    <div
      v-if="evolvedStage > 0"
      class="fixed inset-0 z-50 grid place-items-center bg-slate-900/50 backdrop-blur-sm p-4"
      @click.self="evolvedStage = 0"
    >
      <div class="yg-card max-w-sm w-full p-6 text-center">
        <div class="text-5xl mb-1">{{ evolvedStage >= 3 ? "🌈" : evolvedStage === 2 ? "🌟" : "✨" }}</div>
        <WhaleSpeaker :word="t(`growth.form${evolvedStage}`)" class="mx-auto" />
        <h3 class="text-xl font-bold text-slate-800 mt-2">{{ t("growth.evolveTitle") }}</h3>
        <p class="text-sm text-slate-600 mt-1.5">
          {{ t("growth.evolveDesc", { n: growth.profile?.totalCorrect ?? 0, form: t(`growth.form${evolvedStage}`) }) }}
        </p>
        <button class="mt-4 px-6 py-2.5 rounded-xl bg-blue-600 text-white font-semibold yg-press" @click="evolvedStage = 0">
          {{ t("growth.gotIt") }}
        </button>
      </div>
    </div>
  </div>
</template>
