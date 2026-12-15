type Category = { id: string; name: string; color: string; score: number };
type Rule = { category: string; score: number | null };
type Settings = {
  categories: Category[];
  rules: Record<string, Rule>;
  excluded: string[];
  idle: number;
  theme: string;
  sites: boolean;
};
type Activity = {
  id: string;
  key: string;
  start: number;
  end: number;
  idle: boolean;
};
type State = {
  settings: Settings;
  sessions: Activity[];
  paused: number;
  idle: boolean;
  autostart: boolean;
  executable: string;
  from: number;
  to: number;
  sources: string[];
};
interface Window {
  ipc: { postMessage: (message: string) => void };
  startSettings?: boolean;
}

const root = document.querySelector<HTMLElement>("#app")!;
const modal = document.querySelector<HTMLDialogElement>("#modal")!;
const toast = document.querySelector<HTMLElement>("#toast")!;
let state: State;
let page = window.startSettings ? "settings" : "overview";
let period = "day";
let anchor = new Date();
let followToday = true;
let query = "";
let filter = "all";
let toastTimer = 0;
const scores = ["Отвлекает", "Нейтрально", "Продуктивно"];
const unknown: Category = {
  id: "",
  name: "Без категории",
  score: 0,
  color: "#a2abb4",
};
const icons: Record<string, string> = {
  left: "M15 5l-7 7 7 7",
  right: "M9 5l7 7-7 7",
  close: "M6 6l12 12M18 6L6 18",
  plus: "M12 5v14M5 12h14",
  pause: "M9 6v12m6-12v12",
  play: "M7 5l12 7-12 7z",
  settings:
    "M4 7h8m4 0h4M4 17h4m4 0h8M16 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M12 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0",
  download: "M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5",
  arrow: "M4 12h16m-6-6 6 6-6 6",
  clock: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 7v5l3 2",
};
function icon(id: string) {
  return `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${icons[id]}"/></svg>`;
}
function esc(text: string) {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}
function btn(action: string, text: string, value = "", style = "", title = "") {
  return `<button type="button" class="${style}" data-action="${action}" data-value="${esc(value)}" ${title ? 'title="' + esc(title) + '" aria-label="' + esc(title) + '"' : ""}>${text}</button>`;
}
function notify(text: string) {
  toast.textContent = text;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (toast.textContent = ""), 4500);
}
function range() {
  const start = new Date(anchor);
  start.setHours(0, 0, 0, 0);
  if (period === "week")
    start.setDate(start.getDate() - ((start.getDay() + 6) % 7));
  if (period === "month") start.setDate(1);
  const end = new Date(start);
  if (period === "month") end.setMonth(end.getMonth() + 1);
  else end.setDate(end.getDate() + (period === "week" ? 7 : 1));
  return { from: +start, to: +end };
}
function send(action: string, data?: unknown) {
  window.ipc.postMessage(
    JSON.stringify({
      action,
      ...range(),
      data,
      categories: page === "categories",
    }),
  );
}
function refresh() {
  if (followToday) anchor = new Date();
  send("read");
}
function receive(next: State) {
  if (next.from !== range().from || next.to !== range().to) return;
  state = next;
  document.documentElement.dataset.theme = state.settings.theme;
  render();
}
function navigate(tab: string) {
  page = tab;
  query = "";
  filter = "all";
  window.scrollTo(0, 0);
  if (state) render();
  refresh();
}
function duration(ms: number) {
  const m = Math.floor(ms / 60000);
  if (m >= 60)
    return (
      Math.floor(m / 60) + " ч " + String(m % 60).padStart(2, "0") + " мин"
    );
  if (m > 0) return m + " мин";
  return ms > 0 ? Math.max(1, Math.floor(ms / 1000)) + " с" : "0 мин";
}
const clock = (time: number) =>
  new Date(time).toLocaleTimeString("ru", {
    hour: "2-digit",
    minute: "2-digit",
  });
const date = (time: number) =>
  new Date(time).toLocaleDateString("ru", { day: "numeric", month: "short" });
