<script setup lang="ts">
// 词库地图（阶段33 批次5）：全库词数饼图总览 + 分模块切换的圆点星空墙。
// 四态：未学=灰 / 已学=功能主色 / 错题=红 / 今日待复习=橙呼吸;搜索走真实库（四表,词形/中英义）,命中模块点亮、未命中置灰;点词弹完整卡。
// 功能→词表映射见 TABLE_OF：同源 words 的 gender/plural/noun 共用一份命中集,徽标词数则各取各的字段。
import { ref, computed, onMounted, watch } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import ContentCard from "../components/ContentCard.vue";
import AsyncState from "../components/AsyncState.vue";
import { useUserStore } from "../stores/userStore";
import { FEATURE_LIST } from "../stores/featureStore";
import { errText } from "../utils/errors";
import { moduleShort, compareModules, wordLevel, CEFR_LEVELS, type WordLevel } from "../utils/moduleLabel";
import type { WordMapItemDto, WordTableCountsDto, WordMapTableHitsDto, ModuleTypeCountDto } from "../types";

const { t } = useI18n();
const router = useRouter();
const userStore = useUserStore();

const activeFeature = ref("gender");
const words = ref<WordMapItemDto[]>([]);
const loading = ref(true);
const loadError = ref<string | null>(null);
const query = ref("");
const selected = ref<WordMapItemDto | null>(null);

// 饼图总览与真实库搜索状态
const dbCounts = ref<WordTableCountsDto | null>(null);
const modCounts = ref<ModuleTypeCountDto[]>([]);
const hitTables = ref<Record<string, number[]>>({}); // 物理表名 → 命中 id 集
const searchActive = ref(false); // 有生效搜索（区分“未搜”与“搜了但零命中”）
const busy = ref(false);

/** 功能→物理词表（gender/plural/noun 同源 words 表；plural 只考其中有复数词形的子集）。
 * 搜索命中按 table 归集，缺此行会让 plural 页签在搜索态恒置灰、点阵永不点亮。 */
const TABLE_OF: Record<string, string> = {
  gender: "words",
  plural: "words",
  noun: "words",
  verb: "verbs",
  adjective: "adjectives",
  special: "special_words",
};
/** 功能→徽标词数取哪个 DTO 字段（与 table 同名键；special 的 DTO 键不带 _words）。 */
const COUNT_FIELD_OF: Record<string, keyof WordTableCountsDto> = {
  gender: "words",
  plural: "plural",
  noun: "words",
  verb: "verbs",
  adjective: "adjectives",
  special: "special",
};

/** 饼图四段：颜色与功能 Tabs 主题色对齐(special 的 DTO 键为 special)。 */
const PIE_SEGMENTS = [
  { key: "map.typeNoun", table: "words", field: "words", color: "var(--pie-noun)" },
  { key: "map.typeVerb", table: "verbs", field: "verbs", color: "var(--pie-verb)" },
  { key: "map.typeAdj", table: "adjectives", field: "adjectives", color: "var(--pie-adj)" },
  { key: "map.typeSpecial", table: "special_words", field: "special", color: "var(--pie-special)" },
] as const;
const pie = computed(() => {
  const c = dbCounts.value;
  if (!c) return [];
  const total = c.total || 1;
  let acc = 0;
  return PIE_SEGMENTS.map((s) => {
    const n = c[s.field];
    const from = (acc / total) * 100;
    acc += n;
    return { ...s, n, from, to: (acc / total) * 100, pct: Math.round((n / total) * 1000) / 10 };
  });
});
const pieStyle = computed(() => ({
  background: `conic-gradient(${pie.value.map((s) => `${s.color} ${s.from}% ${s.to}%`).join(", ")})`,
}));

function moduleTotal(f: string): number {
  const c = dbCounts.value;
  if (!c) return 0;
  const field = COUNT_FIELD_OF[f];
  return field ? c[field] : 0;
}
function moduleHits(f: string): number {
  return (hitTables.value[TABLE_OF[f]] ?? []).length;
}
/** 搜索激活时:对应词表有命中→图标点亮,否则置灰;未搜索恒亮。 */
function tabLit(f: string): boolean {
  return !searchActive.value || moduleHits(f) > 0;
}

