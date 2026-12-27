import { createApp } from "vue";
import { createPinia } from "pinia";
import App from "./App.vue";
import router from "./router";
import { i18n } from "./i18n";
import { useThemeStore } from "./stores/themeStore";
import "./style.css";

const app = createApp(App);
app.use(createPinia());
useThemeStore(); // 启动即实例化：把持久化主题应用到 <html>，挂载前完成、不闪变
app.use(router);
app.use(i18n);
app.mount("#app");
