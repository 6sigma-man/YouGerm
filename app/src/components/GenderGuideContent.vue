<script setup lang="ts">
/** 性别说明正文：10 个场景 × der/die/das 联想映射；供说明页与弹窗共用。 */
import { useI18n } from "vue-i18n";
import { GENDER_KEYS, GENDER_LABELS, GENDER_SCENES, type GenderKey } from "../utils/genderGuide";

const { t } = useI18n();

type SceneField = "title" | GenderKey;
const sceneText = (sceneKey: string, field: SceneField) =>
  t(`genderGuide.scenes.${sceneKey}.${field}`);

// Tailwind v4 只生成源码里出现过的静态类，映射表必须写成字面量。
const solidClass: Record<GenderKey, string> = {
  der: "yg-gender-der",
  die: "yg-gender-die",
  das: "yg-gender-das",
};
const rowClass: Record<GenderKey, string> = {
  der: "bg-red-50 border-red-100",
  die: "bg-blue-50 border-blue-100",
  das: "bg-emerald-50 border-emerald-100",
};
const wordClass: Record<GenderKey, string> = {
  der: "text-red-700",
  die: "text-blue-700",
  das: "text-emerald-700",
};
</script>

<template>
  <section class="yg-card p-5 sm:p-6 mb-5 bg-gradient-to-br from-emerald-50 via-white to-indigo-50 border-emerald-100">
    <h1 class="text-2xl sm:text-3xl font-extrabold text-slate-800 tracking-wide">
      {{ t("genderGuide.title") }}
    </h1>
    <p class="text-sm sm:text-base text-slate-600 mt-2 leading-relaxed">
      {{ t("genderGuide.subtitle") }}
    </p>

    <div class="mt-5 grid grid-cols-1 sm:grid-cols-3 gap-3">
      <div
        v-for="g in GENDER_KEYS"
        :key="g"
        class="flex items-center gap-3 rounded-2xl bg-white/80 border border-slate-200 px-4 py-3 shadow-sm"
      >
        <span
          class="yg-gender-pill text-white px-3 py-1 rounded-full text-lg font-extrabold"
          :class="solidClass[g]"
        >{{ GENDER_LABELS[g] }}</span>
        <span class="text-sm font-semibold text-slate-600">{{ t(`gender.${g}`) }}</span>
      </div>
    </div>
  </section>

  <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
    <article
      v-for="(scene, i) in GENDER_SCENES"
      :key="scene.key"
      class="yg-card p-4 sm:p-5 border-slate-200/80"
    >
      <div class="flex items-center justify-between gap-2 mb-3">
        <div class="flex items-center gap-2 min-w-0">
          <span class="text-2xl" aria-hidden="true">{{ scene.icon }}</span>
          <h3 class="font-extrabold text-lg text-slate-800 truncate">{{ sceneText(scene.key, "title") }}</h3>
        </div>
        <span class="text-[11px] font-bold uppercase tracking-wide text-slate-400">
          {{ t("genderGuide.sceneTitle", { n: i + 1 }) }}
        </span>
      </div>

      <div class="flex flex-col gap-2">
        <div
          v-for="g in GENDER_KEYS"
          :key="g"
          class="flex items-center gap-3 rounded-xl border px-3 py-2"
          :class="rowClass[g]"
        >
          <span
            class="yg-gender-pill text-white px-2.5 py-0.5 rounded-full text-sm font-extrabold"
            :class="solidClass[g]"
          >{{ GENDER_LABELS[g] }}</span>
          <span class="text-lg font-extrabold" :class="wordClass[g]">{{ sceneText(scene.key, g) }}</span>
        </div>
      </div>
    </article>
  </div>

  <section class="yg-card p-5 mt-5 border-emerald-100 bg-emerald-50/60">
    <h3 class="font-extrabold text-slate-800">💡 {{ t("genderGuide.tipTitle") }}</h3>
    <p class="text-sm text-slate-600 mt-1 leading-relaxed">{{ t("genderGuide.tipBody") }}</p>
  </section>
</template>

<style scoped>
.yg-gender-pill {
  display: inline-flex;
  align-items: center;
  line-height: 1.3;
  box-shadow: 0 3px 10px rgba(15, 23, 42, 0.18);
}
</style>