function dateLabel() {
  const { from, to } = range();
  if (period === "month")
    return new Date(from).toLocaleDateString("ru", {
      month: "long",
      year: "numeric",
    });
  if (period === "week") return date(from) + " – " + date(to - 1);
  const today = new Date().setHours(0, 0, 0, 0);
  return (
    (from === today ? "Сегодня, " : to === today ? "Вчера, " : "") +
    new Date(from).toLocaleDateString("ru", {
      day: "numeric",
      month: "long",
      year:
        new Date(from).getFullYear() === new Date().getFullYear()
          ? undefined
          : "numeric",
    })
  );
}
function dateBar() {
  return `<div class="datebar line"><div class="line compact">
    ${btn("shift", icon("left"), "-1", "square", "Назад")}
    <h1>${dateLabel()}</h1>
    ${range().to <= Date.now() ? btn("shift", icon("right"), "1", "square", "Вперёд") : '<span class="square faint">' + icon("right") + "</span>"}
    ${range().to <= Date.now() ? btn("today", "Сегодня", "", "small") : ""}
    </div><div class="segments">${[
      ["day", "День"],
      ["week", "Неделя"],
      ["month", "Месяц"],
    ]
      .map(([key, title]) =>
        btn("period", title, key, period === key ? "current" : ""),
      )
      .join("")}</div></div>`;
}
function ruleFor(key: string): Rule {
  const rules = state.settings.rules;
  if (rules[key]) return rules[key];
  if (key.startsWith("site:")) {
    const parts = key.slice(5).split(".");
    while (parts.length > 1) {
      parts.shift();
      const rule = rules["site:" + parts.join(".")];
      if (rule) return rule;
    }
  }
  return { category: "", score: null };
}
function category(id: string) {
  return state.settings.categories.find((c) => c.id === id) ?? unknown;
}
function group(key: string) {
  return category(ruleFor(key).category);
}
function score(key: string) {
  return ruleFor(key).score ?? group(key).score;
}
function marker(c: Category) {
  return `<span class="dot" style="background:${c.color}"></span>${esc(c.name)}`;
}
const names: Record<string, string> = {
  "code.exe": "Visual Studio Code",
  "chrome.exe": "Google Chrome",
  "msedge.exe": "Microsoft Edge",
  "explorer.exe": "Проводник",
  "windowsterminal.exe": "Windows Terminal",
  "winword.exe": "Word",
  "browser.exe": "Яндекс Браузер",
  "devenv.exe": "Visual Studio",
  "taskmgr.exe": "Диспетчер задач",
  "systemsettings.exe": "Параметры",
  "pycharm64.exe": "PyCharm",
  "idea64.exe": "IntelliJ IDEA",
  "powershell.exe": "PowerShell",
};
function label(key: string) {
  const name = key.slice(key.indexOf(":") + 1);
  return key.startsWith("site:")
    ? name
    : (names[name] ??
        name.replace(/\.exe$/, "").replace(/^./, (s) => s.toUpperCase()));
}
const pictures = new Map<string, string>();
const requested = new Set<string>();
const visibleIcons = new IntersectionObserver((entries) => {
  const keys: string[] = [];
  for (const entry of entries) {
    if (!entry.isIntersecting) continue;
    visibleIcons.unobserve(entry.target);
    const key = (entry.target as HTMLElement).dataset.icon!;
    if (requested.has(key)) continue;
    requested.add(key);
    keys.push(key);
  }
  if (keys.length) window.ipc.postMessage("icons:" + JSON.stringify(keys));
}, { rootMargin: "100px" });

