<script setup lang="ts">
import { computed } from "vue";
import { useRoute } from "vue-router";
import AnimalDecor from "./components/AnimalDecor.vue";
import LangPicker from "./components/LangPicker.vue";
import SeasonDecor from "./components/SeasonDecor.vue";
import ThemeDecor from "./components/ThemeDecor.vue";
import { useThemeStore } from "./stores/themeStore";

const route = useRoute();
const themeStore = useThemeStore();
// theme_role §D：whale（原版基线）保留 AnimalDecor 全幅线稿（内含 SeasonDecor）；
// 7 新主题改挂 ThemeDecor（半透渐变+粒子）,季节层独立挂最顶装饰档（全主题共存）。
const isWhale = computed(() => themeStore.theme === "whale");
// 自定义背景图（配置页上传）：有图时铺满全局、跨所有界面显示,并抑制该主题默认装饰层（取消后恢复）。
const customBgUrl = computed<string | null>(() => themeStore.customBg[themeStore.theme] ?? null);

// 悬浮控件会遮挡底部按钮（如测试页「下一题」），故不再放悬浮「回到首页」：
// 各页面头部已有返回/回到首页胶囊。仅登录页（注册已关闭）没有首页头部，
// 在其右上角（无内容区域）放一个语言选择器。
const AUTH_ROUTES = ["login"];
const showLangFab = computed(() => AUTH_ROUTES.includes(String(route.name)));
</script>

<template>
  <!-- 有自定义背景图：铺满全局、隐藏默认装饰（AnimalDecor/ThemeDecor + 季节层）。 -->
  <div
    v-if="customBgUrl"
    class="yg-custombg"
    aria-hidden="true"
    :style="{ backgroundImage: `url(${customBgUrl})` }"
  ></div>
  <template v-else>
    <AnimalDecor v-if="isWhale" />
    <template v-else>
      <ThemeDecor />
      <div class="yg-season-top" aria-hidden="true"><SeasonDecor /></div>
    </template>
  </template>
  <!-- 按 feature 键控重挂载：同路由仅改 :feature 参数时 Vue 会复用实例，导致题集/答案/scope 跨功能残留（审计修复·前端） -->
  <router-view :key="$route.params.feature ? `${String($route.name)}:${$route.params.feature}` : String($route.name)" />

  <LangPicker v-if="showLangFab" class="yg-lang-fab" />
</template>

<style scoped>
/* 自定义背景图层：全局 fixed 最底档,cover 铺满不拦截交互（跨所有界面显示）。 */
.yg-custombg {
  position: fixed;
  inset: 0;
  z-index: -1;
  pointer-events: none;
  background-size: cover;
  background-position: center;
  background-repeat: no-repeat;
}
/* 非 whale 主题的季节层容器：最顶装饰档,不拦截交互 */
.yg-season-top {
  position: fixed;
  inset: 0;
  z-index: -1;
  pointer-events: none;
}
/* 登录页专用：右上角语言选择器，该区域无交互内容，不会遮挡任何按钮 */
.yg-lang-fab {
  position: fixed;
  top: 14px;
  right: 14px;
  z-index: 30;
}
</style>
