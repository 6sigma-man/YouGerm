// 发音体系调度器（阶段35）：德语离线发音两档——①运行期合成 supertonic / ②系统语音 system（Piper 已整体移除）。
// 全局唯一发音入口 speakGermanFile：纠正发音覆盖层（已修复单词）永远最优先；其余按当前配置走
// Supertonic（AI）· 音色 6 运行期合成（后端 base64 载荷 → data URL 播放），
// 合成不可用自动降级到 Web Speech 系统语音,绝不断音。偏好存 localStorage,切换即时全局生效。

import { invoke } from "@tauri-apps/api/core";
import { message } from "./notify";
import { i18n } from "../i18n";
import type { VoiceAudioDto } from "../types";

export type SpeakResult = "ok" | "no-voice" | "unsupported";
export type VoiceEngine = "supertonic" | "system";

const PREF_KEY = "yg_voice_engine";

/** 当前发音体系（默认 supertonic：全库 @5 预渲染已就位，且纠正发音覆盖层优先；用户可手动改选系统语音）。
 * 有明确记录时尊重选择(supertonic/system 原样返回);无记录/非法值(含存量 piper)回落 Supertonic。 */
export function getVoiceEngine(): VoiceEngine {
  const v = localStorage.getItem(PREF_KEY);
  if (v === "supertonic" || v === "system") return v;
  return "supertonic";
}

export function setVoiceEngine(e: VoiceEngine) {
  localStorage.setItem(PREF_KEY, e);
}

const SID_KEY = "yg_supertonic_sid";
const N_SID = 10; // 与后端 supertonic::N_SID 对齐（实测 num_speakers=10）
// 德语标准音色：设置页「音色 6」按 1 起编号 → 内部 sid=5（全库 @5 预渲染已就位）。
const DEFAULT_DE_SID = 5;

/** 当前 Supertonic 音色 sid（0..9,默认 5 即界面「音色 6」;越界回落 5）。 */
export function getSupertonicSid(): number {
  const v = Number.parseInt(localStorage.getItem(SID_KEY) ?? String(DEFAULT_DE_SID), 10);
  return Number.isFinite(v) && v >= 0 && v < N_SID ? v : DEFAULT_DE_SID;
}

export function setSupertonicSid(n: number) {
  const v = Math.min(N_SID - 1, Math.max(0, Math.trunc(Number.isFinite(n) ? n : 0)));
  localStorage.setItem(SID_KEY, String(v));
}

// ---------------- 三语发音体系（de/en/zh 各自引擎偏好 + en/zh 调度） ----------------

export type SpeakLang = "de" | "en" | "zh";
/** 引擎全集：de 用运行期合成 Supertonic + 系统;en/zh 用运行期合成(supertonic/kokoro/vits)+系统。 */
export type LangEngine = "supertonic" | "kokoro" | "vits" | "system";

// 每语言可选项（配置页渲染与合法性校验共用;de 的 key 沿用旧 yg_voice_engine,与 getVoiceEngine 同源）。
export const LANG_ENGINE_OPTIONS: Record<SpeakLang, LangEngine[]> = {
  de: ["supertonic", "system"],
  en: ["supertonic", "kokoro", "system"],
  zh: ["vits", "kokoro", "system"],
};
const LANG_ENGINE_KEY: Record<SpeakLang, string> = {
  de: PREF_KEY, // 与德语旧偏好同键,保持一致
  en: "yg_voice_engine_en",
  zh: "yg_voice_engine_zh",
};
const LANG_ENGINE_DEFAULT: Record<SpeakLang, LangEngine> = {
  de: "supertonic", // 德语默认 Supertonic（AI）· 音色 6（sid=5），纠正发音覆盖层始终优先
  en: "supertonic", // 英文 Supertonic 现可用
  zh: "system", // 中文 Kokoro/VITS 待模型落地,先系统保底
};

/** 取某语言当前引擎偏好（越界/非法值回落该语言默认）。 */
export function getLangEngine(lang: SpeakLang): LangEngine {
  const v = localStorage.getItem(LANG_ENGINE_KEY[lang]) as LangEngine | null;
  return v && LANG_ENGINE_OPTIONS[lang].includes(v) ? v : LANG_ENGINE_DEFAULT[lang];
}

