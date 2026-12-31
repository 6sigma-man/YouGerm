import { defineStore } from "pinia";
import { ref, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type {
  Feature,
  Question,
  QuizOption,
  ContentItem,
  TestDetailDto,
  TestResult,
  WordSource,
} from "../types";

/** 冠词选项（gender 功能沿用）。 */
export type Gender = "der" | "die" | "das";

/** 一次作答：所选文本（含义文本或冠词）+ 是否正确 + 该题耗时 ms（阶段33，进题→作答）。 */
export interface Answered {
  chosenText: string;
  correct: boolean;
  ms?: number;
}

export const useTestStore = defineStore("test", () => {
  const questions = ref<Question[]>([]);
  const answers = ref<(Answered | null)[]>([]);
  const feature = ref<Feature>("gender");
  const source = ref<WordSource>("db");
  const current = ref(0);
  const startedAt = ref(0);
  // 当前题进入时刻（阶段33 逐题耗时）：setTest/next/prev 时刷新
  const questionStartAt = ref(0);
  // 提交确认时刻（ms）：>0 表示计时已冻结，0 表示进行中
  const finishedAt = ref(0);
  const result = ref<TestResult | null>(null);

  const total = computed(() => questions.value.length);
  const currentQuestion = computed(() => questions.value[current.value]);

  function setTest(f: Feature, list: Question[], src: WordSource) {
    feature.value = f;
    questions.value = list;
    answers.value = list.map(() => null);
    source.value = src;
    current.value = 0;
    startedAt.value = Date.now();
    questionStartAt.value = startedAt.value;
    finishedAt.value = 0;
    result.value = null;
  }

  /** 该题正确答案文本：冠词题=gender；含义题=正确选项中文（缺省回退 item 含义）。 */
  function correctText(index: number): string {
    const q = questions.value[index];
    if (!q) return "";
    if (q.options.length === 0) return q.item.gender ?? "";
    return q.options.find((o) => o.correct)?.textZh ?? q.item.meaningZh ?? "";
  }

  function isCorrect(index: number): boolean {
    return answers.value[index]?.correct === true;
  }

  /** 冠词题作答（gender 功能）；已答不可改。 */
  function chooseArticle(index: number, g: Gender): boolean {
    if (answers.value[index] !== null) return false;
    const correct = g === (questions.value[index]?.item.gender ?? "");
    answers.value[index] = { chosenText: g, correct, ms: msOfQuestion() };
    return correct;
  }

  /** 含义题作答（三选一）；已答不可改。 */
  function chooseOption(index: number, opt: QuizOption): boolean {
    if (answers.value[index] !== null) return false;
    answers.value[index] = { chosenText: opt.textZh, correct: opt.correct, ms: msOfQuestion() };
    return opt.correct;
  }

  /** 该题耗时 ms：进题时刻至作答时刻；无起点（异常路径）记 0。 */
  function msOfQuestion(): number {
    return questionStartAt.value > 0 ? Math.max(0, Date.now() - questionStartAt.value) : 0;
  }

  function next() {
    if (current.value < total.value - 1) {
      current.value++;
      questionStartAt.value = Date.now();
    }
  }
  function prev() {
    if (current.value > 0) {
      current.value--;
      questionStartAt.value = Date.now();
    }
  }

  /** 已用毫秒：未提交时按当前时刻计算，提交后冻结在确认那一刻。 */
  function elapsedMs(): number {
    if (!startedAt.value) return 0;
    const end = finishedAt.value > 0 ? finishedAt.value : Date.now();
    return Math.max(0, end - startedAt.value);
  }

  /** 冻结计时：点击「确认提交」时立即调用，不将提交的网络耗时计入成绩。 */
  function stopTimer(): void {
    if (!finishedAt.value) finishedAt.value = Date.now();
  }

  function elapsedSeconds(): number {
    return Math.floor(elapsedMs() / 1000);
  }

  function buildDetails(): TestDetailDto[] {
    return questions.value.map((q, i) => ({
      wordId: q.item.id,
      userAnswer: answers.value[i]?.chosenText ?? correctText(i),
      isCorrect: isCorrect(i),
      answerMs: answers.value[i]?.ms ?? 0,
      feature: q.item.feature,
    }));
  }

  /** 结束并提交；未答题按答错计（不写入 details）。 */
  async function submit(
    userId: number,
    questionCount: number,
  ): Promise<TestResult> {
    const answered: TestDetailDto[] = questions.value
      .map((q, i) => ({ q, a: answers.value[i], i }))
      .filter((x) => x.a !== null)
      .map((x) => ({
        wordId: x.q.item.id,
        userAnswer: x.a!.chosenText,
        isCorrect: x.a!.correct,
        answerMs: x.a!.ms ?? 0,
        feature: x.q.item.feature,
      }));
    // 先冻结计时：点击确认的时刻即为最终用时，后续提交往返不计入
    stopTimer();
    const duration = elapsedSeconds();
    const durationMs = elapsedMs();
    const res = await invoke<TestResult>("submit_test", {
      feature: feature.value,
      userId,
      questionCount: questionCount > 0 ? questionCount : answered.length,
      durationSeconds: duration,
      durationMs,
      source: source.value,
      details: answered,
    });
    result.value = res;
    return res;
  }

  /** 学习模式即时记错用：返回该题错答上报所需 (wordId, wrongAnswer)。 */
  function learningWrongAnswer(item: ContentItem, chosenText: string): { wordId: number; wrongAnswer: string } {
    return { wordId: item.id, wrongAnswer: chosenText };
  }

  /** 结果页展示用：全部行。 */
  const allRows = computed(() =>
    questions.value.map((q, i) => ({
      item: q.item,
      answer: answers.value[i],
      correct: isCorrect(i),
      answered: answers.value[i] !== null,
      correctText: correctText(i),
    })),
  );

  function reset() {
    questions.value = [];
    answers.value = [];
    current.value = 0;
    startedAt.value = 0;
    questionStartAt.value = 0;
    finishedAt.value = 0;
    result.value = null;
    // feature/source 一并清：否则 ResultView 返回后残留旧功能上下文（审计修复·前端）
    feature.value = "gender";
    source.value = "db";
  }

  return {
    questions,
    answers,
    feature,
    source,
    current,
    startedAt,
    questionStartAt,
    finishedAt,
    result,
    total,
    currentQuestion,
    allRows,
    setTest,
    correctText,
    isCorrect,
    chooseArticle,
    chooseOption,
    learningWrongAnswer,
    next,
    prev,
    elapsedSeconds,
    elapsedMs,
    stopTimer,
    buildDetails,
    submit,
    reset,
  };
});
