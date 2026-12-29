<script setup lang="ts">
// 单词管理（阶段31）：检索四张合并词表（words/verbs/adjectives/special_words），
// 命中后可修改任意字段或删除。写操作仅管理员；base 行编辑走 overlay 覆盖机制（后端处理）。
// 阶段44：①各模块改为「新增/检索/回收站」标签左右切换（原本纵向全部平铺）;②检索命中行可上传音频「纠正发音」
// （写覆盖层 `voices/override/de/<key>.<ext>`,仅 AAC/M4A/MP3/WAV）,上传后该词发音即刻被替换。
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { dialog, message } from "../utils/notify";
import { errCode, errText } from "../utils/errors";
import { deleteWordAudioOverride, setWordAudioOverride, speakGermanFile } from "../utils/tts";
import { useUserStore } from "../stores/userStore";
import AsyncState from "../components/AsyncState.vue";
import GenderGuideButton from "../components/GenderGuideButton.vue";
import GenderRecogText from "../components/GenderRecogText.vue";
import SceneSelect from "../components/SceneSelect.vue";
import { crossTable } from "../utils/crossTable";
import { formatDbTime } from "../utils/time";
import type {
  ContentItem,
  DeletedWordDto,
  Feature,
  SceneMainInfo,
  SearchResult,
  WordAddResult,
  WordSceneInfo,
  WordSearchHit,
} from "../types";

const { t, te, locale } = useI18n();
const router = useRouter();
const userStore = useUserStore();

// ---- 模块标签（阶段44）：新增/检索/回收站左右切换,一次只看一个模块 ----
const TABS = ["add", "search", "trash"] as const;
type TabId = (typeof TABS)[number];
const TAB_META: Record<TabId, { icon: string; nameKey: string }> = {
  add: { icon: "➕", nameKey: "word.tabAdd" },
  search: { icon: "🔍", nameKey: "word.tabSearch" },
  trash: { icon: "♻️", nameKey: "word.tabTrash" },
};
// 默认停在检索:纠正发音的入口就在命中行上
const activeTab = ref<TabId>("search");
// 新增与回收站都是管理员写操作,普通用户只保留检索
const visibleTabs = computed<TabId[]>(() => (userStore.isAdmin ? [...TABS] : ["search"]));

// 回收站面板首次切进时才拉列表（进页不背三个请求）
watch(activeTab, (tb) => {
  if (tb === "trash" && trashItems.value.length === 0) void loadTrash();
});

// ---- 检索 ----
const query = ref("");
const exact = ref(false);
const searching = ref(false);
const searched = ref(false);
const searchError = ref<string | null>(null);
const hits = ref<WordSearchHit[]>([]);
// 分页（阶段38）：四表命中总数与是否还有下一页
const PAGE_SIZE = 50;
const totalHits = ref(0);
const hasMore = ref(false);

/** `reset=true` 从第 0 条重查（换词/刷新）；否则按已加载条数续接下一页。 */
async function fetchPage(reset: boolean) {
  const q = query.value.trim();
  if (!q) return;
  searching.value = true;
  searchError.value = null;
  if (reset) {
    closeForm();
    closeVoice(); // 重查后 hits 整体换代,旧面板的目标词对象会失效
    hits.value = [];
  }
  const offset = reset ? 0 : hits.value.length;
  try {
    const r = await invoke<SearchResult>("search_words", {
      userId: userStore.userId ?? 0,
      query: q,
      exact: exact.value,
      offset,
      limit: PAGE_SIZE,
    });
    hits.value = reset ? r.hits : [...hits.value, ...r.hits];
    totalHits.value = r.total;
    hasMore.value = r.hasMore;
    searched.value = true;
  } catch (e) {
    if (reset) hits.value = [];
    searched.value = true;
    totalHits.value = 0;
    hasMore.value = false;
    searchError.value = errText(e);
  } finally {
    searching.value = false;
  }
}

const search = () => fetchPage(true);
const loadMore = () => fetchPage(false);

// ---- 编辑表单 ----
const TABLE_LABEL_KEYS: Record<string, string> = {
  words: "feature.gender",
  verbs: "feature.verb",
  adjectives: "feature.adjective",
  special_words: "feature.special",
};
// 冠词只能是 der/die/das：base.db 与 overlay 的 words.gender 均有 CHECK(der/die/das)，
// 旧版编辑下拉放过 des/dem/den 会直接撞约束使整次保存失败，故与新增口径统一收窄为三冠词。
const GENDERS = ["der", "die", "das"] as const;

const editing = ref<WordSearchHit | null>(null);
const formCols = ref<{ col: string; value: string }[]>([]);
const saving = ref(false);

