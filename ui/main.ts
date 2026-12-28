import { createLiquidGlass, supported } from "./vendor/liquid-glass/index.js";

type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
interface Language { id: string; name: string; ext: string; project: boolean }
interface RunOutput { output: string; success: boolean; timed_out: boolean }

interface AppWindow {
  minimize(): Promise<void>; toggleMaximize(): Promise<void>; close(): Promise<void>;
  isMaximized(): Promise<boolean>; onResized(handler: () => void): Promise<unknown>;
}
interface Tauri { core: { invoke: Invoke }; window?: { getCurrentWindow(): AppWindow } }
const bridge = (window as unknown as { __TAURI__?: Tauri }).__TAURI__;
const invoke: Invoke = bridge?.core.invoke ?? (() => Promise.reject("Функция доступна только в приложении"));

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const doc = $("doc"), page = $("page"), code = $<HTMLTextAreaElement>("code");
const language = $<HTMLSelectElement>("language"), font = $<HTMLSelectElement>("font");
let languages: Language[] = [];
let mode: "text" | "code" = "text";
const paths: { text: string | null; code: string | null } = { text: null, code: null };

/* Логистическая кривая y = 1 / (1 + e^(-x)), x от -6 до 6, приведенная к отрезку 0..1. */
function logisticEasing(): string {
  const f = (x: number) => 1 / (1 + Math.exp(-x));
  const points = Array.from({ length: 25 }, (_, i) => (f(i / 2 - 6) - f(-6)) / (f(6) - f(-6)));
  return `linear(${points.map((p) => p.toFixed(4)).join(",")})`;
}
if (CSS.supports("animation-timing-function", "linear(0, 1)")) {
  document.documentElement.style.setProperty("--ease", logisticEasing());
}

let statusTimer = 0;
function notify(message: unknown) {
  const box = $("status");
  box.textContent = String(message);
  box.classList.add("show");
  clearTimeout(statusTimer);
  statusTimer = window.setTimeout(() => box.classList.remove("show"), 3500);
}
const on = (id: string, event: string, handler: (e: Event) => unknown) =>
  $(id).addEventListener(event, (e) => void Promise.resolve(handler(e)).catch(notify));

/* Очистка HTML из файлов и буфера обмена: остается только форматирование. */
const TAGS = new Set("B STRONG I EM U S STRIKE DEL BR DIV P SPAN FONT H1 H2 H3 UL OL LI PRE FIGURE".split(" "));
const DROP = new Set("SCRIPT STYLE IFRAME OBJECT TEMPLATE TITLE".split(" "));
const STYLES = ["font-weight", "font-family", "font-style", "text-decoration"];
function sanitize(html: string): DocumentFragment {
  const source = new DOMParser().parseFromString(html, "text/html").body;
  const copy = (from: Node, to: Node) => {
    for (const node of Array.from(from.childNodes)) {
      if (node.nodeType === Node.TEXT_NODE) to.appendChild(document.createTextNode(node.textContent ?? ""));
      if (!(node instanceof HTMLElement) || DROP.has(node.tagName)) continue;
      if (!TAGS.has(node.tagName)) { copy(node, to); continue; }
      const el = document.createElement(node.tagName);
      for (const name of STYLES) {
        const value = node.style.getPropertyValue(name);
        if (value) el.style.setProperty(name, value);
      }
      for (const name of ["face", "data-graph", "data-x", "data-y"]) {
        const value = node.getAttribute(name);
        if (value !== null) el.setAttribute(name, value);
      }
      to.appendChild(el);
      copy(node, el);
    }
  };
  const result = document.createDocumentFragment();
  copy(source, result);
  return result;
}
const toHtml = (fragment: DocumentFragment) => {
  const box = document.createElement("div");
  box.append(fragment);
  return box.innerHTML;
};

/* Жидкое стекло: преломление рисует библиотека на Chromium, на WebKit остаются стили. */
const lenses = new WeakMap<HTMLElement, { destroy(): void }>();
function addLens(el: HTMLElement, blur: number) {
  if (!supported()) return;
  el.classList.add("refract");
  lenses.set(el, createLiquidGlass(el, { bevel: 20, thickness: 36, slope: 1.4, blur, dispersion: 0.9, sat: 1.2, rim: 1.2, edge: 0 }));
}
function removeCard(card: Element) {
  lenses.get(card as HTMLElement)?.destroy();
  card.remove();
}
addLens($("dock"), 2.5);
document.querySelectorAll<HTMLElement>("dialog").forEach((dialog) => addLens(dialog, 6));

