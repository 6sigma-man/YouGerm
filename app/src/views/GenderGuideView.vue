<script setup lang="ts">
/**
 * 性别说明完整页：保留给功能选择入口使用；单词卡上的入口走 GenderGuideButton 弹窗。
 */
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { GENDER_SCENES } from "../utils/genderGuide";
import GenderGuideContent from "../components/GenderGuideContent.vue";

const router = useRouter();
const { t } = useI18n();

function back() {
  if (window.history.length > 1) router.back();
  else void router.push({ name: "select" });
}
</script>

<template>
  <div class="min-h-full flex flex-col bg-slate-100">
    <header class="flex items-center justify-between px-4 sm:px-6 py-3 bg-white shadow-sm sticky top-0 z-10">
      <button class="yg-pill" @click="back">← {{ t("common.back") }}</button>
      <h2 class="font-bold text-lg text-slate-800">📖 {{ t("genderGuide.title") }}</h2>
      <span class="yg-pill text-sm">{{ GENDER_SCENES.length }}</span>
    </header>

    <main class="flex-1 p-4 sm:p-6 max-w-5xl mx-auto w-full">
      <GenderGuideContent />
    </main>
  </div>
</template>
