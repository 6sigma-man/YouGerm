// 听写判分归一化（阶段33 批次3）：只比单词本体——
// 去首尾空白、小写、变音等价(ä=ae,ö=oe,ü=ue,ß=ss)、剥离用户顺手敲的冠词前缀。

/** 变音字符等价展开(与正确值/用户输入双侧执行) */
function foldUmlauts(s: string): string {
  return s
    .replace(/ä/g, "ae")
    .replace(/ö/g, "oe")
    .replace(/ü/g, "ue")
    .replace(/ß/g, "ss");
}

/** 剥离句首冠词(用户听写时顺手带 der/die/das/ein-)，仅清一次前缀 */
function stripArticle(s: string): string {
  return s.replace(/^(der|die|das|ein|eine)\s+/i, "");
}

/** 判分用归一化：小写 → 去空白 → 变音展开 → 去冠词;连字符与空格视为等价(复合词写法宽松) */
export function normalizeDictation(raw: string): string {
  let s = raw.trim().toLowerCase();
  s = foldUmlauts(s);
  s = stripArticle(s);
  s = s.replace(/[\s\-_]/g, "");
  return s;
}

/** 听写比对：用户输入与词库拼写归一化后相等即对 */
export function checkDictation(input: string, word: string): boolean {
  const got = normalizeDictation(input);
  if (!got) return false;
  return got === normalizeDictation(word);
}
