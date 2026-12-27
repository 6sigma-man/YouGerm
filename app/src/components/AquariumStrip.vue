<script setup lang="ts">
// 首页水族缸（阶段33 批次6）：每掌握 20 词解锁一只小动物,封顶 12 只。
// 纯 CSS 循环游动（错峰时长/延迟,奇数只反向）;整层 pointer-events:none 不挡任何交互。
// 阶段39：缸体/水质/底砂/光束/植物随主题变化（令牌 --t-tank-* 见 theme.css 尾段）。
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useGrowthStore } from "../stores/growthStore";
import { useThemeStore } from "../stores/themeStore";

const { t } = useI18n();
const growth = useGrowthStore();
const themeStore = useThemeStore();

// 物种解锁顺序：从近到远、由小到大的海洋动物园
const SPECIES = ["🐬", "🐟", "🦆", "🐸", "🐢", "🐙", "🦀", "🐠", "🦑", "🐋", "🦈", "🦭"];

// 缸底景观按主题换（左中右三簇）：同一缸水在七套主题里是七片不同的海域
const PLANTS: Record<string, [string, string, string]> = {
  whale: ["🌿", "🪸", "🌿"],
  fish: ["🪸", "🐚", "🌿"],
  moon: ["🎋", "🪷", "🌾"],
  castle: ["🪵", "⚙️", "🌿"],
  wind: ["🌾", "🍃", "🌱"],
  name: ["🪢", "🏮", "🌾"],
  dream: ["🌼", "🕯️", "🌙"],
  spider: ["🕸️", "🪨", "🌿"],
};
const plants = computed(() => PLANTS[themeStore.theme] ?? PLANTS.whale);

const swimmers = computed(() =>
  Array.from({ length: growth.creatures }, (_, i) => ({
    emoji: SPECIES[i % SPECIES.length],
    // 泳道分层：上中下水草带,时长 16~30s 错开,负延迟让画面开场即满
    top: `${12 + ((i * 23) % 58)}%`,
    duration: `${16 + ((i * 7) % 15)}s`,
    delay: `${-((i * 5.3) % 20)}s`,
    reverse: i % 2 === 1,
    size: 20 + ((i * 5) % 10),
    bobDur: `${2.2 + ((i * 0.7) % 1.8)}s`,
    bobDelay: `${-(i * 0.9)}s`,
  })),
);

// 横渡终点=缸宽+余量：写入 --tg-w 供 keyframes 使用（transform % 相对元素自身,不能直接用）
const tankEl = ref<HTMLElement | null>(null);
function measure() {
  const el = tankEl.value;
  if (el) el.style.setProperty("--tg-w", `${el.clientWidth + 40}px`);
}
onMounted(async () => {
  await nextTick();
  measure();
});
watch(() => growth.creatures, async () => {
  await nextTick();
  measure();
});
</script>

<template>
  <section v-if="swimmers.length > 0" class="w-full max-w-lg mt-6" :aria-label="t('growth.aquarium')">
    <div class="flex items-center justify-between text-xs text-slate-500 mb-1.5 px-1">
      <span class="font-semibold">🫧 {{ t("growth.aquarium") }}</span>
      <span class="tabular-nums">{{ t("growth.unlocked", { n: swimmers.length }) }}</span>
    </div>
    <div ref="tankEl" class="yg-tank relative h-24 rounded-2xl overflow-hidden border shadow-inner">
      <!-- 斜射光束 + 水面高光（::before/::after，颜色随主题换） -->
      <!-- 气泡装饰（静态,增水体层次） -->
      <i class="yg-tank__bubble" style="left: 12%; bottom: 8px; width: 7px; height: 7px"></i>
      <i class="yg-tank__bubble" style="left: 46%; bottom: 16px; width: 5px; height: 5px"></i>
      <i class="yg-tank__bubble" style="left: 78%; bottom: 6px; width: 8px; height: 8px"></i>
      <!-- 底砂与水草（三种簇按主题换品种） -->
      <div class="yg-tank__sand"></div>
      <span class="yg-tank__plant" style="left: 8%">{{ plants[0] }}</span>
      <span class="yg-tank__plant" style="left: 62%">{{ plants[1] }}</span>
      <span class="yg-tank__plant" style="left: 88%">{{ plants[2] }}</span>
      <!-- 游动的小动物（外层横渡,内层上下 bob,反向只镜像） -->
      <span
        v-for="(s, i) in swimmers"
        :key="i"
        class="yg-swim absolute leading-none"
        :style="{ top: s.top, animationDuration: s.duration, animationDelay: s.delay }"
        :class="{ 'yg-swim--rev': s.reverse }"
      >
        <span
          class="yg-bob block"
          :style="{ fontSize: `${s.size}px`, animationDuration: s.bobDur, animationDelay: s.bobDelay }"
        >{{ s.emoji }}</span>
      </span>
    </div>
    <p v-if="swimmers.length < 12" class="text-[11px] text-slate-400 mt-1 px-1">
      {{ t("growth.nextHint") }}
    </p>
  </section>
