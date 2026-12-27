<script setup lang="ts">
// 三语音色试听台：语言→发音体系→音色 三级树，同批 50 词逐音色按需试听（synthesize_word 命中缓存即秒回）。
// 与后端 voices.rs layout / render_voice_sids 同步:de→Supertonic(10) · en→Supertonic(10)+Kokoro(10) · zh→VITS(1)+Kokoro(10)。
// 每音色试听对应语言的文本(de→german_word / en→meaning_en / zh→meaning_zh),未就位引擎自动提示无音,系统语音保底。
import { onMounted, ref, computed } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { message } from "../utils/notify";
import BrandMark from "../components/BrandMark.vue";
import {
  audioKeyOf,
  auditionLang,
  auditionSystem,
  shouldWarnNoVoice,
  type SpeakLang,
} from "../utils/tts";
import {
  allVoiceCombos,
  comboKey,
  ENGINE_META,
  getVoiceLikes,
  LANG_ENGINES,
  LANG_META,
  setVoiceLikes,
  voiceDisplayName,
  voiceSids,
  voiceWarnNote,
  type SynthEngine,
} from "../utils/voiceTree";
import type { VoiceTestWord } from "../types";

const { t } = useI18n();
const router = useRouter();

const words = ref<VoiceTestWord[]>([]);
const loading = ref(true);
const UMLAUT = /[äöüßÄÖÜ]/;
const LANGS: SpeakLang[] = ["de", "en", "zh"];
// 已知合成失败的音色键 `${idx}|lang|engine|sid`（组件缺失/进程失败时标记,按钮转灰）。
const missing = ref<Set<string>>(new Set());
const busy = ref<string | null>(null); // 正在合成的音色键

let audio: HTMLAudioElement | null = null;
let token = 0; // 打断守卫:新播放使旧的异步序列作废

function stop() {
  token += 1;
  if (audio) {
    audio.pause();
    audio = null;
  }
}

function markMissing(mk: string) {
  missing.value.add(mk);
  missing.value = new Set(missing.value);
}

/** 播放 data URL,播完(或被新播放打断)后 resolve 是否自然播完。 */
function playUrl(url: string, my: number): Promise<boolean> {
  return new Promise<boolean>((resolve) => {
    if (audio) audio.pause();
    audio = new Audio(url);
    audio.volume = 1;
    audio.onended = () => resolve(my === token);
    audio.onerror = () => resolve(false);
    void audio!.play().catch(() => resolve(false));
  });
}

/** 音色键:词序号 + 语言·引擎·音色。 */
const vkey = (idx: number, lang: SpeakLang, engine: SynthEngine, sid: number) =>
  `${idx}|${comboKey(lang, engine, sid)}`;

/** 取某词某语言的合成文本(de→german_word / en→meaning_en / zh→meaning_zh)。 */
function textFor(w: VoiceTestWord, lang: SpeakLang): string | null {
  if (lang === "en") return w.meaningEn || null;
  if (lang === "zh") return w.meaningZh || null;
  return w.germanWord || null;
}

/** 按需试听某词·某语言·某引擎·某音色(合成不可用标记 missing 并返回 false)。 */
async function auditionVoice(
  w: VoiceTestWord,
  idx: number,
  lang: SpeakLang,
  engine: SynthEngine,
  sid: number,
  seqToken?: number,
): Promise<boolean> {
  const text = textFor(w, lang);
  if (!text) return false;
  const mk = vkey(idx, lang, engine, sid);
  busy.value = mk;
  const key = audioKeyOf(w.feature, w.id);
  let url: string | null = null;
  try {
    url = await auditionLang(text, lang, engine, sid, key);
  } finally {
    if (busy.value === mk) busy.value = null;
  }
  if (seqToken !== undefined && seqToken !== token) return false;
  if (!url) {
    markMissing(mk);
    return false;
  }
  const my = seqToken ?? ++token;
  return playUrl(url, my);
}

/** 点击逐条播放:试听某音色(无文本提示缺义,合成失败提示无音)。 */
async function clickVoice(
  w: VoiceTestWord,
  idx: number,
  lang: SpeakLang,
  engine: SynthEngine,
  sid: number,
) {
  stop();
  if (!textFor(w, lang)) {
    message.info(t("voice.noMeaning"));
    return;
  }
  const ok = await auditionVoice(w, idx, lang, engine, sid);
  if (!ok) message.info(t("voice.missing"));
}

/** 顺序播放该词的整棵音色树(缺义语言跳过、失败音色跳过,可随时打断)。 */
async function playWordTree(w: VoiceTestWord, idx: number) {
  stop();
  const myToken = token;
  for (const lang of LANGS) {
    if (!textFor(w, lang)) continue;
    for (const engine of LANG_ENGINES[lang]) {
      for (const sid of voiceSids(engine, lang)) {
        if (token !== myToken) return;
        if (missing.value.has(vkey(idx, lang, engine, sid))) continue;
        await auditionVoice(w, idx, lang, engine, sid, myToken);
      }
    }
  }
}

