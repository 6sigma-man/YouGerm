<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { Section } from "../types";
import { PALETTE, NEUTRAL, colorAssign } from "../utils/wordColor";

/** 动词变位 → present/past 对比表（行=5 人称，10 值统一同值同色）。 */
const props = defineProps<{ section: Section }>();

const { t } = useI18n();

// 变位人称顺序（present/past 各 5 项）
const PERSONS = ["ich", "du", "er_es_sie", "ihr", "wir_sie_Sie"];

function personLabel(p: string): string {
  return p.replace(/_/g, "/");
}

interface ConjCell {
  display: string;
  cls: string;
  empty: boolean;
}

const rows = computed(() => {
  const find = (key: string) => props.section.entries.find((x) => x.key === key)?.value.trim() ?? "";
  const raws = PERSONS.flatMap((p) => [{ raw: find(`present.${p}`) }, { raw: find(`past.${p}`) }]);
  const assign = colorAssign(raws);
  const cell = (raw: string): ConjCell => ({
    display: raw,
    cls: assign[raw] ? PALETTE[assign[raw]] : NEUTRAL,
    empty: !raw,
  });
  return PERSONS.map((p) => ({
    person: personLabel(p),
    present: cell(find(`present.${p}`)),
    past: cell(find(`past.${p}`)),
  }));
});
</script>

<template>
  <div>
    <div class="text-[11px] font-bold uppercase tracking-wide text-gray-400 mb-1.5">
      {{ t("groups.conjugation") }}
    </div>
    <table class="yg-conj-table w-full border-collapse text-sm">
      <thead>
        <tr class="text-[11px] uppercase tracking-wide text-gray-400">
          <th class="w-16 whitespace-nowrap text-left font-bold py-1 sm:w-20">{{ t("table.person") }}</th>
          <th class="text-left font-bold py-1">{{ t("table.present") }}</th>
          <th class="text-left font-bold py-1">{{ t("table.past") }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="row in rows" :key="row.person">
          <td class="min-w-0 text-left pr-2 py-1 font-semibold text-gray-500 align-top">{{ row.person }}</td>
          <td class="min-w-0 py-1 pr-2 align-top">
            <span
              class="yg-conj-cell block w-full px-2.5 py-1 rounded-lg border"
              :class="row.present.empty ? 'opacity-40' : row.present.cls"
            >{{ row.present.display }}</span>
          </td>
          <td class="min-w-0 py-1 align-top">
            <span
              class="yg-conj-cell block w-full px-2.5 py-1 rounded-lg border"
              :class="row.past.empty ? 'opacity-40' : row.past.cls"
            >{{ row.past.display }}</span>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.yg-conj-table {
  table-layout: auto;
}
.yg-conj-table th,
.yg-conj-table td {
  min-width: 0;
}
.yg-conj-cell {
  max-width: 100%;
  overflow-wrap: anywhere;
  word-break: normal;
  line-height: 1.35;
}
</style>
