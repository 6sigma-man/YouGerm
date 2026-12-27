/**
 * 性别与场景映射（用户词表：10 个场景 × der/die/das）。
 * 供「性别说明」页展示，也供单词卡联想句高亮：当前词 + 对应性别的场景关键词。
 * 这里只存用户给定的中文 mapping；界面文案仍走 i18n，避免把 UI 语言写死在数据中。
 */

export const GENDER_KEYS = ["der", "die", "das"] as const;
export type GenderKey = (typeof GENDER_KEYS)[number];

export const GENDER_LABELS: Record<GenderKey, string> = {
  der: "der",
  die: "die",
  das: "das",
};

export interface GenderScene {
  key: string;
  icon: string;
  title: string;
  der: string;
  die: string;
  das: string;
}

export const GENDER_SCENES: GenderScene[] = [
  { key: "color", icon: "🎨", title: "颜色", der: "红色", die: "蓝色", das: "绿色" },
  { key: "space", icon: "🧭", title: "空间", der: "天上", die: "地下", das: "地表" },
  { key: "motion", icon: "🚀", title: "运动", der: "上升", die: "下降", das: "停止" },
  { key: "sound", icon: "🎵", title: "声音", der: "悦耳", die: "吵闹", das: "有节奏" },
  { key: "temperature", icon: "🌡️", title: "温度", der: "热", die: "冷", das: "温和" },
  { key: "person", icon: "👥", title: "人物", der: "男人", die: "女人", das: "孩子" },
  { key: "speed", icon: "🏃", title: "速度", der: "速度快", die: "速度慢", das: "速度匀速" },
  { key: "style", icon: "🏛️", title: "风格", der: "美式", die: "德式", das: "中式" },
  { key: "taste", icon: "🍬", title: "味道", der: "甜", die: "苦", das: "酸" },
  { key: "texture", icon: "🧊", title: "质感", der: "硬", die: "软", das: "有弹性" },
];

export function normalizeGender(gender?: string | null): GenderKey | null {
  const g = (gender ?? "").trim().toLowerCase();
  return g === "der" || g === "die" || g === "das" ? g : null;
}

/** 当前性别在 10 个场景里对应的全部关键词。 */
export function genderKeywords(gender?: string | null): string[] {
  const g = normalizeGender(gender);
  if (!g) return [];
  return GENDER_SCENES.map((scene) => scene[g]).filter((v) => v.trim() !== "");
}

export interface RecogSegment {
  text: string;
  kind: "plain" | "word" | "scene";
  gender?: GenderKey;
}

/** 大小写不敏感的定长匹配；中文无大小写，德语当前词用 lowerCase 比对。 */
function lower(value: string): string {
  return value.toLowerCase();
}

interface Needle {
  value: string;
  kind: Exclude<RecogSegment["kind"], "plain">;
  gender?: GenderKey;
}

/**
 * 把联想句切成「普通 / 当前词 / 场景关键词」三段，供单词卡高亮渲染。
 * 长的关键词优先（如「速度快」先于「快」），避免短词把长词切碎。
 */
export function splitGenderRecog(
  text: string,
  word?: string | null,
  gender?: string | null,
): RecogSegment[] {
  const source = text ?? "";
  if (!source) return [];

  const needles: Needle[] = [];
  const current = (word ?? "").trim();
  if (current) needles.push({ value: current, kind: "word" });
  for (const keyword of genderKeywords(gender)) {
    if (!needles.some((n) => n.value === keyword && n.kind === "scene")) {
      needles.push({ value: keyword, kind: "scene", gender: normalizeGender(gender) ?? undefined });
    }
  }
  if (!needles.length) return [{ text: source, kind: "plain" }];

  // 长词优先，保证「速度快」不会被「快」截断；同长时保持插入顺序。
  const sorted = needles
    .filter((n) => n.value.length > 0)
    .sort((a, b) => b.value.length - a.value.length);
  const hay = lower(source);
  const out: RecogSegment[] = [];
  let pos = 0;

  while (pos < source.length) {
    let match: Needle | null = null;
    for (const needle of sorted) {
      if (hay.startsWith(lower(needle.value), pos)) {
        match = needle;
        break;
      }
    }

    if (match) {
      out.push({
        text: source.slice(pos, pos + match.value.length),
        kind: match.kind,
        gender: match.gender,
      });
      pos += match.value.length;
      continue;
    }

    let next = source.length;
    for (const needle of sorted) {
      const found = hay.indexOf(lower(needle.value), pos);
      if (found >= 0 && found < next) next = found;
    }
    out.push({ text: source.slice(pos, next), kind: "plain" });
    pos = next;
  }

  // 合并相邻同类型片段，减少模板里无意义的小 span。
  return out.reduce<RecogSegment[]>((acc, seg) => {
    const last = acc[acc.length - 1];
    if (last && last.kind === seg.kind && last.gender === seg.gender) {
      last.text += seg.text;
    } else {
      acc.push({ ...seg });
    }
    return acc;
  }, []);
}