/* Графики: свободно перемещаемые карточки поверх страницы. */
async function addGraph(spec: string, x: number, y: number) {
  const svg = await invoke<string>("draw_plot", { spec });
  const card = document.createElement("figure");
  card.className = "graph glass";
  card.dataset.graph = spec;
  const place = (left: number, top: number) => {
    card.dataset.x = String(Math.max(0, left));
    card.dataset.y = String(Math.max(12, top));
    card.style.left = `${card.dataset.x}px`;
    card.style.top = `${card.dataset.y}px`;
  };
  place(x, y);
  const bar = document.createElement("header");
  const close = document.createElement("button");
  close.textContent = "Убрать";
  close.onclick = () => { removeCard(card); saveDraft(); };
  bar.append("График", close);
  card.append(bar);
  card.insertAdjacentHTML("beforeend", svg);
  bar.onpointerdown = (down) => {
    if (down.target === close) return;
    const startX = card.offsetLeft, startY = card.offsetTop;
    bar.setPointerCapture(down.pointerId);
    bar.onpointermove = (move) => place(startX + move.clientX - down.clientX, startY + move.clientY - down.clientY);
    bar.onpointerup = () => { bar.onpointermove = null; saveDraft(); };
  };
  page.append(card);
  addLens(card, 4);
}

function documentHtml(): string {
  const graphs = Array.from(page.querySelectorAll<HTMLElement>("figure.graph"), (card) => {
    const figure = document.createElement("figure");
    Object.assign(figure.dataset, card.dataset);
    return figure.outerHTML;
  });
  return doc.innerHTML + graphs.join("");
}

async function loadDocument(html: string) {
  const fragment = sanitize(html);
  const graphs = Array.from(fragment.querySelectorAll<HTMLElement>("figure"));
  graphs.forEach((g) => g.remove());
  page.querySelectorAll("figure.graph").forEach(removeCard);
  doc.replaceChildren(fragment);
  for (const g of graphs) {
    await addGraph(g.dataset.graph ?? "", Number(g.dataset.x) || 0, Number(g.dataset.y) || 0).catch(notify);
  }
}

/* Черновик переживает случайное закрытие окна. */
function saveDraft() {
  try {
    localStorage.setItem("draft", documentHtml());
    localStorage.setItem("draft-code", code.value);
  } catch { /* хранилище может быть недоступно */ }
}

/* Название файла в заголовке и сведения в нижней строке. */
function refreshLabels() {
  $("docName").textContent = paths[mode]?.split(/[\\/]/).pop() ?? "Без названия";
  if (mode === "text") {
    const words = (doc.textContent ?? "").match(/[\p{L}\p{N}]+/gu)?.length ?? 0;
    $("position").textContent = "";
    $("counter").textContent = `Слов: ${words}`;
  } else {
    const before = code.value.slice(0, code.selectionStart).split("\n");
    $("position").textContent = `Строка ${before.length}, столбец ${before[before.length - 1].length + 1}`;
    $("counter").textContent = `Символов: ${code.value.length}`;
  }
}

function setMode(next: "text" | "code") {
  mode = next;
  $("page").hidden = $("textTools").hidden = next !== "text";
  $("codeView").hidden = $("codeTools").hidden = next !== "code";
  $("modeText").classList.toggle("active", next === "text");
  $("modeCode").classList.toggle("active", next === "code");
  $("modes").classList.toggle("code", next === "code");
  refreshLabels();
}

function updateNumbers() {
  $("numbers").textContent = code.value.split("\n").map((_, i) => i + 1).join("\n");
}

async function loadLanguages() {
  languages = await invoke<Language[]>("list_languages");
  language.replaceChildren(...languages.map((l) => new Option(l.name, l.id)));
}
const currentLanguage = () => languages.find((l) => l.id === language.value);

/* Оборачивает выделенный фрагмент: для полужирного и своих шрифтов. */
function styleSelection(property: "fontWeight" | "fontFamily", value: string) {
  const selection = getSelection();
  if (!selection?.rangeCount || selection.isCollapsed || !doc.contains(selection.anchorNode)) {
    return notify("Выделите текст");
  }
  const range = selection.getRangeAt(0);
  const span = document.createElement("span");
  span.style[property] = value;
  span.append(range.extractContents());
  range.insertNode(span);
  selection.selectAllChildren(span);
  saveDraft();
}

