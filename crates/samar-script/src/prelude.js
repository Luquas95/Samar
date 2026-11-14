// API bloků `samar-js` (ADR 0029). Běží před skriptem bloku v globálním prostoru;
// data přicházejí jako JSON v `__data`, výstup se sbírá do `__out` a akce do `__actions`.
"use strict";
(() => {
  const data = JSON.parse(globalThis.__data);
  const out = [];
  const actions = [];
  globalThis.__out = out;
  globalThis.__actions = actions;

  const show = (value) => {
    if (value === undefined || value === null) return "";
    if (typeof value === "object") {
      if (typeof value.path === "string" && typeof value.name === "string") return value.name;
      return JSON.stringify(value);
    }
    return String(value);
  };

  const page = (p) =>
    Object.freeze({
      ...p,
      link: `[[${p.path.replace(/\.md$/i, "")}|${p.name}]]`,
      /** První tag se zadanou předponou (`p.tag("stav/")`), nebo `undefined`. */
      tag(prefix) {
        const wanted = String(prefix).replace(/^#/, "").toLowerCase();
        return p.tags.find((t) => t.toLowerCase() === wanted || t.toLowerCase().startsWith(wanted));
      },
      /** Má poznámka tag (i jako podtag)? */
      hasTag(name) {
        const wanted = String(name).replace(/^#/, "").toLowerCase();
        return p.tags.some((t) => {
          const tag = t.toLowerCase();
          return tag === wanted || tag.startsWith(wanted + "/");
        });
      },
    });

  const pages = data.pages.map(page);
  const byPath = new Map(pages.map((p) => [p.path, p]));

  const tagFilter = (filter) => {
    const raw = String(filter).replace(/^#/, "").toLowerCase();
    if (raw.endsWith("/*")) {
      const prefix = raw.slice(0, -1);
      return (p) => p.tags.some((t) => t.toLowerCase().startsWith(prefix));
    }
    return (p) => p.hasTag(raw);
  };

  globalThis.vault = Object.freeze({
    /** Poznámky vaultu; filtr `{ folder, tag, where }` nebo funkce. */
    pages(filter) {
      let list = pages;
      if (typeof filter === "function") return list.filter(filter);
      const f = filter || {};
      if (f.folder !== undefined && f.folder !== null) {
        const folder = String(f.folder).replace(/^\/+|\/+$/g, "");
        list = list.filter((p) => folder === "" || p.path.startsWith(folder + "/"));
      }
      if (f.tag) list = list.filter(tagFilter(f.tag));
      if (typeof f.where === "function") list = list.filter(f.where);
      return list;
    },
    /** Poznámka podle cesty (`Projekty/A.md`, `.md` lze vynechat) nebo názvu. */
    page(target) {
      const t = String(target);
      return (
        byPath.get(t) ||
        byPath.get(t + ".md") ||
        pages.find((p) => p.name === t) ||
        null
      );
    },
    /** Text poznámky, nebo `null`. */
    read(target) {
      const p = this.page(target);
      return globalThis.__read(p ? p.path : String(target));
    },
    /** Fulltext přes index: `[{ path, title, snippet }]`. */
    search(query, limit) {
      return JSON.parse(globalThis.__search(String(query), Number(limit) || 20));
    },
  });

  globalThis.here = data.here ? byPath.get(data.here) || null : null;
  globalThis.tasks = Object.freeze(data.tasks.map((t) => Object.freeze(t)));
  globalThis.state = Object.freeze({ ...data.state });

  /** Otevře poznámku; provede se, když skript běží kvůli akci uživatele (tlačítko). */
  globalThis.open = (target) => {
    actions.push({ type: "open", target: String(target && target.path ? target.path : target) });
  };

  const ui = {
    /** Odstavec textu. */
    text(...parts) {
      out.push({ type: "text", text: parts.map(show).join(" ") });
    },
  };
  globalThis.ui = ui;
  globalThis.__show = show;

  const log = (...parts) => out.push({ type: "text", text: parts.map(show).join(" ") });
  globalThis.console = Object.freeze({ log, info: log, warn: log, error: log });
})();
