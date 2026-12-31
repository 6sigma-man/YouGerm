import { h } from "vue";
import { createRouter, createWebHistory, RouterView } from "vue-router";
import type { RouteRecordRaw } from "vue-router";
import { useUserStore } from "../stores/userStore";
import { useFeatureStore, isValidFeature } from "../stores/featureStore";
// 首屏仅需登录页(未登录第一屏),保持静态引入避免冷启动再多一次网络往返;
// 其余 21 视图改为路由级懒加载(动态 import),把 ~650KB 单包按路由拆成小 chunk:
// 冷启动首屏只解析入口+登录,dev 下 Vite 也不再一次性把全部视图模块走 HTTP 送首屏。
import LoginView from "../views/LoginView.vue";

// 这些工作区模块只服务「词义/拼写」玩法，复数识别（名词形态题）不开放；
// 首页已按 excludeFeatures 隐藏，此处再防一手直链访问。
const PLURAL_BLOCKED_MODULES = new Set(["listen", "dictate", "flash", "memory"]);

// 工作区：所有子模块路径带 :feature，进入时由全局守卫校验并写入 featureStore。
const workspaceChildren: RouteRecordRaw[] = [
  { path: "", name: "workspace", component: () => import("../views/HomeView.vue") },
  { path: "test", name: "test-config", component: () => import("../views/TestConfigView.vue") },
  { path: "test/run", name: "test-run", component: () => import("../views/TestView.vue") },
  { path: "test/result", name: "test-result", component: () => import("../views/ResultView.vue") },
  { path: "learning", name: "learning", component: () => import("../views/LearningView.vue") },
  // 单词审查（阶段51）：未审查/已审查 + 发音/书写两本错题；仅四类词义功能开放（同 export 口径）
  { path: "audit", name: "audit", component: () => import("../views/AuditView.vue") },
  // 单词导出（阶段49）：仅 noun/verb/adjective/special 四类开放，视图内再做一次守卫
  { path: "export", name: "export", component: () => import("../views/ExportView.vue") },
  // SRS 间隔复习（阶段33）：到期错题重练，不计时不计分
  { path: "review", name: "review", component: () => import("../views/ReviewView.vue") },
  // 听力/听写（阶段33 批次3）：仅 noun/verb/adjective/special 四功能开放
  { path: "listen", name: "listen", component: () => import("../views/ListenView.vue") },
  { path: "dictate", name: "dictate", component: () => import("../views/DictateView.vue") },
  // 听力闪卡（第④项）：三玩法播德/英/中发音 + 限时翻卡刷卡，gender 不适用
  { path: "flash", name: "flash", component: () => import("../views/FlashView.vue") },
  // 消消乐词义配对（阶段33 批次4):娱乐榜入口在 LeaderboardView「🎮」分区
  { path: "memory", name: "memory", component: () => import("../views/MemoryView.vue") },
  // 卡牌对战（阶段33 批次7）：5 功能皆可战（含 gender 冠词牌）
  { path: "battle", name: "battle", component: () => import("../views/BattleView.vue") },
  { path: "leaderboard", name: "leaderboard", component: () => import("../views/LeaderboardView.vue") },
  { path: "profile", name: "profile", component: () => import("../views/ProfileView.vue") },
  // 数据导入：仅管理员可访问
  { path: "admin", name: "admin", component: () => import("../views/AdminView.vue"), meta: { requiresAdmin: true } },
];

// 单词管理（阶段31）：全局功能，不依赖 :feature 作用域；写操作仅管理员。
const wordManageRoute: RouteRecordRaw = {
  path: "/words",
  name: "word-manage",
  component: () => import("../views/WordManageView.vue"),
  meta: { requiresAuth: true, requiresAdmin: true },
};

// 词库地图（阶段33 批次5）：全局页,内部自带功能 Tabs,登录用户可看
const wordMapRoute: RouteRecordRaw = {
  path: "/map",
  name: "word-map",
  component: () => import("../views/WordMapView.vue"),
  meta: { requiresAuth: true },
};

