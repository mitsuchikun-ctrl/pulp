// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Which language the window speaks. The words are in i18n/, one file for each.
import { de, dePc } from "./i18n/de";
import { en, type Strings } from "./i18n/en";
import { es } from "./i18n/es";
import { fr } from "./i18n/fr";
import { ja } from "./i18n/ja";
import { ko } from "./i18n/ko";
import { detect, LANGUAGES, type Lang } from "./i18n/locale";
import { platform } from "./platform";
import { ptBR } from "./i18n/pt-BR";
import { ru } from "./i18n/ru";
import { th } from "./i18n/th";
import { zhHans, zhHansPc } from "./i18n/zh-Hans";
import { zhHant, zhHantPc } from "./i18n/zh-Hant";

export { LANGUAGES, type Lang, type Strings };

const tables: Record<Lang, Strings> = { en, "zh-Hans": zhHans, "zh-Hant": zhHant, ja, ko, es, fr, de, "pt-BR": ptBR, ru, th };

/** More that Windows and Linux say differently from the Mac, where a language needs it. */
const onPc: Partial<Record<Lang, (t: Strings) => Partial<Strings>>> = { de: dePc, "zh-Hans": zhHansPc, "zh-Hant": zhHantPc };

/** The words of the language in use. A live binding: read it when the words are needed, don't keep it. */
export let t: Strings = en;
export let lang: Lang = "en";

/** Follows the system's languages, in the person's order. Read once, at launch. */
export function setLanguage() {
  // For looking at the page in a browser during development.
  const asked = import.meta.env.DEV ? new URLSearchParams(location.search).get("lang") : null;
  lang = asked && (LANGUAGES as readonly string[]).includes(asked) ? (asked as Lang) : detect(navigator.languages);
  t = tables[lang];
  if (platform !== "mac") {
    const { chooseFiles, openPage, menu } = t.pc;
    const { offline, ...words } = t[platform];
    t = { ...t, ...onPc[lang]?.(t), ...words, chooseFiles, update: { ...t.update, openPage, offline }, menu: { ...t.menu, ...menu } };
  }
  document.documentElement.lang = lang;
}
