import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { icon, folderPic } from "./icons";
import { version } from "../package.json";

type Rule = {
  name: string;
  extensions: string[];
  dest: string;
  enabled: boolean;
};
type Item = {
  name: string;
  renamed?: string | null;
  dest: string;
  error: string | null;
};
type Entry = Item & { time: number; automatic: boolean };
type Folder = {
  version: number;
  path: string;
  rules: Rule[];
  enabled: boolean;
  history: Entry[];
  error: string | null;
};
type Preview = { id: number; items: Item[]; unmatched: number };
type Change =
  | { kind: "rules"; rules: Rule[] }
  | { kind: "complete"; names: string[] }
  | { kind: "listen"; enabled: boolean }
  | { kind: "remove" };

const nav = document.querySelector("nav")!;
const main = document.querySelector("main")!;
const heading = document.querySelector("header")!;
heading.innerHTML = `${folderPic}<div><h1></h1><div class="path"></div></div>
  <button class="primary" data-act="preview">${icon("eye")}预览整理</button>`;
const folderName = heading.querySelector("h1")!;
const folderPath = heading.querySelector<HTMLElement>(".path")!;
const modal = document.querySelector("dialog")!;
const notice = document.querySelector<HTMLElement>("#notice")!;
const esc = (s: string) =>
  s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
const clean = (p: string) =>
  p.replace(/^\\\\\?\\UNC\\/, "\\\\").replace(/^\\\\\?\\/, "");
const label = (f: Folder) =>
  clean(f.path).split(/[\\/]/).filter(Boolean).at(-1) || clean(f.path);
const folderIcon = (name: string) =>
  /^(downloads|下载)$/i.test(name)
    ? "download"
    : /^(desktop|桌面)$/i.test(name)
      ? "desktop"
      : "folder";
const watching = (f: Folder) => f.enabled && !f.error;
const categories = [
  ["image", "#14836d", "png jpg jpeg webp gif svg heic bmp"],
  ["box", "#c47215", "zip rar 7z tar gz"],
  ["video", "#8050d0", "mp4 mov mkv webm avi"],
  ["audio", "#d14878", "mp3 wav flac aac m4a"],
  ["file", "#3169dc", ""],
  ["download", "#5371c5", "exe msi msix apk dmg pkg deb rpm appx msu appimage"],
  [
    "code",
    "#0b8198",
    "py js ts java c h cpp hpp cs rs go rb php swift kt sh ps1 html css jsx tsx vue sql",
  ],
] as const;
let folders: Folder[] = [];
type Library = {
  folders: Folder[];
  browser?: string;
  catalog: { version: number };
  checked: number | null;
  paused: boolean;
  sync_error?: string;
};
let cloud: Library;
let checking = false;
let checkResult = "";
type Release = { version: string; notes: string | null };
let release: Release | null = null;
let checkingVersion = false;
let autostart: boolean | undefined;
let selected = localStorage.getItem("selected") || "";
let logs = false;
let busy = false;
let revision = 0;
let timer: number | undefined;
let dark =
  (localStorage.getItem("theme") ??
    (matchMedia("(prefers-color-scheme:dark)").matches ? "dark" : "light")) ===
  "dark";

function theme() {
  document.body.classList.toggle("dark", dark);
  const mode = dark ? "dark" : "light";
  localStorage.setItem("theme", mode);
  void getCurrentWindow()
    .setTheme(mode)
    .catch(() => {});
}
function toast(message: string) {
  clearTimeout(timer);
  notice.textContent = message;
  timer = window.setTimeout(() => (notice.textContent = ""), 4800);
}
function report(error: unknown) {
  const target = modal.querySelector<HTMLElement>("[role=alert]");
  if (modal.open && target) target.textContent = String(error);
  else toast(String(error));
}
async function run(action: () => Promise<void>) {
  if (busy) return;
  busy = true;
  const submit = modal.querySelector<HTMLButtonElement>("[type=submit]");
  if (submit) submit.disabled = true;
  const progress = window.setTimeout(
    () => (document.body.style.cursor = "progress"),
    240,
  );
  try {
    await action();
  } catch (error) {
    report(error);
  } finally {
    busy = false;
    if (submit) submit.disabled = false;
    clearTimeout(progress);
    document.body.style.cursor = "";
  }
}