// 场景编辑与同场景对照词
const sceneMains = ref<SceneMainInfo[]>([]);
const wordScenes = ref<WordSceneInfo[]>([]);
const selectedSceneIds = ref<string[]>([]);
const relatedGroups = ref<Record<string, ContentItem[]>>({
  synonym: [],
  near_synonym: [],
  antonym: [],
});
const sceneDirty = ref(false);
const sceneLoading = ref(false);

let crossScenesSeq = 0;
watch(crossTable, async () => {
  if (!editing.value) return;
  const seq = ++crossScenesSeq;
  const feature = TABLE_FEATURE[editing.value.table] ?? "noun";
  try {
    const list = await invoke<SceneMainInfo[]>("list_scenes", {
      feature,
      crossTable: crossTable.value,
    });
    if (seq === crossScenesSeq) sceneMains.value = list;
  } catch {
    // 仅刷新场景计数，忽略并发切换词条导致的瞬时失败
  }
});

/** 列名 → 本地化标签：conj_* 复用 fields.*；其余优先 fields.*，其次 word.*，兜底原列名。 */
function labelOf(col: string): string {
  const base = col.startsWith("conj_") ? col.slice(5) : col;
  if (te(`fields.${base}`)) return t(`fields.${base}`);
  if (te(`word.${col}`)) return t(`word.${col}`);
  return col;
}

function isGenderCol(col: string) {
  return col === "gender";
}
function isSeparableCol(col: string) {
  return col === "separable";
}

const TABLE_FEATURE: Record<string, Feature> = {
  words: "noun",
  verbs: "verb",
  adjectives: "adjective",
  special_words: "special",
};

function sceneSelectionOf(id: string): { mainId: string; subId: string }[] {
  for (const m of sceneMains.value) {
    const s = m.subs.find((x) => x.id === id);
    if (s) return [{ mainId: m.id, subId: s.id }];
  }
  return [];
}

function toggleWordScene(id: string) {
  const i = selectedSceneIds.value.indexOf(id);
  if (i >= 0) selectedSceneIds.value.splice(i, 1);
  else selectedSceneIds.value.push(id);
  sceneDirty.value = true;
}

function replaceWordScenes(ids: string[]) {
  selectedSceneIds.value = [...ids];
  sceneDirty.value = true;
}

function sceneLabel(s: WordSceneInfo): string {
  const main = locale.value.startsWith("zh") ? s.mainNameZh : locale.value.startsWith("de") ? s.mainNameDe : s.mainNameEn;
  const sub = locale.value.startsWith("zh") ? s.subNameZh : locale.value.startsWith("de") ? s.subNameDe : s.subNameEn;
  return `${main} / ${sub}`;
}

async function loadWordScenes(hit: WordSearchHit) {
  sceneLoading.value = true;
  try {
    const feature = TABLE_FEATURE[hit.table] ?? "noun";
    const [mains, scenes, synonym, near, antonym] = await Promise.all([
      invoke<SceneMainInfo[]>("list_scenes", { feature, crossTable: crossTable.value }),
      invoke<WordSceneInfo[]>("get_word_scenes", {
        userId: userStore.userId ?? 0,
        table: hit.table,
        source: hit.source,
        id: hit.id,
      }),
      invoke<ContentItem[]>("list_related_words", { feature, id: hit.id, relationType: "synonym" }),
      invoke<ContentItem[]>("list_related_words", { feature, id: hit.id, relationType: "near_synonym" }),
      invoke<ContentItem[]>("list_related_words", { feature, id: hit.id, relationType: "antonym" }),
    ]);
    sceneMains.value = mains;
    wordScenes.value = scenes;
    selectedSceneIds.value = scenes.map((s) => s.subId);
    relatedGroups.value = { synonym, near_synonym: near, antonym };
    sceneDirty.value = false;
  } catch (e) {
    message.error(errText(e));
  } finally {
    sceneLoading.value = false;
  }
}

async function reMatchScenes() {
  const hit = editing.value;
  if (!hit) return;
  try {
    await invoke("set_word_scenes", {
      userId: userStore.userId ?? 0,
      table: hit.table,
      source: hit.source,
      id: hit.id,
      scenes: [],
    });
    await loadWordScenes(hit);
    message.success(t("scene.reMatch"));
  } catch (e) {
    message.error(errText(e));
  }
}

async function openEdit(hit: WordSearchHit) {
  try {
    const rows = await invoke<[string, string | null][]>("get_word_fields", {
      userId: userStore.userId ?? 0,
      table: hit.table,
      source: hit.source,
      id: hit.id,
    });
    formCols.value = rows.map(([col, value]) => ({ col, value: value ?? "" }));
    editing.value = hit;
    void loadWordScenes(hit);
  } catch (e) {
    message.error(errText(e));
  }
}

