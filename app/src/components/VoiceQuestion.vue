<script setup lang="ts">
// 语音题面（阶段33 批次3）：听力/听写共用的「听角色读词」区——
// 鲸鱼可反复点听、盲听阶段不显示音标防透题、听写可选「慢速再听」;揭晓后展示完整词形、音标与含义。
import { useI18n } from "vue-i18n";
import { message } from "../utils/notify";
import WhaleSpeaker from "./WhaleSpeaker.vue";
import GenderGuideButton from "./GenderGuideButton.vue";
import { speakGermanFile, shouldWarnNoVoice } from "../utils/tts";

const props = withDefaults(
  defineProps<{
    /** 德语单词本体(朗读用;未揭晓前界面不显示词形) */
    word: string;
    /** 音频体系 key（`<表>_<id>`,阶段35;缺省走系统语音） */
    audioKey?: string | null;
    /** 音标(仅揭晓后显示，盲听阶段不提示) */
    ipa?: string;
    /** 含义(揭晓区显示) */
    meaning?: string;
    /** 是否已揭晓 */
    revealed: boolean;
    /** 是否显示慢速再听按钮(听写) */
    showSlow?: boolean;
  }>(),
  { ipa: "", meaning: "", showSlow: false, audioKey: null },
);

const { t } = useI18n();

function slowReplay() {
  const r = speakGermanFile(props.word, props.audioKey, {}, { slow: true });
  if (r !== "ok" && shouldWarnNoVoice()) message.warning(t("tts.noVoice"));
}
</script>

<template>
  <div class="flex flex-col items-center gap-3">
    <WhaleSpeaker :word="word" :audio-key="audioKey" />

    <div class="flex items-center gap-2">
      <p class="text-sm text-gray-500">{{ t("voice.hint") }}</p>
      <GenderGuideButton compact />
      <button
        v-if="showSlow"
        class="yg-pill yg-press text-sm"
        :title="t('dictate.slow')"
        @click="slowReplay"
      >
        🐢 {{ t("dictate.slow") }}
      </button>
    </div>

    <!-- 揭晓区：完整词形 + 含义 -->
    <div
      v-if="revealed"
      class="w-full max-w-xl text-center rounded-2xl bg-white/90 border border-slate-200 shadow-sm px-4 py-3"
    >
      <div class="text-xl font-bold text-slate-800">{{ word }}</div>
      <div class="text-sm text-slate-500 mt-0.5" v-if="ipa"><span class="yg-ipa">{{ ipa }}</span></div>
      <div class="text-base text-emerald-700 mt-1" v-if="meaning">{{ meaning }}</div>
    </div>
  </div>
</template>

<style scoped>
/* 与 ContentCard 音标同款等宽细体 */
.yg-ipa {
  font-family: "Segoe UI", system-ui, sans-serif;
  letter-spacing: 0.02em;
}
</style>
