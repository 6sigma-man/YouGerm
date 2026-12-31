<script setup lang="ts">
// 配置页（阶段35）：三语「发音引擎」选择树——语言 → 发音体系(引擎) → 音色(sid)。
// 选中即写入该语言偏好并全局生效（utils/tts.ts 调度器读取）;各语言可按随机示范词即时试听对比。
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { dialog, message } from "../utils/notify";
import { errCode, errText } from "../utils/errors";
import { hotkeysOn, toggleHotkeys } from "../utils/keyPref";
import { fxOn, toggleFx } from "../utils/fx/fxPref";
import { useUserStore } from "../stores/userStore";
import BrandMark from "../components/BrandMark.vue";
import { useThemeStore, THEME_LIST, weekdayTheme, todayStr, type AppTheme } from "../stores/themeStore";
import { playNext } from "../utils/voiceSfx";
import {
  getLangEngine,
  setLangEngine,
  getLangSid,
  setLangSid,
  auditionLang,
  auditionSystem,
  clearWordAudio,
  LANG_ENGINE_OPTIONS,
  shouldWarnNoVoice,
  audioKeyOf,
  type LangEngine,
  type SpeakLang,
} from "../utils/tts";
import {
  comboKey,
  LANG_META,
  LANG_ENGINES,
  ENGINE_META,
  voiceCount,
  voiceDisplayName,
  voiceSids,
  voiceWarnNote,
  type SynthEngine,
} from "../utils/voiceTree";
import type {
  BackupFileDto,
  CacheStats,
  ClearResult,
  RandomWordDto,
  RenderStatusDto,
  RenderLangDto,
  SearchResult,
  VoiceStatusDto,
  WordSearchHit,
} from "../types";

const { t } = useI18n();
const router = useRouter();

// 一键切换主题（Phase 0）：选色即写 localStorage + <html data-theme>，全站 CSS 变量即时生效。
const themeStore = useThemeStore();

// ---------------- 主题：当天/永久/每日轮换 + 自定义背景图（改版） ----------------
const pendingTheme = ref<AppTheme | null>(null); // 卡片点击后待选应用范围
const themeName = (id: string) => t(`theme.${id}`);
/** 当前生效口径：today(今日临时) / permanent(永久) / rotate(每日轮换)。 */
const currentScope = computed<"today" | "permanent" | "rotate">(() => {
  const m = themeStore.mode;
  if (m.override && m.override.date === todayStr()) return "today";
  if (m.mode === "permanent") return "permanent";
  return "rotate";
});
const scopeLabel = computed(() => {
  const s = currentScope.value;
  if (s === "today") return t("theme.statusToday", { name: themeName(themeStore.theme) });
  if (s === "permanent")
    return t("theme.statusPermanent", { name: themeName(themeStore.mode.permanent ?? themeStore.theme) });
  return t("theme.statusRotate", { name: themeName(weekdayTheme()) });
});
function onCardClick(id: AppTheme) {
  pendingTheme.value = pendingTheme.value === id ? null : id;
  playNext();
}
function applyScope(scope: "today" | "permanent", id: AppTheme) {
  if (scope === "today") themeStore.setTodayOnly(id);
  else themeStore.setPermanent(id);
  pendingTheme.value = null;
  playNext();
}
function resumeRotate() {
  themeStore.resumeRotation();
  playNext();
}

// 自定义背景图（针对当前主题）：有图隐藏默认装饰,取消后恢复。
const MAX_BG_BYTES = 4 * 1024 * 1024;
const bgInput = ref<HTMLInputElement | null>(null);
const hasCustomBg = computed(() => !!themeStore.customBg[themeStore.theme]);
function pickBgFile() {
  bgInput.value?.click();
}
function onBgFile(e: Event) {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  if (file.size > MAX_BG_BYTES) {
    message.warning(t("theme.bgTooLarge"));
    return;
  }
  const reader = new FileReader();
  reader.onload = async () => {
    try {
      await themeStore.uploadCustomBg(themeStore.theme, String(reader.result));
      message.success(t("theme.bgUploaded"));
    } catch (err) {
      message.warning(errText(err));
    }
  };
  reader.readAsDataURL(file);
}
async function cancelBg() {
  await themeStore.clearCustomBg(themeStore.theme);
  message.info(t("theme.bgCancelled"));
}

const status = ref<VoiceStatusDto | null>(null);
// 试听示范词：进页随机取一词（真实词表 id,音频按 key 定位）
const demo = ref<RandomWordDto | null>(null);
const auditioning = ref(false);

// ---------------- 三语「发音引擎」选择树：语言 → 发音体系(引擎) → 音色(sid) ----------------
// 每种语言列出其全部发音体系;多音色体系(supertonic/kokoro/vits)展开逐个音色。
// 选中即写入该语言偏好(utils/tts.ts),三语发音全局即时生效,并按当前示范词试听。
const CFG_LANGS: SpeakLang[] = ["de", "en", "zh"];
const SYNTH_ENGINES = new Set<LangEngine>(["supertonic", "kokoro", "vits"]);
/** 某引擎在某语言下的可选音色数(多音色体系=voiceCount;system 等单档=0,不展开音色行)。 */
const engineVoiceCount = (e: LangEngine, lang: SpeakLang): number =>
  SYNTH_ENGINES.has(e) ? voiceCount(e as SynthEngine, lang) : 0;

/** 读偏好并把 sid 收窄到该语言引擎实际暴露的音色数内(zh-Kokoro 10→8,存量 8/9 需回落)。 */
function readCfg(lang: SpeakLang): { engine: LangEngine; sid: number } {
  const engine = getLangEngine(lang);
  const n = engineVoiceCount(engine, lang);
  return { engine, sid: n > 0 ? Math.min(getLangSid(lang), n - 1) : 0 };
}

// 各语言当前配置(引擎 + 音色 sid),进页从偏好读取,选择即更新并持久化。
const cfg = ref<Record<SpeakLang, { engine: LangEngine; sid: number }>>({
  de: readCfg("de"),
  en: readCfg("en"),
  zh: readCfg("zh"),
});

// 引擎元信息（图标 + 名称 i18n 键）。
const LANG_ENGINE_META: Record<LangEngine, { icon: string; nameKey: string }> = {
  supertonic: { icon: "🗣️", nameKey: "settings.engineSupertonic" },
  kokoro: { icon: "🎼", nameKey: "voice.engineKokoro" },
  vits: { icon: "🀄", nameKey: "voice.engineVits" },
  system: { icon: "🖥️", nameKey: "settings.engineSystem" },
};