const toggle = (act: string, on: boolean, text: string) =>
  `<button type="button" class="switch" data-act="${act}" role="switch" aria-label="${esc(text)}" aria-checked="${on}"><span class="track"></span></button>`;

function renderNav() {
  const offset = nav.querySelector(".folders")?.scrollTop ?? 0;
  nav.innerHTML = `<small>文件夹</small><div class="folders">${folders
    .map((f, i) => {
      const state = f.error ? "监听异常" : watching(f) ? "监听中" : "已暂停";
      return `<button data-act="dir:${i}" class="${selected === f.path ? "active" : ""}" aria-pressed="${selected === f.path}" title="${esc(clean(f.path))} · ${state}" aria-label="${esc(label(f))}，${state}">
 ${icon(folderIcon(label(f)), 18)}<span class="navname">${esc(label(f))}</span>
 ${f.error ? '<b class="push error">!</b>' : `<i class="push ${watching(f) ? "dot" : "pause"}"></i>`}</button>`;
    })
    .join("")}</div>
 <button class="add" data-act="add">${icon("plus", 18)}添加文件夹</button>
 <div class="summary flex">${icon("radio")}正在监听 ${folders.filter(watching).length} 个文件夹</div>
 ${navigator.userAgent.includes("Windows") ? `<button class="add" data-act="browser">${icon("download")}浏览器下载</button>` : ""}
 <div class="startup flex" title="登录后在托盘中启动，自动恢复监听"><span>开机自启</span>
 ${autostart === undefined ? '<button data-act="check-startup">重试</button>' : toggle("startup", autostart, "开机自启")}</div>
 <button class="add" data-act="theme">${icon(dark ? "sun" : "moon")}${dark ? "切换浅色" : "切换深色"}</button>
 <button class="version" data-act="version">v${version}<span class="push">${release ? "有新版本" : "检查更新"}</span></button>`;
  if (offset) nav.querySelector(".folders")!.scrollTop = offset;
}
function renderChips(r: Rule, i: number, expanded = false) {
  const limit = 4;
  const tags = (expanded ? r.extensions : r.extensions.slice(0, limit))
    .map((x) => `<code>.${esc(x)}</code>`)
    .join("");
  if (r.extensions.length <= limit) return tags;
  return (
    tags +
    `<button class="more" data-act="more:${i}" aria-expanded="${expanded}" aria-label="${expanded ? "收起" : "展开"}${esc(r.name)}后缀">${expanded ? "收起" : "+" + (r.extensions.length - limit)}</button>`
  );
}
function renderRule(r: Rule, i: number) {
  const [key, color] =
    categories.find((c) => c[2].split(" ").includes(r.extensions[0])) ??
    categories[4];
  return `<div class="row"><div class="type"><span class="symbol" style="--c:${color}">${icon(key, 18)}</span>${esc(r.name)}</div>
 <div class="chips">${renderChips(r, i)}</div>${icon("right", 16)}
 <div class="dest">${icon("folder", 18)}${esc(r.dest)}</div>
 ${toggle("rule:" + i, r.enabled, "启用" + r.name + "规则")}
 <button class="edit" data-act="edit:${i}" aria-label="编辑${esc(r.name)}规则" title="编辑规则">${icon("edit", 16)}</button></div>`;
}
function fileRow(r: Item) {
  return `<div class="log"><div>${esc(r.name)}</div>${icon("right", 15)}<div class="dest">${icon("folder")}${esc(r.dest)}</div>${r.renamed ? `<small class="rename">重命名为 ${esc(r.renamed)}</small>` : ""}${r.error ? `<small class="error">跳过 · ${esc(r.error)}</small>` : ""}</div>`;
}

const timestamp = new Intl.DateTimeFormat("zh-CN", {
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hour12: false,
});

function historyRow(entry: Entry, index: number) {
  const time = timestamp.format(entry.time * 1000);
  const filename = entry.renamed ?? entry.name;
  const tooltip = entry.renamed ? `${entry.name} → ${entry.renamed}` : filename;
  const chars = Array.from(filename);
  const tail = chars.length > 16 ? chars.splice(-12).join("") : "";
  return `<button type="button" class="history-row" data-act="detail:${index}">
    <span class="filename" title="${esc(tooltip)}"><span>${esc(chars.join(""))}</span><span>${esc(tail)}</span></span>
    <span class="dest" title="${esc(entry.dest)}">${icon("folder", 15)}<span>${esc(entry.dest)}</span></span>
    <span>${entry.automatic ? "自动" : "手动"}</span>
    <span class="${entry.error ? "error" : "success"}" title="${esc(entry.error ?? "已移动")}">${entry.error ? "未移动" : "已移动"}</span>
    <time title="${time}">${time}</time>
  </button>`;
}

