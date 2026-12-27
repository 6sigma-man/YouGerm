// 结算特效偏好（阶段43）：控制「学完 / 测完」的 10 秒庆祝特效（动画 + 炸裂 + BGM）。
// 与 soundPref / keyPref 同口径：localStorage 持久化、默认开启。
// 声音另由 soundPref.soundOn 单独把关（特效开、声音关 = 静音动画），这里不重复判断。
import { ref, watch } from "vue";

const KEY = "yougerm.settlefx";

export const fxOn = ref(localStorage.getItem(KEY) !== "0");

watch(fxOn, (v) => localStorage.setItem(KEY, v ? "1" : "0"));

export function toggleFx() {
  fxOn.value = !fxOn.value;
}

/** 系统「减少动态效果」：命中时不放飞舞台，只留结果页（尊重无障碍设置，且省掉全屏抖动）。 */
export function prefersReducedMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;
}

/** 特效是否真该播：开关 + 无障碍一起判。调用方（ResultView/LearningView）用它决定挂不挂 FxStage。 */
export function shouldPlayFx(): boolean {
  return fxOn.value && !prefersReducedMotion();
}
