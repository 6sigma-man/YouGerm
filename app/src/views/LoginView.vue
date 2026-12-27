<script setup lang="ts">
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { useUserStore } from "../stores/userStore";
import BrandMark from "../components/BrandMark.vue";
import { errCode, errText } from "../utils/errors";
import type { User } from "../types";

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();

const username = ref("");
const password = ref("");
const loading = ref(false);
const error = ref("");

// 隐藏入口：连点标题 5 次进入管理员导入页
const logoClicks = ref(0);
let logoTimer: number | undefined;
function secretTap() {
  logoClicks.value++;
  window.clearTimeout(logoTimer);
  logoTimer = window.setTimeout(() => (logoClicks.value = 0), 1500);
  if (logoClicks.value >= 5) {
    logoClicks.value = 0;
    router.push({ name: "admin", params: { feature: "gender" } });
  }
}

async function submit() {
  error.value = "";
  if (!username.value.trim()) {
    error.value = t("auth.username") + "?";
    return;
  }
  loading.value = true;
  try {
    const u = await invoke<User>("login_user", {
      username: username.value,
      password: password.value,
    });
    userStore.setUser(u);
    // 阶段28：登录后校验累计使用时长并开启会话；普通账号超 30 分钟 → 提示后自动关闭
    try {
      await userStore.beginUsage();
    } catch (e2) {
      if (errCode(e2) === "TIME_LIMIT_EXCEEDED") {
        error.value = t("auth.timeLimitExceeded");
        void userStore.logout(); // 清除登录态，退出前不再属于已登录
        window.setTimeout(() => void invoke("exit_app").catch(() => {}), 3000);
        return;
      }
      throw e2;
    }
    router.replace({ name: "select" });
  } catch (e) {
    error.value = errCode(e) === "LOGIN_FAILED" ? t("auth.loginFailed") : errText(e);
  } finally {
    loading.value = false;
  }
}
</script>

<template>
  <div class="min-h-full flex items-center justify-center p-6">
    <form class="yg-card p-8 w-full max-w-sm flex flex-col gap-4" @submit.prevent="submit">
      <div class="flex flex-col items-center gap-1 select-none">
        <BrandMark :size="46" dots class="cursor-pointer" @click="secretTap" />
        <h1 class="yg-brand text-2xl" @click="secretTap">{{ t("app.title") }}</h1>
        <p class="text-center text-sm text-gray-500">{{ t("app.subtitle") }}</p>
      </div>

      <label class="flex flex-col gap-1 text-sm">
        <span class="text-gray-600">{{ t("auth.username") }}</span>
        <input
          v-model="username"
          class="border rounded-lg px-3 py-2 focus:outline-none focus:ring-2 focus:ring-blue-400"
          autocomplete="username"
        />
      </label>

      <label class="flex flex-col gap-1 text-sm">
        <span class="text-gray-600">{{ t("auth.password") }}</span>
        <input
          v-model="password"
          type="password"
          class="border rounded-lg px-3 py-2 focus:outline-none focus:ring-2 focus:ring-blue-400"
          autocomplete="current-password"
        />
      </label>

      <p v-if="error" class="text-red-600 text-sm">{{ error }}</p>

      <button
        type="submit"
        class="yg-press rounded-lg bg-blue-600 text-white py-2 font-medium disabled:opacity-50"
        :disabled="loading"
      >
        {{ loading ? t("common.loading") : t("auth.login") }}
      </button>
    </form>
  </div>
</template>