/** 某语言示范试听文本(de→德语词 / en→英文释义 / zh→中文释义)。 */
function langText(lang: SpeakLang): string | null {
  const w = demo.value;
  if (!w) return null;
  if (lang === "de") return w.germanWord || null;
  return (lang === "en" ? w.meaningEn : w.meaningZh) || null;
}

/** 该语言当前配置摘要(引擎图标+名称,多音色附音色号)。 */
function activeLabel(lang: SpeakLang): string {
  const { engine, sid } = cfg.value[lang];
  const meta = LANG_ENGINE_META[engine];
  const v = engineVoiceCount(engine, lang) > 0 ? ` · ${t("settings.voiceN", { n: sid + 1 })}` : "";
  return `${meta.icon} ${t(meta.nameKey)}${v}`;
}

async function playDemoUrl(url: string | null) {
  if (!url) {
    message.info(t("settings.noAudio"));
    return;
  }
  const audio = new Audio(url);
  audio.volume = 1;
  void audio.play();
}

/** 试听某语言当前配置:system 直朗;synth 运行期合成。 */
async function auditionConfig(lang: SpeakLang) {
  const text = langText(lang);
  if (!text) {
    message.info(t("voice.noMeaning"));
    return;
  }
  const { engine, sid } = cfg.value[lang];
  if (engine === "system") {
    const r = auditionSystem(text, lang);
    if (r !== "ok" && shouldWarnNoVoice()) message.warning(t("tts.noVoice"));
    return;
  }
  auditioning.value = true;
  try {
    const w = demo.value;
    const key = w ? audioKeyOf(w.feature, w.id) : null;
    const url = await auditionLang(text, lang, engine as "supertonic" | "kokoro" | "vits", sid, key);
    await playDemoUrl(url);
  } finally {
    auditioning.value = false;
  }
}

/** 选中某语言具体配置(引擎 + 音色):存偏好 → 更新状态 → 即时试听,三语发音全局生效。 */
async function pickConfig(lang: SpeakLang, engine: LangEngine, sid: number) {
  setLangEngine(lang, engine);
  setLangSid(lang, sid, engineVoiceCount(engine, lang) || 1);
  cfg.value[lang] = { engine, sid };
  await auditionConfig(lang);
}

const ENGINE_ICONS: Record<string, string> = { supertonic: "🗣️" };

// ---------------- 第3项：分类渲染树（语言→发音体系→音色），多选 + 顺序渲染 + 每音色进度 ----------------

const overview = ref<RenderLangDto[]>([]);
const selected = ref<Set<string>>(new Set()); // comboKey 集合
const expandedLang = ref<Set<string>>(new Set(["de", "en", "zh"])); // 默认展开三大语言
const queueing = ref(false); // 正在跑渲染队列（后端全局锁,同一刻只渲一个音色）
const currentKey = ref<string | null>(null); // 当前正在渲染的音色 key
const liveProg = ref<{ key: string; processed: number; total: number } | null>(null);
let unlistenRender: (() => void) | null = null;
let resolveCurrent: (() => void) | null = null; // 等待当前音色 done 事件的 resolve
/** 单音色等待上限:后端渲染线程异常/事件丢失时不能永久挂死整个队列(超时告警后跳下一个)。 */
const RENDER_WAIT_MS = 30 * 60 * 1000;
let renderTimer: number | undefined;
let disposed = false; // 页面已卸载:停止继续发下一个音色(等待中的 resolve 由 onUnmounted 兑现)

async function refreshRender() {
  try {
    overview.value = await invoke<RenderLangDto[]>("get_render_overview");
  } catch {
    overview.value = [];
  }
}

const isExpandedLang = (lang: string) => expandedLang.value.has(lang);
function toggleLang(lang: string) {
  const s = new Set(expandedLang.value);
  s.has(lang) ? s.delete(lang) : s.add(lang);
  expandedLang.value = s;
}

const isSelected = (key: string) => selected.value.has(key);
function toggleSelect(key: string) {
  if (queueing.value) return;
  const s = new Set(selected.value);
  s.has(key) ? s.delete(key) : s.add(key);
  selected.value = s;
}

/** 某语言下所有「引擎已就位且仍有未渲染词」的音色 key。 */
function selectableKeys(lang: string): string[] {
  const l = overview.value.find((x) => x.lang === lang);
  if (!l) return [];
  const keys: string[] = [];
  for (const e of l.engines) {
    if (!e.installed) continue;
    for (const v of e.voices) if (v.unrendered > 0) keys.push(comboKey(lang, e.engine, v.sid));
  }
  return keys;
}

/** 一键选中/取消某语言全部待渲染音色。 */
function toggleLangSelectAll(lang: string) {
  if (queueing.value) return;
  const keys = selectableKeys(lang);
  if (!keys.length) return;
  const s = new Set(selected.value);
  const allIn = keys.every((k) => s.has(k));
  keys.forEach((k) => (allIn ? s.delete(k) : s.add(k)));
  selected.value = s;
}

const selectedCount = computed(() => selected.value.size);
const pct = (rendered: number, total: number) => (total > 0 ? Math.round((rendered / total) * 100) : 0);

// 三级树展示元信息（脚本内做类型索引,模板不写 as 断言）。
const langFlag = (lang: string) => LANG_META[lang as SpeakLang]?.flag ?? "";
const langNameKey = (lang: string) => LANG_META[lang as SpeakLang]?.nameKey ?? "";
const engineIcon = (e: string) => ENGINE_META[e as SynthEngine]?.icon ?? "•";
const engineNameKey = (e: string) => ENGINE_META[e as SynthEngine]?.nameKey ?? "";

/** 渲染所选音色：逐个顺序渲染（后端全局锁只容单任务），每个渲染完再下一个。 */
async function renderSelected() {
  if (queueing.value) {
    message.info(t("settings.renderBusy"));
    return;
  }
  const items: { lang: string; engine: string; sid: number }[] = [];
  for (const l of overview.value)
    for (const e of l.engines)
      if (e.installed)
        for (const v of e.voices)
          if (selected.value.has(comboKey(l.lang, e.engine, v.sid)) && v.unrendered > 0)
            items.push({ lang: l.lang, engine: e.engine, sid: v.sid });
  if (!items.length) {
    message.info(t("settings.renderNone"));
    return;
  }
  queueing.value = true;
  cancelRequested = false;
  for (const it of items) {
    if (disposed || cancelRequested) break;
    const key = comboKey(it.lang, it.engine, it.sid);
    try {
      const st = await invoke<RenderStatusDto>("start_render_batch", it);
      currentKey.value = key;
      liveProg.value = { key, processed: 0, total: Math.max(0, st.total - st.rendered) };
      await new Promise<void>((res) => {
        const done = () => {
          window.clearTimeout(renderTimer);
          renderTimer = undefined;
          res();
        };
        resolveCurrent = done;
        renderTimer = window.setTimeout(() => {
          if (resolveCurrent !== done) return;
          resolveCurrent = null;
          message.warning(t("settings.renderTimeout"));
          done();
        }, RENDER_WAIT_MS);
      });
    } catch (err) {
      message.warning(errText(err));
      resolveCurrent = null;
    } finally {
      currentKey.value = null;
      liveProg.value = null;
    }
  }
  queueing.value = false;
  cancelRequested = false;
  selected.value = new Set();
  await refreshRender();
}