let searchSeq = 0;
async function runSearch() {
  const q = query.value.trim();
  if (!q) {
    clearSearch();
    return;
  }
  const seq = ++searchSeq;
  busy.value = true;
  try {
    const res = await invoke<WordMapTableHitsDto[]>("search_word_map", { query: q });
    if (seq !== searchSeq) return;
    hitTables.value = Object.fromEntries(res.map((h) => [h.table, h.ids]));
    searchActive.value = true;
  } finally {
    if (seq === searchSeq) busy.value = false;
  }
}
function clearSearch() {
  searchSeq += 1;
  query.value = "";
  hitTables.value = {};
  searchActive.value = false;
}

async function loadCounts() {
  try {
    dbCounts.value = await invoke<WordTableCountsDto>("get_word_table_counts");
  } catch {
    dbCounts.value = null; // 总览失败给出空态而非未处理 rejection（审计修复·前端）
  }
  try {
    modCounts.value = await invoke<ModuleTypeCountDto[]>("get_module_type_counts");
  } catch {
    modCounts.value = []; // 等级矩阵为增强信息,失败不阻塞总览
  }
}

/** 等级×四类词矩阵：A1→C1 + 未标注（仅在有词时出现）；口径与饼图四段一致（words 含阴阳/名词同源）。 */
interface LevelRow {
  level: string;
  total: number;
  words: number;
  verbs: number;
  adjectives: number;
  special: number;
}
const levelMatrix = computed<LevelRow[]>(() => {
  const rows: LevelRow[] = CEFR_LEVELS.map((lv) => ({ level: lv, total: 0, words: 0, verbs: 0, adjectives: 0, special: 0 }));
  const byLv: Record<string, LevelRow> = Object.fromEntries(rows.map((r) => [r.level, r]));
  const none: LevelRow = { level: "", total: 0, words: 0, verbs: 0, adjectives: 0, special: 0 };
  for (const m of modCounts.value) {
    const row = byLv[wordLevel(m.module) || ""] ?? none;
    const field = m.table === "special_words" ? "special" : (m.table as "words" | "verbs" | "adjectives");
    if (field in row) row[field] += m.count;
    row.total += m.count;
  }
  return none.total > 0 ? [...rows, none] : rows;
});

const activeMeta = computed(() => FEATURE_LIST.find((f) => f.feature === activeFeature.value)!);

let loadSeq = 0;
async function load() {
  const seq = ++loadSeq;
  loading.value = true;
  loadError.value = null;
  selected.value = null;
  try {
    const list = await invoke<WordMapItemDto[]>("get_word_map", {
      feature: activeFeature.value,
      userId: userStore.userId ?? 0,
    });
    if (seq !== loadSeq) return;
    words.value = list;
  } catch (e) {
    if (seq !== loadSeq) return;
    words.value = [];
    loadError.value = errText(e);
  } finally {
    if (seq === loadSeq) loading.value = false;
  }
}
onMounted(() => {
  load();
  void loadCounts();
});
watch(activeFeature, load);

const counts = computed(() => {
  const c = { total: words.value.length, learned: 0, wrong: 0, due: 0, new: 0 };
  for (const w of words.value) {
    if (w.status === "learned") c.learned++;
    else if (w.status === "wrong") c.wrong++;
    else if (w.status === "due") c.due++;
    else c.new++;
  }
  return c;
});

/** 搜索命中集:供命中数摘要与点阵点亮判定(命中=彩色,未命中=普通灰)。 */
const activeHits = computed(() => new Set(hitTables.value[TABLE_OF[activeFeature.value]] ?? []));

/** 按模块分组：A1→A2→B1→B2→C1，组内按模块数字序列递增（module 空置最后） */
const groups = computed(() => {
  const map = new Map<string, WordMapItemDto[]>();
  for (const w of words.value) {
    const m = w.item.module?.trim() || "";
    if (!map.has(m)) map.set(m, []);
    map.get(m)!.push(w);
  }
  return [...map.entries()]
    .filter(([m]) => m !== "")
    .sort((a, b) => compareModules(a[0], b[0]))
    .concat([...map.entries()].filter(([m]) => m === ""));
});

/** 五级配色（与单词卡片级别胶囊一致） */
const LEVEL_CLS: Record<string, string> = {
  A1: "bg-emerald-600 text-white",
  A2: "bg-sky-600 text-white",
  B1: "bg-amber-500 text-white",
  B2: "bg-violet-600 text-white",
  C1: "bg-rose-600 text-white",
};