export function setLangEngine(lang: SpeakLang, e: LangEngine) {
  localStorage.setItem(LANG_ENGINE_KEY[lang], e);
}

// 每语言选定的音色 sid（供配置页语言→体系→音色树持久化;非多音色引擎恒 0）。
const LANG_SID_KEY: Record<SpeakLang, string> = {
  de: "yg_voice_sid_de",
  en: "yg_voice_sid_en",
  zh: "yg_voice_sid_zh",
};

/** 取某语言选定音色 sid（越界回落 0;de 无记录时迁移旧全局 Supertonic 音色键）。 */
export function getLangSid(lang: SpeakLang): number {
  const v = Number.parseInt(localStorage.getItem(LANG_SID_KEY[lang]) ?? "", 10);
  if (Number.isFinite(v) && v >= 0) return v;
  return lang === "de" ? getSupertonicSid() : 0;
}

/** 设定某语言选定音色 sid（裁剪至 [0, maxExclusive-1];de 同步写旧全局键保持兼容）。
 * maxExclusive 由调用方按引擎暴露音色数传入(如 Supertonic/Kokoro 10、VITS 1)，缺省不封顶。 */
export function setLangSid(lang: SpeakLang, sid: number, maxExclusive?: number) {
  let v = Math.max(0, Math.trunc(Number.isFinite(sid) ? sid : 0));
  if (maxExclusive && maxExclusive > 0) v = Math.min(maxExclusive - 1, v);
  localStorage.setItem(LANG_SID_KEY[lang], String(v));
  if (lang === "de") setSupertonicSid(v);
}

/**
 * 朗读 en/zh 文本（听力闪卡玩法2/3、配置页试听用;de 仍走 speakGermanFile）。
 * 按该语言引擎偏好走运行期合成（Supertonic 现可用;Kokoro/VITS 后端未接入时返回 null）,失败一律降级系统语音,绝不断音。
 */
export function speakText(
  lang: Exclude<SpeakLang, "de">,
  text: string,
  audioKey?: string | null,
  handlers: { onStart?: () => void; onEnd?: () => void } = {},
  opts: { slow?: boolean } = {},
): SpeakResult {
  const engine = getLangEngine(lang);
  const sysRate = opts.slow ? 0.42 : 0.6;
  const degrade = () => {
    const r = speakSystem(text, handlers, sysRate, lang);
    if (r !== "ok" && shouldWarnNoVoice()) warnNoVoice();
  };
  if (engine === "system" || !text) {
    degrade();
    return "ok";
  }
  stopActive();
  const myToken = ++speakToken;
  const synthEngine = engine as "supertonic" | "kokoro" | "vits";
  // 慢速只用下方 playbackRate=0.65 统一降速,合成侧恒 1.0×——避免"合成放慢×播放降速"双重叠加（与德语慢速口径一致）。
  void fetchSynth(
    text,
    audioKey ?? `t_${lang}_${engine}`,
    getLangSid(lang),
    1.0,
    lang,
    synthEngine,
  )
    .then((url) => {
      if (myToken !== speakToken) return;
      if (!url) {
        degrade();
        return;
      }
      const audio = new Audio(url);
      (audio as HTMLAudioElement & { preservesPitch?: boolean }).preservesPitch = true;
      audio.playbackRate = opts.slow ? 0.65 : 1;
      audio.volume = 1;
      currentAudio = audio;
      if (handlers.onStart) audio.onplay = () => { if (myToken === speakToken) handlers.onStart?.(); };
      if (handlers.onEnd) {
        audio.onended = () => {
          if (myToken === speakToken) handlers.onEnd?.();
          if (currentAudio === audio) currentAudio = null;
        };
      }
      audio.onerror = () => { if (myToken === speakToken) degrade(); };
      audio.play().catch(() => { if (myToken === speakToken) degrade(); });
    })
    .catch(() => { if (myToken === speakToken) degrade(); });
  return "ok";
}

// ---------------- 系统语音（Web Speech,降级链最后一级;支持 de/en/zh） ----------------

// 语言 → BCP-47 标签 + voice 查找前缀（系统按前缀选本地化音色）。
const LANG_TAG: Record<string, string> = { de: "de-DE", en: "en-US", zh: "zh-CN" };

const voiceCache = new Map<string, SpeechSynthesisVoice | null>(); // lang前缀 → 命中音色(null=查过没有)
let noVoiceWarned = false;

