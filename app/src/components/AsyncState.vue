<script setup lang="ts">
// 列表三态（阶段38）：加载骨架 / 错误重试 / 空态 一套组件，统一各列表页观感与可达性。
// 用法：<AsyncState :loading :error :empty @retry="load"><列表/></AsyncState>（默认插槽只承载"有数据"态）。
import { useI18n } from "vue-i18n";

const { t } = useI18n();

withDefaults(
  defineProps<{
    loading: boolean;
    error?: string | null;
    empty: boolean;
    /** 空态文案（默认读 common.empty） */
    emptyText?: string;
    /** 重试按钮文案（默认读 common.retry） */
    retryText?: string;
    /** 骨架卡数量 */
    skeleton?: number;
  }>(),
  { error: null, emptyText: "", retryText: "", skeleton: 3 },
);

defineEmits<{ retry: [] }>();
</script>

<template>
  <div v-if="loading" class="space-y-2" role="status" aria-busy="true">
    <div v-for="i in skeleton" :key="i" class="yg-card p-4 animate-pulse">
      <div class="h-3.5 w-1/3 rounded bg-slate-200"></div>
      <div class="mt-2 h-3 w-2/3 rounded bg-slate-100"></div>
    </div>
  </div>

  <div v-else-if="error" class="yg-card p-5 text-center">
    <p class="text-sm text-red-600 break-all">{{ error }}</p>
    <button class="yg-pill yg-press mt-3" @click="$emit('retry')">↻ {{ retryText || t("common.retry") }}</button>
  </div>

  <p v-else-if="empty" class="text-center text-gray-400 py-8">{{ emptyText || t("common.empty") }}</p>

  <slot v-else />
</template>