function closeForm() {
  editing.value = null;
  formCols.value = [];
  wordScenes.value = [];
  selectedSceneIds.value = [];
  relatedGroups.value = { synonym: [], near_synonym: [], antonym: [] };
  sceneDirty.value = false;
}

async function save() {
  const hit = editing.value;
  if (!hit) return;
  saving.value = true;
  try {
    const fields: Record<string, string> = {};
    for (const c of formCols.value) fields[c.col] = c.value;
    // 先写场景再改词：base 行编辑会换成 overlay 新 id，后端会把场景关系一并迁移过去。
    if (sceneDirty.value) {
      await invoke("set_word_scenes", {
        userId: userStore.userId ?? 0,
        table: hit.table,
        source: hit.source,
        id: hit.id,
        scenes: selectedSceneIds.value.flatMap(sceneSelectionOf),
      });
    }
    await invoke("update_word", {
      userId: userStore.userId ?? 0,
      table: hit.table,
      source: hit.source,
      id: hit.id,
      fields,
    });
    message.success(t("word.saved"));
    closeForm();
    await search();
  } catch (e) {
    message.error(errText(e));
  } finally {
    saving.value = false;
  }
}

function askDelete(hit: WordSearchHit) {
  dialog.warning({
    title: t("word.delete"),
    content: `${t("word.deleteConfirm")} ${hit.germanWord}`,
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("delete_word", {
          userId: userStore.userId ?? 0,
          table: hit.table,
          source: hit.source,
          id: hit.id,
        });
        message.success(t("word.deleted"));
        if (editing.value?.id === hit.id && editing.value?.table === hit.table) closeForm();
        await search();
        if (activeTab.value === "trash") await loadTrash();
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}

// ---- 回收站（阶段38）：删除改为可还原；纯 overlay 增量词可彻底删除 ----
const trashLoading = ref(false);
const trashItems = ref<DeletedWordDto[]>([]);

async function loadTrash() {
  trashLoading.value = true;
  try {
    trashItems.value = await invoke<DeletedWordDto[]>("list_deleted_words", {
      userId: userStore.userId ?? 0,
    });
  } catch (e) {
    message.error(errText(e));
  } finally {
    trashLoading.value = false;
  }
}

async function restoreItem(item: DeletedWordDto) {
  try {
    await invoke("restore_word", { userId: userStore.userId ?? 0, recordId: item.recordId });
    message.success(t("trash.restored", { word: item.germanWord }));
    await loadTrash();
    if (searched.value) await search();
  } catch (e) {
    if (errCode(e) === "DUPLICATE_WORD") message.warning(t("trash.restoreDuplicate", { word: item.germanWord }));
    else message.error(errText(e));
  }
}

function askPurge(item: DeletedWordDto) {
  dialog.warning({
    title: t("trash.purge"),
    content: t("trash.purgeConfirm", { word: item.germanWord }),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await invoke("purge_deleted_word", { userId: userStore.userId ?? 0, recordId: item.recordId });
        message.success(t("trash.purged"));
        await loadTrash();
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}

// ---- 新增单词（阶段36）：先选 4 类词性决定写入哪张表，再按后端白名单动态渲染该表字段 ----
const ADD_KINDS = [
  { table: "words", labelKey: "feature.gender" },
  { table: "verbs", labelKey: "feature.verb" },
  { table: "adjectives", labelKey: "feature.adjective" },
  { table: "special_words", labelKey: "feature.special" },
] as const;
// 新增只能三冠词：overlay.words.gender 有 CHECK(der/die/das)（des/dem/den 仅编辑存量行可用）。
const ADD_GENDERS = ["der", "die", "das"] as const;
const addTable = ref("");
const addLoading = ref(false);
const adding = ref(false);
const addFields = ref<{ col: string; value: string }[]>([]);
/** 新增表单默认值：separable 默认 0；gender 必须用户显式选（空串会被后端 GENDER_REQUIRED 拦住）。 */
const ADD_DEFAULTS: Record<string, string> = { separable: "0" };

function resetAdd() {
  addTable.value = "";
  addFields.value = [];
}

/** 选词性 → 拉该表白名单 → 生成空表单。words/verbs/adjectives 的 word_class 有表默认值，不暴露避免误改。 */
async function pickAddKind(table: string) {
  addTable.value = table;
  addFields.value = [];
  addLoading.value = true;
  try {
    const cols = await invoke<string[]>("word_columns", { table });
    addFields.value = cols
      .filter((c) => table === "special_words" || c !== "word_class")
      .map((c) => ({ col: c, value: ADD_DEFAULTS[c] ?? "" }));
  } catch (e) {
    message.error(errText(e));
  } finally {
    addLoading.value = false;
  }
}

/** 必填列：德语单词四表均必填；名词额外必须选冠词。 */
function addRequiredCol(col: string) {
  return col === "german_word" || (addTable.value === "words" && col === "gender");
}

async function addSubmit() {
  if (!addTable.value || adding.value) return;
  const fields: Record<string, string> = {};
  for (const c of addFields.value) {
    const v = c.value.trim();
    if (v) fields[c.col] = v;
  }
  if (!fields.german_word) {
    message.warning(t("word.addRequired"));
    return;
  }
  adding.value = true;
  try {
    const r = await invoke<WordAddResult>("add_word", {
      userId: userStore.userId ?? 0,
      table: addTable.value,
      fields,
    });
    message.success(t("word.added", { key: r.key }));
    // 连续录入：只清字段值、保留已选词性（不关闭表单）
    addFields.value = addFields.value.map((c) => ({ col: c.col, value: ADD_DEFAULTS[c.col] ?? "" }));
    // 检索面板若已有结果,同步刷新让新词立刻可见（不抢当前面板、也不重置分页）
    if (query.value.trim() && !editing.value) void search();
  } catch (e) {
    const code = errCode(e);
    if (code === "DUPLICATE_WORD") message.warning(t("word.addDuplicate"));
    else if (code === "GENDER_REQUIRED") message.warning(t("word.addGenderRequired"));
    else if (code === "GERMAN_WORD_REQUIRED") message.warning(t("word.addRequired"));
    else if (code === "FORBIDDEN") message.error(t("word.forbidden"));
    else message.error(errText(e));
  } finally {
    adding.value = false;
  }
}

function goBack() {
  router.push({ name: "select" });
}

// ---- 纠正发音（阶段44）：管理员为单个单词上传一段音频,覆盖该词原发音 ----
// 复用现有检索链:命中行点「纠正发音」→ 选本地音频(AAC/M4A/MP3/WAV)→ base64 传后端落盘
// `voices/override/de/<key>.<ext>`;播放链最前端优先取它（speakGermanFile/synthesize_word 都是）,
// 故上传后该词在学到/测试/错题本/听写/对战等任意入口的发音即刻变成上传的音频。
const VOICE_PREFIX: Record<string, string> = {
  words: "noun",
  verbs: "verb",
  adjectives: "adjective",
  special_words: "special",
};
/** 后端音频 key（`<表前缀>_<id>`;与 commands.voice_prefix_for_table 同映射）。 */
function voiceKeyOf(h: WordSearchHit): string | null {
  const p = VOICE_PREFIX[h.table];
  return p ? `${p}_${h.id}` : null;
}
const VOICE_EXTS = ["aac", "m4a", "mp3", "wav"];
/** 与后端 MAX_UPLOAD_BYTES 同口径（8MB）：先在前端拦一次,才能给出可读提示。 */
const VOICE_MAX_BYTES = 8 * 1024 * 1024;
const voiceOpenKey = ref<string | null>(null); // 展开面板的词 key（同时只开一个）
const voiceInput = ref<HTMLInputElement | null>(null);
const voiceTarget = ref<WordSearchHit | null>(null); // 隐藏 input 全局共用,靠它记住目标词
const voiceUploading = ref(false);

function toggleVoice(h: WordSearchHit) {
  const k = voiceKeyOf(h);
  if (!k) return;
  voiceOpenKey.value = voiceOpenKey.value === k ? null : k;
}

function closeVoice() {
  voiceOpenKey.value = null;
  voiceTarget.value = null;
}

/** 点「选文件」→ 触发隐藏 input;先记目标词,避免同页多面板串目标。 */
function pickVoiceFile(h: WordSearchHit) {
  voiceTarget.value = h;
  voiceInput.value?.click();
}

/** 选中文件即上传：校验格式/大小 → data URL 拆 base64 → 写覆盖层（同词旧音频后端自动替掉）。 */
async function onVoiceFile(e: Event) {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = ""; // 清空,允许重选同一个文件
  const hit = voiceTarget.value;
  if (!file || !hit) return;
  const key = voiceKeyOf(hit);
  if (!key) return;
  const ext = (file.name.split(".").pop() ?? "").toLowerCase();
  if (!VOICE_EXTS.includes(ext)) {
    message.error(t("word.voiceUnsupported"));
    return;
  }
  if (file.size > VOICE_MAX_BYTES) {
    message.error(t("word.voiceTooLarge", { max: VOICE_MAX_BYTES / 1024 / 1024 }));
    return;
  }
  voiceUploading.value = true;
  try {
    const dataB64 = await fileToBase64(file);
    await setWordAudioOverride(key, userStore.userId ?? 0, dataB64, ext);
    hit.voiceOverride = ext; // 就地打标,重检前就能看到“已纠正”
    message.success(t("word.voiceUploaded", { word: hit.germanWord }));
  } catch (err) {
    message.error(errText(err));
  } finally {
    voiceUploading.value = false;
  }
}

/** FileReader 读成 data URL 后只取 base64 段（后端 `b64_decode` 要纯 base64）。 */
function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const fr = new FileReader();
    fr.onload = () => {
      const s = String(fr.result ?? "");
      const i = s.indexOf(",");
      if (i < 0) reject(new Error("AUDIO_DECODE_FAILED"));
      else resolve(s.slice(i + 1));
    };
    fr.onerror = () => reject(fr.error ?? new Error("AUDIO_DECODE_FAILED"));
    fr.readAsDataURL(file);
  });
}

/** 试听当前生效的发音（走唯一入口:覆盖层→合成→系统语音,与日常点词完全一条链）。 */
function auditionVoice(h: WordSearchHit) {
  speakGermanFile(h.germanWord, voiceKeyOf(h));
}

/** 恢复默认发音：删掉覆盖层,该词回到引擎合成/系统语音。 */
function restoreVoice(h: WordSearchHit) {
  const key = voiceKeyOf(h);
  if (!key) return;
  dialog.warning({
    title: t("word.voiceRestore"),
    content: t("word.voiceRestoreConfirm", { word: h.germanWord }),
    positiveText: t("common.confirm"),
    negativeText: t("common.cancel"),
    onPositiveClick: async () => {
      try {
        await deleteWordAudioOverride(key, userStore.userId ?? 0);
        h.voiceOverride = null;
        message.success(t("word.voiceRestored"));
      } catch (e) {
        message.error(errText(e));
      }
    },
  });
}
</script>

<template>
  <div class="min-h-full flex flex-col">
    <header class="flex items-center justify-between px-6 py-3 bg-white shadow-sm">
      <h1 class="font-semibold">🗂️ {{ t("word.manage") }}</h1>
      <button class="yg-pill" @click="goBack">← {{ t("common.back") }}</button>
    </header>

    <main class="flex-1 p-6 max-w-3xl mx-auto w-full">
      <p class="text-sm text-gray-500 mb-4">{{ t("word.manageDesc") }}</p>

      <!-- 模块标签栏（阶段44）：新增/检索/回收站左右切换,一次只看一个面板 -->
      <div class="mb-5 flex flex-wrap gap-1.5 rounded-xl bg-white/70 border border-slate-200/70 p-1.5">
        <button
          v-for="tb in visibleTabs"
          :key="tb"
          class="yg-pill yg-press flex items-center gap-1.5 px-3 py-1.5 text-sm font-semibold transition"
          :class="activeTab === tb ? 'bg-blue-500 text-white' : 'text-slate-600 hover:bg-slate-100'"
          @click="activeTab = tb"
        >
          <span>{{ TAB_META[tb].icon }}</span>
          <span>{{ t(TAB_META[tb].nameKey) }}</span>
        </button>
      </div>

      <!-- 面板① 新增单词（阶段36）：选词性 → 定表 → 按该表白名单填写；仅管理员 -->
      <div v-if="userStore.isAdmin" v-show="activeTab === 'add'" class="yg-card p-4">
        <h2 class="font-semibold">➕ {{ t("word.addTitle") }}</h2>
        <p class="text-xs text-gray-500 mt-0.5">{{ t("word.addDesc") }}</p>

        <p class="text-xs text-gray-500 mt-3">{{ t("word.addPickKind") }}</p>
        <div class="flex flex-wrap gap-2 mt-1.5">
          <button
            v-for="k in ADD_KINDS"
            :key="k.table"
            class="yg-pill yg-press"
            :class="addTable === k.table ? 'bg-blue-600 text-white' : ''"
            @click="pickAddKind(k.table)"
          >{{ t(k.labelKey) }}</button>
        </div>

        <p v-if="addLoading" class="text-xs text-gray-400 mt-3">{{ t("common.loading") }}</p>

        <div v-if="addFields.length" class="mt-3">
          <p class="text-xs text-gray-500 mb-2">
            {{ t("word.addFillFields") }} · {{ t(TABLE_LABEL_KEYS[addTable] ?? "word.table") }}
          </p>
          <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div v-for="c in addFields" :key="c.col" class="flex flex-col gap-1">
              <label class="text-xs text-gray-500">
                {{ labelOf(c.col) }}<span v-if="addRequiredCol(c.col)" class="text-red-500"> *</span>
              </label>
              <select
                v-if="isGenderCol(c.col)"
                v-model="c.value"
                class="px-2 py-1.5 rounded-lg border border-gray-300 bg-white text-sm"
              >
                <option value="">—</option>
                <option v-for="g in ADD_GENDERS" :key="g" :value="g">{{ g }}</option>
              </select>
              <select
                v-else-if="isSeparableCol(c.col)"
                v-model="c.value"
                class="px-2 py-1.5 rounded-lg border border-gray-300 bg-white text-sm"
              >
                <option value="1">{{ t("word.separable_1") }}</option>
                <option value="0">{{ t("word.separable_0") }}</option>
              </select>
              <input
                v-else
                v-model="c.value"
                class="px-2 py-1.5 rounded-lg border border-gray-300 text-sm"
              />
            </div>
          </div>
          <p class="text-xs text-gray-400 mt-2">{{ t("word.addWordClassHint") }}</p>
          <div class="flex gap-3 mt-3">
            <button class="yg-pill flex-1 justify-center" @click="resetAdd">
              {{ t("common.cancel") }}
            </button>
            <button
              class="flex-1 px-4 py-2 rounded-lg bg-emerald-600 text-white font-semibold yg-press disabled:opacity-40"
              :disabled="adding"
              @click="addSubmit"
            >
              {{ adding ? t("common.loading") : t("word.addSubmit") }}
            </button>
          </div>
        </div>
      </div>

      <!-- 面板② 检索单词（阶段44）：命中行带「纠正发音」入口;编辑表单与结果都局限在本面板 -->
      <div v-show="activeTab === 'search'" class="flex flex-col gap-4">
        <!-- 检索框 -->
        <div class="yg-card p-4 flex flex-col gap-3">
          <div class="flex gap-3">
            <input
              v-model="query"
              class="flex-1 px-3 py-2 rounded-lg border border-gray-300 focus:border-blue-500 focus:outline-none"
              :placeholder="t('word.searchHint')"
              @keyup.enter="search"
            />
            <button
              class="px-5 py-2 rounded-lg bg-blue-600 text-white font-semibold yg-press disabled:opacity-40"
              :disabled="searching || !query.trim()"
              @click="search"
            >
              {{ searching ? t("common.loading") : t("word.searchBtn") }}
            </button>
          </div>
          <label class="flex items-center gap-2 text-sm text-gray-600 cursor-pointer">
            <input v-model="exact" type="checkbox" class="accent-blue-600" />
            {{ t("word.exact") }}
          </label>
        </div>

        <!-- 编辑表单（命中行下方展开） -->
        <div v-if="editing" class="yg-card p-4 border-2 border-blue-300">
          <div class="flex items-center justify-between mb-3">
            <h2 class="font-semibold">{{ t("word.editTitle") }} · {{ editing.germanWord }}</h2>
            <button class="yg-pill" @click="closeForm">✕ {{ t("common.close") }}</button>
          </div>
          <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div v-for="c in formCols" :key="c.col" class="flex flex-col gap-1">
              <label class="text-xs text-gray-500">{{ labelOf(c.col) }}</label>
              <select
                v-if="isGenderCol(c.col)"
                v-model="c.value"
                class="px-2 py-1.5 rounded-lg border border-gray-300 bg-white text-sm"
              >
                <option v-for="g in GENDERS" :key="g" :value="g">{{ g }}</option>
              </select>
              <select
                v-else-if="isSeparableCol(c.col)"
                v-model="c.value"
                class="px-2 py-1.5 rounded-lg border border-gray-300 bg-white text-sm"
              >
                <option value="1">{{ t("word.separable_1") }}</option>
                <option value="0">{{ t("word.separable_0") }}</option>
              </select>
              <input
                v-else
                v-model="c.value"
                class="px-2 py-1.5 rounded-lg border border-gray-300 text-sm"
              />
            </div>
          </div>

          <!-- 场景编辑与同场景对照词（独立表，不写入原词表字段） -->
          <div class="mt-4 rounded-xl border border-slate-200 bg-slate-50/70 p-3">
            <div class="flex items-center justify-between gap-2 mb-2">
              <h3 class="font-semibold text-slate-700">{{ t("scene.edit") }}</h3>
              <button class="yg-pill text-xs" :disabled="sceneLoading" @click="reMatchScenes">
                ↺ {{ t("scene.reMatch") }}
              </button>
            </div>
            <div v-if="sceneLoading" class="text-sm text-gray-500">{{ t("common.loading") }}</div>
            <template v-else>
              <SceneSelect
                :mains="sceneMains"
                :model-value="selectedSceneIds"
                :feature="editing ? (TABLE_FEATURE[editing.table] ?? 'noun') : 'noun'"
                enable-entry-search
                @toggle="toggleWordScene"
                @replace="replaceWordScenes"
              />
              <div class="flex flex-wrap gap-2 mt-2">
                <span
                  v-for="s in wordScenes"
                  :key="s.mainId + '/' + s.subId"
                  class="px-2 py-0.5 rounded-full text-xs bg-white border border-slate-200 text-slate-600"
                >
                  {{ sceneLabel(s) }} · {{ t(s.source === "manual" ? "scene.manual" : "scene.auto") }}
                </span>
                <span v-if="!wordScenes.length" class="text-xs text-gray-400">{{ t("scene.none") }}</span>
              </div>

              <div v-for="group in [
                { key: 'synonym', label: t('scene.synonym'), items: relatedGroups.synonym },
                { key: 'near_synonym', label: t('scene.nearSynonym'), items: relatedGroups.near_synonym },
                { key: 'antonym', label: t('scene.antonym'), items: relatedGroups.antonym },
              ]" :key="group.key" class="mt-3">
                <p v-if="group.items.length" class="text-xs font-semibold text-slate-600 mb-1">
                  {{ t("scene.related") }} · {{ group.label }}
                </p>
                <div v-if="group.items.length" class="flex flex-wrap gap-2">
                  <span
                    v-for="r in group.items"
                    :key="r.id"
                    class="px-2 py-1 rounded-lg bg-white border border-slate-200 text-xs text-slate-700"
                  >
                    {{ r.germanWord }}
                    <span class="text-gray-400">{{ r.meaningZh ?? r.meaningEn ?? "" }}</span>
                  </span>
                </div>
              </div>
            </template>
          </div>

          <div class="flex gap-3 mt-4">
            <button class="yg-pill flex-1 justify-center" @click="closeForm">
              {{ t("common.cancel") }}
            </button>
            <button
              class="flex-1 px-4 py-2 rounded-lg bg-emerald-600 text-white font-semibold yg-press disabled:opacity-40"
              :disabled="saving"
              @click="save"
            >
              {{ saving ? t("common.loading") : t("word.save") }}
            </button>
          </div>
        </div>

        <!-- 结果条数 / 分页 -->
        <div
          v-if="searched && totalHits > 0"
          class="flex items-center justify-between gap-3 text-xs text-gray-500"
        >
          <span>{{ t("word.showing", { shown: hits.length, total: totalHits }) }}</span>
          <button
            v-if="hasMore"
            class="yg-pill yg-press shrink-0 disabled:opacity-40"
            :disabled="searching"
            @click="loadMore"
          >{{ searching ? t("common.loading") : t("word.loadMore") }}</button>
        </div>
        <AsyncState
          :loading="searching && hits.length === 0"
          :error="searchError"
          :empty="searched && hits.length === 0"
          :empty-text="t('word.noResult')"
          @retry="search"
        >
        <div v-for="h in hits" :key="h.table + '-' + h.id" class="yg-card p-4 mb-3">
          <div class="flex items-center justify-between gap-3 flex-wrap">
            <div class="min-w-0">
              <div class="font-bold text-slate-800 break-all">
                {{ h.germanWord }}
                <span v-if="h.phonetic" class="text-sm font-normal text-gray-500">{{ h.phonetic }}</span>
                <!-- 已纠正标记（阶段44） -->
                <span v-if="h.voiceOverride" class="ml-1 text-xs font-normal text-emerald-600">
                  🎙 {{ t("word.voiceTag") }}
                </span>
              </div>
              <div class="text-sm text-gray-600 mt-0.5">
                <span v-if="h.extraValue" class="mr-2">{{
                  h.extraKey === "gender" && te(`gender.${h.extraValue}`) ? t(`gender.${h.extraValue}`) : h.extraValue
                }}</span>
                <span>{{ h.meaningZh || "—" }}</span>
              </div>
              <div v-if="h.genderRecog" class="text-xs text-amber-700 mt-0.5 break-all">
                <GenderRecogText :text="h.genderRecog" :word="h.germanWord" :gender="h.extraValue" />
              </div>
              <div class="text-xs text-gray-400 mt-1">
                {{ t("word.table") }}: {{ t(TABLE_LABEL_KEYS[h.table] ?? "word.table") }}
                · {{ h.source === "base" ? t("word.srcBase") : t("word.srcOverlay") }}
              </div>
            </div>
            <div class="flex gap-2 shrink-0">
              <GenderGuideButton compact />
              <button
                class="yg-pill yg-press"
                :disabled="!userStore.isAdmin"
                :title="userStore.isAdmin ? t('word.voiceBtn') : t('word.forbidden')"
                @click="toggleVoice(h)"
              >
                🎙 {{ t("word.voiceBtn") }}
              </button>
              <button
                class="yg-pill yg-press"
                :disabled="!userStore.isAdmin"
                :title="userStore.isAdmin ? t('word.edit') : t('word.forbidden')"
                @click="openEdit(h)"
              >
                ✏️ {{ t("word.edit") }}
              </button>
              <button
                class="yg-pill yg-press text-red-600"
                :disabled="!userStore.isAdmin"
                :title="userStore.isAdmin ? t('word.delete') : t('word.forbidden')"
                @click="askDelete(h)"
              >
                🗑 {{ t("word.delete") }}
              </button>
            </div>
          </div>

          <!-- 纠正发音面板（阶段44）：选文件即上传,覆盖该词发音;试听走日常同一播放链 -->
          <div v-if="voiceOpenKey === voiceKeyOf(h)" class="mt-3 pt-3 border-t border-gray-100">
            <p class="text-xs text-gray-500">{{ t("word.voiceDesc") }}</p>
            <p class="text-xs mt-1" :class="h.voiceOverride ? 'text-emerald-600' : 'text-gray-400'">
              {{ h.voiceOverride
                ? t("word.voiceCurrent", { ext: h.voiceOverride.toUpperCase() })
                : t("word.voiceDefault") }}
            </p>
            <div class="flex flex-wrap gap-2 mt-2">
              <button
                class="yg-pill yg-press disabled:opacity-40"
                :disabled="voiceUploading"
                @click="pickVoiceFile(h)"
              >
                {{ voiceUploading ? t("common.loading") : t("word.voicePick") }}
              </button>
              <button class="yg-pill yg-press" @click="auditionVoice(h)">▶ {{ t("word.voiceAudition") }}</button>
              <button
                v-if="h.voiceOverride"
                class="yg-pill yg-press text-red-600"
                @click="restoreVoice(h)"
              >
                ↺ {{ t("word.voiceRestore") }}
              </button>
              <button class="yg-pill yg-press" @click="closeVoice">✕ {{ t("common.close") }}</button>
            </div>
            <p class="text-xs text-gray-400 mt-2">{{ t("word.voiceFormats") }}</p>
          </div>
        </div>
        </AsyncState>
      </div>

      <!-- 面板③ 回收站（阶段38）：删除可还原；纯 overlay 增量词可彻底删除 -->
      <div v-if="userStore.isAdmin" v-show="activeTab === 'trash'" class="yg-card p-4">
        <div class="flex items-center justify-between gap-3">
          <div class="min-w-0">
            <h2 class="font-semibold">♻️ {{ t("trash.title") }}</h2>
            <p class="text-xs text-gray-500 mt-0.5">{{ t("trash.desc") }}</p>
          </div>
          <button
            class="yg-pill yg-press shrink-0 disabled:opacity-40"
            :disabled="trashLoading"
            @click="loadTrash"
          >
            ↻ {{ t("trash.reload") }}
          </button>
        </div>

        <p v-if="trashLoading" class="text-xs text-gray-400 mt-3">{{ t("common.loading") }}</p>
        <p v-else-if="trashItems.length === 0" class="text-sm text-gray-400 py-4 text-center">
          {{ t("trash.empty") }}
        </p>
        <div v-for="it in trashItems" :key="it.recordId" class="border-t border-gray-100 py-2 mt-2 first:border-0">
          <div class="flex items-center justify-between gap-3 flex-wrap">
            <div class="min-w-0">
              <div class="font-semibold text-slate-700 break-all">{{ it.germanWord }}</div>
              <div class="text-xs text-gray-400 mt-0.5">
                {{ t(TABLE_LABEL_KEYS[it.table] ?? "word.table") }}
                · {{ t("trash.deletedAt", { at: formatDbTime(it.deletedAt) }) }}
              </div>
            </div>
            <div class="flex gap-2 shrink-0">
              <button class="yg-pill yg-press" @click="restoreItem(it)">
                ↺ {{ t("trash.restore") }}
              </button>
              <button
                v-if="it.purgeable"
                class="yg-pill yg-press text-red-600"
                @click="askPurge(it)"
              >
                🗑 {{ t("trash.purge") }}
              </button>
            </div>
          </div>
        </div>
      </div>

      <!-- 纠正发音的隐藏文件输入（阶段44）：全页共用一个,目标词记在 voiceTarget -->
      <input
        ref="voiceInput"
        type="file"
        accept=".aac,.m4a,.mp3,.wav"
        class="hidden"
        @change="onVoiceFile"
      />
    </main>
  </div>
</template>