function supported(): boolean {
  return typeof window !== "undefined" && "speechSynthesis" in window;
}

/** 懒查找并缓存指定语言系统语音（前缀 de/en/zh;voiceschanged 后失效重查）。 */
function findVoice(lang: string): SpeechSynthesisVoice | null {
  if (!supported()) return null;
  const prefix = (LANG_TAG[lang] || lang).slice(0, 2).toLowerCase();
  if (voiceCache.has(prefix)) return voiceCache.get(prefix) ?? null;
  const voices = window.speechSynthesis.getVoices();
  const v = voices.find((x) => (x.lang || "").toLowerCase().startsWith(prefix)) ?? null;
  voiceCache.set(prefix, v);
  return v;
}

if (supported()) {
  window.speechSynthesis.addEventListener?.("voiceschanged", () => {
    voiceCache.clear();
  });
}

/** 缺语音包的一次性警告判定（整个会话只提醒一次,由调用方展示文案）。 */
export function shouldWarnNoVoice(): boolean {
  if (noVoiceWarned) return false;
  noVoiceWarned = true;
  return true;
}

/** 文件与系统语音全部不可用时的全局提示（会话内仅一次）。 */
function warnNoVoice() {
  message.warning(i18n.global.t("tts.noVoice"));
}

// ---------------- 全局发音状态（打断与防串音） ----------------

let speakToken = 0; // 递增令牌：新发音使旧的异步探测/回调作废
let currentAudio: HTMLAudioElement | null = null;

function stopActive() {
  speakToken += 1;
  if (currentAudio) {
    currentAudio.pause();
    currentAudio = null;
  }
  if (supported()) window.speechSynthesis.cancel();
}

/** 系统语音朗读（音量拉满、语速慢,阶段32 用户反馈"太小太快"）;lang 决定 u.lang 与音色 de/en/zh。 */
function speakSystem(
  word: string,
  handlers: { onStart?: () => void; onEnd?: () => void },
  rate: number,
  lang = "de",
): SpeakResult {
  if (!supported()) return "unsupported";
  const voice = findVoice(lang);
  if (!voice) return "no-voice";
  const u = new SpeechSynthesisUtterance(word);
  u.lang = LANG_TAG[lang] || lang;
  u.voice = voice;
  u.rate = rate;
  u.volume = 1;
  if (handlers.onStart) u.onstart = handlers.onStart;
  if (handlers.onEnd) {
    u.onend = handlers.onEnd;
    u.onerror = handlers.onEnd;
  }
  stopActive();
  window.speechSynthesis.speak(u);
  return "ok";
}

// ---------------- 音频文件缓存与播放 ----------------

// 运行期合成缓存（lang:engine:key@sid@speed@text → data URL;键含 text 防缺省 audioKey 时跨词串音,后端另有磁盘缓存,前端仅防同会话重复 invoke）。
const stCache = new Map<string, string>();

/** 仅清前端会话缓存中该词的全部合成条目（磁盘清完后必须一并失效,否则仍读内存 data URL）。 */
function purgeStCache(audioKey: string) {
  const marker = `:${audioKey}@`;
  for (const k of [...stCache.keys()]) {
    if (k.includes(marker)) stCache.delete(k);
  }
}

// ---------------- 纠正发音覆盖层（阶段44） ----------------

// 管理员代本词上传的一段音频,优先级高于所有引擎/音色/语速偏好（后端 `voices/override/<lang>/<key>.<ext>`）。
// 缓存 null 结果,避免日常点词每词一次 invoke;上传/恢复时必须失效。
const ovrCache = new Map<string, string | null>();

/** 失效某词的全部前端会话缓存（合成 stCache + 纠正发音 ovrCache）：磁盘音频被改写或删除后必调。 */
export function invalidateAudioCache(audioKey: string) {
  purgeStCache(audioKey);
  ovrCache.delete(audioKey);
}

/** 取某词的纠正发音音频 data URL（会话内缓存;未纠正/出错一律 null 交由后续链路）。 */
async function fetchOverride(audioKey: string): Promise<string | null> {
  if (ovrCache.has(audioKey)) return ovrCache.get(audioKey) ?? null;
  const a = await invoke<VoiceAudioDto | null>("get_word_audio_override", {
    key: audioKey,
    lang: "de",
  });
  const url = a ? `data:${a.mime};base64,${a.data}` : null;
  if (ovrCache.size >= 200) ovrCache.clear();
  ovrCache.set(audioKey, url);
  return url;
}