document.querySelectorAll<HTMLButtonElement>("button[data-cmd]").forEach((button) => {
  button.onmousedown = (e) => e.preventDefault();
  button.onclick = () => { doc.focus(); document.execCommand(button.dataset.cmd ?? ""); saveDraft(); };
});
$("semibold").onmousedown = (e) => e.preventDefault();
on("semibold", "click", () => styleSelection("fontWeight", "600"));
on("font", "change", () => styleSelection("fontFamily", font.value));
on("fontFile", "change", async (e) => {
  const input = e.target as HTMLInputElement, file = input.files?.[0];
  if (!file) return;
  const name = file.name.replace(/\.[^.]+$/, "").replace(/[^\p{L}\p{N} -]/gu, "");
  document.fonts.add(await new FontFace(name, await file.arrayBuffer()).load());
  font.add(new Option(name, name));
  input.value = "";
  notify(`Шрифт добавлен: ${name}`);
});

doc.addEventListener("paste", (e) => {
  const html = e.clipboardData?.getData("text/html");
  if (!html) return;
  e.preventDefault();
  document.execCommand("insertHTML", false, toHtml(sanitize(html)));
});
doc.addEventListener("input", () => { saveDraft(); refreshLabels(); });
for (const event of ["input", "keyup", "click"]) code.addEventListener(event, refreshLabels);
code.addEventListener("input", () => { updateNumbers(); saveDraft(); });
code.addEventListener("scroll", () => { $("numbers").scrollTop = code.scrollTop; });
code.addEventListener("keydown", (e) => {
  if (e.key !== "Tab" || e.shiftKey) return;
  e.preventDefault();
  document.execCommand("insertText", false, "    ");
});

on("modeText", "click", () => setMode("text"));
on("modeCode", "click", () => setMode("code"));
on("language", "change", () => { $("projectDir").hidden = !currentLanguage()?.project; });

on("new", "click", async () => {
  if (!confirm("Очистить текущий документ?")) return;
  paths[mode] = null;
  if (mode === "text") await loadDocument(""); else { code.value = ""; updateNumbers(); }
  saveDraft();
  refreshLabels();
});
on("open", "click", async () => {
  const file = await invoke<{ path: string; content: string } | null>("open_file");
  if (!file) return;
  if (/\.html?$/i.test(file.path)) {
    setMode("text");
    await loadDocument(file.content);
  } else {
    setMode("code");
    code.value = file.content;
    updateNumbers();
    const ext = file.path.split(".").pop();
    const match = languages.find((l) => !l.project && l.ext === ext);
    if (match) language.value = match.id;
  }
  paths[mode] = file.path;
  saveDraft();
  refreshLabels();
});
on("save", "click", async () => {
  const name = mode === "text" ? "document.html" : `main.${currentLanguage()?.ext ?? "md"}`;
  const content = mode === "text" ? documentHtml() : code.value;
  const saved = await invoke<string | null>("save_file", { path: paths[mode], name, content });
  if (saved) { paths[mode] = saved; refreshLabels(); notify(`Сохранено: ${saved}`); }
});

on("run", "click", async () => {
  const output = $("output"), button = $<HTMLButtonElement>("run");
  button.disabled = true;
  output.textContent = "";
  $("runState").textContent = "Выполняется";
  try {
    const projectDir = currentLanguage()?.project ? $<HTMLInputElement>("projectDir").value : null;
    const r = await invoke<RunOutput>("run_code", { language: language.value, source: code.value, projectDir });
    const state = r.timed_out ? "Превышено время выполнения" : r.success ? "Готово" : "Ошибка";
    output.textContent = r.output;
    $("runState").textContent = state;
  } catch (e) {
    output.textContent = String(e);
    $("runState").textContent = "Ошибка";
  } finally {
    button.disabled = false;
  }
});
on("preview", "click", async () => {
  const box = $("markdown");
  if (box.hidden) box.innerHTML = await invoke<string>("render_markdown", { source: code.value });
  box.hidden = !box.hidden;
});
on("newLanguage", "click", () => $<HTMLDialogElement>("languageDialog").showModal());
on("languageDialog", "close", async () => {
  if ($<HTMLDialogElement>("languageDialog").returnValue !== "ok") return;
  const line = ["langId", "langName", "langExt", "langBuild", "langRun"].map((id) => $<HTMLInputElement>(id).value.trim()).join("|");
  await invoke("add_language", { line });
  await loadLanguages();
  notify("Язык добавлен");
});

