// 全局声音偏好（阶段32）：一个开关同时控制「答题动物音效」与「单词自动发音」。
// 学习/测试模式共用，状态持久化 localStorage，默认开。
import { ref } from "vue";

const KEY = "yougerm.autosound";

export const soundOn = ref(localStorage.getItem(KEY) !== "0");

export function toggleSound() {
  soundOn.value = !soundOn.value;
  localStorage.setItem(KEY, soundOn.value ? "1" : "0");
  if (!soundOn.value && typeof window !== "undefined" && "speechSynthesis" in window) {
    window.speechSynthesis.cancel();
  }
}