// ---- 渲染取消（阶段38）：置后端标志→worker 下一轮停点，队列也不再发下一个音色 ----
let cancelRequested = false;
async function cancelRender() {
  cancelRequested = true;
  try {
    await invoke("cancel_render");
  } catch (e) {
    message.warning(errText(e));
  }
}

const coverageText = computed(() =>
  status.value
    ? `${t("settings.coverage")} ${status.value.engines
        .map((e) => `${ENGINE_ICONS[e.name] ?? "•"} ${e.count}/${status.value?.totalWords}`)
        .join("  ")}`
    : "",
);

// ---------------- 标签菜单：配置页按模块切换（主题 / 发音引擎 / 一键渲染 / 指定单词渲染 / 语音库） ----------------
const TABS = ["theme", "engine", "render", "word", "lib"] as const;
type TabId = (typeof TABS)[number];
const activeTab = ref<TabId>("theme");
const TAB_META: Record<TabId, { icon: string; nameKey: string }> = {
  theme: { icon: "🎨", nameKey: "settings.tabTheme" },
  engine: { icon: "🎚️", nameKey: "settings.tabEngine" },
  render: { icon: "🎞️", nameKey: "settings.tabRender" },
  word: { icon: "🔤", nameKey: "settings.tabWord" },
  lib: { icon: "📦", nameKey: "settings.tabLib" },
};

// ---------------- 指定单词渲染：检索四表 → 选词 → 语言→体系→音色 级联 → 渲染缓存 ----------------
// 渲染文本按语言取(de→德语词/en→英文释义/zh→中文释义),经 auditionLang 走运行期合成并落盘缓存;
// 缓存名含 key+lang+engine+sid,重渲染同组合天然覆盖旧音频(需求第 8 条)。
const userStore = useUserStore();
const wrQuery = ref("");
const wrSearching = ref(false);
const wrHits = ref<WordSearchHit[]>([]);
const wrSearched = ref(false);
const wrSel = ref<WordSearchHit | null>(null);
const wrLang = ref<SpeakLang>("de");
const wrEngine = ref<SynthEngine>("supertonic");
const wrSid = ref(0);
const wrRendering = ref(false);
// 覆盖重渲染（需求第 2 条：默认开）：先清该词已有音频与缓存，再重新合成，避免“秒回旧音频”。
const wrClear = ref(true);

// 级联第二级:当前语言可选的发音体系(de supertonic、en supertonic/kokoro、zh vits/kokoro)。
const wrEngines = computed<SynthEngine[]>(() => LANG_ENGINES[wrLang.value]);
// 级联第三级:当前发音体系的音色 sid 列表(zh 的 Kokoro 仅 8 个中文发音人)。
const wrVoices = computed<number[]>(() => voiceSids(wrEngine.value, wrLang.value));
// 指定单词渲染级联的音色标签:统一沿用「音色 N」编号。
const wrVoiceLabel = (sid: number) =>
  voiceDisplayName(wrEngine.value, sid) ?? t("settings.voiceN", { n: sid + 1 });
// 悬停提示:如引擎带有音色质量警示则拼接(现均无警示引擎,等价于基础标签)。
const wrVoiceTip = (sid: number) => {
  const base = wrVoiceLabel(sid);
  const warn = voiceWarnNote(wrEngine.value, sid);
  return warn ? `${base}｜${warn}` : base;
};

function wrPickLang(lang: SpeakLang) {
  wrLang.value = lang;
  wrEngine.value = LANG_ENGINES[lang][0];
  wrSid.value = 0;
}
function wrPickEngine(e: SynthEngine) {
  wrEngine.value = e;
  wrSid.value = 0;
}

// 物理表名 → 音频 key 前缀(words→noun;与 utils/tts.ts audioKeyOf 口径一致)。
const WR_TABLE_PREFIX: Record<string, string> = {
  words: "noun",
  verbs: "verb",
  adjectives: "adjective",
  special_words: "special",
};
const wrKeyOf = (h: WordSearchHit): string => `${WR_TABLE_PREFIX[h.table] ?? "noun"}_${h.id}`;
/** 该词在指定语言下的渲染文本(缺失返回 null,渲染前拦截)。 */
function wrText(h: WordSearchHit, lang: SpeakLang): string | null {
  if (lang === "de") return h.germanWord || null;
  return (lang === "en" ? h.meaningEn : h.meaningZh) || null;
}

/** 检索四表:无命中→弹窗提示无法渲染(需求第 1 条);有命中→展示列表待选(第 2 条)。 */
let wrSearchSeq = 0;
async function wrSearch() {
  const q = wrQuery.value.trim();
  if (!q) return;
  const seq = ++wrSearchSeq;
  wrSearching.value = true;
  wrSel.value = null;
  try {
    const r = await invoke<SearchResult>("search_words", {
      userId: userStore.userId ?? 0,
      query: q,
      exact: false,
      offset: 0,
      limit: 50,
    });
    if (seq !== wrSearchSeq) return;
    wrHits.value = r.hits;
    wrSearched.value = true;
    if (!wrHits.value.length) {
      dialog.warning({
        title: t("settings.wordTitle"),
        content: t("settings.wordNotFound"),
        positiveText: t("common.confirm"),
      });
    }
  } catch (e) {
    if (seq === wrSearchSeq) message.error(errText(e));
  } finally {
    if (seq === wrSearchSeq) wrSearching.value = false;
  }
}

