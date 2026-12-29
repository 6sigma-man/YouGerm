<script setup lang="ts">
// 到期胶囊庆祝弹窗（阶段33 批次9）：角色衔胶囊游来,点击拆开 → 展示未来的信。
// 每拆开一封即 mark_capsule_opened（弹窗只弹一次）;多封按序「拆开下一封」。
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import type { CapsuleDto } from "../types";
import { playCorrect } from "../utils/voiceSfx";
import { formatDbDate } from "../utils/time";
import ThemeCharacter from "./ThemeCharacter.vue";

const props = defineProps<{ capsules: CapsuleDto[]; userId: number }>();
const emit = defineEmits<{ cleared: [] }>();

const { t } = useI18n();
const idx = ref(0);
const openedNow = ref(false);

const current = ref<CapsuleDto | null>(props.capsules[0] ?? null);
const remaining = ref(props.capsules.length);

function fmt(sec: number) {
  return new Date(sec * 1000).toLocaleDateString();
}

async function tear() {
  if (openedNow.value || !current.value) return;
  openedNow.value = true;
  playCorrect();
  try {
    await invoke("mark_capsule_opened", { userId: props.userId, capsuleId: current.value.id });
  } catch {
    /* 标记失败不遮挡阅读 */
  }
}

function next() {
  if (idx.value + 1 >= props.capsules.length) {
    emit("cleared");
    return;
  }
  idx.value += 1;
  current.value = props.capsules[idx.value];
  remaining.value = props.capsules.length - idx.value;
  openedNow.value = false;
}
</script>

<template>
  <div v-if="current" class="fixed inset-0 z-50 grid place-items-center bg-slate-900/55 backdrop-blur-sm p-4">
    <div class="yg-card max-w-md w-full p-6 text-center overflow-hidden relative">
      <!-- 未拆：角色衔胶囊（上下浮动动画;theme_role §C 换当前主题角色,bubble 态,whale 与原图一致） -->
      <template v-if="!openedNow">
        <div class="yg-capsail yg-capsail--wrap mb-2">
          <ThemeCharacter size="bubble" class="yg-capsail--char" />
          <!-- 衔接口 overlay：金色药丸 + 呼吸光（与原坐标一致,叠于角色左下口前） -->
          <svg class="yg-capsail--capsule" width="150" height="96" viewBox="0 0 210 150" aria-hidden="true">
            <g class="yg-capsule">
              <rect x="16" y="96" width="34" height="18" rx="9" fill="#fbbf24" stroke="#b45309" stroke-width="2.4" />
              <path d="M33 96v18" stroke="#b45309" stroke-width="2" />
              <circle cx="25" cy="102" r="1.8" fill="#fff7ed" />
            </g>
          </svg>
        </div>
        <h3 class="text-xl font-bold text-slate-800">⏳ {{ t("capsule.found", { n: remaining }) }}</h3>
        <p class="text-sm text-slate-500 mt-1.5">{{ t("capsule.foundHint") }}</p>
        <button class="mt-5 px-6 py-3 rounded-xl bg-amber-500 text-white font-bold yg-press" @click="tear">
          ✂️ {{ t("capsule.open") }}
        </button>
      </template>

      <!-- 已拆：展示那封给未来的信 -->
      <template v-else>
        <div class="text-5xl mb-2">💌</div>
        <h3 class="text-lg font-bold text-slate-800">{{ t("capsule.from", { d: formatDbDate(current.createdAt) }) }}</h3>
        <div class="yg-letter text-left text-sm text-slate-700 whitespace-pre-wrap mt-3 max-h-64 overflow-y-auto">
          {{ current.note }}
        </div>
        <p class="text-xs text-slate-400 mt-2">{{ t("capsule.dueLabel", { d: fmt(current.openAt) }) }}</p>
        <button class="mt-4 px-6 py-2.5 rounded-xl bg-amber-500 text-white font-bold yg-press" @click="next">
          {{ idx + 1 < capsules.length ? `✂️ ${t("capsule.next")}` : t("capsule.done") }}
        </button>
      </template>
    </div>
  </div>
</template>

<style scoped>
/* 角色衔胶囊容器：固定 150×96,角色图与衔接口 overlay 叠合 */
.yg-capsail--wrap {
  position: relative;
  width: 150px;
  height: 96px;
  margin: 0 auto;
}
.yg-capsail--char {
  display: block;
  width: 100%;
  height: 100%;
}
.yg-capsail--capsule {
  position: absolute;
  inset: 0;
  pointer-events: none;
}
/* 鲸鱼衔胶囊浮动（两层同节奏,如衔物共体） */
.yg-capsail--char svg,
.yg-capsail--capsule {
  animation: yg-capsail 2.6s ease-in-out infinite;
}
@keyframes yg-capsail {
  0%,
  100% {
    transform: translateY(0) rotate(-1.5deg);
  }
  50% {
    transform: translateY(-8px) rotate(1.5deg);
  }
}
/* 胶囊呼吸光 */
.yg-capsule {
  transform-box: fill-box;
  transform-origin: center;
  animation: yg-capsule-pulse 1.4s ease-in-out infinite;
}
@keyframes yg-capsule-pulse {
  0%,
  100% {
    transform: scale(1);
    opacity: 1;
  }
  50% {
    transform: scale(1.12);
    opacity: 0.85;
  }
}
/* 信纸质感 */
.yg-letter {
  background: linear-gradient(180deg, #fffbeb, #fef3c7);
  border: 1px solid #fde68a;
  border-radius: 12px;
  padding: 14px 16px;
}
</style>
