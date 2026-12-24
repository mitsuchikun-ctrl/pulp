// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// The languages the app speaks, and what each needs to count and to write numbers.
export const LANGUAGES = ["en", "zh-Hans", "zh-Hant", "ja", "ko", "es", "fr", "de", "pt-BR", "ru", "th"] as const;
export type Lang = (typeof LANGUAGES)[number];

type Forms = Partial<Record<Intl.LDMLPluralRule, string>> & { other: string };

/** Picks the form the language uses for `n`, and writes `n` where it says {n}. */
export function counter(lang: Lang) {
  const rules = new Intl.PluralRules(lang);
  const figures = new Intl.NumberFormat(lang, { useGrouping: false });
  return (n: number, forms: Forms) => (forms[rules.select(n)] ?? forms.other).replaceAll("{n}", figures.format(n));
}

/** The first language of the system's list that the app speaks; English if none. */
export function detect(preferred: readonly string[]): Lang {
  for (const tag of preferred) {
    const [base, ...rest] = tag.toLowerCase().split(/[-_]/);
    if (base === "zh") {
      if (rest.includes("hans")) return "zh-Hans";
      return rest.some((p) => p === "hant" || p === "tw" || p === "hk" || p === "mo") ? "zh-Hant" : "zh-Hans";
    }
    if (base === "pt") return "pt-BR";
    const found = LANGUAGES.find((l) => l === base);
    if (found) return found;
  }
  return "en";
}