function historyList(entries: Entry[]) {
  if (!entries.length)
    return '<p class="no-record">这个文件夹还没有整理记录。</p>';
  return `<div class="table history" aria-label="整理记录">
    <div class="history-row labels"><span>文件名</span><span>目标文件夹</span><span>方式</span><span>结果</span><span>整理时间</span></div>
    ${entries.map(historyRow).join("")}
  </div>`;
}

function showEntry(entry: Entry) {
  show(
    "整理详情",
    `<p>${entry.renamed ? "原文件名" : "文件名"}</p><strong>${esc(entry.name)}</strong>
    ${entry.renamed ? `<p>移动后文件名</p><strong>${esc(entry.renamed)}</strong>` : ""}
    <p>目标文件夹</p><strong>${esc(entry.dest)}</strong>
    <p>${timestamp.format(entry.time * 1000)} · ${entry.automatic ? "自动" : "手动"} · ${entry.error ? "未移动" : "已移动"}</p>
    ${entry.error ? `<p class="error">${esc(entry.error)}</p>` : ""}`,
    "关闭",
  );
}

function render() {
  const focused =
    document.activeElement instanceof HTMLButtonElement
      ? document.activeElement.dataset.act
      : null;
  const f = folders.find((f) => f.path === selected) ?? folders[0];
  const previousList = main.querySelector(".table");
  const offset =
    previousList &&
    folderPath.title === (f && clean(f.path)) &&
    previousList.classList.contains("history") === logs
      ? previousList.scrollTop
      : 0;
  selected = f?.path ?? "";
  localStorage.setItem("selected", selected);
  renderNav();
  heading.hidden = !f;
  if (!f) {
    main.innerHTML = `<div class="empty">${folderPic}<h1>添加第一个文件夹</h1>
  <p>选择下载、桌面或其他目录，按文件后缀整理到子文件夹。<br>添加后可先预览文件去向，再决定是否开启自动整理。</p>
  <div class="flex"><button class="primary" data-act="add">${icon("plus")}添加文件夹</button>
  <button class="outline" data-act="presets">${icon("cloud")}云端规则</button></div></div>`;
    return;
  }
  if (folderPath.title !== clean(f.path)) {
    folderName.textContent = folderName.title = label(f);
    folderPath.textContent = folderPath.title = clean(f.path);
  }
  main.innerHTML = `<div class="auto flex">${icon("radio", 22)}<div><strong>自动整理</strong>
 <small class="${f.error ? "error" : ""}">${f.error ? "监听中断，重新打开开关可重试。" + esc(f.error) : f.enabled ? "正在监听。关闭窗口后，FileDirect 会在托盘中继续整理新文件。" : "未开启监听，可先预览已有文件的整理结果。"}</small></div>
 ${f.error ? '<button class="outline push" data-act="pause">停用</button>' : ""}
 <div class="${f.error ? "" : "push"}">${toggle("listen", !!watching(f), "自动整理")}</div></div>
 <div class="tools flex"><button data-act="rules" aria-pressed="${!logs}">整理规则</button><button data-act="logs" aria-pressed="${logs}">整理记录</button>
 ${logs ? '<small class="push">最近 200 条</small>' : `<div class="flex push"><button class="outline" data-act="presets">${icon("cloud", 16)}云端规则</button><button class="outline" data-act="new">${icon("plus", 16)}添加规则</button></div>`}</div>
 ${
   logs
     ? historyList(f.history)
     : f.rules.length
       ? `<div class="table" aria-label="整理规则"><div class="row labels"><span>文件类型</span><span>文件后缀</span><span></span><span>移至子文件夹</span><span style="text-align:center">启用</span></div>${f.rules.map(renderRule).join("")}</div>`
       : '<p class="no-record">添加规则后，即可按后缀匹配文件。</p>'
 }
 <div class="hint">${logs ? "点击记录查看完整文件名与整理详情。" : "按顺序匹配首条启用的规则。同名文件自动加 -1、-2 等编号。"}<button class="push" data-act="remove">移除此文件夹</button></div>`;
  const list = main.querySelector(".table");
  if (list && offset) list.scrollTop = offset;
  if (focused && !modal.open)
    document
      .querySelector<HTMLElement>(`[data-act="${focused}"]`)
      ?.focus({ preventScroll: true });
}

