<script setup lang="ts">
// 品牌徽标：YouGerm 字母标（深色圆角底 + 白色 “Y”，可带 der/die/das 三色小点）
// 原德国三色旗按用户要求退役；不用国旗 emoji —— Windows 下常渲染成 “DE” 字母方块
import { computed } from "vue";

const props = withDefaults(defineProps<{ size?: number; dots?: boolean }>(), {
  size: 36,
  dots: false,
});

const boxStyle = computed(() => ({
  width: props.size + "px",
  height: props.size + "px",
  borderRadius: Math.round(props.size * 0.28) + "px",
}));

// 带三色点时字母略上移，给底部小点留位
const letterStyle = computed(() => ({
  fontSize: Math.round(props.size * (props.dots ? 0.52 : 0.6)) + "px",
  marginTop: props.dots ? `${-Math.round(props.size * 0.1)}px` : "0px",
}));
</script>

<template>
  <span class="yg-mark" :style="boxStyle">
    <span class="yg-mark__letter" :style="letterStyle">Y</span>
    <!-- 词性三色小点：der 红 / die 蓝 / das 绿，呼应应用主功能 -->
    <span v-if="dots" class="yg-mark__dots">
      <i style="background: var(--gender-der)" />
      <i style="background: var(--gender-die)" />
      <i style="background: var(--gender-das)" />
    </span>
    <span class="yg-mark__shine" />
  </span>
</template>

<style scoped>
.yg-mark {
  position: relative;
  display: inline-grid;
  place-items: center;
  flex: none;
  overflow: hidden;
  background: var(--t-mark-grad);
  box-shadow:
    0 3px 10px rgba(15, 23, 42, 0.18),
    inset 0 0 0 1.5px rgba(255, 255, 255, 0.8);
}
.yg-mark__letter {
  font-weight: 800;
  color: #fff;
  line-height: 1;
  user-select: none;
}
/* 玻璃高光，让深色底更像一枚精心设计的图标 */
.yg-mark__shine {
  position: absolute;
  inset: 0;
  pointer-events: none;
  background: linear-gradient(
    150deg,
    rgba(255, 255, 255, 0.28) 0%,
    rgba(255, 255, 255, 0.08) 42%,
    rgba(255, 255, 255, 0) 62%
  );
}
.yg-mark__dots {
  position: absolute;
  left: 50%;
  bottom: 11%;
  transform: translateX(-50%);
  display: flex;
  gap: 3px;
}
.yg-mark__dots i {
  display: block;
  width: 5px;
  height: 5px;
  border-radius: 9999px;
  box-shadow: 0 0 0 1px var(--t-mark-dot-ring);
}
</style>
