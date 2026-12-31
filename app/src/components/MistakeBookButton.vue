<script setup lang="ts">
// 错题本卡片旁的「查看错题」小按钮：打开该模式错题单词清单，支持逐词/整表复制粘贴。
// 后端 list_mistake_words 与选块计数、错题本出题完全同口径：
// listen_progress(user_id, feature, mode, last_wrong <> '') ⋈ 当前功能合并词表。
import { ref, computed } from "vue";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { copyText } from "../utils/clipboard";
import { errText } from "../utils/errors";
import { message } from "../utils/notify";
import { useUserStore } from "../stores/userStore";

interface MistakeWord {
  id: number;
  germanWord: string;
  gender?: string | null;
  phonetic?: string | null;
  meaningZh?: string | null;
  meaningEn?: string | null;
  module?: string | null;
  lastWrong: string;
  updatedAt?: string | null;
}

const props = defineProps<{
  feature: string;
  mode: "learn" | "test" | "listen" | "dictate" | "flash" | "audit_voice" | "audit_write";
  /** 错题本显示名（如「学习错题本」「听力错题本」） */
  label: string;
  /** 卡片上的当前错题数，用于弹窗标题展示 */
  count?: number | null;
}>();

const { t } = useI18n();
const userStore = useUserStore();
const open = ref(false);
const loading = ref(false);
const error = ref("");
const items = ref<MistakeWord[]>([]);
const copied = ref("");
let reqSeq = 0;

/** 纯词表：每行一个德语单词，最方便直接粘贴到其他工具 */
const plain = computed(() => items.value.map((i) => i.germanWord).join("\n"));

function meaningOf(i: MistakeWord): string {
  return [i.meaningZh, i.meaningEn].filter(Boolean).join(" / ");
}

async function openList() {
  open.value = true;
  const seq = ++reqSeq;
  loading.value = true;
  error.value = "";
  copied.value = "";
  try {
    const list = await invoke<MistakeWord[]>("list_mistake_words", {
      feature: props.feature,
      mode: props.mode,
      userId: userStore.userId ?? 0,
    });
    if (seq === reqSeq) items.value = list;
  } catch (e) {
    if (seq === reqSeq) {
      error.value = errText(e);
      items.value = [];
    }
  } finally {
    if (seq === reqSeq) loading.value = false;
  }
}

function close() {
  reqSeq += 1;
  open.value = false;
}

async function copyOne(i: MistakeWord) {
  try {
    await copyText(i.germanWord);
    copied.value = String(i.id);
    message.success(t("mistake.copied"));
  } catch {
    message.error(t("mistake.copyFailed"));
  }
}

async function copyAll() {
  if (!plain.value) return;
  try {
    await copyText(plain.value);
    copied.value = "all";
    message.success(t("mistake.copied"));
  } catch {
    message.error(t("mistake.copyFailed"));
  }
}
</script>