async function refresh() {
  const id = ++revision;
  const state = await invoke<Library>("library");
  if (id !== revision) return;
  const previous = cloud?.catalog.version;
  cloud = state;
  folders = state.folders.map((f) => ({
    ...f,
    version: state.catalog.version,
  }));
  render();
  if (modal.open && modal.querySelector(".cloud-status")) {
    const current = folders.find((f) => f.path === selected);
    if (current && previous !== cloud.catalog.version) await presets(current);
    else renderCloud();
  }
}
async function update(f: Folder, change: Change) {
  await invoke("update_folder", {
    path: f.path,
    change: { ...change, version: f.version },
  });
  await refresh();
}

function show(
  title: string,
  body: string,
  submit: string,
  save?: (v: FormData) => Promise<void>,
  extra = "",
) {
  modal.classList.toggle("wide", title === "整理预览" || title === "云端规则");
  modal.innerHTML = `<form><div class="flex"><h2 id="dialog-title">${title}</h2>
 <button class="edit push" type="button" data-act="close" aria-label="关闭">${icon("close", 20)}</button></div>
 ${body}<p class="error" role="alert"></p>
 <div class="actions flex">${extra}${save ? '<button type="button" data-act="close">取消</button>' : ""}
 <button type="submit" class="primary">${submit}</button></div></form>`;
  const form = modal.querySelector("form")!;
  form.onsubmit = (e) => {
    e.preventDefault();
    void run(async () => {
      if (save) await save(new FormData(form));
      modal.close();
    });
  };
  if (!modal.open) modal.showModal();
  modal.querySelector("input")?.focus();
}

function versionDialog(message = "") {
  const next = release;
  show(
    "软件更新",
    `<p>当前版本 v${version} · Windows x64</p>
      ${next ? `<h3>可更新至 v${esc(next.version)}</h3>
        <p class="release-notes">${esc(next.notes ?? "")}</p>
        <p>下载并验证签名后将重启 FileDirect，期间会短暂停止监听。</p>` : ""}
      <p role="status" class="update-status">${esc(message)}</p>`,
    next ? "更新并重启" : "关闭",
    next ? async () => {
      const status = modal.querySelector<HTMLElement>(".update-status")!;
      status.textContent = "正在下载更新…";
      const off = await listen<number>("update-progress", ({ payload }) => {
        status.textContent = payload < 100 ? `正在下载更新 · ${payload}%` : "正在校验签名…";
      });
      try {
        await invoke("install_version", { version: next.version });
      } catch (e) {
        status.textContent = "";
        throw new Error("更新未完成，请重新检查版本。" + String(e));
      } finally {
        off();
      }
    } : undefined,
    checkingVersion ? "" : '<button type="button" class="outline" data-act="retry-version">重新检查</button>',
  );
}

async function checkVersion(manual: boolean) {
  if (checkingVersion) {
    if (manual) versionDialog("正在检查 GitHub Releases…");
    return;
  }
  checkingVersion = true;
  release = null;
  if (manual) versionDialog("正在检查 GitHub Releases…");
  let result = "";
  try {
    release = await invoke<Release | null>("check_version");
    result = release ? "" : "已是最新版本。";
  } catch {
    result = "无法连接更新服务，请稍后重试。";
  } finally {
    checkingVersion = false;
    const label = nav.querySelector('[data-act="version"] span');
    if (label) label.textContent = release ? "有新版本" : "检查更新";
    if (modal.open && modal.querySelector(".update-status")) versionDialog(result);
  }
}