</template>

<style scoped>
/* 缸体：主题水质渐变 + 主题纹理层（--t-tank-tex 缺省 none）
   注意：用 background-image 而非 background 简写，避免与主题令牌分层次序冲突。 */
.yg-tank {
  background-image: var(--t-tank-tex), var(--t-tank-grad);
  background-size: var(--t-tank-tex-size), 100% 100%;
  border-color: var(--t-tank-bd);
  border-radius: var(--t-tile-radius); /* 直角/大圆角随主题（spider 硬边、wind/dream 云弧） */
  box-shadow:
    inset 0 0 0 1px var(--t-tank-shine),
    inset 0 -12px 20px -14px rgba(15, 23, 42, 0.22);
  isolation: isolate; /* 光束/水面高光/小动物的层级关在缸内，不影响页面其他层 */
  pointer-events: none; /* 整层不拦截点击 */
}
/* 斜射光束：缓慢折射摆动（透明玻璃感，不遮小动物） */
.yg-tank::before {
  content: "";
  position: absolute;
  inset: -20% -12%;
  z-index: 0;
  background:
    linear-gradient(102deg, transparent 40%, var(--t-tank-ray) 50%, transparent 58%),
    linear-gradient(74deg, transparent 60%, var(--t-tank-ray) 68%, transparent 74%);
  animation: yg-tank-ray 16s ease-in-out infinite;
}
@keyframes yg-tank-ray {
  0%,
  100% {
    transform: translateX(-3%);
    opacity: 0.75;
  }
  50% {
    transform: translateX(3%);
    opacity: 1;
  }
}
/* 水面高光：玻璃缸顶缘折光（z-index:1 → 只压在水体上，不压小动物） */
.yg-tank::after {
  content: "";
  position: absolute;
  left: 0;
  right: 0;
  top: 0;
  z-index: 1;
  height: 38%;
  background: linear-gradient(180deg, var(--t-tank-shine), transparent);
  border-radius: inherit;
  pointer-events: none;
}
.yg-tank__sand {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 1;
  height: 10px;
  background: linear-gradient(180deg, var(--t-sand1), var(--t-sand2));
  /* 圆角交给外层 overflow-hidden 裁切，随主题半径变化 */
}
.yg-tank__plant {
  position: absolute;
  bottom: 2px;
  z-index: 2;
  font-size: 18px;
  opacity: 0.8;
  animation: yg-plant-sway 5.6s ease-in-out infinite;
  transform-origin: bottom center;
}
@keyframes yg-plant-sway {
  0%,
  100% {
    transform: rotate(-3deg);
  }
  50% {
    transform: rotate(3deg);
  }
}
.yg-tank__bubble {
  position: absolute;
  z-index: 1;
  border-radius: 9999px;
  background: rgb(255 255 255 / 0.65);
  animation: yg-bubble 3.4s ease-in infinite;
}
@keyframes yg-bubble {
  0% {
    transform: translateY(0);
    opacity: 0.7;
  }
  100% {
    transform: translateY(-70px);
    opacity: 0;
  }
}
/* 横渡：从左缘外游到右缘外 */
.yg-swim {
  left: 0;
  z-index: 2;
  animation-name: yg-swim-x;
  animation-timing-function: linear;
  animation-iteration-count: infinite;
}
.yg-swim--rev {
  animation-name: yg-swim-x-rev;
}
.yg-swim--rev .yg-bob {
  transform: scaleX(-1);
}
@keyframes yg-swim-x {
  from {
    transform: translateX(-40px);
  }
  to {
    transform: translateX(var(--tg-w, 520px));
  }
}
@keyframes yg-swim-x-rev {
  from {
    transform: translateX(var(--tg-w, 520px));
  }
  to {
    transform: translateX(-40px);
  }
}
/* 上下浮沉 */
.yg-bob {
  animation-name: yg-bob-y;
  animation-timing-function: ease-in-out;
  animation-iteration-count: infinite;
}
@keyframes yg-bob-y {
  0%,
  100% {
    margin-top: 0;
  }
  50% {
    margin-top: -9px;
  }
}
</style>