/** 上传/恢复纠正发音（仅管理员）：落盘后失效前端缓存,返回后端实际写入字节数。 */
export async function setWordAudioOverride(
  audioKey: string,
  userId: number,
  dataB64: string,
  ext: string,
): Promise<number> {
  const n = await invoke<number>("set_word_audio_override", {
    userId,
    key: audioKey,
    lang: "de",
    dataB64,
    ext,
  });
  invalidateAudioCache(audioKey);
  return n;
}

/** 取消纠正发音（仅管理员）：删覆盖层,该词回到引擎合成/系统语音;返回删除数。 */
export async function deleteWordAudioOverride(audioKey: string, userId: number): Promise<number> {
  const n = await invoke<number>("delete_word_audio_override", { userId, key: audioKey, lang: "de" });
  invalidateAudioCache(audioKey);
  return n;
}

/** 清除某单词已缓存的全部旧音频（后端扫 `voices/<lang>/<engine>` 删 `<key>@*` 与 flat `<key>.<ext>`;管理员限定）。
 * 音频是“先落盘后命中”,必须在合成前清磁盘:否则 synthesize_word 直接命中旧文件秒回原音频。
 * 同时失效前端 stCache,返回后端实际删除的文件数。 */
export async function clearWordAudio(audioKey: string, userId: number): Promise<number> {
  invalidateAudioCache(audioKey);
  return invoke<number>("clear_word_audio", { userId, key: audioKey });
}

/** 取一段运行期合成音频的 data URL（后端磁盘缓存命中即秒回;不可用返回 null 供降级）。
 * lang/engine 透传后端 synthesize_word;未落地引擎（如 zh 的 kokoro/vits）后端回 null。
 * force=true 跳过前端缓存（配合 clearWordAudio 的覆盖重渲染）。 */
async function fetchSynth(
  text: string,
  audioKey: string,
  sid: number,
  speed: number,
  lang: string,
  engine: string,
  force = false,
): Promise<string | null> {
  const ck = `${lang}:${engine}:${audioKey}@${sid}@${speed}@${text}`;
  if (force) stCache.delete(ck);
  else {
    const hit = stCache.get(ck);
    if (hit) return hit;
  }
  const a = await invoke<VoiceAudioDto | null>("synthesize_word", {
    key: audioKey,
    text,
    sid,
    speed,
    lang,
    engine,
  });
  if (!a) return null;
  const url = `data:${a.mime};base64,${a.data}`;
  if (stCache.size >= 150) stCache.clear();
  stCache.set(ck, url);
  return url;
}

/** 取一段德语 Supertonic 合成音频（兼容旧签名;等价 fetchSynth(de, supertonic)）。 */
async function fetchSupertonic(
  word: string,
  audioKey: string,
  sid: number,
  speed: number,
): Promise<string | null> {
  return fetchSynth(word, audioKey, sid, speed, "de", "supertonic");
}

/** 供配置页/试听页：对指定 sid 合成一个德语示范词,返回 data URL(不可用时 null)。 */
export async function auditionSupertonic(
  word: string,
  sid: number,
  audioKey?: string | null,
): Promise<string | null> {
  return fetchSynth(word, audioKey ?? `probe_${sid}`, sid, 1.0, "de", "supertonic");
}

/** 三语试听台统一入口：按 (lang,engine) 合成一个示范词,返回 data URL(引擎未落地/不可用时 null)。
 * force=true 用于“覆盖重渲染”:跳过前端缓存强制走后端（配合 clearWordAudio）。 */
export async function auditionLang(
  text: string,
  lang: "de" | "en" | "zh",
  engine: "supertonic" | "kokoro" | "vits",
  sid: number,
  audioKey?: string | null,
  force = false,
): Promise<string | null> {
  return fetchSynth(text, audioKey ?? `probe_${lang}_${engine}_${sid}`, sid, 1.0, lang, engine, force);
}

/** 三语系统语音试听（降级链末级,无需模型）:直接 Web Speech 朗读指定语言。 */
export function auditionSystem(
  text: string,
  lang: "de" | "en" | "zh",
): SpeakResult {
  return speakSystem(text, {}, 0.6, lang);
}