/** 渲染选中词:未选词→弹窗;缺当前兰文本→提示;否则合成并播放(成功即缓存覆盖)。 */
async function wrRender() {
  const h = wrSel.value;
  if (!h) {
    dialog.warning({
      title: t("settings.wordTitle"),
      content: t("settings.wordNeedPick"),
      positiveText: t("common.confirm"),
    });
    return;
  }
  const text = wrText(h, wrLang.value);
  if (!text) {
    message.warning(t("settings.wordNoMeaning"));
    return;
  }
  wrRendering.value = true;
  try {
    // 先清后端磁盘旧音频（跨语言/引擎/音色/语速）+ 前端会话缓存，再合成落盘：
    // 后端 synthesize_word 是“先磁盘命中”，不先删就会直接返回旧文件;后端另有管理员校验，非管理员直接拒绝。
    if (wrClear.value) await clearWordAudio(wrKeyOf(h), userStore.userId ?? 0);
    const url = await auditionLang(
      text,
      wrLang.value,
      wrEngine.value,
      wrSid.value,
      wrKeyOf(h),
      wrClear.value,
    );
    if (url) {
      message.success(t("settings.wordRenderDone"));
      const audio = new Audio(url);
      audio.volume = 1;
      void audio.play();
      void refreshRender(); // 新缓存已落盘,同步刷新「一键渲染」树对应(词·引擎·音色)的已/未渲染计数
    } else {
      // 引擎未就位等后端降级(Ok(None))：渲染不成但非错误串
      message.warning(t("settings.wordRenderFail"));
    }
  } catch (e) {
    // 单词渲染失败：已有错误码走本地文案，其余统一「渲染失败」，绝不透出后端原始串
    message.warning(errCode(e) ? errText(e) : t("settings.wordRenderFail"));
  } finally {
    wrRendering.value = false;
  }
}

// ---- 数据备份（阶段38）：启动即有滚动备份（保留 5 份）；可手动导出、可从备份还原 ----
const backups = ref<BackupFileDto[]>([]);
const backupLoading = ref(false);
const backupBusy = ref(false);

/** 字节数 → 人类可读（备份多为 MB 级）。 */
function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/** 备份时间：epoch 秒 → 本地时间（后端只给秒，避免时区歧义）。 */
function fmtTime(secs: number): string {
  if (!secs) return "—";
  return new Date(secs * 1000).toLocaleString();
}

const backupKindKey = (kind: string) =>
  kind === "auto" ? "backup.kindAuto" : kind === "pre_restore" ? "backup.kindPreRestore" : "backup.kindManual";

async function refreshBackups() {
  backupLoading.value = true;
  try {
    backups.value = await invoke<BackupFileDto[]>("list_backups");
  } catch (e) {
    message.error(errText(e));
  } finally {
    backupLoading.value = false;
  }
}

/** 手动导出一份快照到默认备份目录（VACUUM INTO，WAL 安全）；返回最终路径。 */
async function doExport() {
  if (backupBusy.value) return;
  backupBusy.value = true;
  try {
    const p = await invoke<string>("export_overlay_backup", { dest: null });
    message.success(t("backup.exported", { path: p }));
    await refreshBackups();
  } catch (e) {
    message.error(errText(e));
  } finally {
    backupBusy.value = false;
  }
}