function observeIcons() {
  visibleIcons.disconnect();
  for (const item of root.querySelectorAll("[data-icon]")) visibleIcons.observe(item);
}
function receiveIcons(found: Record<string, string>) {
  for (const [key, bytes] of Object.entries(found)) pictures.set(key, bytes);
  for (const el of root.querySelectorAll<HTMLElement>("[data-icon]")) {
    const key = el.dataset.icon!;
    if (pictures.has(key)) el.outerHTML = sourceIcon(key);
  }
}
function sourceIcon(key: string) {
  const bytes = pictures.get(key);
  if (bytes) return `<img class="source-icon" alt="" src="data:image/png;base64,${bytes}">`;
  let hue = 0;
  for (const c of key) hue = (hue * 31 + c.charCodeAt(0)) % 360;
  const first = Array.from(label(key))[0]?.toUpperCase() || "?";
  return `<b aria-hidden="true" data-icon="${esc(key)}" class="source-icon" style="--hue:${hue}">${esc(first)}</b>`;
}
function source(key: string) {
  const badge = key.startsWith("site:")
    ? `<svg class="web-badge" viewBox="0 0 16 16" role="img" aria-label="Вкладка браузера">
        <title>Вкладка браузера</title>
        <circle cx="8" cy="8" r="6.8"/>
        <ellipse cx="8" cy="8" rx="3" ry="6.8"/>
        <path d="M1.2 8h13.6"/>
      </svg>`
    : "";
  return `<span class="source" title="${esc(key)}">${sourceIcon(key)}${badge}<span>${esc(label(key))}</span></span>`;
}
function rank(rows: Activity[], byCategory = false) {
  const sums = new Map<string, number>();
  for (const s of rows) {
    const id = byCategory ? group(s.key).id : s.key;
    sums.set(id, (sums.get(id) ?? 0) + s.end - s.start);
  }
  return [...sums].sort((a, b) => b[1] - a[1]);
}
function graph(rows: Activity[]) {
  const buckets: {
    start: number;
    end: number;
    parts: Map<string, number>;
    label: string;
  }[] = [];
  let start = state.from;
  while (start < state.to) {
    const d = new Date(start);
    const label =
      period === "day"
        ? String(d.getHours()).padStart(2, "0")
        : period === "week"
          ? d.toLocaleDateString("ru", { weekday: "short" })
          : String(d.getDate());
    const end = period === "day" ? start + 3600000 : d.setDate(d.getDate() + 1);
    buckets.push({ start, end, label, parts: new Map() });
    start = end;
  }
  let max = period === "day" ? 3600000 : 1;
  for (const b of buckets) {
    let sum = 0;
    for (const s of rows) {
      const ms = Math.min(s.end, b.end) - Math.max(s.start, b.start);
      if (ms <= 0) continue;
      const id = group(s.key).id;
      b.parts.set(id, (b.parts.get(id) ?? 0) + ms);
      sum += ms;
    }
    max = Math.max(max, sum);
  }
  const bars = buckets
    .map((b, i) => {
      const parts = [...b.parts].sort(([a], [b]) => a.localeCompare(b));
      const details = parts
        .map(([id, n]) => esc(category(id).name) + " · " + duration(n))
        .join("&#10;");
      const caption = period === "day" ? b.label + ":00" : date(b.start);
      const show = period === "week" || i % (period === "day" ? 3 : 5) === 0;
      return `<div class="bar" title="${caption}&#10;${details}">${parts.map(([id, n]) => `<i style="background:${category(id).color};height:${(n / max) * 100}%"></i>`).join("")}<small>${show ? b.label : ""}</small></div>`;
    })
    .join("");
  return `<div class="graph">${bars}</div>`;
}
function overview() {
  const rows = state.sessions.filter((s) => !s.idle);
  const apps = rank(rows);
  const categories = rank(rows, true);
  const total = apps.reduce((sum, [, n]) => sum + n, 0);
  const balance = [0, 0, 0];
  for (const [key, ms] of apps) balance[score(key) + 1] += ms;
  const productive = balance[2];
  const distribution = total ? `<div class="balance">
    <div class="split">${[2,1,0].map(i=>`<i class="level-${i}" style="width:${100 * balance[i] / total}%"></i>`).join("")}</div>
    <div class="legend">${[2,1,0].map(i=>`<span><i class="dot level-${i}"></i>${scores[i]} <strong>${duration(balance[i])}</strong></span>`).join("")}</div>
  </div>` : "";
  const efficiency = total ? Math.round((productive * 100) / total) + "%" : "—";
  const stats = [
    ["За компьютером", duration(total)],
    ["Продуктивно", duration(productive)],
    ["Эффективность", efficiency],
  ];
  return (
    dateBar() +
    `<div class="metrics">${stats.map(([name, value]) => `<div><span>${name}</span><strong>${value}</strong></div>`).join("")}</div>
    ${distribution}
    ${graph(rows)}
    ${
      total === 0
        ? empty(
            range().to > Date.now()
              ? "Здесь появится статистика"
              : "Нет активности за этот период",
            range().to > Date.now()
              ? "Переключитесь в другую программу. Время в самом WTF исключено из отчёта."
              : "Выберите другую дату.",
          )
        : `<div class="columns"><section><div class="line"><h2>Категории</h2>${btn("nav", icon("settings"), "categories", "square", "Изменить категории")}</div>
      ${categories.map(([id, ms]) => btn("filter", `<span class="line"><span>${marker(category(id))}</span><time>${duration(ms)}</time></span><span class="track"><i style="background:${category(id).color};width:${(ms / total) * 100}%"></i></span>`, id, "category-row")).join("")}
    </section><section><div class="line"><h2>Программы и сайты</h2>${btn("nav", "Все " + icon("arrow"), "activity", "small")}</div>
      ${apps
        .slice(0, 7)
        .map(([k, n]) =>
          btn("rule", `${source(k)}<time>${duration(n)}</time>`, k, "row"),
        )
        .join("")}
    </section></div>`
    }
    <footer>${btn("export", icon("download") + " Экспорт CSV", "", "small")}</footer>`
  );
}
function empty(head: string, body: string) {
  return `<section class="empty">${icon("clock")}<h2>${head}</h2><p>${body}</p></section>`;
}
function options(values: string[][], selected: string) {
  return values
    .map(
      ([key, title]) =>
        `<option value="${esc(key)}" ${selected === key ? "selected" : ""}>${esc(title)}</option>`,
    )
    .join("");
}
function categories() {
  return [...state.settings.categories, unknown].map((c) => [c.id, c.name]);
}
function activity() {
  const choices = [
    ["all", "Вся активность"],
    ["idle", "Только простой"],
    ...categories(),
  ];
  return (
    dateBar() +
    `<div class="tools"><input type="search" id="search" placeholder="Поиск программ и сайтов" value="${esc(query)}"><select id="filter">${options(choices, filter)}</select>${btn("export", icon("download"), "", "square", "Экспорт периода в CSV")}</div>
    <div id="rows">${historyRows()}</div>`
  );
}
let limit = 100;
function historyRows() {
  const rows = state.sessions.filter(
    (s) =>
      (filter === "all" ||
        (filter === "idle" ? s.idle : group(s.key).id === filter)) &&
      (label(s.key) + " " + s.key).toLowerCase().includes(query.toLowerCase()),
  );
  if (!rows.length)
    return empty("Нет записей", "Попробуйте другую дату или измените фильтр.");
  let day = "";
  let html = "";
  for (const s of rows.slice(0, limit)) {
    if (day !== date(s.start)) {
      day = date(s.start);
      html += "<h3>" + day + "</h3>";
    }
    html += btn(
      "session",
      `<span>${clock(s.start)} – ${clock(s.end)}</span>${source(s.key)}<span>${s.idle ? "Простой · вернуть" : marker(group(s.key))}</span><time>${duration(s.end - s.start)}</time>`,
      s.id,
      "entry" + (s.idle ? " idle" : ""),
    );
  }
  return (
    html +
    (rows.length > limit ? btn("more", "Показать ещё", "", "outline") : "")
  );
}
function categoryPage() {
  const { categories } = state.settings;
  return `<div class="line heading"><h1>Категории</h1>${btn("category", icon("plus") + " Добавить", "", "primary")}</div>
    ${categories.map((c) => btn("category", `<span>${marker(c)}</span><span>${scores[c.score + 1]}</span>`, c.id, "row")).join("")}
    <div class="line heading"><h2>Правила программ и сайтов</h2>${btn("rule", icon("plus") + " Правило", "", "outline")}</div>
    <div class="tools"><input type="search" id="ruleSearch" placeholder="Поиск программ и сайтов" value="${esc(query)}"></div>
    <div id="rows">${ruleRows()}</div>`;
}
function ruleRows() {
  const list = [...new Set([...state.sources, ...Object.keys(state.settings.rules)])]
    .filter((key) => (label(key) + " " + key).toLowerCase().includes(query.toLowerCase()))
    .sort((a, b) => label(a).localeCompare(label(b), "ru"));
  return list.map((k) => btn("rule", `${source(k)}<span>${marker(group(k))}</span><span>${scores[score(k) + 1]}</span>`, k, "row rule")).join("") || "<p>Совпадений нет</p>";
}
function settingsPage() {
  const s = state.settings;
  const toggle = (id: string, value: boolean) =>
    `<input type="checkbox" id="${id}" ${value ? "checked" : ""}>`;
  return `<div class="heading"><h1>Настройки</h1></div>
    <label>Автозапуск при входе в Windows${toggle("autostart", state.autostart)}</label>
    <label>Тема<select id="theme">${options(
      [
        ["auto", "Системная"],
        ["light", "Светлая"],
        ["dark", "Тёмная"],
      ],
      s.theme,
    )}</select></label>
    <label>Простой без ввода, минут<input id="idle" type="number" min="1" max="120" value="${s.idle}"></label>
    <label>Распознавать сайты в Chrome и Яндекс Браузере${toggle("sites", s.sites)}</label>
    <div class="line heading"><h2>Расширение Chrome</h2>${btn("extension", "Подключить", "", "outline")}</div>
    <p>WTF определяет домены через адресную строку. Расширение помогает в полноэкранном режиме Chrome. В приватных окнах учитывается только браузер.</p>
    <div class="line heading"><h2>Исключения</h2>${btn("exclude", icon("plus") + " Добавить", "", "outline")}</div>
    <p>Новые интервалы для исключённых программ и доменов пропускаются.</p>
    ${s.excluded.map((k) => `<div class="row">${source(k)}${btn("include", icon("close"), k, "square", "Вернуть в учёт")}</div>`).join("")}
    <div class="line heading"><h2>Доступ для ИИ через MCP</h2>${btn("mcp", "Конфигурация", "", "outline")}</div>
    <p>Локальный сервер для чтения отчётов. Запускается по запросу подключённого клиента.</p>
    <div class="line heading"><h2>Локальная история</h2>${btn("clear", "Очистить историю", "", "danger")}</div>
    <p>Данные хранятся на этом компьютере в %LOCALAPPDATA%\\WTF.</p>`;
}
function render() {
  const tabs = [
    ["overview", "Обзор"],
    ["activity", "Активность"],
    ["categories", "Категории"],
  ];
  const paused = state.paused > Date.now();
  const status = paused ? "Пауза" : state.idle ? "Простой" : "Идёт учёт";
  root.innerHTML = `<header><div class="brand" title="Where Time Flew"><span aria-hidden="true"></span>WTF</div>
    <nav>${tabs.map(([k, t]) => btn("nav", t, k, page === k ? "active" : "")).join("")}</nav>
    ${btn(paused ? "resume" : "pause", '<span class="dot"></span>' + status + icon(paused ? "play" : "pause"), "", paused ? "status paused" : "status", paused ? "Возобновить" : "Приостановить")}
    ${btn("nav", icon("settings"), "settings", "square " + (page === "settings" ? "active" : ""), "Настройки")}</header>
    <div class="content">${page === "overview" ? overview() : page === "activity" ? activity() : page === "categories" ? categoryPage() : settingsPage()}</div>`;
  observeIcons();
}