async function browserSettings() {
  const extension = await invoke<string>("browser_info");
  const configured = cloud.browser;
  const available = folders.filter((f) => f.enabled);
  const preferred = configured ?? available.find((f) => /^(downloads?|下载)$/i.test(label(f)))?.path ?? selected;
  const options = available.map((f) =>
    `<option value="${esc(f.path)}" ${f.path === preferred ? "selected" : ""}>${esc(clean(f.path))}</option>`
  ).join("");
  show(
    "浏览器下载",
    `<p>让 Edge 和 Chrome 直接把新文件保存到分类目录，方便从下载记录打开。</p>
     ${configured ? `<section class="browser-setup">
       <strong>已配置 · ${esc(clean(configured))}</strong>
       <p>${available.some(f => f.path === configured) ? "首次使用时，在浏览器的扩展管理页打开「开发人员模式」，选择「加载解压缩的扩展」，粘贴下方路径。" : "当前已暂停，请先开启此文件夹的自动整理。"}</p>
       <div class="flex"><code>${esc(extension)}</code><button type="button" class="outline" data-act="copy-extension">复制路径</button></div>
       <p>打开 edge://extensions 或 chrome://extensions。加载后点击扩展图标，显示 OK 即连接成功。</p>
     </section>` : ""}
     ${options ? `<label>浏览器默认下载目录<select id="download-root">${options}</select></label>
       <p>请与浏览器设置保持一致。仅列出开启自动整理的文件夹。设置后会为当前用户注册内置扩展的本地连接。</p>`
       : "<p>请先添加浏览器默认下载目录，并开启自动整理。</p>"}`,
    "完成",
    undefined,
    `${configured ? '<button type="button" class="danger" data-act="disconnect">停用</button>' : ""}
     ${options ? `<button type="button" class="outline" data-act="connect">${configured ? "重新配置" : "准备扩展"}</button>` : ""}`,
  );
}

function renderCloud() {
  const panel = modal.querySelector<HTMLElement>(".cloud-status");
  if (!panel) return;
  const last = cloud.checked
    ? "上次检查 " + timestamp.format(cloud.checked * 1000)
    : "尚未成功检查";
  panel.innerHTML = `<div class="flex"><div><strong>GitHub · v${cloud.catalog.version}${!cloud.sync_error && checkResult ? " · " + checkResult : ""}</strong>
    <small>${last}</small></div>
    <button class="outline push" type="button" data-act="sync" ${checking ? "disabled" : ""}>${checking ? "检查中…" : "立即检查"}</button></div>
    <div class="flex"><div>自动更新<small>启动时和每 24 小时检查，适用于所有文件夹。</small></div>
    <div class="push">${toggle("cloud-auto", !cloud.paused, "自动更新云端规则")}</div></div>
    ${cloud.sync_error && !checking ? `<small class="error">${esc(cloud.sync_error)} 继续使用当前规则。</small>` : ""}`;
}

async function checkCloud() {
  if (checking) return;
  checking = true;
  checkResult = "";
  renderCloud();
  try {
    const changed = await invoke<boolean>("check_rules");
    await refresh();
    checkResult = changed ? "已更新" : "已是最新";
    if (!modal.open || !modal.querySelector(".cloud-status"))
      toast(`云端规则 v${cloud.catalog.version} ${checkResult}`);
  } catch (error) {
    if (!modal.open || !modal.querySelector(".cloud-status"))
      toast(String(error));
  } finally {
    checking = false;
    renderCloud();
  }
}

