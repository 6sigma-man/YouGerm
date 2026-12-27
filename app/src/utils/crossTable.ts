import { ref, watch } from "vue";

/** 跨表查询开关（默认关闭）：全局共享，所有场景界面同步。 */
const STORAGE_KEY = "yougerm_cross_table";

function loadInitial(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

export const crossTable = ref<boolean>(loadInitial());

watch(crossTable, (on) => {
  try {
    localStorage.setItem(STORAGE_KEY, on ? "1" : "0");
  } catch {
    // 隐私模式下 localStorage 不可用时仅保持内存状态
  }
});

export function toggleCrossTable() {
  crossTable.value = !crossTable.value;
}
