// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// The real backend inside the app; a stand-in when the page is opened in a browser during development.
import type * as Api from "./api";

export interface DragState {
  type: "enter" | "over" | "leave" | "drop";
  /** In CSS pixels from the window's top left. */
  x: number;
  y: number;
  /** Known on enter and drop. */
  paths: string[];
}

export type Backend = typeof Api & {
  onDrag(handler: (drag: DragState) => void): Promise<() => void>;
};

export async function loadBackend(): Promise<Backend> {
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) return (await import("./mock")).mock;

  const api = await import("./api");
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return {
    ...api,
    onDrag: (handler) =>
      getCurrentWebview().onDragDropEvent(({ payload }) => {
        const at = "position" in payload ? payload.position : { x: 0, y: 0 };
        handler({
          type: payload.type,
          x: at.x / devicePixelRatio,
          y: at.y / devicePixelRatio,
          paths: "paths" in payload ? payload.paths : [],
        });
      }),
  };
}