/** 系统语音保底试听(无需模型,直接 Web Speech 朗读)。 */
function auditionSystemOne(w: VoiceTestWord, lang: SpeakLang) {
  stop();
  const text = textFor(w, lang);
  if (!text) {
    message.info(t("voice.noMeaning"));
    return;
  }
  const r = auditionSystem(text, lang);
  if (r !== "ok" && shouldWarnNoVoice()) message.warning(t("tts.noVoice"));
}

// 模板辅助:某词某音色是否正在合成 / 已知缺失。
const isBusy = (idx: number, lang: SpeakLang, engine: SynthEngine, sid: number) =>
  busy.value === vkey(idx, lang, engine, sid);
const isMissing = (idx: number, lang: SpeakLang, engine: SynthEngine, sid: number) =>
  missing.value.has(vkey(idx, lang, engine, sid));

// 语言/引擎展示元信息(脚本内索引,模板不写 as 断言)。
const langFlag = (lang: SpeakLang) => LANG_META[lang].flag;
const langNameKey = (lang: SpeakLang) => LANG_META[lang].nameKey;
const engineIcon = (e: SynthEngine) => ENGINE_META[e].icon;
const engineNameKey = (e: SynthEngine) => ENGINE_META[e].nameKey;
// 音色标签:统一沿用「音色 N」/裸序号编号。悬停可附引擎质量警示(现均无)。
const voicePill = (e: SynthEngine, sid: number) => voiceDisplayName(e, sid) ?? String(sid + 1); // 树内牌:序号或音色名
const voiceChip = (e: SynthEngine, sid: number) => voiceDisplayName(e, sid) ?? t("settings.voiceN", { n: sid + 1 }); // 面板标签
const voiceTip = (e: SynthEngine, sid: number) => {
  const base = voiceChip(e, sid);
  const warn = voiceWarnNote(e, sid);
  return warn ? `${base}｜${warn}` : base;
};

// ---------------- 顶部「喜爱设置」板:全量列举音色,逐个标喜欢/不喜欢(localStorage 持久) ----------------
const ALL_VOICES = allVoiceCombos();
const likes = ref<Set<string>>(getVoiceLikes());
const isLiked = (key: string) => likes.value.has(key);
function toggleLike(key: string) {
  const s = new Set(likes.value);
  s.has(key) ? s.delete(key) : s.add(key);
  likes.value = s;
  setVoiceLikes(s);
}
// 某语言已喜欢音色数(面板语言头展示)。
const likedInLang = (lang: SpeakLang) =>
  ALL_VOICES.filter((v) => v.lang === lang && likes.value.has(v.key)).length;
const likedTotal = computed(() => likes.value.size);

onMounted(async () => {
  try {
    words.value = await invoke<VoiceTestWord[]>("get_voice_test_words");
  } catch {
    words.value = [];
    message.error(t("voice.loadFailed"));
  } finally {
    loading.value = false;
  }
});
</script>

