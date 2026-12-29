import { defineStore } from "pinia";
import { ref, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { message } from "../utils/notify";
import type { User, UsageInfo } from "../types";
import { i18n } from "../i18n";

/**
 * 用户与使用时长 store（阶段28）。
 * - 普通用户登录态不持久化：每次打开应用必须先登录（时间超限重开也被 begin_usage 拦截）。
 * - 管理员持久登录（阶段34，用户裁定）：仅管理员 id 写入 localStorage；关程序不退出登录则下次打开
 *   由路由守卫调 get_user 后台复核管理员身份后自动恢复会话（普通用户/篡改 id 均被后端拒绝）。
 * - 登录后 begin_usage 校验累计时长并开会话；普通用户与临时管理员倒计时到 0 自动结算并退出应用。
 * - 心跳每 10s 刷新 last_tick：进程被强杀时长按心跳截止统计；正常关窗/退出由 Rust 端兜底结算全量时长。
 */
export const useUserStore = defineStore("user", () => {
  const user = ref<User | null>(null);

  /** 管理员持久登录标记键：仅存用户 id，真实身份以后端 get_user 复核为准。 */
  const ADMIN_SESSION_KEY = "yg_admin_session";

  // 使用时长状态
  const sessionId = ref(0);
  const remaining = ref(-1); // 剩余可用秒数；-1 = 不限时（管理员）
  let tickTimer: number | undefined;
  let beatTimer: number | undefined;
  let warned = false;

  const isLoggedIn = computed(() => user.value !== null);
  const userId = computed(() => user.value?.id ?? null);
  const username = computed(() => user.value?.username ?? "");
  const isAdmin = computed(() => user.value?.isAdmin ?? false);
  /** 是否需要在头部展示倒计时（限时账号且已开会话；临时管理员同样展示） */
  const showCountdown = computed(
    () => isLoggedIn.value && remaining.value >= 0 && sessionId.value > 0,
  );

  function setUser(u: User) {
    user.value = u;
    // 阶段34：管理员登录写持久标记；普通用户登录清残留标记（防旧管理员标记混登）
    if (u.isAdmin) localStorage.setItem(ADMIN_SESSION_KEY, String(u.id));
    else localStorage.removeItem(ADMIN_SESSION_KEY);
  }

  /** 启动时恢复管理员会话（每进程仅尝试一次）：后端复核非管理员/失败则清标记回登录页。 */
  let restoring: Promise<boolean> | null = null;
  function restoreAdminSession(): Promise<boolean> {
    if (restoring) return restoring;
    restoring = (async () => {
      const id = Number(localStorage.getItem(ADMIN_SESSION_KEY));
      if (!id) return false;
      try {
        const u = await invoke<User>("get_user", { userId: id });
        user.value = u;
        // 管理员不限时但仍记录使用时长（与普通登录同流程）
        await beginUsage();
        return true;
      } catch {
        localStorage.removeItem(ADMIN_SESSION_KEY);
        user.value = null;
        return false;
      }
    })();
    return restoring;
  }

  /** 登录成功后调用：校验累计时长并开启使用会话。超限时抛 TIME_LIMIT_EXCEEDED（由调用方提示并退出）。 */
  async function beginUsage(): Promise<UsageInfo> {
    const info = await invoke<UsageInfo>("begin_usage", { userId: user.value?.id ?? 0 });
    sessionId.value = info.sessionId;
    // 后端对永久管理员返回 -1（不限时），普通用户与临时管理员返回剩余秒数。
    // 不限时仍需起定时器：tick 对 remaining<0 直接返回，beatTimer 继续每 10s 心跳，
    // 否则会话被强杀时 last_tick 停在开会话那一刻，使用时长统计严重偏小。
    remaining.value = info.remainingSeconds;
    startTimers();
    return info;
  }

  function startTimers() {
    stopTimers();
    warned = false;
    tickTimer = window.setInterval(() => {
      if (remaining.value < 0) return;
      remaining.value -= 1;
      if (remaining.value <= 60 && !warned) {
        warned = true;
        message.warning(i18n.global.t("usage.warnSoon"), { duration: 5000 });
      }
      if (remaining.value <= 0) void expireAndExit();
    }, 1000);
    beatTimer = window.setInterval(() => {
      if (sessionId.value > 0) {
        void invoke("touch_usage", { sessionId: sessionId.value }).catch(() => {});
      }
    }, 10000);
  }

  function stopTimers() {
    window.clearInterval(tickTimer);
    window.clearInterval(beatTimer);
    tickTimer = undefined;
    beatTimer = undefined;
  }

  /** 到时：结算本次时长 → 提示 → 3 秒后自动关闭应用（给用户看到提示） */
  async function expireAndExit() {
    stopTimers();
    await endSession();
    message.error(i18n.global.t("usage.expired"), { duration: 2800 });
    window.setTimeout(() => void invoke("exit_app").catch(() => {}), 3000);
  }

  async function endSession() {
    if (sessionId.value > 0) {
      try {
        await invoke("end_usage", { sessionId: sessionId.value });
      } catch {
        /* 结算失败不阻塞退出/登出 */
      }
      sessionId.value = 0;
    }
    remaining.value = -1;
  }

  /** 退出登录：先同步清登录态与持久标记（避免路由守卫与异步结算竞态），再测算并记录本次使用时长 */
  async function logout() {
    stopTimers();
    user.value = null;
    localStorage.removeItem(ADMIN_SESSION_KEY); // 主动登出才清标记；仅关程序保留
    await endSession();
  }

  return {
    user,
    isLoggedIn,
    userId,
    username,
    isAdmin,
    showCountdown,
    sessionId,
    remaining,
    setUser,
    beginUsage,
    restoreAdminSession,
    logout,
  };
});
