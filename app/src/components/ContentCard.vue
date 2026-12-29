<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { ContentItem, Section } from "../types";
import { PALETTE, NEUTRAL, colorAssign } from "../utils/wordColor";
import ConjugationTable from "./ConjugationTable.vue";
import NumberCompare from "./NumberCompare.vue";
import WhaleSpeaker from "./WhaleSpeaker.vue";
import { audioKeyOf } from "../utils/tts";
import GenderGuideButton from "./GenderGuideButton.vue";
import GenderRecogText from "./GenderRecogText.vue";
import { wordLevel } from "../utils/moduleLabel";

const props = withDefaults(
  defineProps<{
    item: ContentItem;
    /** 题型：article=阴阳识别/plural=复数识别（含义非答案，始终展示）；meaning=含义为答案，揭晓/学习前隐藏 */
    quizType?: "article" | "plural" | "meaning";
    /** 测试模式：揭晓答案后才展示含义/例句，避免泄露 */
    revealed?: boolean;
    /** 学习模式：答题前即展示全部字段，方便对照学习 */
    showAll?: boolean;
    /** 分栏布局（阶段21·动词学习模式）：左=单词/含义/信息/例句，右=变位表，减少纵向堆叠 */
    twoCol?: boolean;
  }>(),
  { quizType: "meaning", revealed: false, showAll: false, twoCol: false },
);

const { t } = useI18n();

/** 单词级别：由 module 唯一派生（A1/A2/B1/B2/C1），五级配色与词库地图一致。 */
const level = computed(() => wordLevel(props.item.module));
const LEVEL_CLS: Record<string, string> = {
  A1: "bg-emerald-600 text-white",
  A2: "bg-sky-600 text-white",
  B1: "bg-amber-500 text-white",
  B2: "bg-violet-600 text-white",
  C1: "bg-rose-600 text-white",
};

// 发音体系音频 key（阶段35）：gender 映射 words 表（noun）
const audioKey = computed(() => audioKeyOf(props.item.feature, props.item.id));

// 答案相关内容（含义/例句/其它明细）：仅「已揭晓」或「学习模式常显」时展示
const showDetail = computed(() => props.revealed || props.showAll);
// 冠词题/复数题的含义不是答案，始终展示
const showMeaning = computed(
  () => showDetail.value || props.quizType === "article" || props.quizType === "plural",
);

/**
 * 结构比较组：不含含义答案，即使测试模式（未揭晓）也常显，方便对照辨别。
 * - number（单/复数，阴阳&名词）、conjugation（动词 10 变位）、degree（形容词比较/最高/原级）。
 */
const STRUCT_ALWAYS = new Set(["number", "conjugation", "degree"]);
/** 仅这些比较组启用「组内同值同色」。 */
const COLOR_GROUPS = new Set(["number", "conjugation", "degree"]);

function entryDisplay(key: string, value: string): string {
  if (key === "separable") return value === "1" ? t("common.yes") : t("common.no");
  return value;
}
function entryLabel(key: string): string {
  return t(`fields.${key.replace(/\./g, "_")}`);
}

interface RenderEntry {
  key: string;
  display: string;
  label: string;
  cls: string;
}

/** 胶囊型 section（number/degree/info/detail）：过滤空值 + 组内同值同色。 */
function renderSection(s: Section): RenderEntry[] {
  const entries = s.entries
    .map((e) => ({ key: e.key, raw: e.value.trim() }))
    .filter((e) => e.raw !== "" || e.key === "separable");
  const colorable = COLOR_GROUPS.has(s.group);
  const assign = colorable ? colorAssign(entries) : {};
  return entries.map((e) => ({
    key: e.key,
    display: entryDisplay(e.key, e.raw),
    label: entryLabel(e.key),
    cls: colorable && assign[e.raw] ? PALETTE[assign[e.raw]] : NEUTRAL,
  }));
}

// 需要展示的分组：学习/揭晓时全部；测试模式仅结构比较组
// 例外：阴阳(article)的 number 组含冠词（der/die/das）会泄露答案，复数(plural)的 number 组
// 直接写着复数词形——两者作答前都必须隐藏，揭晓后再显示
function sectionVisible(s: Section): boolean {
  if (showDetail.value) return true;
  if (props.quizType !== "meaning" && s.group === "number") return false;
  return STRUCT_ALWAYS.has(s.group);
}
const visibleSections = computed(() => props.item.sections.filter(sectionVisible));