async function presets(f?: Folder) {
  const status = '<div class="cloud-status" aria-live="polite"></div>';
  if (!f) {
    show(
      "云端规则",
      status + "<p>新添加的文件夹会使用当前版本的规则。</p>",
      "完成",
    );
    renderCloud();
    return;
  }
  const wasOpen = modal.open;
  const available = await invoke<Rule[]>("available_presets", { path: f.path });
  if (wasOpen && (!modal.open || !modal.querySelector(".cloud-status"))) return;
  if (f.version !== cloud.catalog.version) {
    await presets(folders.find((folder) => folder.path === f.path));
    return;
  }
  if (!available.length) {
    show(
      "云端规则",
      status +
        "<p>当前文件夹已包含全部规则。更新会保留自定义目录和停用状态。</p>",
      "完成",
    );
    renderCloud();
    return;
  }
  const rows = available
    .map((rule) => {
      const current = f.rules.find((x) => x.name === rule.name);
      const count = rule.extensions.length;
      const summary = count
        ? `${current ? "补充" : "新增"} ${count} 个后缀`
        : "更新目标文件夹";
      const destination =
        current && current.dest !== rule.dest
          ? `${current.dest} → ${rule.dest}`
          : rule.dest;
      return `<label class="preset"><input type="checkbox" name="preset" value="${esc(rule.name)}" checked>
   <span><strong>${esc(rule.name)}</strong> · ${summary}
   ${count ? `<small>${rule.extensions.map((x) => "." + esc(x)).join("　")}</small>` : ""}</span>
   <small>${rule.enabled ? "" : "已停用 · "}${esc(destination)}</small></label>`;
    })
    .join("");
  show(
    "云端规则",
    `${status}<p>当前文件夹可手动补充以下规则。已整理的文件留在原处。</p>
 <label class="select-all"><input type="checkbox" checked>全选</label>
 <div class="dialog-list">${rows}</div>`,
    "应用所选",
    async (data) => {
      const names = data.getAll("preset").map(String);
      if (!names.length) throw new Error("请选择需要更新的规则。");
      await update(f, { kind: "complete", names });
      toast(`已更新 ${names.length} 类规则`);
    },
  );
  renderCloud();
  const all = modal.querySelector<HTMLInputElement>(".select-all input")!;
  const boxes = [...modal.querySelectorAll<HTMLInputElement>(".preset input")];
  all.onchange = () => boxes.forEach((x) => (x.checked = all.checked));
  for (const box of boxes)
    box.onchange = () => {
      all.checked = boxes.every((x) => x.checked);
      all.indeterminate = !all.checked && boxes.some((x) => x.checked);
    };
}

async function chooseDestination(folder: Folder, input: HTMLInputElement) {
  const picker = document.createElement("dialog");
  picker.className = "folder-picker";
  picker.setAttribute("aria-labelledby", "picker-title");
  picker.innerHTML = `<div class="flex"><h2 id="picker-title">选择已有子文件夹</h2>
    <button class="edit push" type="button" aria-label="关闭选择器">${icon("close", 20)}</button></div>
    <p class="path" title="${esc(clean(folder.path))}">${esc(clean(folder.path))}</p>
    <input type="search" aria-label="搜索子文件夹" placeholder="搜索子文件夹" autocomplete="off" autofocus>
    <div class="dialog-list"></div><p role="status">正在读取子文件夹…</p>`;
  const search = picker.querySelector("input")!;
  const list = picker.querySelector<HTMLElement>(".dialog-list")!;
  const status = picker.querySelector<HTMLElement>('[role="status"]')!;
  picker.querySelector("button")!.onclick = () => picker.close();
  picker.onclose = () => picker.remove();
  document.body.append(picker);
  picker.showModal();
  try {
    const names = await invoke<string[]>("list_subfolders", {
      path: folder.path,
    });
    if (!picker.open) return;
    const collator = new Intl.Collator("zh-CN", { numeric: true });
    names.sort(collator.compare);
    const filter = () => {
      const query = search.value.trim().toLowerCase();
      const matches = names.filter((name) =>
        name.toLowerCase().includes(query),
      );
      list.innerHTML = matches
        .map(
          (name) =>
            `<button type="button" class="dest" aria-current="${name === input.value}" value="${esc(name)}">${icon("folder")}<span>${esc(name)}</span></button>`,
        )
        .join("");
      list.scrollTop = 0;
      status.textContent = !names.length
        ? "暂无可选子文件夹，返回后可直接输入新名称。"
        : !matches.length
          ? "没有匹配的子文件夹。"
          : "";
    };
    list.onclick = (event) => {
      const button =
        event.target instanceof Element ? event.target.closest("button") : null;
      if (!button) return;
      input.value = button.value;
      picker.close();
      input.focus();
    };
    search.oninput = filter;
    search.onkeydown = (event) => {
      if (event.isComposing) return;
      const first = list.querySelector("button");
      if (event.key === "Enter") first?.click();
      if (event.key === "ArrowDown") {
        event.preventDefault();
        first?.focus();
      }
    };
    filter();
  } catch (error) {
    status.className = "error";
    status.textContent = `无法读取子文件夹：${error}`;
  }
}

