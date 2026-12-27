/**
 * 名词单复数对照（纯展示工具）。
 * 库内 single_format / plural_format 形如 `der Arzt [deːɐ̯ aːɐ̯t͡st]`（冠词 + 词形 + 音标），
 * 无复数时是 `-`。这里只做「拆字段 + 字母级差异」，入库数据与判分逻辑一概不动。
 */

export interface NounForm {
  /** 库内无复数（`-` / 空） */
  none: boolean;
  /** der/die/das 等冠词（可能为空） */
  article: string;
  /** 去掉冠词与音标后的词形 */
  word: string;
  /** 方括号内的音标（不含括号） */
  ipa: string;
}

const NO_PLURAL = new Set(["-", "—", "–", "−", ""]);
/** 冠词部分：单个（der）或双性别写法（der/die Bekannte）。 */
const ARTICLE_RE = /^(der|die|das|des|dem|den)(?:\/(der|die|das|des|dem|den))?\s+(.+)$/i;

/** 拆解一条单/复数原文；解析不出来时整体当词形，绝不丢内容。 */
export function parseNounForm(raw: string | undefined | null): NounForm {
  const s = (raw ?? "").trim();
  if (NO_PLURAL.has(s)) return { none: true, article: "", word: "", ipa: "" };

  let body = s;
  let ipa = "";
  const bm = /\[([^\]]*)\]\s*$/.exec(s);
  if (bm) {
    ipa = bm[1].trim();
    body = s.slice(0, bm.index).trim();
  }

  // 并列复数写法（如 `die Strauße; die Sträuße`）只展示首项，与后端 parse_plural_word 对齐
  const semi = body.search(/[;,]/);
  if (semi >= 0) body = body.slice(0, semi).trim();

  const am = ARTICLE_RE.exec(body);
  if (am) {
    const a = am[1].toLowerCase();
    const b = am[2]?.toLowerCase();
    return { none: false, article: b ? `${a}/${b}` : a, word: am[3].trim(), ipa };
  }
  return { none: false, article: "", word: body, ipa };
}

/** same=两边一致；add=复数新增的字母；swap=被替换/消失的字母（含变音） */
export type DiffKind = "same" | "add" | "swap";

export interface DiffSeg {
  text: string;
  kind: DiffKind;
}

export interface FormDiff {
  /** 单数分段（用于渲染差异高亮） */
  single: DiffSeg[];
  /** 复数分段 */
  plural: DiffSeg[];
  /** 复数尾部新增的连续字母，如 Buch→Bücher 的 "er" */
  tail: string;
  /** 是否只是加了变音点（a→ä / o→ö / u→ü） */
  umlaut: boolean;
  /** 词干被换掉（非纯变音、非纯加尾） */
  radical: boolean;
  /** 单复完全同形 */
  sameForm: boolean;
}

/** 变音折叠：只用于判定「同一字母加了变音点」；ß→s 保持 1:1 映射。 */
function fold(ch: string): string {
  switch (ch) {
    case "ä":
    case "Ä":
      return "a";
    case "ö":
    case "Ö":
      return "o";
    case "ü":
    case "Ü":
      return "u";
    case "ß":
      return "s";
    default:
      return ch.toLowerCase();
  }
}

/** 把逐字标记压成连续片段，避免每个字母一个 span。 */
function compress(text: string, kinds: DiffKind[]): DiffSeg[] {
  const out: DiffSeg[] = [];
  for (let i = 0; i < text.length; i++) {
    const last = out[out.length - 1];
    if (last && last.kind === kinds[i]) last.text += text[i];
    else out.push({ text: text[i], kind: kinds[i] });
  }
  return out;
}

/**
 * 字母级差异（LCS）：既能标出复数新增的尾巴，也能标出变音与词干变化。
 * 纯函数、无副作用，可单测。
 */
export function diffForms(sg: string, pl: string): FormDiff {
  const n = sg.length;
  const m = pl.length;
  // 后缀式 LCS 长度表
  const dp: number[][] = Array.from({ length: n + 1 }, () => new Array<number>(m + 1).fill(0));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      dp[i][j] =
        fold(sg[i]) === fold(pl[j])
          ? dp[i + 1][j + 1] + 1
          : Math.max(dp[i + 1][j], dp[i][j + 1]);
    }
  }
  const ks: DiffKind[] = new Array(n).fill("swap");
  const kp: DiffKind[] = new Array(m).fill("add");
  let umlaut = false;
  let removed = 0;
  let inserted = 0;
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (fold(sg[i]) === fold(pl[j]) && dp[i][j] === dp[i + 1][j + 1] + 1) {
      const exact = sg[i] === pl[j];
      if (!exact) umlaut = true;
      ks[i] = exact ? "same" : "swap";
      kp[j] = exact ? "same" : "swap";
      i++;
      j++;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      removed++; // 单数多出来的字母
      i++;
    } else {
      inserted++; // 复数多出来的字母
      j++;
    }
  }
  removed += n - i;
  inserted += m - j;

  // 复数尾部连续新增 = 最典型的「加词尾」变形
  let tail = "";
  let k = m - 1;
  while (k >= 0 && kp[k] === "add") {
    tail = pl[k] + tail;
    k--;
  }
  const midAdded = inserted - tail.length;

  return {
    single: compress(sg, ks),
    plural: compress(pl, kp),
    tail,
    umlaut,
    radical: removed > 0 || midAdded > 0,
    sameForm: sg === pl,
  };
}
