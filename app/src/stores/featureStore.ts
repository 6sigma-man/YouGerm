import { defineStore } from "pinia";
import { ref } from "vue";
import type { Feature } from "../types";

/** 单个功能的元数据：驱动功能选择卡、路由校验、题型与展示色。 */
export interface FeatureMeta {
  feature: Feature;
  /** i18n 名称键 */
  nameKey: string;
  /** i18n 简介键 */
  descKey: string;
  icon: string;
  /** 功能主题色（Tailwind 实心底；用于词库地图页签/点阵与图例） */
  color: string;
  /** 磁贴染色色值（取 --color-*，各主题重映射 → 同一张卡随主题换色相） */
  tint: string;
  /** 答题类型：article=选冠词(der/die/das)；plural=三选一选复数词形；meaning=三选一选含义 */
  quizType: "article" | "plural" | "meaning";
}

/** 六大功能固定清单（顺序即功能选择页展示顺序）。 */
export const FEATURE_LIST: FeatureMeta[] = [
  {
    feature: "gender",
    nameKey: "feature.gender",
    descKey: "feature.genderDesc",
    icon: "🎭",
    color: "bg-blue-600",
    tint: "var(--color-blue-600)",
    quizType: "article",
  },
  {
    // 复数识别（阶段42）：与阴阳识别同源 words 表，题面给名词、三选一选复数词形
    feature: "plural",
    nameKey: "feature.plural",
    descKey: "feature.pluralDesc",
    icon: "🔢",
    color: "bg-teal-600",
    tint: "var(--color-teal-600)",
    quizType: "plural",
  },
  {
    feature: "noun",
    nameKey: "feature.noun",
    descKey: "feature.nounDesc",
    icon: "📦",
    color: "bg-indigo-600",
    tint: "var(--color-indigo-600)",
    quizType: "meaning",
  },
  {
    feature: "verb",
    nameKey: "feature.verb",
    descKey: "feature.verbDesc",
    icon: "⚡",
    color: "bg-emerald-600",
    tint: "var(--color-emerald-600)",
    quizType: "meaning",
  },
  {
    feature: "adjective",
    nameKey: "feature.adjective",
    descKey: "feature.adjectiveDesc",
    icon: "🎨",
    color: "bg-amber-500",
    tint: "var(--color-amber-500)",
    quizType: "meaning",
  },
  {
    feature: "special",
    nameKey: "feature.special",
    descKey: "feature.specialDesc",
    icon: "✨",
    color: "bg-violet-500",
    tint: "var(--color-violet-500)",
    quizType: "meaning",
  },
];

const ALL_FEATURES: Feature[] = FEATURE_LIST.map((f) => f.feature);

export function isValidFeature(v: unknown): v is Feature {
  return typeof v === "string" && (ALL_FEATURES as string[]).includes(v);
}

const STORAGE_KEY = "yougerm.feature";

export const useFeatureStore = defineStore("feature", () => {
  const currentFeature = ref<Feature>("gender");

  // 会话保持：从 localStorage 恢复上次功能
  const saved = localStorage.getItem(STORAGE_KEY);
  if (isValidFeature(saved)) currentFeature.value = saved;

  function meta(f: Feature = currentFeature.value): FeatureMeta {
    return FEATURE_LIST.find((m) => m.feature === f) ?? FEATURE_LIST[0];
  }

  function setFeature(f: Feature) {
    currentFeature.value = f;
    localStorage.setItem(STORAGE_KEY, f);
  }

  return { currentFeature, setFeature, meta };
});