const routes: RouteRecordRaw[] = [
  { path: "/", redirect: { name: "select" } },
  { path: "/login", name: "login", component: LoginView, meta: { guestOnly: true } },
  // 注册功能已关闭（阶段28）：/register 重定向到登录页
  { path: "/register", redirect: { name: "login" } },
  // 登录后默认落到功能选择页
  { path: "/select", name: "select", component: () => import("../views/FunctionSelectView.vue"), meta: { requiresAuth: true } },
  wordManageRoute,
  wordMapRoute,
  // 性别说明（场景映射）：全局页，任何单词卡都可跳入并返回上一页
  { path: "/gender-guide", name: "gender-guide", component: () => import("../views/GenderGuideView.vue"), meta: { requiresAuth: true } },
  // 单词比对（阶段50）：全局页，上传 JSON 拼写列表与四类词库比对
  { path: "/compare", name: "compare", component: () => import("../views/CompareView.vue"), meta: { requiresAuth: true } },
  // 分级考试（CEFR A1-C1）：全局页，独立组卷与评分记录
  { path: "/placement-exam", name: "placement-exam", component: () => import("../views/PlacementExamView.vue"), meta: { requiresAuth: true } },
  // 项目介绍：全局只读页，分类展示全部功能与更新变动说明
  { path: "/about", name: "about", component: () => import("../views/AboutView.vue"), meta: { requiresAuth: true } },
  // 时间胶囊（阶段33 批次9）：全局页,登录用户可埋/可回看
  { path: "/capsules", name: "capsules", component: () => import("../views/CapsuleView.vue"), meta: { requiresAuth: true } },
  // 配置（阶段35）：发音体系切换,机器级偏好,全体登录用户可设
  { path: "/settings", name: "settings", component: () => import("../views/SettingsView.vue"), meta: { requiresAuth: true } },
  // 发音评测台：50 词逐词多引擎横向对比(全员,选型用)
  { path: "/voice-test", name: "voice-test", component: () => import("../views/VoiceTestView.vue"), meta: { requiresAuth: true } },
  // 旧首页重定向到功能选择
  { path: "/home", redirect: { name: "select" } },
  {
    path: "/f/:feature",
    // 运行时仅含 render（runtime-only 构建不编译 template 字符串，否则整段工作区空白）
    component: { render: () => h(RouterView) },
    meta: { requiresAuth: true, featureScope: true },
    children: workspaceChildren,
  },
];

const router = createRouter({
  history: createWebHistory(),
  routes,
});

// 路由守卫：登录校验 + :feature 合法性校验（合法则写入 featureStore）。
router.beforeEach(async (to) => {
  const userStore = useUserStore();
  // 阶段34·管理员持久登录：未登录时先等恢复尝试完成（进程内仅真正执行一次，无标记则立即 false）
  if (!userStore.isLoggedIn) await userStore.restoreAdminSession();
  if (to.meta.requiresAuth && !userStore.isLoggedIn) {
    return { name: "login" };
  }
  if (to.meta.guestOnly && userStore.isLoggedIn) {
    return { name: "select" };
  }
  // feature 作用域路由：校验 :feature 合法并持久化当前功能
  if (to.meta.featureScope) {
    const f = to.params.feature;
    if (!isValidFeature(f)) return { name: "select" };
    if (f === "plural" && to.name && PLURAL_BLOCKED_MODULES.has(String(to.name))) {
      return { name: "workspace", params: { feature: f } };
    }
    // 单词导出/单词审查仅四类词义功能开放（gender/plural 与 noun 同源，不单列）
    if ((to.name === "export" || to.name === "audit") && (f === "gender" || f === "plural")) {
      return { name: "workspace", params: { feature: f } };
    }
    useFeatureStore().setFeature(f);
  }
  if (to.meta.requiresAdmin && !userStore.isAdmin) {
    // 带 :feature 的路径回对应工作区；全局路径（如 /words）回功能选择页
    return to.params.feature
      ? { name: "workspace", params: { feature: to.params.feature } }
      : { name: "select" };
  }
  return true;
});

export default router;