/** 分栏布局时变位表移到右列；否则按原顺序内联渲染 */
const conjSection = computed(() =>
  props.twoCol ? visibleSections.value.find((s) => s.group === "conjugation") : undefined,
);
const stackedSections = computed(() =>
  props.twoCol ? visibleSections.value.filter((s) => s.group !== "conjugation") : visibleSections.value,
);

const hasMeaning = computed(
  () => showMeaning.value && !!(props.item.meaningZh || props.item.meaningEn),
);

/** 词性重点胶囊（用户 2026-10-20）：仅学习模式(showAll)且词有 gender 值时展示;
 * der/die/das 用冠词三色实心(与选冠词答题同色),des/dem/den 中性深灰兜底。 */
const genderPill = computed(() => {
  const g = (props.item.gender ?? "").trim();
  if (!props.showAll || !g) return null;
  const solid = ["der", "die", "das"].includes(g) ? `yg-gender-${g}` : "bg-slate-700";
  return { g, solid };
});
const hasExample = computed(() => {
  if (!showDetail.value) return false;
  const ex = props.item.example;
  return !!(ex && (ex.de || ex.phonetic || ex.zh || ex.en));
});

/** 性别联想句单独高亮渲染：当前词 + der/die/das 对应场景关键词。 */
const recogText = computed(
  () =>
    props.item.sections
      .find((s) => s.group === "recog")
      ?.entries.find((e) => e.key === "gender_recog")
      ?.value.trim() ?? "",
);
</script>