function editRule(f: Folder, i: number) {
  const current = f.rules[i];
  const count = f.rules.length + (current ? 0 : 1);
  const field = (
    name: string,
    title: string,
    value: string,
    example: string,
    max: number,
  ) =>
    `<label>${title}<input name="${name}" required maxlength="${max}" value="${esc(value)}" placeholder="${example}"></label>`;
  const body =
    field("name", "文件类型", current?.name ?? "", "例如，图片", 40) +
    field(
      "ext",
      "文件后缀，用空格或逗号分隔",
      current?.extensions.join(" ") ?? "",
      "jpg png webp",
      1024,
    ) +
    `<label for="rule-dest">目标子文件夹</label>
    <div class="destination-field flex">
      <input id="rule-dest" name="dest" required maxlength="255" value="${esc(current?.dest ?? "")}" placeholder="输入新文件夹名称">
      <button type="button" class="outline" aria-haspopup="dialog">${icon("folder", 16)}选择已有</button>
    </div>` +
    `<label class="priority">匹配顺序<input name="order" type="number" min="1" max="${count}" value="${i + 1}" required><small>数字越小，越先匹配</small></label>`;
  show(
    current ? "编辑规则" : "添加规则",
    body,
    "保存规则",
    async (v) => {
      const rules = f.rules.slice();
      if (current) rules.splice(i, 1);
      rules.splice(Number(v.get("order")) - 1, 0, {
        name: String(v.get("name")).trim(),
        extensions: String(v.get("ext"))
          .split(/[,，、\s]+/)
          .filter(Boolean),
        dest: String(v.get("dest")).trim(),
        enabled: current?.enabled ?? true,
      });
      await update(f, { kind: "rules", rules });
    },
    current
      ? `<button type="button" class="danger" data-act="delete:${i}">删除规则</button>`
      : "",
  );
  const destination = modal.querySelector<HTMLInputElement>("#rule-dest")!;
  modal.querySelector<HTMLButtonElement>(".destination-field button")!.onclick =
    () => void chooseDestination(f, destination);
}

async function preview(f: Folder) {
  const plan = await invoke<Preview>("preview", { path: f.path });
  const count = plan.items.filter((x) => !x.error).length;
  const list = plan.items.length ? '<div class="dialog-list"></div>' : "";
  show(
    "整理预览",
    `<p>${esc(label(f))} · 可移动 ${count} 个，跳过 ${plan.items.length - count} 个，未匹配 ${plan.unmatched} 个。</p>
 ${list}<p>仅处理当前目录的文件。同名时自动编号，保留已有文件。若预览后名称被占用，编号会随之调整。</p>`,
    count ? `确认移动 ${count} 个文件` : "关闭",
    count
      ? async () => {
          const result = await invoke<{
            moved: number;
            skipped: number;
            warning: string | null;
          }>("organize", { id: plan.id });
          logs = true;
          await refresh();
          toast(
            `已移动 ${result.moved} 个，跳过 ${result.skipped} 个。${result.warning ? "记录保存失败：" + result.warning : ""}`,
          );
        }
      : undefined,
  );
  const container = modal.querySelector<HTMLElement>(".dialog-list");
  if (container) {
    let shown = 0;
    const more = () => {
      container.insertAdjacentHTML(
        "beforeend",
        plan.items
          .slice(shown, shown + 100)
          .map(fileRow)
          .join(""),
      );
      shown += 100;
    };
    more();
    container.onscroll = () => {
      if (
        shown < plan.items.length &&
        container.scrollHeight - container.scrollTop - container.clientHeight <
          200
      )
        more();
    };
  }
}

