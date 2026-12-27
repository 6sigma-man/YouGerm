<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useUserStore } from "../stores/userStore";

/** 使用时长倒计时胶囊（阶段28）：仅普通账号（非管理员）登录后显示，剩余 ≤5 分钟转警示色。 */
const { t } = useI18n();
const userStore = useUserStore();

const text = computed(() => {
  const s = Math.max(userStore.remaining, 0);
  const m = Math.floor(s / 60);
  return t("usage.remaining", { m, s: s % 60 });
});

const urgent = computed(() => userStore.remaining <= 5 * 60);
</script>

<template>
  <span
    v-if="userStore.showCountdown"
    class="px-3 py-1 rounded-full text-xs font-semibold tabular-nums border"
    :class="
      urgent
        ? 'bg-red-50 text-red-600 border-red-200'
        : 'bg-violet-50 text-violet-700 border-violet-200'
    "
    :title="t('usage.limitTip')"
  >
    ⏱ {{ text }}
  </span>
</template>