/** 按级别汇总模块，保持模块序列顺序 */
const levelSections = computed(() => {
  const byLevel = new Map<string, [string, WordMapItemDto[]][]>();
  for (const entry of groups.value) {
    const lv = wordLevel(entry[0]) || "";
    if (!byLevel.has(lv)) byLevel.set(lv, []);
    byLevel.get(lv)!.push(entry);
  }
  return [...byLevel.entries()]
    .sort((a, b) => {
      const ia = a[0] ? CEFR_LEVELS.indexOf(a[0] as WordLevel) : CEFR_LEVELS.length;
      const ib = b[0] ? CEFR_LEVELS.indexOf(b[0] as WordLevel) : CEFR_LEVELS.length;
      return ia - ib;
    })
    .map(([level, mods]) => ({
      level,
      count: mods.reduce((s, [, list]) => s + list.length, 0),
      mods,
    }));
});

/** 点阵配色:搜索态命中→功能主色点亮,未命中→普通灰;未搜索→四态(未学灰/已学主色/错题红/今日复习橙呼吸)。 */
function dotClass(w: WordMapItemDto) {
  if (searchActive.value) {
    return activeHits.value.has(w.item.id) ? activeMeta.value.color : "bg-slate-200";
  }
  switch (w.status) {
    case "due": return "bg-amber-400 yg-dot-due";
    case "wrong": return "bg-red-500";
    case "learned": return activeMeta.value.color;
    default: return "bg-slate-300";
  }
}

function hoverText(w: WordMapItemDto) {
  return `${w.item.germanWord}${w.status !== "new" ? " · " + (w.item.meaningZh ?? "") : ""}`;
}

function goReview() {
  router.push({ name: "review", params: { feature: activeFeature.value } });
}

function back() {
  router.back();
}
</script>

