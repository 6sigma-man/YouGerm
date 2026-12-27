// 全局快捷键偏好（阶段38）：学习/测试模式共用「1/2/3 作答、←/→ 切题、空格发音」等键盘操作。
// 与 soundPref 同口径：持久化 localStorage，默认开启；关闭后 useHotkeys 直接不挂监听。
import { ref, watch } from "vue";

const KEY = "yougerm.hotkeys";

export const hotkeysOn = ref(localStorage.getItem(KEY) !== "0");

watch(hotkeysOn, (v) => localStorage.setItem(KEY, v ? "1" : "0"));

export function toggleHotkeys() {
  hotkeysOn.value = !hotkeysOn.value;
}