function mcpDialog() {
  dialog("Подключить MCP", `
    <label>Клиент<select id="mcp-format"><option value="codex">Codex · TOML</option><option value="json">Другой · JSON</option></select></label>
    <label>Включить программы, сайты и интервалы<input type="checkbox" id="mcp-details"></label>
    <p>По умолчанию доступны сводки и категории. Клиент может отправлять полученные данные облачной модели.</p>
    <textarea id="mcp-code" readonly spellcheck="false" aria-label="Конфигурация MCP"></textarea>
    <p id="mcp-hint"></p>`, "Готово");
  const format = modal.querySelector<HTMLSelectElement>("#mcp-format")!;
  const details = modal.querySelector<HTMLInputElement>("#mcp-details")!;
  const code = modal.querySelector<HTMLTextAreaElement>("#mcp-code")!;
  function update() {
    const args = details.checked ? ["--mcp", "--details"] : ["--mcp"];
    const command = state.executable;
    const codex = format.value === "codex";
    code.value = codex
      ? `[mcp_servers.wtf]\ncommand = ${JSON.stringify(command)}\nargs = ${JSON.stringify(args)}`
      : JSON.stringify({mcpServers: {wtf: {command, args}}}, null, 2);
    modal.querySelector("#mcp-hint")!.textContent = codex
      ? "Скопируйте блок в ~/.codex/config.toml и перезапустите клиент."
      : "Добавьте запись wtf в mcpServers вашего клиента и перезапустите его.";
  }
  format.onchange = details.onchange = update;
  code.onclick = () => code.select();
  update();
}