/** 还原：先落到 restore_pending.db，重启后由 init_db 替换（同时留存还原前备份）。 */
function askRestore(b: BackupFileDto) {
  dialog.warning({
    title: t("backup.confirmTitle"),
    content: t("backup.confirmContent", { name: b.name }),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("stage_restore", { dest: b.path });
        message.success(t("backup.staged"));
        dialog.info({
          title: t("backup.restartTitle"),
          content: t("backup.restartHint"),
          positiveText: t("backup.restartNow"),
          negativeText: t("common.cancel"),
          onPositiveClick: () => {
            void invoke("restart_app");
          },
        });
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}

// ---- 缓存占用（阶段38）：扫描 voices/<lang>/<engine>，可按键/引擎清理运行时合成缓存 ----
const cache = ref<CacheStats | null>(null);
const cacheLoading = ref(false);
const cacheBusy = ref(false);

async function refreshCache() {
  cacheLoading.value = true;
  try {
    cache.value = await invoke<CacheStats>("get_cache_stats");
  } catch (e) {
    message.error(errText(e));
  } finally {
    cacheLoading.value = false;
  }
}

/** 清理：不传 lang/engine 则全部清理；后端只删运行时合成缓存（录音包不动）。 */
async function clearCache(lang?: string, engine?: string) {
  if (cacheBusy.value) return;
  cacheBusy.value = true;
  try {
    const r = await invoke<ClearResult>("clear_cache", {
      userId: userStore.userId ?? 0,
      lang: lang ?? null,
      engine: engine ?? null,
    });
    message.success(t("settings.cacheCleared", { n: r.removedFiles, size: fmtBytes(r.freedBytes) }));
    await refreshCache();
  } catch (e) {
    message.error(errText(e));
  } finally {
    cacheBusy.value = false;
  }
}

function askClearAll() {
  dialog.warning({
    title: t("settings.cacheClearAll"),
    content: t("settings.cacheClearConfirm", { size: fmtBytes(cache.value?.totalBytes ?? 0) }),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => clearCache(),
  });
}

onMounted(async () => {
  try {
    status.value = await invoke<VoiceStatusDto>("get_voice_status");
  } catch {
    status.value = null;
  }
  try {
    demo.value = await invoke<RandomWordDto>("get_random_word");
  } catch {
    demo.value = null;
  }
  void refreshRender();
  void refreshBackups();
  void refreshCache();
  // 渲染进度:命中当前音色刷新实时进度,done 时释放等待让队列继续下一个。
  unlistenRender = await listen<{
    lang: string; engine: string; sid: number; processed: number; total: number; done: boolean; cancelled?: boolean;
  }>("render-progress", (ev) => {
    const p = ev.payload;
    const key = comboKey(p.lang, p.engine, p.sid);
    if (liveProg.value && liveProg.value.key === key) {
      liveProg.value = { key, processed: p.processed, total: p.total };
    }
    if (p.done && key === currentKey.value) {
      // 取消终态：提示并复位进度 UI（队列也会因 cancelRequested 停止）
      if (p.cancelled) message.info(t("settings.renderCancelled"));
      resolveCurrent?.();
      resolveCurrent = null;
    }
  });
});

onUnmounted(() => {
  // 先停队列:兑现等待中的 resolve,否则 renderSelected 会挂着并继续向后端发下一个音色。
  disposed = true;
  resolveCurrent?.();
  resolveCurrent = null;
  window.clearTimeout(renderTimer);
  renderTimer = undefined;
  unlistenRender?.();
  unlistenRender = null;
});
</script>

<template>
  <div class="min-h-full flex flex-col">
    <header class="flex items-center justify-between px-6 py-3 bg-white/80 backdrop-blur border-b border-slate-200/70 shadow-sm">
      <h1 class="flex items-center gap-2.5 text-lg font-bold text-slate-800">
        <BrandMark :size="34" dots />
        ⚙️ {{ t("settings.title") }}
      </h1>
      <button class="yg-pill yg-press" @click="router.push({ name: 'select' })">↩ {{ t("common.back") }}</button>
    </header>

    <main class="flex-1 flex flex-col items-center p-6">
      <div class="w-full max-w-2xl">
        <!-- 模块标签栏：点击切换主题/发音引擎/一键渲染/指定单词渲染/语音库 -->
        <div class="mb-5 flex flex-wrap gap-1.5 rounded-xl bg-white/70 border border-slate-200/70 p-1.5">
          <button
            v-for="tb in TABS"
            :key="tb"
            class="yg-pill yg-press flex items-center gap-1.5 px-3 py-1.5 text-sm font-semibold transition"
            :class="activeTab === tb ? 'bg-blue-500 text-white' : 'text-slate-600 hover:bg-slate-100'"
            @click="activeTab = tb"
          >
            <span>{{ TAB_META[tb].icon }}</span>
            <span>{{ t(TAB_META[tb].nameKey) }}</span>
          </button>
        </div>

        <!-- 一键切换主题（Phase 0）：八套主题,点击选「当天/永久」;仅改视觉、业务逻辑与功能不变 -->
        <div v-show="activeTab === 'theme'" class="yg-card p-4">
          <h2 class="text-xl font-bold text-slate-800 mb-1">🎨 {{ t("theme.title") }}</h2>
          <p class="text-sm text-slate-500 mb-3">{{ t("theme.desc") }}</p>

          <!-- 状态条：当前生效口径（轮换/永久/今日临时）+ 恢复每日轮换 -->
          <div class="flex items-center justify-between gap-2 rounded-lg bg-slate-50 border border-slate-100 px-3 py-2 mb-3">
            <span class="text-xs font-semibold text-slate-600">{{ scopeLabel }}</span>
            <button
              v-if="currentScope !== 'rotate'"
              class="yg-pill yg-press text-xs py-1 px-2.5 bg-slate-100 text-slate-600 shrink-0"
              @click="resumeRotate"
            >↻ {{ t("theme.resumeRotate") }}</button>
          </div>

          <div class="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-2.5">
            <div
              v-for="th in THEME_LIST"
              :key="th.id"
              role="button"
              tabindex="0"
              class="yg-press flex flex-col items-center gap-2 rounded-xl border p-3 transition text-center cursor-pointer"
              :class="themeStore.theme === th.id ? 'border-blue-500 bg-blue-50/60 ring-2 ring-blue-400' : 'border-slate-200 bg-white hover:border-blue-300'"
              @click="onCardClick(th.id)"
              @keydown.enter="onCardClick(th.id)"
            >
              <span class="flex gap-1">
                <span v-for="(c, i) in th.swatches" :key="i" class="w-4 h-4 rounded-full border border-black/10" :style="{ background: c }"></span>
              </span>
              <span class="text-xs font-semibold text-slate-700">{{ t(th.nameKey) }}</span>
              <span v-if="themeStore.theme === th.id" class="text-[10px] font-semibold text-blue-600">✓ {{ t("theme.inUse") }}</span>

              <!-- 点击卡片展开二选一：当天（仅今日临时）/ 永久（长期锁定） -->
              <div v-if="pendingTheme === th.id" class="flex gap-1.5 mt-1">
                <button
                  class="yg-pill yg-press text-[11px] py-1 px-2 bg-white border border-blue-200 text-blue-600"
                  @click.stop="applyScope('today', th.id)"
                >{{ t("theme.today") }}</button>
                <button
                  class="yg-pill yg-press text-[11px] py-1 px-2 bg-blue-500 text-white"
                  @click.stop="applyScope('permanent', th.id)"
                >{{ t("theme.permanent") }}</button>
              </div>
            </div>
          </div>

          <!-- 自定义背景图（针对当前主题）：上传跨界面显示、有图隐默认装饰;取消恢复 -->
          <div class="mt-4 pt-3 border-t border-slate-100">
            <div class="flex items-center justify-between gap-2 mb-1">
              <span class="text-sm font-semibold text-slate-700">🖼️ {{ t("theme.customBgTitle") }} · {{ themeName(themeStore.theme) }}</span>
              <div class="flex items-center gap-2 shrink-0">
                <button class="yg-pill yg-press text-xs py-1 px-2.5 bg-blue-500 text-white" @click="pickBgFile">{{ t("theme.uploadBg") }}</button>
                <button v-if="hasCustomBg" class="yg-pill yg-press text-xs py-1 px-2.5 bg-slate-100 text-slate-600" @click="cancelBg">{{ t("theme.cancelCustomBg") }}</button>
              </div>
            </div>
            <p class="text-xs text-slate-500">{{ t("theme.customBgHint") }}</p>
            <input ref="bgInput" type="file" accept="image/*" class="hidden" @change="onBgFile" />
          </div>
        </div>

        <!-- 发音引擎：语言 → 发音体系 → 音色 三级选择树（选中标签才展开） -->
        <div v-show="activeTab === 'engine'">
        <h2 class="text-xl font-bold text-slate-800 mb-1">🎚️ {{ t("settings.selectEngineTitle") }}</h2>
        <p class="text-sm text-slate-500 mb-4">{{ t("settings.selectEngineDesc") }}</p>

        <!-- 德语发音方案：默认 Supertonic 音色 6（全库预渲染）+ 已修复纠正发音恒优先 -->
        <div class="yg-card p-4 mb-4">
          <div class="flex items-center justify-between gap-2 mb-1">
            <span class="text-sm font-semibold text-slate-800">🇩🇪 {{ t("settings.dePolicyTitle") }}</span>
            <span class="text-xs font-semibold text-blue-600">{{ activeLabel("de") }}</span>
          </div>
          <p class="text-xs text-slate-500 mb-3">{{ t("settings.dePolicyDesc") }}</p>
          <div class="flex flex-wrap gap-2">
            <button
              class="yg-pill yg-press text-xs py-1.5 px-3"
              :class="cfg.de.engine === 'supertonic' && cfg.de.sid === 5 ? 'bg-blue-500 text-white font-semibold' : 'bg-slate-100 text-slate-700'"
              :disabled="auditioning"
              @click="pickConfig('de', 'supertonic', 5)"
            >✓ {{ t("settings.deUseRecommended") }}</button>
            <button
              class="yg-pill yg-press text-xs py-1.5 px-3 bg-slate-100 text-slate-700"
              @click="router.push('/words')"
            >🛠️ {{ t("settings.deManageOverrides") }}</button>
          </div>
        </div>

        <!-- 随包音频保护提示：预渲染与纠正发音已内置，禁止改动随包音频目录 -->
        <div class="yg-card p-4 mb-4 border border-amber-200 bg-amber-50/70">
          <div class="text-sm font-semibold text-amber-900">⚠️ {{ t("settings.audioGuardTitle") }}</div>
          <p class="text-xs text-amber-800 mt-1">{{ t("settings.audioGuardDesc") }}</p>
        </div>

        <!-- 答题快捷键（阶段38）：学习/测试页 1/2/3 作答、←/→ 切题、空格发音 -->
        <div class="yg-card p-4 mb-4 flex items-center justify-between gap-3">
          <div class="min-w-0">
            <div class="text-sm font-semibold text-slate-800">⌨️ {{ t("settings.hotkeys") }}</div>
            <p class="text-xs text-slate-500 mt-0.5">{{ t("settings.hotkeysHint") }}</p>
          </div>
          <button
            class="yg-pill yg-press shrink-0"
            role="switch"
            :aria-checked="hotkeysOn"
            :class="hotkeysOn ? 'bg-emerald-500 text-white' : 'bg-slate-100 text-slate-500'"
            @click="toggleHotkeys"
          >
            {{ hotkeysOn ? t("settings.hotkeysOn") : t("settings.hotkeysOff") }}
          </button>
        </div>

        <!-- 结算庆祝特效（阶段43）：学完一组 / 结束测试的 10 秒动画 + 燃曲 -->
        <div class="yg-card p-4 mb-4 flex items-center justify-between gap-3">
          <div class="min-w-0">
            <div class="text-sm font-semibold text-slate-800">🎆 {{ t("settings.fx") }}</div>
            <p class="text-xs text-slate-500 mt-0.5">{{ t("settings.fxHint") }}</p>
          </div>
          <button
            class="yg-pill yg-press shrink-0"
            role="switch"
            :aria-checked="fxOn"
            :class="fxOn ? 'bg-emerald-500 text-white' : 'bg-slate-100 text-slate-500'"
            @click="toggleFx"
          >
            {{ fxOn ? t("settings.fxOn") : t("settings.fxOff") }}
          </button>
        </div>

        <!-- 语言 → 发音体系 → 音色 三级选择树：选中即三语发音即时生效 -->
        <div class="space-y-3">
          <div v-for="lang in CFG_LANGS" :key="lang" class="yg-card p-4">
            <div class="flex items-center justify-between mb-2">
              <div class="flex items-center gap-2">
                <span class="text-base leading-none">{{ langFlag(lang) }}</span>
                <span class="text-sm font-semibold text-slate-800">{{ t(langNameKey(lang)) }}</span>
              </div>
              <span class="text-xs font-semibold text-blue-600">{{ activeLabel(lang) }}</span>
            </div>
            <div class="space-y-2">
              <div
                v-for="e in LANG_ENGINE_OPTIONS[lang]"
                :key="e"
                class="rounded-lg border p-2.5 transition"
                :class="cfg[lang].engine === e ? 'border-blue-400 bg-blue-50/60' : 'border-slate-100 bg-white'"
              >
                <button
                  class="flex items-center gap-2 w-full text-left yg-press"
                  :disabled="auditioning"
                  @click="pickConfig(lang, e, engineVoiceCount(e, lang) > 0 ? (cfg[lang].engine === e ? cfg[lang].sid : 0) : 0)"
                >
                  <span class="text-base leading-none">{{ LANG_ENGINE_META[e].icon }}</span>
                  <span class="text-sm font-semibold text-slate-800">{{ t(LANG_ENGINE_META[e].nameKey) }}</span>
                  <span v-if="cfg[lang].engine === e" class="ml-auto text-[11px] font-semibold text-blue-600">✓ {{ t("settings.inUse") }}</span>
                </button>
                <div v-if="engineVoiceCount(e, lang) > 0" class="flex flex-wrap gap-1.5 pl-7 mt-2">
                  <button
                    v-for="n in engineVoiceCount(e, lang)"
                    :key="n"
                    class="yg-pill yg-press text-xs py-1 px-2.5"
                    :class="cfg[lang].engine === e && cfg[lang].sid === n - 1 ? 'bg-blue-500 text-white font-semibold' : 'bg-slate-100 text-slate-700'"
                    :disabled="auditioning"
                    @click="pickConfig(lang, e, n - 1)"
                  >{{ t("settings.voiceN", { n }) }}</button>
                </div>
              </div>
            </div>
          </div>
        </div>

        </div>

        <!-- 一键渲染：语言→发音体系→音色 三级分类树,多选 + 顺序渲染 + 每音色进度/已未渲染计数 -->
        <div v-show="activeTab === 'render'" class="mt-6 yg-card p-4 border border-amber-200 bg-amber-50/70 mb-3">
          <div class="text-sm font-semibold text-amber-900">⚠️ {{ t("settings.audioGuardTitle") }}</div>
          <p class="text-xs text-amber-800 mt-1">{{ t("settings.audioGuardDesc") }}</p>
        </div>
        <div v-show="activeTab === 'render'" class="mt-6 yg-card p-4">
          <div class="flex items-center justify-between mb-1">
            <span class="text-sm font-semibold text-slate-800">🎞️ {{ t("settings.renderTitle") }}</span>
            <div class="flex items-center gap-2">
              <button
                class="yg-pill yg-press text-xs py-1 px-2.5 bg-blue-500 text-white disabled:bg-slate-200 disabled:text-slate-400"
                :disabled="queueing || selectedCount === 0"
                @click="renderSelected"
              >▶ {{ t("settings.renderSelected", { n: selectedCount }) }}</button>
              <button
                v-if="queueing"
                class="yg-pill yg-press text-xs py-1 px-2.5 bg-rose-500 text-white"
                @click="cancelRender"
              >⏹ {{ t("settings.renderCancel") }}</button>
              <button
                class="yg-pill yg-press text-xs py-1 px-2.5 bg-slate-100 text-slate-600"
                :disabled="queueing"
                @click="refreshRender"
              >↻ {{ t("settings.renderRefresh") }}</button>
            </div>
          </div>
          <p class="text-xs text-slate-500 mb-3">{{ t("settings.renderDesc") }}</p>

          <div class="space-y-3">
            <div v-for="l in overview" :key="l.lang" class="rounded-lg border border-slate-100 overflow-hidden">
              <!-- 语言头 -->
              <div class="flex items-center justify-between px-3 py-2 bg-slate-50/70">
                <button class="flex items-center gap-2 yg-press text-left" @click="toggleLang(l.lang)">
                  <span class="text-slate-400 text-xs w-3">{{ isExpandedLang(l.lang) ? "▾" : "▸" }}</span>
                  <span class="text-base leading-none">{{ langFlag(l.lang) }}</span>
                  <span class="text-sm font-semibold text-slate-800">{{ t(langNameKey(l.lang)) }}</span>
                  <span class="text-xs text-slate-500 tabular-nums">{{ t("settings.renderTotalWords", { n: l.total }) }}</span>
                </button>
                <button
                  class="text-xs text-blue-600 yg-press disabled:text-slate-300 whitespace-nowrap"
                  :disabled="queueing || !selectableKeys(l.lang).length"
                  @click="toggleLangSelectAll(l.lang)"
                >{{ t("settings.renderSelectPending") }}</button>
              </div>

              <!-- 引擎分组 → 音色行 -->
              <div v-if="isExpandedLang(l.lang)" class="px-3 py-2.5 space-y-3">
                <div v-for="e in l.engines" :key="e.engine">
                  <div class="flex items-center gap-1.5 mb-1.5">
                    <span class="text-sm leading-none">{{ engineIcon(e.engine) }}</span>
                    <span class="text-xs font-semibold text-slate-600">{{ t(engineNameKey(e.engine)) }}</span>
                    <span v-if="!e.installed" class="text-[11px] text-amber-600">{{ t("settings.notInstalled") }}</span>
                  </div>
                  <div class="space-y-1.5 pl-4">
                    <div v-for="v in e.voices" :key="v.sid" class="flex items-center gap-2.5">
                      <input
                        type="checkbox"
                        class="accent-blue-500 shrink-0"
                        :checked="isSelected(comboKey(l.lang, e.engine, v.sid))"
                        :disabled="queueing || !e.installed || v.unrendered === 0"
                        @change="toggleSelect(comboKey(l.lang, e.engine, v.sid))"
                      />
                      <span class="w-16 shrink-0 text-xs font-semibold text-slate-700">{{ t("settings.voiceN", { n: v.sid + 1 }) }}</span>
                      <div class="flex-1 h-2 rounded-full bg-slate-100 overflow-hidden">
                        <div
                          class="h-full rounded-full transition-all"
                          :class="v.unrendered === 0 ? 'bg-green-500' : 'bg-blue-500'"
                          :style="{ width: pct(v.rendered, l.total) + '%' }"
                        ></div>
                      </div>
                      <span
                        v-if="currentKey === comboKey(l.lang, e.engine, v.sid) && liveProg"
                        class="w-32 shrink-0 text-right text-[11px] text-blue-600 tabular-nums"
                      >{{ t("settings.rendering", { p: liveProg.processed, q: liveProg.total }) }}</span>
                      <span v-else class="w-32 shrink-0 text-right text-[11px] text-slate-500 tabular-nums">
                        ✓ {{ v.rendered }} · {{ t("settings.renderUnrendered", { n: v.unrendered }) }}
                      </span>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>

        <!-- 指定单词渲染：检索四表 → 选词 → 语言→体系→音色 级联 → 渲染缓存 -->
        <div v-show="activeTab === 'word'" class="mt-6 yg-card p-4">
          <h2 class="text-sm font-semibold text-slate-800 mb-1">🔤 {{ t("settings.wordTitle") }}</h2>
          <p class="text-xs text-slate-500 mb-3">{{ t("settings.wordDesc") }}</p>

          <!-- 检索行 -->
          <div class="flex gap-2 mb-3">
            <input
              v-model="wrQuery"
              type="text"
              class="flex-1 rounded-lg border border-slate-200 px-3 py-2 text-sm outline-none focus:border-blue-400"
              :placeholder="t('settings.wordSearchPh')"
              @keydown.enter="wrSearch"
            />
            <button
              class="yg-pill yg-press bg-blue-500 text-white text-sm py-2 px-4 shrink-0 disabled:bg-slate-200 disabled:text-slate-400"
              :disabled="wrSearching || !wrQuery.trim()"
              @click="wrSearch"
            >🔍 {{ wrSearching ? "…" : t("settings.wordSearchBtn") }}</button>
          </div>

          <!-- 命中列表：需先选中 1 词才能渲染 -->
          <div v-if="wrSearched && wrHits.length" class="mb-3">
            <p class="text-xs text-slate-500 mb-1.5">{{ t("settings.wordResults", { n: wrHits.length }) }} · {{ t("settings.wordPickHint") }}</p>
            <div class="max-h-48 overflow-y-auto space-y-1.5">
              <button
                v-for="h in wrHits"
                :key="h.table + '_' + h.id"
                class="w-full text-left rounded-lg border p-2.5 transition yg-press"
                :class="wrSel && wrSel.id === h.id && wrSel.table === h.table ? 'border-blue-400 bg-blue-50/60' : 'border-slate-100 bg-white hover:border-blue-200'"
                @click="wrSel = h"
              >
                <div class="flex items-center gap-2">
                  <span class="text-sm font-semibold text-slate-800">{{ h.germanWord }}</span>
                  <span v-if="h.phonetic" class="text-xs text-slate-400">[{{ h.phonetic }}]</span>
                  <span v-if="wrSel && wrSel.id === h.id && wrSel.table === h.table" class="ml-auto text-[11px] font-semibold text-blue-600">✓ {{ t("settings.wordSelected") }}</span>
                </div>
                <div class="text-xs text-slate-500 mt-0.5">
                  <span class="text-[10px] px-1.5 py-0.5 rounded bg-slate-100 text-slate-500 mr-1.5">{{ h.table }}</span>
                  {{ h.meaningZh || h.meaningEn || "" }}
                </div>
              </button>
            </div>
          </div>

          <!-- 级联：语言 → 发音体系 → 音色 -->
          <div class="space-y-3 rounded-lg bg-slate-50/70 border border-slate-100 p-3">
            <div>
              <div class="text-xs font-semibold text-slate-600 mb-1.5">{{ t("settings.wordLangLabel") }}</div>
              <div class="flex flex-wrap gap-1.5">
                <button
                  v-for="lang in CFG_LANGS"
                  :key="lang"
                  class="yg-pill yg-press text-sm py-1 px-3"
                  :class="wrLang === lang ? 'bg-blue-500 text-white font-semibold' : 'bg-slate-100 text-slate-700'"
                  @click="wrPickLang(lang)"
                >{{ langFlag(lang) }} {{ t(langNameKey(lang)) }}</button>
              </div>
            </div>
            <div>
              <div class="text-xs font-semibold text-slate-600 mb-1.5">{{ t("settings.wordEngineLabel") }}</div>
              <div class="flex flex-wrap gap-1.5">
                <button
                  v-for="e in wrEngines"
                  :key="e"
                  class="yg-pill yg-press text-sm py-1 px-3 flex items-center gap-1.5"
                  :class="wrEngine === e ? 'bg-blue-500 text-white font-semibold' : 'bg-slate-100 text-slate-700'"
                  @click="wrPickEngine(e)"
                ><span>{{ ENGINE_META[e].icon }}</span><span>{{ t(ENGINE_META[e].nameKey) }}</span></button>
              </div>
            </div>
            <div>
              <div class="text-xs font-semibold text-slate-600 mb-1.5">{{ t("settings.wordVoiceLabel") }}</div>
              <div class="flex flex-wrap gap-1.5">
                <button
                  v-for="sid in wrVoices"
                  :key="sid"
                  class="yg-pill yg-press text-sm py-1 px-3"
                  :class="wrSid === sid ? 'bg-blue-500 text-white font-semibold' : 'bg-slate-100 text-slate-700'"
                  :title="wrVoiceTip(sid)"
                  @click="wrSid = sid"
                >{{ wrVoiceLabel(sid) }}</button>
              </div>
            </div>
          </div>

          <!-- 覆盖重渲染开关（默认开）：勾选=先清该词全部旧音频再重合成；取消=同参数直接命中/新增 -->
          <label class="mt-4 flex items-start gap-2 text-xs text-slate-600 cursor-pointer select-none">
            <input v-model="wrClear" type="checkbox" class="mt-0.5 accent-blue-600" />
            <span>
              <span class="font-semibold">{{ t("settings.wordClearLabel") }}</span>
              <span class="block text-slate-400">{{ t("settings.wordClearHint") }}</span>
            </span>
          </label>

          <!-- 渲染按钮 -->
          <button
            class="mt-3 w-full yg-pill yg-press bg-blue-500 text-white text-sm py-2.5 disabled:bg-slate-200 disabled:text-slate-400"
            :disabled="wrRendering"
            @click="wrRender"
          >▶ {{ wrRendering ? t("settings.wordRendering") : t("settings.wordRenderBtn") }}</button>
        </div>

        <!-- 语音库状态 -->
        <div v-if="status" v-show="activeTab === 'lib'" class="mt-5 yg-card p-4 text-sm text-slate-600 space-y-1.5">
          <div class="font-semibold text-slate-800">📦 {{ t("settings.libTitle") }}</div>
          <div>{{ coverageText }}</div>
          <div>
            {{ t("settings.supertonicTool") }}:
            <span :class="status.supertonicInstalled ? 'text-green-600 font-semibold' : 'text-amber-600'">
              {{ status.supertonicInstalled ? t("settings.installed") : t("settings.notInstalled") }}
            </span>
            <span v-if="!status.supertonicInstalled" class="text-xs text-slate-400">（{{ t("settings.supertonicToolHint") }}）</span>
          </div>
          <div class="text-xs text-slate-400 break-all">{{ t("settings.dir") }}: {{ status.resourceDir ?? t("settings.dirNone") }}</div>
          <div class="text-xs text-slate-400 break-all">{{ t("settings.userDir") }}: {{ status.userDir }}</div>
          <p class="text-xs text-slate-500 pt-1 border-t border-slate-100">{{ t("settings.fallbackHint") }}</p>
        </div>

        <!-- 数据备份（阶段38）：启动滚动备份 + 手动导出 + 从备份还原 -->
        <div v-show="activeTab === 'lib'" class="mt-5 yg-card p-4 text-sm text-slate-600 space-y-1.5">
          <div class="flex items-center justify-between gap-3">
            <div class="font-semibold text-slate-800">💾 {{ t("backup.title") }}</div>
            <button
              class="yg-pill yg-press text-xs shrink-0 disabled:opacity-40"
              :disabled="backupBusy"
              @click="doExport"
            >⬇ {{ backupBusy ? t("common.loading") : t("backup.export") }}</button>
          </div>
          <p class="text-xs text-slate-500">{{ t("backup.desc") }}</p>
          <p v-if="backupLoading" class="text-xs text-slate-400">{{ t("common.loading") }}</p>
          <p v-else-if="backups.length === 0" class="text-xs text-slate-400">{{ t("backup.none") }}</p>
          <div v-else class="max-h-64 overflow-auto space-y-1.5">
            <div
              v-for="b in backups"
              :key="b.path"
              class="flex items-center justify-between gap-2 flex-wrap border-t border-slate-100 pt-1.5 first:border-0 first:pt-0"
            >
              <div class="min-w-0">
                <div class="text-xs font-semibold text-slate-700 break-all">{{ b.name }}</div>
                <div class="text-xs text-slate-400">
                  {{ t(backupKindKey(b.kind)) }} · {{ fmtBytes(b.bytes) }} · {{ fmtTime(b.createdAt) }}
                </div>
              </div>
              <button class="yg-pill yg-press text-xs shrink-0" @click="askRestore(b)">
                ⟲ {{ t("backup.import") }}
              </button>
            </div>
          </div>
          <p class="text-xs text-slate-500 pt-1 border-t border-slate-100">{{ t("backup.autoHint") }}</p>
        </div>

        <!-- 缓存占用（阶段38）：按 语言·引擎 展示，可局部/全部清理（只清运行时合成缓存） -->
        <div v-show="activeTab === 'lib'" class="mt-4 yg-card p-4 text-sm text-slate-600 space-y-1.5">
          <div class="flex items-center justify-between gap-3 flex-wrap">
            <div class="font-semibold text-slate-800">🧹 {{ t("settings.cacheTitle") }}</div>
            <div class="flex items-center gap-2 shrink-0">
              <button class="yg-pill yg-press text-xs" :disabled="cacheBusy" @click="refreshCache">
                ↻ {{ t("settings.cacheRefresh") }}
              </button>
              <button
                class="yg-pill yg-press text-xs text-rose-600 disabled:opacity-40"
                :disabled="cacheBusy || !(cache?.totalFiles ?? 0)"
                @click="askClearAll"
              >🧹 {{ t("settings.cacheClearAll") }}</button>
            </div>
          </div>
          <p v-if="cacheLoading" class="text-xs text-slate-400">{{ t("common.loading") }}</p>
          <template v-else-if="cache">
            <p class="text-xs text-slate-500">
              {{ t("settings.cacheTotal", { n: cache.totalFiles, size: fmtBytes(cache.totalBytes) }) }}
            </p>
            <p v-if="cache.items.length === 0" class="text-xs text-slate-400">{{ t("settings.cacheEmpty") }}</p>
            <div
              v-for="c in cache.items"
              :key="c.lang + '/' + c.engine"
              class="flex items-center justify-between gap-2 border-t border-slate-100 pt-1.5"
            >
              <span class="text-xs">
                {{ c.lang }} · {{ c.engine }} · {{ t("settings.cacheFiles", { n: c.files }) }} · {{ fmtBytes(c.bytes) }}
              </span>
              <button
                class="yg-pill yg-press text-xs shrink-0"
                :disabled="cacheBusy"
                @click="clearCache(c.lang, c.engine)"
              >{{ t("settings.cacheClear") }}</button>
            </div>
            <p class="text-xs text-slate-400 break-all">{{ cache.dir }}</p>
          </template>
        </div>
      </div>
    </main>
  </div>
</template>
