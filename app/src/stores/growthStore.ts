// 鲸鱼成长系统（阶段33 批次6）：跨 feature 汇总档案,全局单份,驱动鲸鱼形态与首页水族缸。
import { defineStore } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import type { GrowthProfileDto } from "../types";

/** 鲸鱼形态档：0 小蓝鲸 / 1 光环鲸(50+) / 2 金鲸(200+) / 3 彩虹鲸(500+) */
export function stageOf(totalCorrect: number): number {
  if (totalCorrect >= 500) return 3;
  if (totalCorrect >= 200) return 2;
  if (totalCorrect >= 50) return 1;
  return 0;
}

export const useGrowthStore = defineStore("growth", {
  state: () => ({
    profile: null as GrowthProfileDto | null,
    loaded: false,
  }),
  getters: {
    stage: (s) => stageOf(s.profile?.totalCorrect ?? 0),
    /** 错题毕业数的体型加成:0 ~ 0.2（毕业 50 词封顶 +20%） */
    sizeBonus: (s) => Math.min((s.profile?.graduatedWords ?? 0) / 50, 1) * 0.2,
    /** 水族缸小动物数:每掌握 20 词解锁 1 只,封顶 12 */
    creatures: (s) => Math.min(Math.floor((s.profile?.learnedWords ?? 0) / 20), 12),
  },
  actions: {
    async load(userId: number) {
      try {
        this.profile = await invoke<GrowthProfileDto>("get_growth_profile", { userId });
      } catch {
        this.profile = null;
      } finally {
        this.loaded = true;
      }
    },
    /**
     * 进化检查（进首页时调用）:当前形态 > 已见形态 → 弹庆祝并写档。
     * 老用户无记录时静默基线化,不为历史成就补发庆祝。
     */
    async checkEvolution(userId: number): Promise<number | null> {
      if (!this.profile) return null;
      const cur = this.stage;
      try {
        const seen = await invoke<number | null>("get_seen_growth_stage", { userId });
        if (seen === null) {
          if (cur > 0) await invoke("set_seen_growth_stage", { userId, stage: cur });
          return null;
        }
        if (cur <= seen) return null;
        await invoke("set_seen_growth_stage", { userId, stage: cur });
        return cur;
      } catch {
        return null;
      }
    },
  },
});
