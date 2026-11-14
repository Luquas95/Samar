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

  // Kus textu: odkaz (`ui.link`), stránka (odkaz na ni), nebo text.
  const inline = (value) => {
    if (value && value.__link) return { target: value.target, label: value.label };
    if (value && typeof value.path === "string" && typeof value.name === "string") {
      return { target: value.path, label: value.name };
    }
    return show(value);
  };
  const inlines = (value) => (Array.isArray(value) ? value.map(inline) : [inline(value)]);
  const lines = (value) => {
    if (value === undefined || value === null) return [];
    if (Array.isArray(value)) return value.map(inlines);
    return String(show(value)).split("\n").map((line) => [line]);
  };
  const card = (title, body) => {
    if (title && typeof title === "object" && !title.__link && !Array.isArray(title) && !title.path) {
      return { title: inlines(title.title === undefined ? "" : title.title), body: lines(title.body) };
    }
    return { title: inlines(title === undefined ? "" : title), body: lines(body) };
  };
  const number = (value, fallback) => {
    const n = Number(value);
    return Number.isFinite(n) ? n : fallback;
  };
  const day = (value) => {
    if (value instanceof Date) {
      const pad = (n) => String(n).padStart(2, "0");
      return `${value.getFullYear()}-${pad(value.getMonth() + 1)}-${pad(value.getDate())}`;
    }
    return String(value).slice(0, 10);
  };

  const handlers = [];
  /** Zavolá obsluhu tlačítka s pořadím `index` (aplikace po kliknutí). */
  globalThis.__fire = (index) => {
    const handler = handlers[index];
    if (typeof handler === "function") handler();
    else if (handler && typeof handler === "object") {
      if (handler.open !== undefined) globalThis.open(handler.open);
      if (handler.command !== undefined) globalThis.run(handler.command);
      if (handler.set && typeof handler.set === "object") {
        for (const [key, value] of Object.entries(handler.set)) globalThis.setState(key, value);
      }
    }
  };
  /** Nastaví `state[key]`; blok se pak spočítá znovu. */
  globalThis.setState = (key, value) => {
    actions.push({ type: "set", key: String(key), value: show(value) });
  };
  /** Spustí příkaz aplikace podle jména akce (jako v `[keys]`). */
  globalThis.run = (id) => {
    actions.push({ type: "command", id: String(id) });
  };

  const ui = {
    /** Řádek textu; části mohou být odkazy (`ui.link`) a stránky. */
    text(...parts) {
      const all = parts.map(inline);
      // Víc řádků v jednom textu = víc uzlů.
      const rows = [[]];
      for (const part of all) {
        if (typeof part !== "string") {
          rows[rows.length - 1].push(part);
          continue;
        }
        const pieces = part.split("\n");
        pieces.forEach((piece, i) => {
          if (i > 0) rows.push([]);
          rows[rows.length - 1].push(piece);
        });
      }
      for (const row of rows) {
        // Mezera mezi částmi jako u console.log.
        const spaced = [];
        row.forEach((part, i) => {
          if (i > 0) spaced.push(" ");
          spaced.push(part);
        });
        out.push({ type: "text", parts: spaced });
      }
    },
    /** Nadpis: `ui.header("Text", 2)`. */
    header(text, level) {
      const l = Math.min(6, Math.max(1, Math.round(number(level, 2))));
      out.push({ type: "header", level: l, text: show(text) });
    },
    /** Seznam: `ui.list(položky, { ordered: true })`. */
    list(items, options) {
      const list = Array.isArray(items) ? items : [items];
      out.push({ type: "list", items: list.map(inlines), ordered: !!(options && options.ordered) });
    },
    /** Tabulka: `ui.table(["A", "B"], [[1, ui.link(p)], …])`. */
    table(headers, rows) {
      const head = (Array.isArray(headers) ? headers : [headers]).map(show);
      const body = (Array.isArray(rows) ? rows : []).map((row) =>
        (Array.isArray(row) ? row : [row]).map(inlines),
      );
      out.push({ type: "table", headers: head, rows: body });
    },
    /** Karta: `ui.card("Titulek", ["řádek", …])` nebo `ui.card({ title, body })`. */
    card(title, body) {
      out.push({ type: "card", ...card(title, body) });
    },
    /** Mřížka karet: `ui.grid([{ title, body }, …], { columns: 3 })`. */
    grid(items, options) {
      const columns = Math.min(6, Math.max(1, Math.round(number(options && options.columns, 3))));
      const cards = (Array.isArray(items) ? items : [items]).map((item) =>
        item && typeof item === "object" && !item.__link && !item.path ? card(item) : card(item, []),
      );
      out.push({ type: "grid", columns, cards });
    },
    /** Odkaz na poznámku (cesta, název nebo stránka); vloží se do textu, tabulky, seznamu. */
    link(target, label) {
      const page = target && target.path ? target : globalThis.vault.page(target);
      const path = page ? page.path : String(target);
      const name = label !== undefined ? show(label) : page ? page.name : String(target);
      return Object.freeze({ __link: true, target: path, label: name });
    },
    /** Průběh: `ui.progress(0.4)`, `ui.progress(4, { max: 10, label, color })`. */
    progress(value, options) {
      const o = options || {};
      const max = number(o.max, 1) || 1;
      const ratio = Math.min(1, Math.max(0, number(value, 0) / max));
      out.push({
        type: "progress",
        value: ratio,
        label: o.label === undefined ? `${Math.round(ratio * 100)} %` : show(o.label),
        color: o.color === undefined ? null : String(o.color),
      });
    },
    /** Heatmapa po dnech: `ui.heatmap({ "2026-11-01": 3, … })` nebo `[{ date, value }]`. */
    heatmap(data, options) {
      const o = options || {};
      let entries = [];
      if (Array.isArray(data)) entries = data.map((d) => [day(d.date), number(d.value, 1)]);
      else if (data && typeof data === "object") {
        entries = Object.entries(data).map(([date, value]) => [day(date), number(value, 0)]);
      }
      out.push({
        type: "heatmap",
        days: entries,
        label: o.label === undefined ? "" : show(o.label),
        color: o.color === undefined ? null : String(o.color),
      });
    },
    /** Graf: `ui.chart({ type: "bar" | "line" | "pie", labels, values | series, title })`. */
    chart(spec) {
      const s = spec || {};
      const kind = ["bar", "line", "pie"].includes(s.type) ? s.type : "bar";
      let series = [];
      if (Array.isArray(s.series)) {
        series = s.series.map((one) => ({
          name: show(one.name),
          values: (one.values || []).map((v) => number(v, 0)),
        }));
      } else {
        series = [{ name: "", values: (s.values || []).map((v) => number(v, 0)) }];
      }
      out.push({
        type: "chart",
        kind,
        title: s.title === undefined ? "" : show(s.title),
        labels: (s.labels || []).map(show),
        series,
      });
    },
    /** Textové pole navázané na `state[key]`; vrací aktuální hodnotu. */
    input(key, options) {
      const o = options || {};
      const k = String(key);
      const value = globalThis.state[k] === undefined ? show(o.value) : globalThis.state[k];
      out.push({
        type: "input",
        key: k,
        label: o.label === undefined ? k : show(o.label),
        placeholder: o.placeholder === undefined ? "" : show(o.placeholder),
        value,
      });
      return value;
    },
    /**
     * Tlačítko: obsluha je funkce (volá `open`, `setState`, `run`) nebo objekt
     * `{ open }`, `{ command }`, `{ set: { klíč: hodnota } }`.
     */
    button(label, handler) {
      const index = handlers.length;
      handlers.push(handler);
      out.push({ type: "button", label: show(label), index });
    },
  };
  globalThis.ui = ui;
  globalThis.__show = show;

  const log = (...parts) => ui.text(...parts);
  globalThis.console = Object.freeze({ log, info: log, warn: log, error: log });
})();