async function handle(action: string) {
  const [a, index] = action.split(":");
  const i = Number(index);
  if (a === "check-startup") {
    await readStartup();
    return;
  }
  if (a === "startup") {
    const enabled = await invoke<boolean>("set_autostart", {
      enabled: !autostart,
    });
    displayStartup(enabled);
    toast(
      enabled ? "已开启开机自启，登录后将在托盘中运行。" : "已关闭开机自启。",
    );
    return;
  }
  if (a === "close") {
    modal.close();
    return;
  }
  if (a === "theme") {
    dark = !dark;
    theme();
    render();
    return;
  }
  if (a === "add") {
    const path = await invoke<string | null>("pick_folder");
    if (path) {
      selected = path;
      logs = false;
      await refresh();
      nav.querySelector(".active")?.scrollIntoView({ block: "nearest" });
    }
    return;
  }
  if (a === "dir") {
    selected = folders[i].path;
    logs = false;
    render();
    const list = main.querySelector(".table");
    if (list) list.scrollTop = 0;
    return;
  }
  const f = folders.find((folder) => folder.path === selected);
  switch (a) {
    case "version":
      if (release) versionDialog();
      else void checkVersion(true);
      return;
    case "retry-version":
      void checkVersion(true);
      return;
    case "browser":
      return browserSettings();
    case "connect":
    case "disconnect": {
      const path = a === "connect"
        ? modal.querySelector<HTMLSelectElement>("#download-root")!.value
        : null;
      await invoke("configure_browser", { path });
      await refresh();
      await browserSettings();
      if (!path) toast("已停用本地连接，可在浏览器中移除扩展。");
      return;
    }
    case "copy-extension": {
      const code = modal.querySelector<HTMLElement>(".browser-setup code")!;
      await navigator.clipboard.writeText(code.textContent ?? "");
      modal.querySelector('[data-act="copy-extension"]')!.textContent = "已复制";
      return;
    }
    case "sync":
      void checkCloud();
      return;
    case "cloud-auto":
      await invoke("set_auto_update", { enabled: cloud.paused });
      await refresh();
      modal
        .querySelector<HTMLButtonElement>('[data-act="cloud-auto"]')
        ?.focus();
      return;
    case "presets":
      checkResult = "";
      await presets(f);
      return;
  }
  if (!f) return;
  switch (a) {
    case "detail":
      showEntry(f.history[i]);
      break;
    case "more": {
      const button = main.querySelector<HTMLButtonElement>(
        `[data-act="more:${i}"]`,
      )!;
      const chips = button.parentElement!;
      chips.innerHTML = renderChips(
        f.rules[i],
        i,
        button.getAttribute("aria-expanded") !== "true",
      );
      chips.querySelector("button")?.focus({ preventScroll: true });
      break;
    }
    case "rules":
    case "logs":
      logs = a === "logs";
      render();
      break;
    case "listen":
    case "pause":
      await update(f, {
        kind: "listen",
        enabled: a === "listen" && !watching(f),
      });
      break;
    case "rule": {
      const rules = f.rules.map((r, j) =>
        j === i ? { ...r, enabled: !r.enabled } : r,
      );
      await update(f, { kind: "rules", rules });
      break;
    }
    case "edit":
    case "new":
      editRule(f, a === "new" ? f.rules.length : i);
      break;
    case "delete":
      show(
        "删除规则",
        `<p>删除「${esc(f.rules[i].name)}」规则？已整理的文件将保留在原处。</p>`,
        "删除规则",
        () =>
          update(f, {
            kind: "rules",
            rules: f.rules.filter((_, j) => j !== i),
          }),
      );
      break;
    case "remove":
      show(
        "移除文件夹",
        `<p>停止监听「${esc(clean(f.path))}」并移除该目录的规则和记录？磁盘上的文件不会被删除。</p>`,
        "确认移除",
        async () => {
          logs = false;
          await update(f, { kind: "remove" });
        },
      );
      break;
    case "preview":
      await preview(f);
      break;
  }
}
document.addEventListener("click", (event) => {
  const act =
    event.target instanceof Element
      ? event.target.closest<HTMLButtonElement>("button")?.dataset.act
      : null;
  if (act) void run(() => handle(act));
});
modal.oncancel = (e) => {
  if (busy) e.preventDefault();
};
modal.onclose = () => modal.replaceChildren();
function displayStartup(value: boolean) {
  autostart = value;
  const control = nav.querySelector('[data-act="startup"]');
  if (control) control.setAttribute("aria-checked", String(value));
  else renderNav();
}
async function readStartup() {
  displayStartup(await invoke<boolean>("autostart"));
}
theme();
if (!import.meta.env.DEV) {
  window.setTimeout(() => { if (!modal.open && !release) void checkVersion(false); }, 8000);
  window.setInterval(() => { if (!modal.open) void checkVersion(false); }, 86400000);
}
void listen<boolean>("autostart-changed", (event) =>
  displayStartup(event.payload),
).catch(report);
void listen<string>("autostart-error", (event) => report(event.payload)).catch(
  report,
);
void readStartup().catch(report);
void listen("library-changed", () => {
  void refresh().catch(report);
}).catch(report);
void refresh().catch((error) => {
  main.innerHTML =
    '<div class="empty"><h2>无法读取文件夹配置</h2><p></p></div>';
  main.querySelector("p")!.textContent = String(error);
});