<template>
  <button
    type="button"
    class="yg-mistake-view-btn"
    :title="t('mistake.viewList')"
    @click.stop="openList"
  >
    👁 {{ t("mistake.viewList") }}
  </button>

  <Teleport to="body">
    <div v-if="open" class="yg-mistake-mask" @click.self="close">
      <div class="yg-mistake-modal" role="dialog" aria-modal="true">
        <div class="yg-mistake-modal__head">
          <div class="min-w-0">
            <h3 class="yg-mistake-modal__title">📕 {{ label }} · {{ t("mistake.listTitle") }}</h3>
            <p class="yg-mistake-modal__sub">
              {{ t("common.total", { n: count ?? items.length }) }}
            </p>
          </div>
          <button type="button" class="yg-mistake-modal__close" @click="close">✕</button>
        </div>

        <p v-if="error" class="yg-mistake-modal__error">{{ error }}</p>
        <p v-else-if="loading" class="yg-mistake-modal__empty">{{ t("common.loading") }}</p>
        <p v-else-if="!items.length" class="yg-mistake-modal__empty">{{ t("mistake.empty") }}</p>

        <template v-else>
          <div class="yg-mistake-modal__tools">
            <button type="button" class="yg-mistake-modal__copy" @click="copyAll">
              {{ copied === "all" ? "✓ " + t("mistake.copied") : "⧉ " + t("mistake.copyAll") }}
            </button>
          </div>

          <div class="yg-mistake-modal__list">
            <div v-for="i in items" :key="i.id" class="yg-mistake-row">
              <div class="min-w-0 flex-1">
                <div class="flex items-baseline gap-2 flex-wrap">
                  <span class="yg-mistake-row__word">{{ i.germanWord }}</span>
                  <span v-if="i.gender" class="yg-mistake-row__gender">{{ i.gender }}</span>
                  <span v-if="i.phonetic" class="yg-mistake-row__ipa">{{ i.phonetic }}</span>
                </div>
                <div v-if="meaningOf(i)" class="yg-mistake-row__meaning">{{ meaningOf(i) }}</div>
                <div v-if="i.lastWrong" class="yg-mistake-row__wrong">
                  {{ t("mistake.lastWrong") }}: {{ i.lastWrong }}
                </div>
              </div>
              <button
                type="button"
                class="yg-mistake-row__copy"
                :title="t('mistake.copyOne')"
                @click="copyOne(i)"
              >
                {{ copied === String(i.id) ? "✓" : "⧉" }}
              </button>
            </div>
          </div>

          <div class="yg-mistake-modal__plain">
            <p class="text-xs text-slate-500 mb-1">{{ t("mistake.plainHint") }}</p>
            <textarea :value="plain" readonly rows="4" class="yg-mistake-modal__textarea"></textarea>
          </div>
        </template>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.yg-mistake-view-btn {
  padding: 3px 9px;
  border-radius: 999px;
  border: 1px solid #ddd6fe;
  background: #f5f3ff;
  color: #6d28d9;
  font-size: 11px;
  font-weight: 600;
  line-height: 1.4;
  cursor: pointer;
  white-space: nowrap;
  transition: background 0.12s ease, border-color 0.12s ease;
}
.yg-mistake-view-btn:hover {
  background: #ede9fe;
  border-color: #c4b5fd;
}
.yg-mistake-mask {
  position: fixed;
  inset: 0;
  z-index: 10001;
  background: rgba(15, 23, 42, 0.45);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 16px;
}
.yg-mistake-modal {
  width: 100%;
  max-width: 560px;
  max-height: 82vh;
  overflow: auto;
  background: #fff;
  border-radius: 16px;
  box-shadow: 0 20px 60px rgba(0, 0, 0, 0.28);
  padding: 18px 20px 16px;
}
.yg-mistake-modal__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 10px;
}
.yg-mistake-modal__title {
  font-size: 16px;
  font-weight: 700;
  color: #1f2937;
}
.yg-mistake-modal__sub {
  font-size: 12px;
  color: #64748b;
  margin-top: 2px;
}
.yg-mistake-modal__close {
  flex: none;
  width: 28px;
  height: 28px;
  border-radius: 8px;
  color: #64748b;
  font-size: 14px;
}
.yg-mistake-modal__close:hover {
  background: #f1f5f9;
}
.yg-mistake-modal__error {
  font-size: 13px;
  color: #dc2626;
  padding: 8px 0;
}
.yg-mistake-modal__empty {
  font-size: 13px;
  color: #94a3b8;
  text-align: center;
  padding: 24px 0;
}
.yg-mistake-modal__tools {
  display: flex;
  justify-content: flex-end;
  margin-bottom: 8px;
}
.yg-mistake-modal__copy {
  padding: 5px 12px;
  border-radius: 9px;
  background: #7c3aed;
  color: #fff;
  font-size: 12px;
  font-weight: 600;
}
.yg-mistake-modal__copy:hover {
  filter: brightness(1.08);
}
.yg-mistake-modal__list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 320px;
  overflow: auto;
  padding-right: 2px;
}
.yg-mistake-row {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 10px;
  border: 1px solid #e2e8f0;
  border-radius: 10px;
  background: #fafaff;
}
.yg-mistake-row__word {
  font-size: 14px;
  font-weight: 700;
  color: #0f172a;
  overflow-wrap: anywhere;
}
.yg-mistake-row__gender {
  padding: 0 5px;
  border-radius: 5px;
  background: #ede9fe;
  color: #6d28d9;
  font-size: 10px;
  font-weight: 600;
}
.yg-mistake-row__ipa {
  font-size: 11px;
  color: #94a3b8;
}
.yg-mistake-row__meaning {
  font-size: 11px;
  color: #475569;
  margin-top: 3px;
}
.yg-mistake-row__wrong {
  font-size: 11px;
  color: #b45309;
  margin-top: 2px;
}
.yg-mistake-row__copy {
  flex: none;
  width: 24px;
  height: 24px;
  border-radius: 6px;
  color: #64748b;
  font-size: 12px;
}
.yg-mistake-row__copy:hover {
  background: #ede9fe;
  color: #6d28d9;
}
.yg-mistake-modal__plain {
  margin-top: 10px;
}
.yg-mistake-modal__textarea {
  width: 100%;
  padding: 7px 9px;
  border: 1px solid #e2e8f0;
  border-radius: 9px;
  background: #f8fafc;
  font-size: 11px;
  line-height: 1.6;
  resize: vertical;
}
</style>