/**
 * 朗读德语单词（全局唯一入口,阶段35）：
 * audioKey = `<表名>_<词id>`（noun/verb/adjective/special + id;gender 功能映射 noun）。
 * 解析顺序：①纠正发音覆盖层（阶段44,与引擎偏好无关）→ ②运行期合成 Supertonic（仅选了该档时）→ ③系统语音。
 * opts.slow 供听写"慢速再听"。
 */
export function speakGermanFile(
  word: string,
  audioKey?: string | null,
  handlers: { onStart?: () => void; onEnd?: () => void } = {},
  opts: { slow?: boolean } = {},
): SpeakResult {
  const engine = getVoiceEngine();
  const sysRate = opts.slow ? 0.42 : 0.6;
  // 无音频 key：没有可寻址的音频层,只能系统语音;缺音同异步路径统一在此提示(会话内仅一次)。
  // 告警归属收敛到工具内部(与 speakText 的 degrade 一致),调用方判空仅为参考、不再负责告警。
  if (!audioKey) {
    const r = speakSystem(word, handlers, sysRate);
    if (r !== "ok" && shouldWarnNoVoice()) warnNoVoice();
    return r;
  }
  const myToken = ++speakToken;
  if (currentAudio) {
    currentAudio.pause();
    currentAudio = null;
  }
  if (supported()) window.speechSynthesis.cancel();
  const degrade = () => {
    const r = speakSystem(word, handlers, sysRate);
    if (r !== "ok" && shouldWarnNoVoice()) warnNoVoice();
  };
  // 解析出一段可播放的 data URL：先探测纠正发音覆盖层(阶段44)——它必须排在引擎判定之前,
  // 保证已修复单词不受任何引擎/音色偏好影响；无覆盖层时才按偏好走合成(不可用回系统语音)。
  // 慢速恒由下方 playbackRate=0.65 统一实现,合成侧固定 1.0×(不叠加 length_scale,避免双重放慢)。
  const resolve = async (): Promise<string | null> => {
    const ovr = await fetchOverride(audioKey);
    if (ovr) return ovr;
    return engine === "supertonic"
      ? fetchSupertonic(word, audioKey, getLangSid("de"), 1.0)
      : null;
  };
  void resolve()
    .then((url) => {
      if (myToken !== speakToken) return; // 期间已有更新的发音
      if (!url) {
        degrade();
        return;
      }
      const audio = new Audio(url);
      (audio as HTMLAudioElement & { preservesPitch?: boolean }).preservesPitch = true;
      audio.playbackRate = opts.slow ? 0.65 : 1;
      audio.volume = 1;
      currentAudio = audio;
      if (handlers.onStart) audio.onplay = () => { if (myToken === speakToken) handlers.onStart?.(); };
      if (handlers.onEnd) {
        audio.onended = () => {
          if (myToken === speakToken) handlers.onEnd?.();
          if (currentAudio === audio) currentAudio = null;
        };
      }
      audio.onerror = () => {
        if (myToken !== speakToken) return;
        degrade();
      };
      audio.play().catch(() => {
        if (myToken === speakToken) degrade();
      });
    })
    .catch(() => {
      if (myToken !== speakToken) return;
      degrade();
    });
  return "ok"; // 已受理;后续若文件缺失自动降级,全链失败由 warnNoVoice 统一提示
}

/** 由功能与词 id 组装音频 key（`<表名>_<id>`；gender/plural 共用 words 表 → noun；无 id/表名不符返回 null）。 */
export function audioKeyOf(feature: string | undefined, id: number | undefined): string | null {
  if (!id) return null;
  // 阴阳识别与复数识别都从 words 表取词，发音包按 noun_<id> 命名
  const table = feature === "gender" || feature === "plural" ? "noun" : feature;
  return table && ["noun", "verb", "adjective", "special"].includes(table) ? `${table}_${id}` : null;
}

/**
 * 兼容旧调用：不带音频体系的纯文本朗读（仅 HomeView 成长弹窗读 i18n 文案这类非词条场景）。
 * 词条发音一律改用 speakGermanFile。
 */
export function speakGerman(
  word: string,
  handlers: { onStart?: () => void; onEnd?: () => void } = {},
  opts: { rate?: number } = {},
): SpeakResult {
  return speakSystem(word, handlers, opts.rate ?? 0.6);
}