on("graph", "click", () => $<HTMLDialogElement>("graphDialog").showModal());
on("graphDialog", "close", async () => {
  if ($<HTMLDialogElement>("graphDialog").returnValue !== "ok") return;
  await addGraph($<HTMLTextAreaElement>("spec").value, 24, page.scrollTop + 24);
  saveDraft();
});
on("image", "change", async (e) => {
  const input = e.target as HTMLInputElement, file = input.files?.[0];
  if (!file) return;
  const image = await createImageBitmap(file);
  input.value = "";
  const width = Math.min(image.width, 400);
  const height = Math.max(1, Math.round((image.height * width) / image.width));
  const canvas = Object.assign(document.createElement("canvas"), { width, height });
  const context = canvas.getContext("2d")!;
  context.fillStyle = "#fff";
  context.fillRect(0, 0, width, height);
  context.drawImage(image, 0, 0, width, height);
  const { data } = context.getImageData(0, 0, width, height);
  const gray = Array.from({ length: width * height }, (_, i) =>
    Math.round(0.299 * data[i * 4] + 0.587 * data[i * 4 + 1] + 0.114 * data[i * 4 + 2]));
  const art = document.createElement("pre");
  art.textContent = await invoke<string>("ascii_art", { gray, width, height, columns: 100 });
  doc.append(art);
  saveDraft();
});
on("tray", "change", (e) => invoke("set_tray", { enabled: (e.target as HTMLInputElement).checked }));

/* Тема: выбор пользователя или системная. */
type ThemeChoice = "system" | "light" | "dark";
const systemDark = matchMedia("(prefers-color-scheme: dark)");
let themeChoice: ThemeChoice = "system";
try {
  const saved = localStorage.getItem("theme");
  if (saved === "light" || saved === "dark") themeChoice = saved;
} catch { /* хранилище может быть недоступно */ }
function setTheme(choice: ThemeChoice) {
  themeChoice = choice;
  document.documentElement.dataset.theme = choice === "system" ? (systemDark.matches ? "dark" : "light") : choice;
  try { localStorage.setItem("theme", choice); } catch { /* выбор действует до закрытия */ }
}
setTheme(themeChoice);
systemDark.addEventListener("change", () => setTheme(themeChoice));
on("theme", "click", () => setTheme(document.documentElement.dataset.theme === "dark" ? "light" : "dark"));
const themeRadios = Array.from(document.querySelectorAll<HTMLInputElement>('input[name="themeChoice"]'));
themeRadios.forEach((radio) => { radio.onchange = () => setTheme(radio.value as ThemeChoice); });
on("settings", "click", () => {
  themeRadios.forEach((radio) => { radio.checked = radio.value === themeChoice; });
  $<HTMLDialogElement>("settingsDialog").showModal();
});

/* Собственная рамка окна. */
const appWindow = bridge?.window?.getCurrentWindow();
$("windowControls").hidden = !appWindow;
if (appWindow) {
  on("minimize", "click", () => appWindow.minimize());
  on("maximize", "click", () => appWindow.toggleMaximize());
  on("close", "click", () => appWindow.close());
  const sync = async () => { $("shell").classList.toggle("maximized", await appWindow.isMaximized()); };
  void appWindow.onResized(() => void sync().catch(notify)).catch(notify);
}

/* Блик на стекле следует за курсором. */
document.addEventListener("pointermove", (e) => {
  const glass = (e.target as Element).closest?.<HTMLElement>(".glass");
  if (!glass) return;
  const box = glass.getBoundingClientRect();
  glass.style.setProperty("--mx", `${e.clientX - box.left}px`);
  glass.style.setProperty("--my", `${e.clientY - box.top}px`);
});

/* Горячие клавиши по физическим кнопкам, чтобы работали в любой раскладке. */
const SHORTCUTS: Record<string, string> = {
  KeyN: "new", KeyO: "open", KeyS: "save", Enter: "run", Digit1: "modeText", Digit2: "modeCode",
};
document.addEventListener("keydown", (e) => {
  const ctrl = e.ctrlKey || e.metaKey;
  if (e.code === "F5" || (ctrl && (e.code === "KeyR" || e.code === "KeyP"))) return e.preventDefault();
  if (!ctrl || e.altKey || document.querySelector("dialog[open]")) return;
  if (e.shiftKey && e.code === "KeyL") { e.preventDefault(); $("theme").click(); return; }
  if (e.shiftKey && e.code === "KeyS") paths[mode] = null;
  const id = SHORTCUTS[e.code];
  if (!id || (id === "run" && mode !== "code")) return;
  e.preventDefault();
  $(id).click();
});
/* Меню браузера не нужно, кроме полей ввода, где есть вырезание и вставка. */
document.addEventListener("contextmenu", (e) => {
  if (!(e.target as Element).closest?.("#doc, textarea, input, #output, #markdown")) e.preventDefault();
});

async function start() {
  try {
    code.value = localStorage.getItem("draft-code") ?? "";
    updateNumbers();
    await loadDocument(localStorage.getItem("draft") ?? "");
  } catch { /* черновика нет */ }
  if (!bridge) return;
  await loadLanguages();
  $<HTMLInputElement>("tray").checked = await invoke<boolean>("get_tray");
}
start().catch(notify).finally(refreshLabels);
