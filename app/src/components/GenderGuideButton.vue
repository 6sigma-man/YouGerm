<script setup lang="ts">
/** 单词卡通用入口：就地弹出「性别与场景映射」说明框，关闭后留在当前页。 */
import { onMounted, onUnmounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import GenderGuideContent from "./GenderGuideContent.vue";

withDefaults(defineProps<{ compact?: boolean }>(), { compact: false });

const { t } = useI18n();
const show = ref(false);
const previousOverflow = ref("");

function openGuide() {
  previousOverflow.value = document.body.style.overflow;
  document.body.style.overflow = "hidden";
  show.value = true;
}

function closeGuide() {
  if (!show.value) return;
  show.value = false;
  document.body.style.overflow = previousOverflow.value;
}

function onKeydown(e: KeyboardEvent) {
  if (e.key === "Escape") closeGuide();
}

onMounted(() => window.addEventListener("keydown", onKeydown));
onUnmounted(() => {
  window.removeEventListener("keydown", onKeydown);
  if (show.value) document.body.style.overflow = previousOverflow.value;
});
</script>

<template>
  <button
    type="button"
    class="yg-pill yg-press inline-flex items-center gap-1 border border-emerald-200 bg-emerald-50 text-emerald-700 hover:bg-emerald-100"
    :class="compact ? 'px-2.5 py-1 text-xs' : 'px-3 py-1.5 text-sm'"
    :title="t('genderGuide.buttonHint')"
    @click.stop.prevent="openGuide"
  >
    <span aria-hidden="true">📖</span>
    <span>{{ t("genderGuide.button") }}</span>
  </button>

  <Teleport to="body">
    <div
      v-if="show"
      class="fixed inset-0 z-[100] flex items-center justify-center bg-slate-950/55 p-3 sm:p-6"
      @click.self="closeGuide"
    >
      <div
        class="yg-card flex flex-col w-full max-w-5xl max-h-[88vh] overflow-hidden"
        role="dialog"
        aria-modal="true"
        :aria-label="t('genderGuide.title')"
      >
        <header class="flex items-center justify-between gap-3 px-4 sm:px-5 py-3 border-b border-slate-200/80">
          <h2 class="font-bold text-base sm:text-lg text-slate-800">📖 {{ t("genderGuide.title") }}</h2>
          <button class="yg-pill yg-press shrink-0" @click="closeGuide">✕ {{ t("common.close") }}</button>
        </header>
        <div class="overflow-y-auto p-4 sm:p-5">
          <GenderGuideContent />
        </div>
      </div>
    </div>
  </Teleport>
</template>