<template>
  <div class="min-h-full flex flex-col">
    <header class="flex items-center justify-between px-6 py-3 bg-white/80 backdrop-blur border-b border-slate-200/70 shadow-sm sticky top-0 z-10">
      <h1 class="flex items-center gap-2.5 text-lg font-bold text-slate-800">
        <BrandMark :size="34" dots />
        🎧 {{ t("voice.testTitle") }}
      </h1>
      <div class="flex items-center gap-2">
        <button class="yg-pill yg-press" @click="router.push({ name: 'settings' })">⚙️ {{ t("settings.title") }}</button>
        <button class="yg-pill yg-press" @click="router.push({ name: 'select' })">↩ {{ t("common.back") }}</button>
      </div>
    </header>

    <main class="flex-1 px-6 py-5">
      <div class="w-full max-w-4xl mx-auto">
        <p class="text-sm text-slate-500 mb-4">{{ t("voice.testIntro") }}</p>

        <!-- 顶部「喜爱设置」板：三大语言→发音体系→音色全量列举,逐个点亮喜欢 -->
        <div class="yg-card p-4 mb-5">
          <div class="flex items-center justify-between mb-1">
            <span class="text-sm font-semibold text-slate-800">💜 {{ t("voice.likeSetupTitle") }}</span>
            <span class="text-xs font-semibold text-rose-500">{{ t("voice.likeCount", { n: likedTotal }) }}</span>
          </div>
          <p class="text-xs text-slate-500 mb-3">{{ t("voice.likeSetupDesc") }}</p>
          <div class="space-y-3">
            <div v-for="lang in LANGS" :key="lang" class="rounded-lg border border-slate-100 p-3">
              <div class="flex items-center gap-2 mb-2">
                <span class="text-base leading-none">{{ langFlag(lang) }}</span>
                <span class="text-sm font-semibold text-slate-800">{{ t(langNameKey(lang)) }}</span>
                <span class="text-xs text-slate-400">{{ t("voice.likeInLang", { n: likedInLang(lang) }) }}</span>
              </div>
              <div
                v-for="engine in LANG_ENGINES[lang]"
                :key="engine"
                class="mb-2 last:mb-0"
              >
                <div class="text-[11px] text-slate-400 mb-1">{{ engineIcon(engine) }} {{ t(engineNameKey(engine)) }}</div>
                <div class="flex flex-wrap gap-1.5">
                  <button
                    v-for="sid in voiceSids(engine, lang)"
                    :key="sid"
                    class="yg-press inline-flex items-center gap-1 rounded-full border px-2.5 py-1 text-xs transition"
                    :class="
                      isLiked(comboKey(lang, engine, sid))
                        ? 'border-rose-300 bg-rose-50 text-rose-600 shadow-sm'
                        : 'border-slate-200 bg-white text-slate-400'
                    "
                    :title="voiceTip(engine, sid)"
                    @click="toggleLike(comboKey(lang, engine, sid))"
                  >
                    <span :class="isLiked(comboKey(lang, engine, sid)) ? 'scale-110' : ''">
                      {{ isLiked(comboKey(lang, engine, sid)) ? "♥" : "♡" }}
                    </span>
                    {{ voiceChip(engine, sid) }}
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>

        <div v-if="loading" class="text-center text-slate-400 py-16">…</div>
        <div v-else-if="!words.length" class="text-center text-slate-400 py-16">
          {{ t("voice.missing") }} — {{ t("voice.wordsNotReady") }}
        </div>

        <div v-else class="yg-card divide-y divide-slate-100">
          <div v-for="(w, idx) in words" :key="`${w.feature}_${w.id}`" class="px-4 py-3">
            <div class="flex items-center gap-3 mb-2">
              <span class="text-xs text-slate-400 w-6 shrink-0 text-right">{{ idx + 1 }}</span>
              <span
                class="font-semibold text-slate-800 flex-1 min-w-0 truncate"
                :class="UMLAUT.test(w.germanWord) ? 'text-amber-700' : ''"
                :title="w.germanWord"
              >{{ w.germanWord }}</span>
              <span class="text-xs text-slate-400 shrink-0">{{ w.feature }}</span>
              <button
                class="yg-pill yg-press text-xs px-2.5 py-1 bg-violet-100 hover:bg-violet-200 text-violet-700"
                :title="t('voice.playAll')"
                @click="playWordTree(w, idx)"
              >▶</button>
            </div>

            <!-- 语言→发音体系→音色 三级树（同批词逐音色按需试听） -->
            <div v-for="lang in LANGS" :key="lang" class="mt-2">
              <div class="flex items-center gap-2 pl-9">
                <span class="text-xs font-semibold text-slate-700 shrink-0">
                  {{ langFlag(lang) }} {{ t(langNameKey(lang)) }}
                </span>
                <span
                  v-if="lang !== 'de'"
                  class="text-xs text-slate-500 flex-1 min-w-0 truncate"
                  :title="textFor(w, lang) || ''"
                >{{ textFor(w, lang) || "—" }}</span>
                <button
                  class="yg-pill yg-press text-xs px-2 py-1 bg-blue-50 hover:bg-blue-100 text-blue-700 shrink-0"
                  :title="t('settings.engineSystem')"
                  @click="auditionSystemOne(w, lang)"
                >🖥️</button>
              </div>
              <div
                v-for="engine in LANG_ENGINES[lang]"
                :key="engine"
                class="flex flex-wrap items-center gap-1.5 pl-12 mt-1"
              >
                <span class="text-[11px] text-slate-400 shrink-0">{{ engineIcon(engine) }} {{ t(engineNameKey(engine)) }}</span>
                <button
                  v-for="sid in voiceSids(engine, lang)"
                  :key="sid"
                  class="yg-pill yg-press text-xs px-2.5 py-1"
                  :class="[
                    isMissing(idx, lang, engine, sid) ? 'opacity-40' : 'bg-slate-100 hover:bg-slate-200 text-slate-700',
                    isBusy(idx, lang, engine, sid) ? 'animate-pulse bg-blue-100 text-blue-700' : '',
                  ]"
                  :title="voiceTip(engine, sid)"
                  @click="clickVoice(w, idx, lang, engine, sid)"
                >{{ voicePill(engine, sid) }}</button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </main>
  </div>
</template>
