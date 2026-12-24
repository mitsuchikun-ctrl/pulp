// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
import { isPc, tameWebView } from "./platform";
import "./style.css";
import { App } from "./app";
import { loadBackend } from "./backend";
import { setLanguage, t } from "./strings";
import { checkForUpdates } from "./updates";

setLanguage();
if (isPc && !import.meta.env.DEV) tameWebView();
const backend = await loadBackend();
const app = new App(backend, document.querySelector<HTMLElement>("#app")!);
if (import.meta.env.DEV) Object.assign(window, { pulp: app });
await backend.onCheckUpdates(() => void checkForUpdates(backend));
void backend.setMenu(t.menu).catch((e) => console.warn(e));
await app.start();
