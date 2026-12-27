<script setup lang="ts">
/**
 * 名词单复数对照块（纯视觉，不改数据/判分）。
 * 原先是两枚长胶囊（`der Arzt [..]` / `die Ärzte [..]`）并排，差异埋在一长串里；
 * 这里拆成 冠词 + 词形 + 音标 三段，两行左对齐，并把「复数新增的字母」与「变音/换字母」
 * 逐字标出来，右上角再给一个变形模式标签（+e / ¨ / ¨+er …）。
 */
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { Section } from "../types";
import { diffForms, parseNounForm, type DiffKind } from "../utils/nounPlural";

const props = defineProps<{ section: Section }>();
const { t } = useI18n();

function pick(key: string): string {
  return props.section.entries.find((e) => e.key === key)?.value ?? "";
}

const sg = computed(() => parseNounForm(pick("single_format")));
const pl = computed(() => parseNounForm(pick("plural_format")));
const cmp = computed(() => (sg.value.none || pl.value.none ? null : diffForms(sg.value.word, pl.value.word)));

// 无对比对象时（只有复数 / 只有单数）仍要原文展示，不能丢词
const sgSegs = computed(() => cmp.value?.single ?? [{ text: sg.value.word, kind: "same" as DiffKind }]);
const plSegs = computed(() => cmp.value?.plural ?? [{ text: pl.value.word, kind: "same" as DiffKind }]);

/** 冠词徽标取双性别写法的第一个（der/die Bekannte → der 红）。 */
function artClass(article: string): string {
  return `yg-form-pill--${article.split("/")[0]}`;
}

/** 变形模式：`+e` / `¨` / `¨+er`（德语教材记法）；其余用文字说明 */
const pattern = computed(() => {
  if (sg.value.none) return { text: t("word.noSingular"), plain: true };
  if (pl.value.none) return { text: t("word.noPlural"), plain: true };
  const d = cmp.value!;
  if (d.sameForm) return { text: t("word.sameForm"), plain: true };
  if (d.radical) return { text: t("word.stemChange"), plain: true };
  const text = `${d.umlaut ? "¨" : ""}${d.tail ? `+${d.tail}` : ""}`;
  return { text, plain: text === "" };
});
</script>

<template>
  <div class="yg-np">
    <div class="flex items-center gap-2 mb-1.5">
      <span class="text-[11px] font-bold uppercase tracking-wide text-gray-400">{{ t("groups.number") }}</span>
      <span
        class="yg-np__pat"
        :class="pattern.plain ? 'bg-slate-100 text-slate-600' : 'bg-amber-100 text-amber-800'"
      >{{ pattern.text }}</span>
    </div>

    <div class="yg-np__grid">
      <!-- 单数：稍弱，作为「基准」 -->
      <span class="yg-np__tag">{{ t("word.single") }}</span>
      <div class="yg-np__line yg-np__line--sg">
        <span v-if="sg.none" class="yg-np__none">—</span>
        <template v-else>
          <span v-if="sg.article" class="yg-form-pill yg-np__art" :class="artClass(sg.article)">{{ sg.article }}</span>
          <span v-for="(seg, i) in sgSegs" :key="i" class="yg-np__ch" :class="`is-${seg.kind}`">{{ seg.text }}</span>
          <span v-if="sg.ipa" class="yg-np__ipa">[{{ sg.ipa }}]</span>
        </template>
      </div>

      <!-- 复数：主线，差异高亮 -->
      <span class="yg-np__tag">{{ t("word.plural") }}</span>
      <div class="yg-np__line yg-np__line--pl">
        <span v-if="pl.none" class="yg-np__none">—</span>
        <template v-else>
          <span v-if="pl.article" class="yg-form-pill yg-np__art" :class="artClass(pl.article)">{{ pl.article }}</span>
          <span v-for="(seg, i) in plSegs" :key="i" class="yg-np__ch" :class="`is-${seg.kind}`">{{ seg.text }}</span>
          <span v-if="pl.ipa" class="yg-np__ipa">[{{ pl.ipa }}]</span>
        </template>
      </div>
    </div>
  </div>
</template>

<style scoped>
/* 对照块：浅色内嵌面板，与卡面同族但略沉一档，形成「表」的感觉。
   取 --color-slate-50/200 而非 --t-soft2/--t-line：前者 7 套主题全部重映射过，
   能跟着 fish 的米色、spider 的灰紫一起变；后者只存在于 :root，会留一块冷灰。 */
.yg-np {
  border: 1px solid var(--color-slate-200, #e2e8f0);
  border-radius: 14px;
  background: var(--color-slate-50, #f8fafc);
  box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.7);
  padding: 0.45rem 0.75rem 0.5rem;
}
/* 两行共用一套列宽：标签列 auto + 内容列 1fr → 冠词/词形必然左对齐 */
.yg-np__grid {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  column-gap: 0.6rem;
  row-gap: 0.15rem;
  align-items: baseline;
}
.yg-np__tag {
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.06em;
  color: var(--t-faint);
  white-space: nowrap;
}
.yg-np__line {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.35rem;
  min-width: 0;
}
/* 冠词徽标：沿用全局词性浅底（der红/die蓝/das绿），此处收小一号 */
.yg-np__art {
  padding: 0.05rem 0.5rem;
  font-size: 0.8125rem;
  font-weight: 800;
}
.yg-np__ch {
  font-size: 1.125rem;
  font-weight: 800;
  letter-spacing: 0.01em;
  line-height: 1.5;
}
.yg-np__line--sg .yg-np__ch {
  font-weight: 700;
  color: var(--t-heading2);
}
.yg-np__line--pl .yg-np__ch {
  color: var(--t-heading);
}
/* 复数新增的字母：实心小块，一眼看出「多了什么」 */
.yg-np__ch.is-add {
  padding: 0 0.15em;
  border-radius: 4px;
  color: var(--color-amber-800, #92400e);
  background: var(--color-amber-100, #fef3c7);
  box-shadow: inset 0 -2px 0 var(--color-amber-400, #fbbf24);
}
/* 被替换/变音的字母：点线下标，不抢变音点的视觉 */
.yg-np__ch.is-swap {
  color: var(--color-amber-700, #b45309);
  text-decoration: underline dotted var(--color-amber-500, #f59e0b);
  text-underline-offset: 3px;
  text-decoration-thickness: 2px;
}
.yg-np__ipa {
  font-size: 0.75rem;
  color: var(--t-muted);
  font-variant-numeric: tabular-nums;
}
.yg-np__none {
  font-size: 1.125rem;
  font-weight: 800;
  color: var(--t-faint2);
}
.yg-np__pat {
  font-size: 10px;
  font-weight: 800;
  letter-spacing: 0.04em;
  padding: 1px 7px;
  border-radius: 9999px;
}
</style>