<template>
  <div class="min-h-full flex flex-col bg-slate-100">
    <header class="flex items-center justify-between px-4 sm:px-6 py-3 bg-white shadow-sm sticky top-0 z-10">
      <button class="yg-pill" @click="back">← {{ t("common.back") }}</button>
      <h2 class="font-bold text-lg text-slate-800">🗺️ {{ t("map.title") }}</h2>
      <!-- 右上角全库合计（base⊕overlay 四表合并,非当前模块词数） -->
      <span class="yg-pill tabular-nums text-sm">{{ dbCounts ? t("map.total", { n: dbCounts.total }) : "…" }}</span>
    </header>

    <main class="flex-1 p-4 sm:p-6 max-w-5xl mx-auto w-full">
      <!-- 词库总览：四张词表占比饼图（阴阳/名词同源 words） -->
      <section v-if="dbCounts" class="yg-card p-5 mb-5">
        <h3 class="text-sm font-semibold text-slate-600 mb-3">🧭 {{ t("map.overview") }}</h3>
        <div class="flex flex-col sm:flex-row items-center gap-6">
          <div class="relative w-32 h-32 shrink-0">
            <div class="w-32 h-32 rounded-full" :style="pieStyle"></div>
            <div class="absolute inset-0 grid place-items-center">
              <div class="w-[72px] h-[72px] rounded-full bg-white shadow-inner flex flex-col items-center justify-center">
                <b class="text-lg tabular-nums text-slate-800">{{ dbCounts.total }}</b>
                <span class="text-[10px] text-slate-400">{{ t("map.dbTotal") }}</span>
              </div>
            </div>
          </div>
          <div class="flex-1 w-full grid grid-cols-2 gap-x-6 gap-y-2 text-sm">
            <div v-for="s in pie" :key="s.table" class="flex items-center gap-2">
              <i class="w-3 h-3 rounded-full shrink-0" :style="{ background: s.color }"></i>
              <span class="text-slate-600">{{ t(s.key) }}</span>
              <span class="ml-auto tabular-nums font-semibold text-slate-700">{{ s.n }}</span>
              <span class="tabular-nums text-xs text-slate-400 w-12 text-right">{{ s.pct }}%</span>
            </div>
            <p class="col-span-2 text-xs text-slate-400">{{ t("map.genderNote") }}</p>
          </div>
        </div>

        <!-- 等级×四类词矩阵：A1-C1 各级词数与名词/动词/形容词/其他分布 -->
        <div v-if="modCounts.length" class="mt-4 pt-4 border-t border-slate-100">
          <h3 class="text-sm font-semibold text-slate-600 mb-2">📊 {{ t("map.levelMatrix") }}</h3>
          <table class="w-full text-sm tabular-nums">
            <thead>
              <tr class="text-xs text-slate-400">
                <th class="text-left font-semibold py-1 pr-2">{{ t("map.colLevel") }}</th>
                <th class="text-right font-semibold px-2">{{ t("map.colTotal") }}</th>
                <th v-for="s in PIE_SEGMENTS" :key="s.table" class="text-right font-semibold px-2 whitespace-nowrap">
                  <i class="w-2 h-2 rounded-full inline-block mr-1" :style="{ background: s.color }"></i>{{ t(s.key) }}
                </th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="row in levelMatrix" :key="row.level || '_none'" class="border-t border-slate-100">
                <td class="py-1.5 pr-2">
                  <span
                    class="px-2 py-0.5 rounded-full text-xs font-extrabold tracking-wide"
                    :class="LEVEL_CLS[row.level] || 'bg-slate-600 text-white'"
                  >{{ row.level || t("map.noModule") }}</span>
                </td>
                <td class="text-right font-bold text-slate-800 px-2">{{ row.total }}</td>
                <td class="text-right text-slate-600 px-2">{{ row.words }}</td>
                <td class="text-right text-slate-600 px-2">{{ row.verbs }}</td>
                <td class="text-right text-slate-600 px-2">{{ row.adjectives }}</td>
                <td class="text-right text-slate-600 px-2">{{ row.special }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <!-- 分模块切换：常态显全库词数;搜索后显命中数,零命中模块置灰 -->
      <div class="flex flex-wrap gap-2 mb-4">
        <button
          v-for="f in FEATURE_LIST"
          :key="f.feature"
          class="px-3.5 py-2 rounded-lg border text-sm font-semibold flex items-center gap-1.5 transition-all"
          :class="[
            activeFeature === f.feature ? `${f.color} text-white border-transparent` : 'bg-white text-slate-600',
            searchActive && !tabLit(f.feature) ? 'opacity-40 grayscale' : '',
          ]"
          @click="activeFeature = f.feature"
        >
          {{ f.icon }} {{ t(f.nameKey) }}
          <span class="tabular-nums text-xs px-1.5 py-0.5 rounded-full bg-black/10">
            {{ searchActive ? moduleHits(f.feature) : moduleTotal(f.feature) }}
          </span>
        </button>
      </div>

      <!-- 搜索：真实库检索四张词表（词形/中文义/英文义） -->
      <div class="flex flex-wrap items-center gap-3 mb-3">
        <input
          v-model="query"
          type="text"
          class="flex-1 min-w-48 px-4 py-2 rounded-xl border border-slate-300 bg-white focus:outline-none focus:ring-2 focus:ring-sky-400"
          :placeholder="t('map.search')"
          @keyup.enter="runSearch"
        />
        <button
          class="px-4 py-2 rounded-xl bg-sky-600 text-white text-sm font-semibold yg-press disabled:opacity-50"
          :disabled="busy"
          @click="runSearch"
        >
          🔍 {{ t("map.searchBtn") }}
        </button>
        <button
          v-if="searchActive"
          class="px-3 py-2 rounded-xl border bg-white text-slate-500 text-sm yg-press"
          @click="clearSearch"
        >
          ✕ {{ t("map.searchClear") }}
        </button>
        <span
          v-if="searchActive"
          class="text-sm tabular-nums font-semibold"
          :class="activeHits.size ? 'text-emerald-700' : 'text-red-500'"
        >
          {{ activeHits.size ? t("map.hitsSummary", { n: activeHits.size }) : t("map.noHits") }}
        </span>
      </div>

      <!-- 四态图例 -->
      <div class="flex items-center gap-3 text-xs text-slate-600 mb-4">
        <span class="flex items-center gap-1"><i class="w-3 h-3 rounded-full bg-slate-300 inline-block"></i>{{ t("map.legendNew") }}</span>
        <span class="flex items-center gap-1"><i class="w-3 h-3 rounded-full inline-block" :class="activeMeta.color"></i>{{ t("map.legendLearned") }}</span>
        <span class="flex items-center gap-1"><i class="w-3 h-3 rounded-full bg-red-500 inline-block"></i>{{ t("map.legendWrong") }}</span>
        <span class="flex items-center gap-1"><i class="w-3 h-3 rounded-full bg-amber-400 inline-block"></i>{{ t("map.legendDue") }}</span>
      </div>

      <!-- 状态计数 -->
      <div class="flex gap-4 text-sm mb-5 tabular-nums">
        <span class="text-slate-500">{{ t("map.legendNew") }} {{ counts.new }}</span>
        <span class="text-blue-700">{{ t("map.legendLearned") }} {{ counts.learned }}</span>
        <span class="text-red-600">{{ t("map.legendWrong") }} {{ counts.wrong }}</span>
        <span class="text-amber-600">{{ t("map.legendDue") }} {{ counts.due }}</span>
      </div>

      <AsyncState
        :loading="loading"
        :error="loadError"
        :empty="groups.length === 0"
        :empty-text="t('map.empty')"
        @retry="load"
      >
        <!-- 五级分区 → 按序列递增的模块卡片点阵 -->
        <div v-for="sec in levelSections" :key="sec.level || '_none'" class="mb-6">
          <div class="flex items-center gap-2.5 mb-3 pb-2 border-b border-slate-200">
            <span
              class="px-2.5 py-0.5 rounded-full text-xs font-extrabold tracking-wide"
              :class="LEVEL_CLS[sec.level] || 'bg-slate-600 text-white'"
            >{{ sec.level || t("map.noModule") }}</span>
            <span class="text-xs text-slate-400 tabular-nums">{{ t("map.total", { n: sec.count }) }}</span>
          </div>
          <div class="grid grid-cols-1 lg:grid-cols-2 gap-3">
            <section
              v-for="[mod, list] in sec.mods"
              :key="mod || '_none'"
              class="rounded-xl border border-slate-200 bg-white/80 p-3"
            >
              <h3 class="text-sm font-semibold text-slate-700 mb-2 flex items-center gap-2">
                <span class="px-2 py-0.5 rounded-md bg-slate-100 text-slate-700 text-xs font-bold tabular-nums">
                  {{ mod ? moduleShort(mod) : t("map.noModule") }}
                </span>
                <span class="text-gray-400 font-normal text-xs tabular-nums">· {{ list.length }}</span>
              </h3>
              <div class="flex flex-wrap gap-1.5">
                <button
                  v-for="w in list"
                  :key="w.item.id"
                  class="yg-dot rounded-full transition-all"
                  :class="dotClass(w)"
                  :title="hoverText(w)"
                  @click="selected = w"
                ></button>
              </div>
            </section>
          </div>
        </div>
      </AsyncState>
    </main>

    <!-- 点词弹层：完整单词卡（ContentCard 揭晓态,自带鲸鱼发音） -->
    <div
      v-if="selected"
      class="fixed inset-0 z-40 bg-slate-900/45 backdrop-blur-[2px] flex items-center justify-center p-4"
      @click.self="selected = null"
    >
      <div class="yg-card max-w-2xl w-full p-5 relative max-h-[90vh] overflow-y-auto">
        <button
          class="absolute top-3 right-3 w-8 h-8 rounded-full bg-slate-100 text-slate-500 hover:bg-slate-200 z-10"
          @click="selected = null"
        >✕</button>
        <div class="mb-2 text-sm font-semibold" :class="`yg-status-${selected.status}`">
          <span v-if="selected.status === 'due'">🟠 {{ t("map.legendDue") }}</span>
          <span v-else-if="selected.status === 'wrong'">🔴 {{ t("map.legendWrong") }}</span>
          <span v-else-if="selected.status === 'learned'">🟢 {{ t("map.legendLearned") }}</span>
          <span v-else>⚪ {{ t("map.legendNew") }}</span>
        </div>
        <ContentCard :item="selected.item" :quiz-type="activeMeta.quizType" :revealed="true" />
        <div class="flex justify-center gap-3 mt-4">
          <button class="px-5 py-2.5 rounded-xl bg-cyan-600 text-white font-semibold yg-press" @click="goReview">
            🔁 {{ t("map.goReview") }}
          </button>
          <button class="px-5 py-2.5 rounded-xl border bg-white font-semibold yg-press" @click="selected = null">
            {{ t("common.close") }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
/* 单词节点：12px 圆点,hover 微放大 */
.yg-dot {
  width: 12px;
  height: 12px;
  cursor: pointer;
}
.yg-dot:hover {
  transform: scale(1.45);
  box-shadow: 0 0 0 2px rgb(255 255 255), 0 0 8px rgb(14 165 233 / 0.5);
}
/* 今日待复习：橙色呼吸（仅未搜索态的四态展示用） */
.yg-dot-due {
  animation: yg-dot-breathe 1.6s ease-in-out infinite;
}
@keyframes yg-dot-breathe {
  0%, 100% { box-shadow: 0 0 0 0 rgb(251 191 36 / 0.55); }
  50% { box-shadow: 0 0 0 4px rgb(251 191 36 / 0); }
}
</style>
