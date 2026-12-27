// 三语发音体系 → 音色的共享树（供配置页「分类渲染」与「音色试听台」复用）。
// ⚠️ 与后端 app/src-tauri/src/voices.rs 的 layout / render_voice_sids 保持同步:
//   de→Supertonic(10) · en→Supertonic(10)+Kokoro(前10) · zh→VITS(1)+Kokoro(8,仅中文发音人)。
import type { SpeakLang } from "./tts";

/** 运行期合成引擎（sid 选同一模型内的说话人/音色）。 */
export type SynthEngine = "supertonic" | "kokoro" | "vits";
/** 渲染树可能出现的引擎键（等价 SynthEngine;三界面与一键渲染/日常播放均走运行期多音色合成，落 voices/<lang>/<engine>/@sid）。 */
export type RenderEngineKey = SynthEngine;

/** 每语言可渲染/试听的运行期合成引擎（主用在前:zh 以 VITS 为主、Kokoro 备选）。 */
export const LANG_ENGINES: Record<SpeakLang, SynthEngine[]> = {
  de: ["supertonic"],
  en: ["supertonic", "kokoro"],
  zh: ["vits", "kokoro"],
};

/** 每引擎暴露的音色(sid)数量:Supertonic 10、Kokoro 精选 10、VITS 1。 */
export const ENGINE_VOICE_COUNT: Record<SynthEngine, number> = {
  supertonic: 10,
  kokoro: 10,
  vits: 1,
};

/** Kokoro 的中文发音人只有 8 个(后端真实 sid 45..52);序号再按 8 取模回绕,
 * 第 9/10 个序号会与第 1/2 个重复,故 zh 的 Kokoro 只暴露 8 档(与后端 render_voice_sids 同步)。 */
const KOKORO_ZH_VOICE_COUNT = 8;

export const ENGINE_META: Record<RenderEngineKey, { icon: string; nameKey: string }> = {
  supertonic: { icon: "🗣️", nameKey: "settings.engineSupertonic" },
  kokoro: { icon: "🎼", nameKey: "voice.engineKokoro" },
  vits: { icon: "🀄", nameKey: "voice.engineVits" },
};

export const LANG_META: Record<SpeakLang, { flag: string; nameKey: string }> = {
  de: { flag: "🇩🇪", nameKey: "voice.langDe" },
  en: { flag: "🇬🇧", nameKey: "voice.langEn" },
  zh: { flag: "🇨🇳", nameKey: "voice.langZh" },
};

/** 某引擎在某语言下暴露的音色数(zh 的 Kokoro 只有 8 个中文发音人)。 */
export const voiceCount = (e: SynthEngine, lang?: SpeakLang): number =>
  e === "kokoro" && lang === "zh" ? KOKORO_ZH_VOICE_COUNT : ENGINE_VOICE_COUNT[e];

/** 某引擎的音色 sid 列表(0..count-1;传 lang 时按该语言可暴露数收窄)。 */
export const voiceSids = (e: SynthEngine, lang?: SpeakLang): number[] =>
  Array.from({ length: voiceCount(e, lang) }, (_, i) => i);

/**
 * 音色显示标签：现均返回 null（调用方用「音色 N」编号）。
 * 保留函数形供试听台/配置页统一渲染语义（Piper 多语义 sid 音色名已随引擎移除）。
 */
export const voiceDisplayName = (_e: SynthEngine, _sid: number): string | null => null;

/** 音色质量警示提示（现均返回 null,无需要额外警示的音色）。 */
export const voiceWarnNote = (_e: SynthEngine, _sid: number): string | null => null;

/** 组合唯一键,贯穿渲染树与试听台。 */
export const comboKey = (lang: string, engine: string, sid: number): string => `${lang}:${engine}:${sid}`;

export interface VoiceCombo {
  lang: SpeakLang;
  engine: SynthEngine;
  sid: number;
  key: string;
}

/** 三大语言→各发音体系→各音色的完整列举(供试听台「喜爱设置」面板一次性渲染)。 */
export const allVoiceCombos = (): VoiceCombo[] => {
  const out: VoiceCombo[] = [];
  (Object.keys(LANG_ENGINES) as SpeakLang[]).forEach((lang) => {
    for (const engine of LANG_ENGINES[lang]) {
      for (const sid of voiceSids(engine, lang)) {
        out.push({ lang, engine, sid, key: comboKey(lang, engine, sid) });
      }
    }
  });
  return out;
};

// ---------------- 音色「喜欢/不喜欢」偏好(试听台顶部设置板;localStorage 持久) ----------------
const LIKES_KEY = "yougerm.voiceLikes";

/** 读取已喜欢的音色 comboKey 集合(解析失败回落空集)。 */
export function getVoiceLikes(): Set<string> {
  try {
    const raw = localStorage.getItem(LIKES_KEY);
    if (!raw) return new Set();
    const arr = JSON.parse(raw);
    return new Set<string>(Array.isArray(arr) ? arr.map(String) : []);
  } catch {
    return new Set();
  }
}

/** 持久化喜欢集合。 */
export function setVoiceLikes(likes: Set<string>): void {
  localStorage.setItem(LIKES_KEY, JSON.stringify([...likes]));
}