function dialog(
  title: string,
  fields: string,
  submit: string,
  save?: (data: FormData) => void,
  actions = "",
) {
  modal.innerHTML = `<form><div class="line"><h2>${esc(title)}</h2>${btn("close", icon("close"), "", "square", "Закрыть")}</div>
    ${fields}<div class="actions">${actions}<button class="primary" type="submit">${submit}</button></div></form>`;
  modal.querySelector("form")!.onsubmit = (e) => {
    e.preventDefault();
    try {
      save?.(new FormData(modal.querySelector("form")!));
      modal.close();
    } catch (error) {
      modal.querySelector("form")!.querySelector("p.error")?.remove();
      modal
        .querySelector(".actions")!
        .insertAdjacentHTML(
          "beforebegin",
          '<p class="error">' + esc(String(error)) + "</p>",
        );
    }
  };
  if (!modal.open) modal.showModal();
}
const scoreOptions = scores.map((s, i) => [String(i - 1), s]);
const sourceField =
  '<label>Программа или сайт<input required name="source" placeholder="code.exe или example.org"></label>';
function parseKey(value: string) {
  const key = value.trim().toLowerCase();
  if (/^[^\\/:*?"<>|]+\.exe$/.test(key)) return "app:" + key;
  const url = new URL(key.includes("://") ? key : "https://" + key);
  if (
    !["http:", "https:"].includes(url.protocol) ||
    (!url.hostname.includes(".") && url.hostname !== "localhost")
  )
    throw "Укажите домен или имя .exe";
  return "site:" + url.hostname.replace(/^www\./, "").replace(/\.$/, "");
}
function changeSettings(overrides: Partial<Settings>) {
  send("settings", { ...state.settings, ...overrides });
}
function editRule(key: string) {
  const rule = ruleFor(key);
  const rules = { ...state.settings.rules };
  dialog(
    key ? label(key) : "Новое правило",
    `${key ? "<p>" + esc(key.slice(key.indexOf(":") + 1)) + "</p>" : sourceField}
    <label>Категория<select name="category">${options(categories(), rule.category)}</select></label>
    <label>Оценка<select name="score">${options([["", "Из категории"], ...scoreOptions], String(rule.score ?? ""))}</select></label>
    <p>Изменения применятся ко всей истории.</p>`,
    "Сохранить",
    (data) => {
      const id = key || parseKey(String(data.get("source")));
      rules[id] = {
        category: String(data.get("category")),
        score: data.get("score") === "" ? null : Number(data.get("score")),
      };
      changeSettings({ rules });
    },
    key
      ? btn("exclude", "Исключить", key, "danger") +
          (rules[key] ? btn("resetRule", "Сбросить", key) : "")
      : "",
  );
}
function editCategory(id: string) {
  const c = category(id);
  dialog(
    id ? "Изменить категорию" : "Новая категория",
    `<label>Название<input name="name" maxlength="48" required value="${id ? esc(c.name) : ""}"></label>
    <label>Цвет<input name="color" type="color" value="${id ? c.color : "#4f9a82"}"></label>
    <label>Оценка<select name="score">${options(scoreOptions, String(c.score))}</select></label>`,
    "Сохранить",
    (data) => {
      const name = String(data.get("name")).trim();
      const others = state.settings.categories.filter((c) => c.id !== id);
      if (
        !name ||
        others.some((c) => c.name.toLowerCase() === name.toLowerCase())
      )
        throw "Введите уникальное название";
      const next = {
        name,
        id: id || crypto.getRandomValues(new Uint32Array(4)).join("-"),
        color: String(data.get("color")),
        score: Number(data.get("score")),
      };
      changeSettings({
        categories: id
          ? state.settings.categories.map((c) => (c.id === id ? next : c))
          : [...others, next],
      });
    },
    id ? btn("deleteCategory", "Удалить", id, "danger") : "",
  );
}
function editSession(id: string) {
  const s = state.sessions.find((s) => s.id === id)!;
  const keys = [
    ...new Set([
      s.key,
      ...state.sessions.map((s) => s.key),
      ...Object.keys(state.settings.rules),
    ]),
  ];
  dialog(
    s.idle ? "Вернуть время простоя" : "Изменить интервал",
    `<p>${date(s.start)} · ${clock(s.start)} – ${clock(s.end)} · ${duration(s.end - s.start)}</p>
    <label>Источник<select name="key">${options(
      keys.map((k) => [k, label(k)]),
      s.key,
    )}</select></label>
    ${btn("rule", "Изменить категорию для " + esc(label(s.key)), s.key, "small")}`,
    s.idle ? "Вернуть в отчёт" : "Сохранить",
    (data) => send("change", { id, key: data.get("key") }),
    btn("remove", "Удалить", id, "danger"),
  );
}
document.addEventListener("click", (event) => {
  const button = (event.target as Element).closest<HTMLButtonElement>(
    "[data-action]",
  );
  if (!button) return;
  const value = button.dataset.value!;
  const s = state.settings;
  switch (button.dataset.action) {
    case "nav":
      navigate(value);
      break;
    case "today":
      followToday = true;
      refresh();
      break;
    case "shift":
      anchor = new Date(range().from);
      if (period === "month")
        anchor.setMonth(anchor.getMonth() + Number(value));
      else
        anchor.setDate(
          anchor.getDate() + Number(value) * (period === "week" ? 7 : 1),
        );
      followToday = range().to > Date.now();
      refresh();
      break;
    case "period":
      period = value;
      refresh();
      break;
    case "filter":
      page = "activity";
      query = "";
      filter = value;
      render();
      break;
    case "more":
      limit += 100;
      render();
      break;
    case "close":
      modal.close();
      break;
    case "pause":
      dialog(
        "Приостановить учёт",
        '<label>Срок<select name="period">' +
          options(
            [
              ["15", "15 минут"],
              ["30", "30 минут"],
              ["60", "1 час"],
              ["tomorrow", "До завтра"],
              ["manual", "До возобновления"],
            ],
            "15",
          ) +
          "</select></label>",
        "Пауза",
        (d) => send("pause", d.get("period")),
      );
      break;
    case "resume":
      send("pause", "resume");
      break;
    case "rule":
      editRule(value);
      break;
    case "resetRule": {
      const rules = { ...s.rules };
      delete rules[value];
      changeSettings({ rules });
      modal.close();
      break;
    }
    case "category":
      editCategory(value);
      break;
    case "deleteCategory":
      dialog(
        "Удалить категорию?",
        "<p>Связанные записи останутся без категории.</p>",
        "Удалить",
        () => {
          const rules = structuredClone(s.rules);
          for (const rule of Object.values(rules))
            if (rule.category === value) rule.category = "";
          changeSettings({
            categories: s.categories.filter((c) => c.id !== value),
            rules,
          });
        },
      );
      break;
    case "session":
      editSession(value);
      break;
    case "remove":
      dialog(
        "Удалить интервал?",
        "<p>Восстановить его будет невозможно.</p>",
        "Удалить",
        () => send("change", { id: value, key: null }),
      );
      break;
    case "clear":
      dialog(
        "Очистить всю историю?",
        "<p>Все интервалы будут удалены без возможности восстановления. Правила сохранятся.</p>",
        "Удалить историю",
        () => send("clear", "clear"),
      );
      break;
    case "exclude":
      dialog(
        "Исключить из учёта",
        value ? "<p>" + esc(label(value)) + "</p>" : sourceField,
        "Исключить",
        (d) => {
          const key = value || parseKey(String(d.get("source")));
          changeSettings({ excluded: [...new Set([...s.excluded, key])] });
        },
      );
      break;
    case "include":
      changeSettings({ excluded: s.excluded.filter((k) => k !== value) });
      break;
    case "export":
      send("export");
      break;
    case "mcp":
      mcpDialog();
      break;
    case "extension":
      dialog(
        "Подключить Chrome",
        "<p>WTF зарегистрирует локальный обработчик в Windows и откроет папку расширения.</p><p>В Chrome откройте <b>chrome://extensions</b>, включите режим разработчика и нажмите «Загрузить распакованное расширение». Выберите открытую папку Chrome.</p>",
        "Открыть папку",
        () => send("extension"),
      );
      break;
  }
});
document.addEventListener("input", (event) => {
  const el = event.target as HTMLInputElement;
  if (el.id === "search" || el.id === "ruleSearch") {
    query = el.value;
    limit = 100;
    document.getElementById("rows")!.innerHTML = el.id === "search" ? historyRows() : ruleRows();
    observeIcons();
  }
});
document.addEventListener("change", (event) => {
  const el = event.target as HTMLInputElement;
  switch (el.id) {
    case "filter":
      filter = el.value;
      limit = 100;
      render();
      break;
    case "theme":
      changeSettings({ theme: el.value });
      break;
    case "idle":
      if (el.reportValidity() && el.value)
        changeSettings({ idle: Number(el.value) });
      break;
    case "sites":
      changeSettings({ sites: el.checked });
      break;
    case "autostart":
      send("autostart", el.checked);
      break;
  }
});
window.addEventListener("focus", () => {
  if (!modal.open) refresh();
});
setInterval(() => {
  if (
    !document.hidden &&
    !modal.open &&
    !document.querySelector("input:focus,select:focus") &&
    page === "overview"
  )
    refresh();
}, 15000);
refresh();
