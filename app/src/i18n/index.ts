import { createI18n } from "vue-i18n";
import zhCN from "./locales/zh-CN.json";
import en from "./locales/en.json";
import de from "./locales/de.json";

export type AppLocale = "zh-CN" | "en" | "de";

const STORAGE_KEY = "yougerm.lang";

export const availableLocales: { value: AppLocale; label: string }[] = [
  { value: "zh-CN", label: "中文" },
  { value: "en", label: "English" },
  { value: "de", label: "Deutsch" },
];

function detectLocale(): AppLocale {
  const saved = localStorage.getItem(STORAGE_KEY) as AppLocale | null;
  if (saved === "zh-CN" || saved === "en" || saved === "de") return saved;
  return "zh-CN";
}

export const i18n = createI18n({
  legacy: false,
  globalInjection: true,
  locale: detectLocale(),
  fallbackLocale: "en",
  messages: {
    "zh-CN": zhCN,
    en,
    de,
  },
});

export function setLocale(lang: AppLocale) {
  i18n.global.locale.value = lang;
  localStorage.setItem(STORAGE_KEY, lang);
}