<template>
  <div class="yg-card" :class="twoCol ? 'p-3 sm:p-4' : 'p-4 sm:p-6'">
    <div
      :class="
        twoCol
          ? 'grid grid-cols-1 lg:grid-cols-[minmax(0,9fr)_minmax(0,11fr)] gap-x-6 gap-y-3 items-start'
          : ''
      "
    >
      <!-- 左列（非分栏时即整卡）：单词 + 音标 + 含义 + 分组字段 + 例句 -->
      <div class="min-w-0">
        <!-- 单词行：[词性胶囊]+单词 紧密成组居左，音标、鲸鱼随后（阶段34：词性前置重点展示） -->
        <div class="yg-word-row flex flex-wrap items-center gap-x-4 gap-y-1.5 sm:gap-x-6" :class="twoCol ? '' : 'justify-center'">
          <div class="yg-word-group flex min-w-0 items-center gap-3">
            <span
              v-if="level"
              class="yg-level-pill shrink-0 px-2.5 py-1 rounded-full text-xs font-extrabold tracking-wide"
              :class="LEVEL_CLS[level]"
              :title="t('fields.level')"
            >{{ level }}</span>
            <span
              v-if="genderPill"
              class="yg-gender-pill shrink-0 text-white px-4 py-1 rounded-full text-lg sm:text-xl font-extrabold tracking-wide"
              :class="genderPill.solid"
            >{{ genderPill.g }}</span>
            <div
              class="yg-word-text min-w-0 font-extrabold tracking-wide text-slate-800"
              :class="twoCol ? 'text-2xl sm:text-3xl' : 'text-3xl sm:text-4xl'"
            >
              {{ item.germanWord }}
            </div>
          </div>
          <span
            v-if="item.phonetic"
            class="yg-phonetic-pill max-w-full px-4 py-1 rounded-full bg-indigo-50 text-indigo-700 text-xl sm:text-2xl font-semibold tabular-nums"
          >
            {{ item.phonetic }}
          </span>
          <!-- 点读角色图标（阶段32）：点角色图标听德语发音;阶段35 起优先本地音频 -->
          <WhaleSpeaker :word="item.germanWord" :audio-key="audioKey" class="-mb-1 shrink-0 self-center" />
          <GenderGuideButton compact class="ml-auto shrink-0" />
        </div>

        <!-- 中英文含义 -->
        <div v-if="hasMeaning" class="mt-3 flex flex-wrap gap-2" :class="twoCol ? '' : 'justify-center'">
          <span v-if="item.meaningZh" class="yg-meaning-pill px-4 py-1 rounded-full bg-blue-50 text-blue-800 text-lg font-bold">
            {{ item.meaningZh }}
          </span>
          <span v-if="item.meaningEn" class="yg-meaning-pill px-3 py-1 rounded-full bg-cyan-50 text-cyan-800 text-sm font-semibold">
            {{ item.meaningEn }}
          </span>
        </div>

        <!-- 分组字段（分栏时不含变位表） -->
        <div v-for="s in stackedSections" :key="s.group" class="mt-3">
          <ConjugationTable v-if="s.group === 'conjugation'" :section="s" />
          <!-- 单复数：字母级对照（冠词/词形/音标分栏 + 变形高亮），取代两枚长胶囊 -->
          <NumberCompare v-else-if="s.group === 'number'" :section="s" />
          <!-- 性别联想：独立美化为「当前词 + 高亮联想句」，并给出说明页入口 -->
          <div v-else-if="s.group === 'recog'" class="rounded-2xl border border-amber-200 bg-amber-50/70 p-3">
            <div class="text-[11px] font-bold uppercase tracking-wide text-amber-600 mb-1.5">
              {{ t(`groups.${s.group}`) }}
            </div>
            <div class="flex flex-wrap items-center gap-2 text-sm">
              <span class="text-[11px] font-semibold text-amber-700">{{ t("genderGuide.currentWord") }}</span>
              <mark class="rounded px-1.5 py-0.5 bg-indigo-50 text-indigo-700 font-extrabold underline decoration-indigo-400 decoration-2 underline-offset-2">
                {{ item.germanWord }}
              </mark>
            </div>
            <div class="mt-1.5 text-sm font-semibold text-slate-700">
              <GenderRecogText :text="recogText" :word="item.germanWord" :gender="item.gender" />
            </div>
          </div>
          <template v-else>
            <div v-if="renderSection(s).length" class="text-[11px] font-bold uppercase tracking-wide text-gray-400 mb-1.5">
              {{ t(`groups.${s.group}`) }}
            </div>
            <div :class="twoCol ? 'flex flex-wrap gap-1.5' : 'grid grid-cols-1 sm:grid-cols-2 gap-2'">
              <span v-for="r in renderSection(s)" :key="r.key" class="yg-field-pill text-sm border rounded-full px-3 py-1 font-bold" :class="r.cls">
                <span class="text-[10px] opacity-60">{{ r.label }}</span>
                {{ r.display }}
              </span>
            </div>
          </template>
        </div>

        <!-- 例句（德/音标/中/英）：学习模式或揭晓后展示 -->
        <div v-if="hasExample" class="yg-example mt-3 rounded-xl bg-amber-50 border border-amber-200 p-3 text-left">
          <div class="text-[11px] font-bold uppercase tracking-wide text-amber-600 mb-1">
            {{ t("word.example") }}
          </div>
          <div v-if="item.example?.de" class="text-base font-semibold text-slate-800">{{ item.example.de }}</div>
          <div v-if="item.example?.phonetic" class="text-xs text-indigo-600 tabular-nums mt-0.5">{{ item.example.phonetic }}</div>
          <div v-if="item.example?.zh" class="text-sm text-blue-700 mt-0.5">{{ item.example.zh }}</div>
          <div v-if="item.example?.en" class="text-xs text-cyan-700 mt-0.5">{{ item.example.en }}</div>
        </div>
      </div>

      <!-- 右列：动词变位对比表（仅分栏布局） -->
      <ConjugationTable v-if="conjSection" :section="conjSection" class="min-w-0" />
    </div>
  </div>
</template>

<style scoped>
/* 词性重点胶囊：阴影突出于普通信息胶囊，高度与单词行垂直居中对齐 */
.yg-gender-pill {
  display: inline-flex;
  align-items: center;
  line-height: 1.3;
  box-shadow: 0 3px 10px rgba(15, 23, 42, 0.18);
}
.yg-level-pill {
  display: inline-flex;
  align-items: center;
  line-height: 1.3;
  box-shadow: 0 2px 8px rgba(15, 23, 42, 0.14);
}
/* 长德语词 / IPA / 释义在窄卡片内换行，避免相邻胶囊相互压叠 */
.yg-word-text,
.yg-phonetic-pill,
.yg-meaning-pill,
.yg-field-pill,
.yg-example {
  max-width: 100%;
  min-width: 0;
  overflow-wrap: anywhere;
  white-space: normal;
  word-break: normal;
}
.yg-meaning-pill,
.yg-field-pill {
  line-height: 1.35;
}
</style>
