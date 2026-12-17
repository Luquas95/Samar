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
      if (handler.template !== undefined) {
        actions.push({ type: "template", name: String(handler.template) });
      }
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

  // ---- Deklarativní bloky (ADR 0031) ----
  const pad = (n) => String(n).padStart(2, "0");
  const dateText = (d) =>
    d.getHours() || d.getMinutes()
      ? `${day(d)} ${pad(d.getHours())}:${pad(d.getMinutes())}`
      : day(d);
  const fileOf = (p) =>
    Object.freeze({
      name: p.name,
      basename: p.name,
      path: p.path,
      folder: p.folder,
      ext: "md",
      title: p.title,
      mtime: new Date(p.mtime),
      size: p.size,
      tags: p.tags,
      link: ui.link(p),
      hasTag: (...names) => names.some((n) => p.hasTag(n)),
      inFolder: (folder) => {
        const f = String(folder).replace(/^\/+|\/+$/g, "");
        return f === "" || p.path.startsWith(f + "/");
      },
      hasProperty: (key) => Object.prototype.hasOwnProperty.call(p.props, key),
    });
  // Funkce Dataview DQL, které jdou použít ve výrazech (`WHERE contains(file.tags, "#x")`).
  const untag = (v) => (typeof v === "string" ? v.replace(/^#/, "") : v);
  const toDate = (value) => {
    if (value instanceof Date) return value;
    const text = String(value).trim().toLowerCase();
    const now = new Date();
    if (text === "now") return now;
    if (text === "today") return new Date(now.getFullYear(), now.getMonth(), now.getDate());
    if (text === "yesterday") return new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
    if (text === "tomorrow") return new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
    const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(text);
    return match ? new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3])) : null;
  };
  const dql = Object.freeze({
    contains: (haystack, needle) => {
      if (Array.isArray(haystack)) {
        return haystack.some((v) => v === needle || untag(v) === untag(needle) || (v && v.target === needle));
      }
      if (haystack && typeof haystack === "object") return Object.prototype.hasOwnProperty.call(haystack, needle);
      return String(haystack ?? "").includes(String(needle));
    },
    icontains: (haystack, needle) => {
      const n = String(untag(needle)).toLowerCase();
      if (Array.isArray(haystack)) return haystack.some((v) => String(untag(v)).toLowerCase().includes(n));
      return String(haystack ?? "").toLowerCase().includes(n);
    },
    length: (v) => (v === undefined || v === null ? 0 : Array.isArray(v) || typeof v === "string" ? v.length : Object.keys(v).length),
    lower: (v) => String(v ?? "").toLowerCase(),
    upper: (v) => String(v ?? "").toUpperCase(),
    startswith: (v, prefix) => String(v ?? "").startsWith(String(prefix)),
    endswith: (v, suffix) => String(v ?? "").endsWith(String(suffix)),
    date: toDate,
    default: (v, fallback) => (v === undefined || v === null || v === "" ? fallback : v),
    choice: (condition, a, b) => (condition ? a : b),
    today: "today",
    now: "now",
  });

  // Rozsah výrazu: vlastnosti poznámky jménem, `file`, `note`, `formula`, `this`, funkce DQL;
  // neznámé jméno, které není globální, je `undefined` (ne chyba).
  const scopeProxy = (target) =>
    new Proxy(target, {
      has: (t, key) => typeof key === "string" && (key in t || !(key in globalThis)),
      get: (t, key) => (typeof key === "string" ? t[key] : undefined),
    });
  // `extra`: hodnoty z FLATTEN (`tags`, `file.tags` …), které v řádku nahradí vlastnost.
  const scopeOf = (p, formula, extra) => {
    const target = Object.assign(Object.create(null), dql, p.props, {
      file: fileOf(p),
      note: p.props,
      formula,
      this: globalThis.here ? fileOf(globalThis.here) : null,
    });
    for (const [name, value] of Object.entries(extra || {})) {
      if (name.startsWith("file.")) {
        target.file = Object.freeze({ ...target.file, [name.slice(5)]: value });
      } else {
        target[name] = value;
      }
    }
    return scopeProxy(target);
  };
  // Pole, ze kterého jde vybrat vlastnost všech prvků naráz (`rows.file.link`), jako v Dataview.
  const swizzle = (items) =>
    new Proxy(items, {
      get: (t, key) => {
        // Vnitřní klíče (`__link`) nejsou vlastnosti prvků: pole se nesmí tvářit jako odkaz.
        if (typeof key !== "string" || key in t || key.startsWith("__")) return t[key];
        return swizzle(
          t.flatMap((item) => {
            const v = item === null || item === undefined ? undefined : item[key];
            return Array.isArray(v) ? Array.from(v) : [v];
          }),
        );
      },
    });
  // Vzorce vlastností (`formula.*`) jsou výrazy JavaScriptu, překládají se proto přes
  // `new Function`. Běží uvnitř QuickJS bez modulů `std`/`os`: žádná síť, procesy ani zápis,
  // jen čtení vaultu přes vlastní funkce (ADR 0006, 0029).
  const compiled = new Map();
  const expr = (code) => {
    let fn = compiled.get(code);
    if (!fn) {
      fn = new Function("__s", `with (__s) { return (${code}); }`);
      compiled.set(code, fn);
    }
    return fn;
  };
  const cell = (value) => {
    if (value === undefined || value === null) return "";
    if (Array.isArray(value)) {
      const items = Array.from(value).filter((v) => v !== undefined && v !== null);
      // Odkazy zůstanou klikací: buňka je pak řada částí oddělených čárkou.
      if (items.some((v) => v && v.__link)) {
        return items.flatMap((v, i) => [...(i ? [", "] : []), v && v.__link ? v : cell(v)]);
      }
      return items.map((v) => (v instanceof Date ? dateText(v) : show(v))).join(", ");
    }
    if (value && value.__link) return value;
    if (value instanceof Date) return dateText(value);
    if (typeof value === "boolean") return value ? "ano" : "ne";
    return show(value);
  };
  const plain = (value) => {
    const c = cell(value);
    if (Array.isArray(c)) return c.map((part) => (part && part.__link ? part.label : part)).join("");
    return c && c.__link ? c.label : c;
  };
  const compare = (a, b) => {
    if (a === b) return 0;
    if (a === undefined || a === null || a === "") return 1;
    if (b === undefined || b === null || b === "") return -1;
    if (a instanceof Date && b instanceof Date) return a - b;
    const na = Number(a);
    const nb = Number(b);
    if (Number.isFinite(na) && Number.isFinite(nb) && String(a).trim() !== "" && String(b).trim() !== "") {
      return na - nb;
    }
    // QuickJS nemá Intl: porovnání bez diakritiky a velikosti písmen, pak přesně.
    const fold = (v) =>
      String(plain(v))
        .normalize("NFD")
        .replace(/[\u0300-\u036f]/g, "")
        .toLowerCase();
    const fa = fold(a);
    const fb = fold(b);
    if (fa !== fb) return fa < fb ? -1 : 1;
    return String(plain(a)) < String(plain(b)) ? -1 : 1;
  };
  const sortRows = (rows, sort, scope) => {
    if (!sort || !sort.length) return rows;
    const keys = sort.map((s) => ({ fn: expr(s.expr), desc: s.desc }));
    return rows
      .map((row) => ({ row, values: keys.map((k) => k.fn(scope(row))) }))
      .sort((a, b) => {
        for (let i = 0; i < keys.length; i += 1) {
          const c = compare(a.values[i], b.values[i]);
          if (c !== 0) return keys[i].desc ? -c : c;
        }
        return 0;
      })
      .map((item) => item.row);
  };
  const columnName = (name) =>
    ({ "file.name": "Název", "file.path": "Cesta", "file.folder": "Složka", "file.mtime": "Upraveno", "file.size": "Velikost", "file.tags": "Tagy", "file.link": "Odkaz" })[name] ||
    String(name).replace(/^(note|formula)\./, "");
  const nothing = () => ui.text("Žádné poznámky.");

  // Klíč, podle kterého GROUP BY pozná stejné hodnoty (data podle času, odkazy podle cíle).
  const groupId = (key) => {
    if (key instanceof Date) return `d${key.getTime()}`;
    if (key && key.__link) return `l${key.target}`;
    if (Array.isArray(key)) return `a${JSON.stringify(Array.from(key).map(groupId))}`;
    return `${typeof key}:${String(key)}`;
  };

  globalThis.__query = (spec) => {
    const from = spec.from ? expr(spec.from) : null;
    // Řádek je poznámka (`page` s hodnotami z FLATTEN v `extra`), nebo po GROUP BY skupina
    // (`group`: `key` a `rows`, z nichž jde vybírat jako `rows.file.link`).
    const make = (row) => {
      if (!row.group) return scopeOf(row.page, {}, row.extra);
      const target = Object.assign(Object.create(null), dql, {
        key: row.group.key,
        rows: swizzle(row.group.rows.map(scope)),
      });
      if (row.group.name) target[row.group.name] = row.group.key;
      Object.assign(target, row.extra);
      return scopeProxy(target);
    };
    const scope = (row) => row.scope || (row.scope = make(row));
    let rows = pages.map((page) => ({ page, extra: {} })).filter((row) => !from || from(scope(row)));
    let grouped = null;
    for (const step of spec.steps) {
      if (step.op === "where") {
        const test = expr(step.expr);
        rows = rows.filter((row) => test(scope(row)));
      } else if (step.op === "sort") {
        rows = sortRows(rows, step.sort, scope);
      } else if (step.op === "limit") {
        rows = rows.slice(0, step.limit);
      } else if (step.op === "flatten") {
        // Pole dá řádek pro každý prvek, jiná hodnota řádek ponechá.
        const get = expr(step.expr);
        rows = rows.flatMap((row) => {
          const value = get(scope(row));
          const items = Array.isArray(value) ? Array.from(value) : [value];
          return items.map((item) => ({ ...row, extra: { ...row.extra, [step.name]: item }, scope: null }));
        });
      } else if (step.op === "group") {
        const get = expr(step.expr);
        const groups = new Map();
        for (const row of rows) {
          const key = get(scope(row));
          const id = groupId(key);
          if (!groups.has(id)) groups.set(id, { key, rows: [] });
          groups.get(id).rows.push(row);
        }
        rows = [...groups.values()]
          .sort((a, b) => compare(a.key, b.key))
          .map((group) => ({ group: { ...group, name: step.name }, extra: {} }));
        grouped = step;
      }
    }
    if (!rows.length) return nothing();
    const fields = spec.fields.map((f) => ({ name: f.name, get: expr(f.expr) }));
    const values = (row) => {
      const s = scope(row);
      return fields.map((f) => cell(f.get(s)));
    };
    const parts = (value) => (Array.isArray(value) ? value : [value]);
    const id = (row) => {
      if (!row.group) return ui.link(row.page);
      const c = cell(row.group.key);
      return c === "" ? "—" : c;
    };
    const names = fields.map((f) => f.name);
    if (spec.kind === "table" && spec.withoutId) {
      ui.table(names, rows.map(values));
    } else if (spec.kind === "table") {
      ui.table([grouped ? grouped.label : "Poznámka", ...names], rows.map((row) => [id(row), ...values(row)]));
    } else if (spec.withoutId) {
      ui.list(rows.map((row) => values(row).flatMap((v, i) => (i === 0 ? parts(v) : [", ", ...parts(v)]))));
    } else if (spec.kind === "cards") {
      ui.grid(
        rows.map((row) => ({
          title: row.group ? plain(row.group.key) || "—" : ui.link(row.page),
          body: fields.map((f, i) => `${f.name}: ${plain(values(row)[i])}`),
        })),
        { columns: 3 },
      );
    } else {
      ui.list(
        rows.map((row) => {
          const out = [...parts(id(row))];
          values(row).forEach((v, i) => out.push(i === 0 ? " – " : ", ", ...parts(v)));
          return out;
        }),
      );
    }
  };

  globalThis.__base = (spec) => {
    const formulas = Object.entries(spec.formulas).map(([name, code]) => [name, expr(code)]);
    const scope = (p) => {
      const formula = {};
      const s = scopeOf(p, formula);
      for (const [name, fn] of formulas) {
        try {
          formula[name] = fn(s);
        } catch (error) {
          formula[name] = `chyba: ${error.message}`;
        }
      }
      return s;
    };
    const scopes = new Map(pages.map((p) => [p.path, scope(p)]));
    const of = (p) => scopes.get(p.path);
    const global = spec.filter ? expr(spec.filter) : null;
    const base = pages.filter((p) => !global || global(of(p)));
    for (const view of spec.views) {
      const local = view.filter ? expr(view.filter) : null;
      let rows = base.filter((p) => !local || local(of(p)));
      rows = sortRows(rows, view.sort, of);
      if (view.limit !== null && view.limit !== undefined) rows = rows.slice(0, view.limit);
      if (spec.views.length > 1 || view.name) ui.header(view.name || view.type, 3);
      if (!rows.length) {
        nothing();
        continue;
      }
      const columns = view.order.map((c) => ({ expr: c.expr, name: columnName(c.name), get: expr(c.expr) }));
      const value = (column, p) =>
        column.expr === "file.name" ? ui.link(p) : cell(column.get(of(p)));
      if (view.type === "cards") {
        ui.grid(
          rows.map((p) => ({
            title: ui.link(p),
            body: columns
              .filter((c) => c.expr !== "file.name")
              .map((c) => `${c.name}: ${plain(value(c, p))}`),
          })),
          { columns: view.columns || 3 },
        );
      } else {
        ui.table(
          columns.map((c) => c.name),
          rows.map((p) => columns.map((c) => value(c, p))),
        );
      }
    }
  };

  // Poznámky ve složce nebo s tagem (`this` = poznámka s blokem).
  const scoped = (spec) => (path) => {
    const p = byPath.get(path);
    if (spec.folder !== undefined) {
      const f = String(spec.folder).replace(/^\/+|\/+$/g, "");
      if (f === "this") return path === data.here;
      if (f !== "" && !path.startsWith(f + "/")) return false;
    }
    if (spec.tag) return !!p && p.hasTag(spec.tag);
    return true;
  };

  globalThis.__progress = (spec) => {
    let value = number(spec.value, 0);
    let max = number(spec.max, 1) || 1;
    let total = null;
    if (spec.tasks !== undefined) {
      const inScope = scoped({ folder: spec.tasks, tag: spec.tag });
      const list = data.tasks.filter((t) => !t.cancelled && inScope(t.path));
      value = list.filter((t) => t.done).length;
      total = list.length;
      max = total || 1;
    }
    const options = { max };
    if (spec.label !== undefined) options.label = spec.label;
    else if (total !== null) options.label = `${value}/${total}`;
    if (spec.color) options.color = spec.color;
    ui.progress(value, options);
  };

  globalThis.__heatmap = (spec) => {
    const inScope = scoped(spec);
    const days = {};
    const add = (date) => {
      if (!date) return;
      const d = day(date);
      if (/^\d{4}-\d{2}-\d{2}$/.test(d)) days[d] = (days[d] || 0) + 1;
    };
    if ((spec.source || "tasks") === "notes") {
      for (const p of pages) {
        if (!inScope(p.path)) continue;
        const own = spec.property ? p.props[spec.property] : undefined;
        add(Array.isArray(own) ? own[0] : own || p.mtime);
      }
    } else {
      for (const t of data.tasks) if (t.done && inScope(t.path)) add(t.completed);
    }
    ui.heatmap(days, { label: spec.label, color: spec.color });
  };

  globalThis.__map = (spec) => {
    const markers = spec.markers.slice();
    const fromNotes = !spec.image && (spec.folder !== undefined || spec.tag || spec.property);
    if (fromNotes) {
      const inScope = scoped(spec);
      const property = spec.property || "location";
      for (const p of pages) {
        if (markers.length >= 500) break;
        if (!inScope(p.path)) continue;
        const value = p.props[property];
        const text = Array.isArray(value) ? value.join(",") : value == null ? "" : String(value);
        const m = text.match(/^\s*(-?\d+(?:\.\d+)?)\s*[,; ]\s*(-?\d+(?:\.\d+)?)\s*$/);
        if (!m) continue;
        const lat = Number(m[1]);
        const lon = Number(m[2]);
        if (Math.abs(lat) <= 90 && Math.abs(lon) <= 180) {
          markers.push({ x: lon, y: lat, label: p.name, link: p.path });
        }
      }
    }
    out.push({
      type: "map",
      image: spec.image === undefined ? null : String(spec.image),
      center: spec.center === undefined ? null : spec.center,
      zoom: spec.zoom === undefined ? null : spec.zoom,
      height: spec.height === undefined ? 320 : spec.height,
      markers,
    });
  };

  globalThis.__button = (spec) => {
    const action = String(spec.action || (spec.command ? "command" : spec.template ? "template" : "open")).toLowerCase();
    const target = spec[action] !== undefined ? spec[action] : spec.target;
    const handler =
      action === "command"
        ? { command: target }
        : action === "template"
          ? { template: target }
          : { open: target !== undefined ? target : spec.link };
    ui.button(spec.label || "Tlačítko", handler);
  };

  // ---- Vrstva Dataview `dv.*` pro bloky `dataviewjs` (ADR 0052) ----
  // Jen funkce, které skutečné vaulty používají; jiné `dv.x` skončí chybou „nepodporováno“
  // a blok ukáže chybu místo výstupu.
  globalThis.__dv = () => {
    const dvPage = (p) => {
      const file = Object.freeze({
        name: p.name,
        path: p.path,
        folder: p.folder,
        ext: "md",
        link: ui.link(p),
        tags: p.tags.map((t) => `#${t}`),
        etags: p.tags.map((t) => `#${t}`),
        mtime: new Date(p.mtime),
        size: p.size,
      });
      return Object.freeze({ ...p.props, file });
    };
    class DataArray extends Array {
      where(fn) {
        return DataArray.from(Array.from(this).filter(fn));
      }
      filter(fn) {
        return this.where(fn);
      }
      map(fn) {
        return DataArray.from(Array.from(this).map(fn));
      }
      sort(key, direction) {
        const get = typeof key === "function" ? key : (x) => x;
        const desc = String(direction || "asc").toLowerCase() === "desc";
        // Kopie je obyčejné pole: `slice` by přes species vrátil DataArray s tímto `sort`.
        const copy = Array.from(this);
        copy.sort((a, b) => {
          const c = compare(get(a), get(b));
          return desc ? -c : c;
        });
        return DataArray.from(copy);
      }
      limit(n) {
        return DataArray.from(Array.from(this).slice(0, n));
      }
      groupBy(key) {
        const groups = new Map();
        for (const row of this) {
          const k = key(row);
          const name = plain(k);
          if (!groups.has(name)) groups.set(name, { key: k, rows: [] });
          groups.get(name).rows.push(row);
        }
        return DataArray.from([...groups.values()].map((g) => ({ key: g.key, rows: DataArray.from(g.rows) })));
      }
      first() {
        return this[0];
      }
      last() {
        return this[this.length - 1];
      }
      array() {
        return Array.from(this);
      }
      values() {
        return Array.from(this);
      }
    }
    // Pole se plní po prvcích (`new DataArray(3)` by bylo prázdné pole délky 3). Neznámá
    // vlastnost pole se vezme z každého prvku jako v Dataview: `dv.pages().file.name`.
    DataArray.from = (items) => {
      const out = new DataArray();
      for (const item of items) out.push(item);
      return new Proxy(out, {
        get: (target, key, receiver) => {
          if (typeof key !== "string" || key in target) return Reflect.get(target, key, receiver);
          const values = [];
          for (const item of target) {
            const value = item === null || item === undefined ? undefined : item[key];
            if (Array.isArray(value)) values.push(...value);
            else if (value !== undefined) values.push(value);
          }
          return DataArray.from(values);
        },
      });
    };
    // Zdroj `dv.pages`: `"složka"`, `#tag`, `-` neguje, `and`/`or`, závorky (jako FROM).
    const fromSource = (source) => {
      const text = String(source ?? "").trim();
      if (!text) return () => true;
      const code = (text.match(/-?"[^"]*"|-?#[^\s()]+|[()]|\S+/g) || [])
        .map((token) => {
          const lower = token.toLowerCase();
          if (lower === "and") return "&&";
          if (lower === "or") return "||";
          if (token === "(" || token === ")") return token;
          const negate = token.startsWith("-") ? "!" : "";
          const body = negate ? token.slice(1) : token;
          if (body.startsWith("#")) return `${negate}f.hasTag(${JSON.stringify(body.slice(1))})`;
          if (body.startsWith('"')) return `${negate}f.inFolder(${JSON.stringify(body.slice(1, -1))})`;
          throw new Error(`dv.pages: zdroj „${token}“ neumím (jen "složka", #tag, and/or)`);
        })
        .join(" ");
      const fn = new Function("f", `return (${code});`);
      return (p) => fn(fileOf(p));
    };
    const toText = (value) => {
      if (value && value.file && value.file.link) return value.file.link;
      return cell(value);
    };
    const container = {
      createEl(tag, options) {
        element(tag, options && options.text);
        return container;
      },
      createDiv(options) {
        return container.createEl("div", options);
      },
      createSpan(options) {
        return container.createEl("span", options);
      },
      appendChild() {
        return container;
      },
      addClass() {},
      empty() {},
    };
    const element = (tag, text) => {
      const level = /^h([1-6])$/i.exec(String(tag));
      if (text === undefined || text === null || text === "") return;
      if (level) ui.header(plain(text), Number(level[1]));
      else ui.text(toText(text));
    };
    const api = {
      current: () => (globalThis.here ? dvPage(globalThis.here) : null),
      pages: (source) => DataArray.from(pages.filter(fromSource(source)).map(dvPage)),
      page: (target) => {
        const p = globalThis.vault.page(String(target && target.target ? target.target : target));
        return p ? dvPage(p) : null;
      },
      array: (items) => DataArray.from(Array.isArray(items) ? items : [items]),
      el: (tag, text) => {
        element(tag, text);
        return container;
      },
      header: (level, text) => ui.header(plain(text), level),
      paragraph: (text) => ui.text(toText(text)),
      span: (text) => ui.text(toText(text)),
      list: (items) => ui.list(Array.from(items || []).map(toText)),
      table: (headers, rows) =>
        ui.table(
          Array.from(headers || []).map(String),
          Array.from(rows || []).map((row) => Array.from(row || []).map(toText)),
        ),
      fileLink: (path, embed, display) => ui.link(String(path), display),
      date: toDate,
      container,
    };
    globalThis.dv = new Proxy(Object.freeze(api), {
      get: (t, key) => {
        if (typeof key !== "string" || key in t) return t[key];
        throw new Error(`dv.${key} Samar nepodporuje (podporované: ${Object.keys(t).join(", ")})`);
      },
    });
  };

  const log = (...parts) => ui.text(...parts);
  globalThis.console = Object.freeze({ log, info: log, warn: log, error: log });
})();
