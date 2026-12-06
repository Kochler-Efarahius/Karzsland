// boards.js —— P5 卡牌测评白板（Fabric.js）
import { api } from "../api.js";
import { store } from "../store.js";
import { toast } from "../ui/toast.js";
import { el } from "../ui/empty.js";
import { openModal, confirmDialog } from "../ui/modal.js";

const EXTRA = ["kind", "cardId", "noteId", "linkId", "linkFrom", "linkTo", "bidirectional", "linkSide", "temp", "assetId", "frameColor", "color"];
const NOTE_COLORS = ["#F4F1EA", "#F3D9A4", "#D9E6D3", "#D6E3F0", "#F0D6D6", "#E4DCF2"];
const DRAW_COLORS = [
  { name: "橙色", value: "#E67E22" },
  { name: "浅红", value: "#E57373" },
  { name: "深红", value: "#B71C1C" },
  { name: "紫色", value: "#8E44AD" },
  { name: "浅蓝", value: "#64B5F6" },
  { name: "深蓝", value: "#1E3A8A" },
  { name: "青色", value: "#00BCD4" },
  { name: "浅绿", value: "#81C784" },
  { name: "深绿", value: "#1B5E20" },
  { name: "褐色", value: "#8D6E63" },
  { name: "黑色", value: "#1B1D19" }
];
let fabricPromise = null;
let state = null;
let els = {};

function ensureFabric() {
  if (window.fabric) return Promise.resolve(window.fabric);
  if (!fabricPromise) {
    fabricPromise = new Promise((resolve, reject) => {
      const s = document.createElement("script");
      s.src = "/vendor/fabric.min.js";
      s.onload = () => resolve(window.fabric);
      s.onerror = () => reject(new Error("Fabric.js 加载失败"));
      document.head.appendChild(s);
    });
  }
  return fabricPromise;
}

function uid(prefix) { return prefix + "_" + Math.random().toString(36).slice(2, 10); }
function canvasJson() { return state.canvas.toJSON(EXTRA); }
function linkObjects() { return state.canvas.getObjects().filter((o) => o.kind === "link"); }
function noteObjects() { return state.canvas.getObjects().filter((o) => o.kind === "note"); }

function normalizeUrls(data) {
  const walk = (obj) => {
    if (!obj || typeof obj !== "object") return;
    for (const key of Object.keys(obj)) {
      if (key === "src" && typeof obj[key] === "string") {
        obj[key] = obj[key].replace(/^https?:\/\/(?:127\.0\.0\.1|localhost)(?::\d+)?/, "");
      } else {
        walk(obj[key]);
      }
    }
  };
  walk(data);
  return data;
}

function flushOnExit() {
  if (!state || !state.boardId || !state.dirty) return;
  try {
    const payload = JSON.stringify({ title: state.board.title, data: normalizeUrls(canvasJson()) });
    fetch("/api/boards/" + encodeURIComponent(state.boardId), {
      method: "PUT", headers: { "Content-Type": "application/json" }, body: payload, keepalive: true,
    });
    state.dirty = false;
  } catch (e) { /* ignore */ }
}

function updateStatus() {
  if (!state || !state.canvas) return;
  const objects = state.canvas.getObjects().filter((o) => o.kind !== "link" && o.kind !== "linkArrow");
  const links = linkObjects();
  const prefix = state.dirty ? "未保存" : "已保存";
  store.set({ statusOverride: prefix + " · " + objects.length + " 个对象 · " + links.length + " 条链接" });
  if (els.empty) els.empty.hidden = objects.length > 0 || links.length > 0;
  if (els.linkViewBtn) els.linkViewBtn.textContent = "链接视图：" + (state.linkView ? "开" : "关");
  if (els.undoBtn) els.undoBtn.disabled = state.historyIndex <= 0;
  if (els.redoBtn) els.redoBtn.disabled = state.historyIndex >= state.history.length - 1;
}

function markDirty() {
  if (!state || state.suppress) return;
  state.dirty = true;
  updateStatus();
  clearTimeout(state.saveTimer);
  state.saveTimer = setTimeout(saveNow, 800);
}

async function saveNow() {
  if (!state || !state.canvas || !state.boardId) return;
  if (state.saving) { state.saveAgain = true; return; }
  state.saving = true;
  try {
    const data = normalizeUrls(canvasJson());
    const result = await api("/api/boards/" + encodeURIComponent(state.boardId), {
      method: "PUT", body: { title: state.board.title, data: data }
    });
    state.board = Object.assign({}, state.board, result || {});
    state.dirty = false;
    state.lastSaved = new Date();
    updateStatus();
  } catch (err) {
    toast("白板自动保存失败：" + err.message, "bad");
  } finally {
    state.saving = false;
    if (state.saveAgain) { state.saveAgain = false; saveNow(); }
  }
}

function recordHistory() {
  if (!state || state.suppress) return;
  const snap = JSON.stringify(canvasJson());
  if (state.history[state.historyIndex] === snap) return;
  state.history = state.history.slice(0, state.historyIndex + 1);
  state.history.push(snap);
  if (state.history.length > 60) state.history.shift();
  state.historyIndex = state.history.length - 1;
}

function applyHistory(index) {
  if (index < 0 || index >= state.history.length) return;
  state.historyIndex = index;
  state.suppress = true;
  state.canvas.loadFromJSON(JSON.parse(state.history[index]), () => {
    state.canvas.renderAll();
    state.suppress = false;
    updateLinks();
    markDirty();
    updateStatus();
  });
}

function setTool(tool) {
  state.tool = tool;
  state.linkStart = null;
  const c = state.canvas;
  c.isDrawingMode = false;
  c.selection = tool === "select";
  c.defaultCursor = tool === "select" ? "default" : tool === "text" ? "text" : "crosshair";
  if (tool === "brush") {
    c.isDrawingMode = true;
    c.freeDrawingBrush = new window.fabric.PencilBrush(c);
    c.freeDrawingBrush.color = state.drawColor;
    c.freeDrawingBrush.width = 4;
  }
  for (const btn of els.toolPanel.querySelectorAll("[data-tool]")) {
    btn.classList.toggle("on", btn.dataset.tool === tool);
  }
  if (els.eraserPanel) els.eraserPanel.hidden = tool !== "eraser";
  if (els.linkPanel) els.linkPanel.hidden = tool !== "link";
  if (els.shapePanel) els.shapePanel.hidden = tool !== "shape";
  if (tool === "link") {
    for (const note of noteObjects()) note.set({ stroke: "#D8B45E", strokeWidth: 3 });
    c.renderAll();
  } else {
    for (const note of noteObjects()) {
      const fc = note.frameColor || "#1B1D19";
      note.set({ stroke: fc, strokeWidth: 2 });
      if (note._objects && note._objects[0]) note._objects[0].set({ stroke: fc, strokeWidth: 2 });
    }
    c.renderAll();
  }
  applyToolInteractivity();
}

// 非「选择」工具下禁止 Fabric 内置的点击拖拽对象：否则用文字/直线/图形等
// 工具点画布时会把压在指针下的卡图/便签一起拖走。链接工具仍需便签可点。
function applyToolInteractivity(target) {
  const c = state.canvas;
  const list = target ? [target] : c.getObjects();
  for (const obj of list) {
    if (state.tool === "select") { obj.set({ selectable: true, evented: true }); continue; }
    if (state.tool === "link") { obj.set({ selectable: false, evented: obj.kind === "note" }); continue; }
    const keep = state.tool === "text" && obj.kind === "text" && obj === c.getActiveObject();
    obj.set({ selectable: keep, evented: keep });
  }
}

function pointer(e) { return state.canvas.getPointer(e.e); }

function vpCenter() {
  const c = state.canvas;
  if (typeof c.getVpCenter === "function") return c.getVpCenter();
  const vt = c.viewportTransform || [1, 0, 0, 1, 0, 0];
  return { x: (c.getWidth() / 2 - vt[4]) / c.getZoom(), y: (c.getHeight() / 2 - vt[5]) / c.getZoom() };
}

function addCardImage(card, left, top) {
  return new Promise((resolve) => {
    window.fabric.Image.fromURL(card.image, (img) => {
      const targetW = 220;
      img.scaleToWidth(targetW);
      img.set({ left: left, top: top, kind: "card", cardId: card.id });
      img.setControlsVisibility({ mt: true, mb: true, ml: true, mr: true });
      state.canvas.add(img);
      state.canvas.setActiveObject(img);
      resolve(img);
    }, { crossOrigin: "anonymous" });
  });
}

function addImageUrl(url, left, top, assetId) {
  return new Promise((resolve) => {
    window.fabric.Image.fromURL(url, (img) => {
      const maxW = 320;
      if (img.width > maxW) img.scaleToWidth(maxW);
      img.set({ left: left, top: top, kind: "image", assetId: assetId || null, stroke: "#FFFFFF", strokeWidth: 4 });
      state.canvas.add(img);
      state.canvas.setActiveObject(img);
      resolve(img);
    }, { crossOrigin: "anonymous" });
  });
}

function addNote(opts) {
  const w = Math.max(120, Number(opts.width) || 240);
  const h = Math.max(90, Number(opts.height) || 160);
  const frameColor = opts.frameColor || state.drawColor || "#1B1D19";
  const rect = new window.fabric.Rect({
    width: w, height: h, fill: opts.color, stroke: frameColor, strokeWidth: 2, rx: 6, ry: 6,
  });
  const text = new window.fabric.Textbox(opts.content || "便签", {
    width: w - 20, left: 10, top: 10, fontSize: 14, lineHeight: 1.35,
    fontFamily: "Microsoft YaHei, sans-serif", fill: "#1B1D19", splitByGrapheme: true,
  });
  const group = new window.fabric.Group([rect, text], {
    left: opts.left, top: opts.top, kind: "note", noteId: uid("n"), color: opts.color, frameColor: frameColor,
  });
  group.set({ stroke: frameColor, strokeWidth: 2 });
  state.canvas.add(group);
  state.canvas.setActiveObject(group);
  return group;
}

function makeArrow(x, y, angle, linkId, side) {
  const tri = new window.fabric.Triangle({
    width: 14, height: 16, fill: "#8A6A34", left: x, top: y, originX: "center", originY: "center",
    angle: angle, selectable: false, evented: false, kind: "linkArrow", linkId: linkId, linkSide: side,
  });
  return tri;
}

function pruneLinks() {
  if (!state || !state.canvas || state.pruning) return;
  state.pruning = true;
  const notes = new Set(noteObjects().map((n) => n.noteId));
  const alive = new Set();
  const remove = [];
  for (const line of linkObjects()) {
    if (notes.has(line.linkFrom) && notes.has(line.linkTo)) alive.add(line.linkId);
    else remove.push(line);
  }
  for (const obj of state.canvas.getObjects()) {
    if (obj.kind === "linkArrow" && !alive.has(obj.linkId)) remove.push(obj);
  }
  for (const obj of remove) state.canvas.remove(obj);
  state.pruning = false;
}

function updateLinks() {
  if (!state || !state.canvas) return;
  const notes = {};
  for (const note of noteObjects()) notes[note.noteId] = note;
  const arrows = {};
  for (const obj of state.canvas.getObjects()) {
    if (obj.kind === "linkArrow") {
      if (!arrows[obj.linkId]) arrows[obj.linkId] = [];
      arrows[obj.linkId].push(obj);
    }
  }
  const aliveLinks = new Set();
  for (const line of linkObjects()) {
    const from = notes[line.linkFrom];
    const to = notes[line.linkTo];
    if (!from || !to) { line.set({ visible: false }); continue; }
    aliveLinks.add(line.linkId);
    const a = from.getCenterPoint();
    const b = to.getCenterPoint();
    line.set({ x1: a.x, y1: a.y, x2: b.x, y2: b.y, visible: true });
    const angle = Math.atan2(b.y - a.y, b.x - a.x) * 180 / Math.PI;
    const list = arrows[line.linkId] || [];
    for (const arrow of list) {
      if (!aliveLinks.has(arrow.linkId)) { arrow.set({ visible: false }); continue; }
      const target = arrow.linkSide === "from" ? a : b;
      const sign = arrow.linkSide === "from" ? 1 : -1;
      arrow.set({ left: target.x + Math.cos((angle + 180) * Math.PI / 180) * 10 * sign,
                  top: target.y + Math.sin((angle + 180) * Math.PI / 180) * 10 * sign,
                  angle: arrow.linkSide === "from" ? angle + 90 : angle - 90, visible: true });
    }
  }
  for (const obj of state.canvas.getObjects()) {
    if (obj.kind === "linkArrow") {
      obj.set({ visible: aliveLinks.has(obj.linkId) });
    }
  }
  state.canvas.renderAll();
}

function createLink(noteA, noteB) {
  const id = uid("l");
  const a = noteA.getCenterPoint();
  const b = noteB.getCenterPoint();
  const line = new window.fabric.Line([a.x, a.y, b.x, b.y], {
    stroke: "#8A6A34", strokeWidth: 2, selectable: false, evented: false,
    kind: "link", linkId: id, linkFrom: noteA.noteId, linkTo: noteB.noteId,
    bidirectional: Boolean(state.bidirectional),
  });
  const angle = Math.atan2(b.y - a.y, b.x - a.x) * 180 / Math.PI;
  const toArrow = makeArrow(b.x, b.y, angle - 90, id, "to");
  const fromArrow = state.bidirectional ? makeArrow(a.x, a.y, angle + 90, id, "from") : null;
  state.canvas.add(line);
  state.canvas.add(toArrow);
  if (fromArrow) state.canvas.add(fromArrow);
  updateLinks();
  applyLinkView();
  markDirty();
  recordHistory();
  toast("已创建" + (state.bidirectional ? "双向" : "") + "链接");
}

function applyLinkView() {
  if (state.linkTimer) { clearInterval(state.linkTimer); state.linkTimer = null; }
  for (const obj of state.canvas.getObjects()) {
    if (obj.kind === "link") {
      obj.set({
        opacity: state.linkView ? 1 : 0.25,
        strokeWidth: state.linkView ? 3 : 1.5,
        strokeDashArray: state.linkView ? [8, 4] : null,
        strokeDashOffset: 0,
      });
      if (state.linkView) state.canvas.bringToFront(obj);
      else state.canvas.sendToBack(obj);
    } else if (obj.kind === "linkArrow") {
      obj.set({ opacity: state.linkView ? 1 : 0.2 });
      if (state.linkView) state.canvas.bringToFront(obj);
      else state.canvas.sendToBack(obj);
    }
  }
  if (state.linkView) {
    state.linkTimer = setInterval(() => {
      if (!state || !state.canvas) return;
      for (const line of linkObjects()) line.set({ strokeDashOffset: ((line.strokeDashOffset || 0) - 1) });
      state.canvas.requestRenderAll();
    }, 90);
  }
  state.canvas.renderAll();
}

function eraseAt(p) {
  const r = state.eraserRadius;
  const remove = [];
  for (const obj of state.canvas.getObjects()) {
    if (!obj.kind || !["draw", "text", "line", "shape"].includes(obj.kind)) continue;
    const b = obj.getBoundingRect(true, true);
    const nx = Math.max(b.left, Math.min(p.x, b.left + b.width));
    const ny = Math.max(b.top, Math.min(p.y, b.top + b.height));
    if (Math.hypot(nx - p.x, ny - p.y) <= r) remove.push(obj);
  }
  for (const obj of remove) state.canvas.remove(obj);
  if (remove.length) { state.canvas.renderAll(); markDirty(); recordHistory(); }
}

async function uploadFile(file) {
  const dataUrl = await new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result);
    reader.onerror = reject;
    reader.readAsDataURL(file);
  });
  const result = await api("/api/boards/" + encodeURIComponent(state.boardId) + "/assets", {
    method: "POST", body: { filename: file.name, mime: file.type, data: dataUrl },
  });
  return result.asset;
}

async function importFiles(files) {
  const list = Array.from(files || []).filter((f) => /^image\/(png|jpeg|webp|gif)$/.test(f.type));
  if (!list.length) { toast("仅支持 png/jpg/webp/gif 图片", "warn"); return; }
  const center = vpCenter();
  for (const file of list) {
    try {
      const asset = await uploadFile(file);
      await addImageUrl(asset.url, center.x - 120, center.y - 120, asset.id);
      markDirty(); recordHistory();
    } catch (err) { toast("图片导入失败：" + err.message, "bad"); }
  }
}

function openNoteModal() {
  let color = NOTE_COLORS[1];
  let frameColor = DRAW_COLORS.some((d) => d.value === state.drawColor)
    ? state.drawColor
    : DRAW_COLORS[DRAW_COLORS.length - 1].value;
  const body = document.createElement("div");
  body.className = "note-modal";
  body.innerHTML =
    "<div class=\"note-form\">" +
      "<label class=\"note-label\">便签内容</label><textarea class=\"textinput note-text\" placeholder=\"输入便签内容…\"></textarea>" +
      "<div class=\"note-row\"><label>宽度 <input class=\"textinput\" id=\"noteW\" type=\"number\" value=\"240\" min=\"120\" max=\"600\"></label>" +
      "<label>高度 <input class=\"textinput\" id=\"noteH\" type=\"number\" value=\"160\" min=\"90\" max=\"500\"></label></div>" +
      "<div class=\"note-label\">内衬颜色（字体与内衬保持不变）</div><div class=\"note-colors\"></div>" +
      "<div class=\"note-label\">框体颜色（与「着色」同 11 色，默认当前着色）</div><div class=\"note-colors note-frame-colors\"></div>" +
    "</div>" +
    "<div class=\"note-preview-wrap\"><div class=\"note-label\">预览</div><div class=\"note-preview\"><div class=\"note-preview-text\"></div></div><div class=\"note-preview-note tiny\">预览同添加便签页面连在一起，右侧显示便签文字与框体颜色。</div></div>";
  const colors = body.querySelector(".note-colors");
  const frameColors = body.querySelector(".note-frame-colors");
  const preview = body.querySelector(".note-preview");
  const previewText = body.querySelector(".note-preview-text");
  const textInput = body.querySelector(".note-text");
  const widthInput = body.querySelector("#noteW");
  const heightInput = body.querySelector("#noteH");
  const updatePreview = () => {
    preview.style.background = color;
    preview.style.borderColor = frameColor;
    previewText.textContent = textInput.value.trim() || "便签";
    preview.style.width = Math.min(300, Math.max(150, Number(widthInput.value) || 240)) + "px";
    preview.style.height = Math.min(220, Math.max(110, Number(heightInput.value) || 160)) + "px";
  };
  for (const c of NOTE_COLORS) {
    const b = document.createElement("button");
    b.type = "button"; b.className = "note-color" + (c === color ? " on" : ""); b.style.background = c; b.dataset.color = c;
    b.addEventListener("click", () => {
      color = c;
      for (const x of colors.querySelectorAll(".note-color")) x.classList.toggle("on", x === b);
      updatePreview();
    });
    colors.appendChild(b);
  }
  for (const item of DRAW_COLORS) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "note-color" + (item.value === frameColor ? " on" : "");
    b.style.background = item.value;
    b.title = item.name;
    b.dataset.color = item.value;
    b.addEventListener("click", () => {
      frameColor = item.value;
      for (const x of frameColors.querySelectorAll(".note-color")) x.classList.toggle("on", x === b);
      updatePreview();
    });
    frameColors.appendChild(b);
  }
  textInput.addEventListener("input", updatePreview);
  widthInput.addEventListener("input", updatePreview);
  heightInput.addEventListener("input", updatePreview);
  updatePreview();
  const modal = openModal({
    title: "添加便签", body, className: "note-dialog",
    footer: [
      { label: "取消", onClick: (close) => close() },
      { label: "确定", primary: true, onClick: (close) => {
        const text = textInput.value.trim() || "便签";
        const w = Number(widthInput.value) || 240;
        const h = Number(heightInput.value) || 160;
        const c = vpCenter();
        const idx = noteObjects().length;
        const offsetX = (idx % 3) * 250;
        const offsetY = Math.floor(idx / 3) * 190;
        state.suppress = true;
        addNote({ content: text, color: color, width: w, height: h, left: c.x - w / 2 + offsetX, top: c.y - h / 2 + offsetY, frameColor: frameColor });
        state.suppress = false;
        markDirty(); recordHistory();
        close();
      } },
    ],
  });
  setTimeout(() => { textInput.focus(); }, 30);
}

function openCardModal() {
  const body = document.createElement("div");
  body.className = "card-picker";
  body.innerHTML = "<div class=\"card-picker-search\"><input class=\"textinput\" placeholder=\"搜索卡牌…\"></div><div class=\"card-picker-grid\"></div>";
  const input = body.querySelector("input");
  const grid = body.querySelector(".card-picker-grid");
  const load = async () => {
    grid.innerHTML = "<div class=\"tiny\">加载中…</div>";
    try {
      const data = await api("/api/cards?limit=60&playable=1&q=" + encodeURIComponent(input.value.trim()));
      grid.innerHTML = "";
      for (const card of data.items || []) {
        const item = document.createElement("button"); item.type = "button"; item.className = "card-pick";
        item.innerHTML = "<img src=\"" + card.thumb + "\" alt=\"\"><span>" + card.name + "</span>";
        item.addEventListener("click", async () => {
          const c = vpCenter();
          const idx = state.canvas.getObjects().filter((o) => o.kind === "card").length;
          await addCardImage(card, c.x - 110 + (idx % 3) * 240, c.y - 150 + Math.floor(idx / 3) * 340);
          markDirty(); recordHistory();
          modal.close();
        });
        grid.appendChild(item);
      }
    } catch (err) { grid.textContent = err.message; }
  };
  const modal = openModal({ title: "导入卡牌", body, className: "card-picker-modal", footer: [{ label: "关闭", onClick: (close) => close() }] });
  input.addEventListener("input", () => { clearTimeout(state.cardTimer); state.cardTimer = setTimeout(load, 180); });
  load();
}

function exportPng() {
  const objects = state.canvas.getObjects().filter((o) => o.visible && o.kind !== "linkArrow");
  if (!objects.length) { toast("白板为空，无法导出", "warn"); return; }
  state.canvas.discardActiveObject();
  state.canvas.renderAll();
  let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
  for (const obj of state.canvas.getObjects()) {
    if (!obj.visible) continue;
    const b = obj.getBoundingRect(true, true);
    left = Math.min(left, b.left); top = Math.min(top, b.top);
    right = Math.max(right, b.left + b.width); bottom = Math.max(bottom, b.top + b.height);
  }
  const margin = 40;
  const width = Math.max(1, right - left + margin * 2);
  const height = Math.max(1, bottom - top + margin * 2);
  const vpt = state.canvas.viewportTransform.slice();
  const zoom = state.canvas.getZoom();
  state.canvas.setViewportTransform([1, 0, 0, 1, 0, 0]);
  state.canvas.setZoom(1);
  state.canvas.renderAll();
  const url = state.canvas.toDataURL({ format: "png", multiplier: 2, left: left - margin, top: top - margin, width: width, height: height });
  state.canvas.setViewportTransform(vpt);
  state.canvas.setZoom(zoom);
  state.canvas.renderAll();
  const a = document.createElement("a");
  a.href = url;
  a.download = (state.board.title || "白板") + "-" + new Date().toISOString().slice(0, 10) + ".png";
  document.body.appendChild(a); a.click(); a.remove();
  toast("已导出白板 PNG");
}

async function renameBoard(target) {
  const board = target || state.board;
  if (!board) return;
  const body = document.createElement("div");
  body.innerHTML = "<input class=\"textinput\" style=\"width:100%\" maxlength=\"100\" value=\"" + (board.title || "").replace(/"/g, "&quot;") + "\">";
  const input = body.querySelector("input");
  openModal({
    title: "重命名白板", body,
    footer: [
      { label: "取消", onClick: (close) => close() },
      { label: "保存", primary: true, onClick: async (close) => {
        const title = input.value.trim();
        if (!title) { toast("名称不能为空", "warn"); return; }
        try {
          const data = await api("/api/boards/" + encodeURIComponent(board.id), { method: "PUT", body: { title: title } });
          if (board.id === state.boardId) state.board = Object.assign({}, state.board, data || {});
          await refreshTabs(); close(); toast("已重命名");
        } catch (err) { toast("重命名失败：" + err.message, "bad"); }
      } },
    ],
  });
}

async function deleteBoard() {
  if (!state.board) return;
  const needConfirm = (store.get("settings") || {}).confirmDeleteBoard !== false;
  if (needConfirm) {
    const ok = await confirmDialog({ title: "删除白板", message: "确定删除「" + state.board.title + "」？", okText: "删除", danger: true });
    if (!ok) return;
  }
  try {
    await api("/api/boards/" + encodeURIComponent(state.boardId), { method: "DELETE" });
    state.dirty = false;
    clearTimeout(state.saveTimer);
    const list = await api("/api/boards?type=eval");
    state.boards = list.items || [];
    if (!state.boards.length) { await newBoard(); return; }
    await selectBoard(state.boards[0].id);
    toast("已删除白板");
  } catch (err) { toast("删除失败：" + err.message, "bad"); }
}

async function newBoard() {
  try {
    const data = await api("/api/boards", { method: "POST", body: { type: "eval" } });
    const board = data.board;
    state.boards = (await api("/api/boards?type=eval")).items || [];
    await selectBoard(board.id);
    toast("已新建「" + board.title + "」");
  } catch (err) { toast("新建白板失败：" + err.message, "bad"); }
}

async function refreshTabs() {
  const list = await api("/api/boards?type=eval");
  state.boards = list.items || [];
  els.tabs.innerHTML = "";
  for (const b of state.boards) {
    const tab = document.createElement("button");
    tab.type = "button"; tab.className = "board-tab" + (b.id === state.boardId ? " on" : "");
    tab.dataset.id = b.id;
    const name = document.createElement("span"); name.textContent = b.title || "未命名白板";
    tab.appendChild(name);
    const close = document.createElement("span"); close.className = "board-tab-close"; close.textContent = "×";
    close.title = "删除白板";
    close.addEventListener("click", async (ev) => {
      ev.stopPropagation();
      if (b.id === state.boardId) { await deleteBoard(); return; }
      const needConfirm = (store.get("settings") || {}).confirmDeleteBoard !== false;
      if (needConfirm) {
        const ok = await confirmDialog({ title: "删除白板", message: "确定删除「" + b.title + "」？", okText: "删除", danger: true });
        if (!ok) return;
      }
      try {
        await api("/api/boards/" + encodeURIComponent(b.id), { method: "DELETE" });
        await refreshTabs();
        if (b.id === state.boardId) await selectBoard(state.boards[0] && state.boards[0].id);
      } catch (err) { toast("删除失败：" + err.message, "bad"); }
    });
    tab.appendChild(close);
    tab.addEventListener("click", () => { if (b.id !== state.boardId) selectBoard(b.id); });
    tab.addEventListener("dblclick", () => renameBoard(b));
    els.tabs.appendChild(tab);
  }
  const add = document.createElement("button"); add.type = "button"; add.className = "board-tab-add"; add.textContent = "＋"; add.title = "新建白板";
  add.addEventListener("click", newBoard);
  els.tabs.appendChild(add);
}

async function selectBoard(id) {
  if (state.boardId && state.dirty) await saveNow();
  const data = await api("/api/boards/" + encodeURIComponent(id));
  state.board = data;
  state.boardId = id;
  state.suppress = true;
  await refreshTabs();
  await loadCanvasData(data);
}

function loadCanvasData(board) {
  return new Promise((resolve) => {
    const c = state.canvas;
    state.suppress = true;
    c.clear();
    c.backgroundColor = "#F4F1EA";
    const finish = async () => {
      c.renderAll();
      state.suppress = false;
      updateLinks();
      state.dirty = false;
      state.history = [JSON.stringify(canvasJson())];
      state.historyIndex = 0;
      updateStatus();
      if (!board.data && board.cardIds && board.cardIds.length) {
        await loadBoardCards(board.cardIds);
        markDirty(); recordHistory();
      }
      resolve();
    };
    if (board.data && Array.isArray(board.data.objects)) {
      c.loadFromJSON(board.data, finish);
    } else {
      finish();
    }
  });
}

async function loadBoardCards(cardIds) {
  let idx = 0;
  for (const cid of cardIds) {
    try {
      const card = await api("/api/cards/" + encodeURIComponent(cid));
      const x = 40 + (idx % 4) * 250;
      const y = 40 + Math.floor(idx / 4) * 340;
      await addCardImage(card, x, y);
      idx++;
    } catch (e) { /* ignore missing */ }
  }
}

function alignSelection(mode) {
  const active = state.canvas.getActiveObjects();
  if (active.length < 2) return;
  const rects = active.map((o) => o.getBoundingRect(true, true));
  const left = Math.min(...rects.map((r) => r.left));
  const right = Math.max(...rects.map((r) => r.left + r.width));
  const top = Math.min(...rects.map((r) => r.top));
  const bottom = Math.max(...rects.map((r) => r.top + r.height));
  for (const obj of active) {
    if (mode === "left") obj.set({ left: left });
    if (mode === "center") obj.set({ left: (left + right) / 2 - obj.getScaledWidth() / 2 });
    if (mode === "right") obj.set({ left: right - obj.getScaledWidth() });
    if (mode === "top") obj.set({ top: top });
    if (mode === "middle") obj.set({ top: (top + bottom) / 2 - obj.getScaledHeight() / 2 });
    if (mode === "bottom") obj.set({ top: bottom - obj.getScaledHeight() });
    obj.setCoords();
  }
  state.canvas.renderAll(); markDirty(); recordHistory();
}

function bindCanvas() {
  const c = state.canvas;
  c.on("object:added", (e) => { applyToolInteractivity(e.target); if (!state.suppress && !e.target.temp) { markDirty(); recordHistory(); } updateStatus(); });
  c.on("object:removed", () => { if (!state.suppress) { markDirty(); recordHistory(); updateLinks(); pruneLinks(); } updateStatus(); });
  c.on("object:modified", () => { if (!state.suppress) { markDirty(); recordHistory(); updateLinks(); } });
  c.on("object:moving", (e) => { if (e.target.kind === "note") updateLinks(); });
  c.on("selection:created", () => { els.alignPanel.hidden = c.getActiveObjects().length < 2; });
  c.on("selection:updated", () => { els.alignPanel.hidden = c.getActiveObjects().length < 2; });
  c.on("selection:cleared", () => { els.alignPanel.hidden = true; });
  c.on("path:created", (e) => { if (!e.path.kind) e.path.set({ kind: "draw" }); });
  c.on("mouse:dblclick", (e) => { if (e.target && e.target.kind === "card") location.hash = "#/cards"; });
  c.on("mouse:wheel", (e) => {
    e.e.preventDefault(); e.e.stopPropagation();
    let zoom = c.getZoom(); zoom *= 0.999 ** e.e.deltaY;
    zoom = Math.max(0.2, Math.min(4, zoom));
    c.zoomToPoint({ x: e.e.offsetX, y: e.e.offsetY }, zoom);
    if (els.zoomLabel) els.zoomLabel.textContent = Math.round(zoom * 100) + "%";
  });
  c.on("mouse:down", (e) => {
    const p = pointer(e);
    if (e.e.button === 1 || state.space) { state.panning = true; state.panLast = { x: e.e.clientX, y: e.e.clientY }; return; }
    if (state.tool === "text") { createText(p); return; }
    if (state.tool === "eraser") { state.erasing = true; eraseAt(p); return; }
    if (state.tool === "line" || state.tool === "shape") { startShape(p); return; }
    if (state.tool === "link" && e.target && e.target.kind === "note") { pickLinkNote(e.target); return; }
  });
  c.on("mouse:move", (e) => {
    if (state.panning) {
      const dx = e.e.clientX - state.panLast.x, dy = e.e.clientY - state.panLast.y;
      c.relativePan(new window.fabric.Point(dx, dy)); state.panLast = { x: e.e.clientX, y: e.e.clientY }; return;
    }
    const p = pointer(e);
    if (state.erasing) { eraseAt(p); return; }
    if (state.dragObj) updateShape(p);
  });
  c.on("mouse:up", () => {
    state.panning = false; state.erasing = false;
    if (state.dragObj) finishShape();
  });
}

function createText(p) {
  setTool("select");
  const text = new window.fabric.Textbox("双击编辑文字", {
    left: p.x, top: p.y, width: 240, fontSize: 18, fill: "#1B1D19",
    fontFamily: "Microsoft YaHei, sans-serif", splitByGrapheme: true, kind: "text",
  });
  state.canvas.add(text); state.canvas.setActiveObject(text); text.enterEditing();
  markDirty(); recordHistory();
}

function hexToRgba(hex, alpha) {
  const h = hex.replace("#", "");
  const r = parseInt(h.slice(0, 2), 16), g = parseInt(h.slice(2, 4), 16), b = parseInt(h.slice(4, 6), 16);
  return "rgba(" + r + "," + g + "," + b + "," + alpha + ")";
}

function startShape(p) {
  state.dragStart = p;
  if (state.tool === "line") {
    state.dragObj = new window.fabric.Line([p.x, p.y, p.x, p.y], { stroke: state.drawColor, strokeWidth: 3, kind: "line", temp: true });
  } else {
    const base = {
      left: p.x, top: p.y, width: 1, height: 1,
      fill: hexToRgba(state.drawColor, 0.15), stroke: state.drawColor, strokeWidth: 2, kind: "shape", temp: true,
    };
    if (state.shapeType === "triangle") state.dragObj = new window.fabric.Triangle(base);
    else if (state.shapeType === "circle") state.dragObj = new window.fabric.Circle(Object.assign({}, base, { radius: 1 }));
    else state.dragObj = new window.fabric.Rect(base);
  }
  state.canvas.add(state.dragObj);
}

function updateShape(p) {
  const o = state.dragObj; if (!o) return;
  const w = p.x - state.dragStart.x;
  const h = p.y - state.dragStart.y;
  if (state.tool === "line") o.set({ x2: p.x, y2: p.y });
  else if (state.shapeType === "circle") {
    const r = Math.max(Math.abs(w), Math.abs(h)) / 2;
    o.set({ radius: r, left: Math.min(state.dragStart.x, p.x), top: Math.min(state.dragStart.y, p.y), width: r * 2, height: r * 2 });
  } else {
    o.set({ left: Math.min(state.dragStart.x, p.x), top: Math.min(state.dragStart.y, p.y), width: Math.abs(w), height: Math.abs(h) });
  }
  state.canvas.renderAll();
}

function finishShape() {
  const o = state.dragObj; state.dragObj = null; if (!o) return;
  o.set({ temp: false });
  if (state.tool === "line" && Math.hypot(o.x2 - o.x1, o.y2 - o.y1) < 8) state.canvas.remove(o);
  else if (state.tool === "shape" && (state.shapeType === "circle" ? (o.radius || 0) < 4 : (o.width < 8 || o.height < 8))) state.canvas.remove(o);
  o.setCoords(); markDirty(); recordHistory(); setTool("select");
}

function setDrawColor(color) {
  state.drawColor = color;
  if (state.canvas.freeDrawingBrush) state.canvas.freeDrawingBrush.color = color;
  if (els.colorSwatch) els.colorSwatch.style.background = color;
  for (const obj of state.canvas.getActiveObjects()) {
    if (obj.kind === "note") {
      obj.set({ frameColor: color, stroke: color, strokeWidth: 2 });
      if (obj._objects && obj._objects[0]) obj._objects[0].set({ stroke: color, strokeWidth: 2 });
    } else if (obj.kind === "line" || obj.kind === "shape") {
      obj.set({ stroke: color, fill: obj.kind === "shape" ? hexToRgba(color, 0.15) : obj.fill });
    } else if (obj.kind === "draw") {
      obj.set({ stroke: color });
    } else if (obj.kind === "card" || obj.kind === "image") {
      obj.set({ stroke: color });
    }
  }
  state.canvas.renderAll();
  markDirty();
  recordHistory();
}

function pickLinkNote(note) {
  if (!state.linkStart) {
    state.linkStart = note; note.set({ shadow: new window.fabric.Shadow({ color: "rgba(216,180,94,.8)", blur: 12 }) }); state.canvas.renderAll(); toast("请选择终点便签"); return;
  }
  if (state.linkStart === note) { toast("起点与终点不能相同", "warn"); return; }
  createLink(state.linkStart, note);
  state.linkStart.set({ shadow: null });
  note.set({ shadow: null });
  state.linkStart = null; state.canvas.renderAll();
}

function onKeyDown(e) {
  const tag = (document.activeElement && document.activeElement.tagName) || "";
  if (/INPUT|TEXTAREA|SELECT/.test(tag)) return;
  if (e.code === "Space") { state.space = true; state.canvas.defaultCursor = "grab"; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") { e.preventDefault(); if (e.shiftKey) redo(); else undo(); }
  else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") { e.preventDefault(); redo(); }
  else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") { e.preventDefault(); saveNow(); }
  else if (e.key === "Escape") { setTool("select"); }
  else if (e.key === "Delete" || e.key === "Backspace") {
    if (document.activeElement && /INPUT|TEXTAREA/.test(document.activeElement.tagName)) return;
    const active = state.canvas.getActiveObjects();
    if (active.length) { for (const o of active) state.canvas.remove(o); state.canvas.discardActiveObject(); state.canvas.renderAll(); markDirty(); recordHistory(); }
  }
}

function onKeyUp(e) { if (e.code === "Space") { state.space = false; state.canvas.defaultCursor = state.tool === "select" ? "default" : "crosshair"; } }

function undo() { if (state.historyIndex > 0) applyHistory(state.historyIndex - 1); }
function redo() { if (state.historyIndex < state.history.length - 1) applyHistory(state.historyIndex + 1); }

function renderShell() {
  const page = document.createElement("section");
  page.className = "boards-page";
  page.innerHTML = [
    "<div class=\"board-tabbar\">",
      "<div class=\"board-tabs\" id=\"boardTabs\"></div>",
      "<div class=\"board-tab-actions\">",
        "<button class=\"btn\" id=\"boardNew\" type=\"button\">＋ 新建</button>",
        "<button class=\"btn\" id=\"boardRename\" type=\"button\">重命名</button>",
        "<button class=\"btn\" id=\"boardDelete\" type=\"button\">删除</button>",
      "</div>",
      "<div class=\"board-zoom\">",
        "<button class=\"btn\" id=\"zoomOut\" type=\"button\">−</button>",
        "<span id=\"zoomLabel\">100%</span>",
        "<button class=\"btn\" id=\"zoomIn\" type=\"button\">＋</button>",
        "<button class=\"btn\" id=\"zoomReset\" type=\"button\">1:1</button>",
        "<button class=\"btn\" id=\"linkViewBtn\" type=\"button\">链接视图：关</button>",
        "<button class=\"btn primary\" id=\"exportTop\" type=\"button\">导出 PNG</button>",
      "</div>",
    "</div>",
    "<div class=\"board-main\">",
      "<aside class=\"board-tools\">",
        "<div class=\"tool-group undo-group\"><button class=\"tool-btn\" id=\"undoBtn\" type=\"button\">↶ 撤销</button><button class=\"tool-btn\" id=\"redoBtn\" type=\"button\">↷ 前进</button></div>",
        "<div class=\"color-section\"><button class=\"tool-btn color-toggle\" id=\"colorToggle\" type=\"button\" aria-expanded=\"false\" aria-controls=\"colorPanel\">着色 <span class=\"color-current\" id=\"colorSwatch\"></span></button><div class=\"color-panel\" id=\"colorPanel\" hidden></div></div>",
        "<div class=\"tool-group\"><button class=\"tool-btn\" data-tool=\"select\" type=\"button\">选择</button><button class=\"tool-btn\" data-tool=\"card\" type=\"button\">导入卡牌</button><button class=\"tool-btn\" data-tool=\"image\" type=\"button\">导入图片</button><button class=\"tool-btn\" data-tool=\"delete\" type=\"button\">删除选中</button></div>",
        "<div class=\"tool-group\"><button class=\"tool-btn\" data-tool=\"text\" type=\"button\">文字</button><button class=\"tool-btn\" data-tool=\"brush\" type=\"button\">画笔</button><button class=\"tool-btn\" data-tool=\"eraser\" type=\"button\">橡皮擦</button><button class=\"tool-btn\" data-tool=\"line\" type=\"button\">直线</button><button class=\"tool-btn\" data-tool=\"shape\" type=\"button\">基本图形</button><button class=\"tool-btn\" data-tool=\"link\" type=\"button\">链接</button></div>",
        "<div class=\"eraser-panel\" id=\"eraserPanel\" hidden>橡皮擦半径 <input id=\"eraserRadius\" type=\"range\" min=\"5\" max=\"80\" value=\"20\"><span id=\"eraserRadiusVal\">20</span>px</div>",
        "<div class=\"link-panel\" id=\"linkPanel\" hidden><label><input id=\"linkBi\" type=\"checkbox\"> 双向链接</label></div>",
        "<div class=\"shape-panel\" id=\"shapePanel\" hidden><button class=\"shape-btn on\" data-shape=\"rect\" type=\"button\">矩形</button><button class=\"shape-btn\" data-shape=\"triangle\" type=\"button\">三角形</button><button class=\"shape-btn\" data-shape=\"circle\" type=\"button\">圆形</button></div>",
        "<div class=\"align-panel\" id=\"alignPanel\" hidden><button class=\"mini-btn\" data-align=\"left\">左</button><button class=\"mini-btn\" data-align=\"center\">中</button><button class=\"mini-btn\" data-align=\"right\">右</button><button class=\"mini-btn\" data-align=\"top\">上</button><button class=\"mini-btn\" data-align=\"middle\">中</button><button class=\"mini-btn\" data-align=\"bottom\">下</button></div>",
        "<div class=\"tool-spacer\"></div>",
        "<button class=\"btn long\" id=\"noteBtn\" type=\"button\">＋ 便签</button>",
        "<button class=\"btn long primary\" id=\"exportBtn\" type=\"button\">白板导出 PNG</button>",
        "<div class=\"tool-hint\">橡皮擦只擦除画笔、文字、直线与基本图形；便签与图片不会被擦除。</div>",
      "</aside>",
      "<div class=\"canvas-wrap\" id=\"canvasWrap\">",
        "<div class=\"canvas-host\" id=\"canvasHost\"><canvas id=\"boardCanvas\"></canvas></div>",
        "<div class=\"board-empty\" id=\"boardEmpty\"><b>空白白板</b><span>导入卡牌、拖入图片或添加便签</span></div>",
      "</div>",
    "</div>"
  ].join("");
  return page;
}

export default async function render({ view }) {
  await ensureFabric();
  view.innerHTML = "";
  const page = renderShell();
  view.appendChild(page);
  els = {
    tabs: page.querySelector("#boardTabs"),
    toolPanel: page.querySelector(".board-tools"),
    eraserPanel: page.querySelector("#eraserPanel"),
    linkPanel: page.querySelector("#linkPanel"),
    alignPanel: page.querySelector("#alignPanel"),
    canvasHost: page.querySelector("#canvasHost"),
    canvasWrap: page.querySelector("#canvasWrap"),
    empty: page.querySelector("#boardEmpty"),
    zoomLabel: page.querySelector("#zoomLabel"),
    linkViewBtn: page.querySelector("#linkViewBtn"),
    undoBtn: page.querySelector("#undoBtn"),
    redoBtn: page.querySelector("#redoBtn"),
    colorToggle: page.querySelector("#colorToggle"),
    colorPanel: page.querySelector("#colorPanel"),
    colorSwatch: page.querySelector("#colorSwatch"),
    shapePanel: page.querySelector("#shapePanel"),
  };
  const canvas = new window.fabric.Canvas("boardCanvas", {
    backgroundColor: "#F4F1EA",
    preserveObjectStacking: true,
    selection: true,
    fireRightClick: false,
  });
  state = {
    canvas, board: null, boardId: null, boards: [], tool: "select",
    eraserRadius: 20, linkStart: null, bidirectional: false, linkView: false,
    suppress: true, dirty: false, saving: false, saveAgain: false, saveTimer: null,
    history: [], historyIndex: 0, space: false, panning: false, panLast: null,
    erasing: false, dragObj: null, dragStart: null, cardTimer: null, pruning: false,
    drawColor: "#1B1D19", shapeType: "rect",
  };
  window.__kzBoard = state;
  const resize = () => {
    const rect = els.canvasHost.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    canvas.setDimensions({ width: Math.floor(rect.width), height: Math.floor(rect.height) });
    canvas.calcOffset(); canvas.renderAll();
  };
  const ro = new ResizeObserver(resize);
  ro.observe(els.canvasHost);
  bindCanvas();
  resize();
  // 工具按钮
  for (const btn of els.toolPanel.querySelectorAll("[data-tool]")) {
    btn.addEventListener("click", () => {
      const tool = btn.dataset.tool;
      if (tool === "card") { openCardModal(); return; }
      if (tool === "image") { importPicker.click(); return; }
      if (tool === "delete") {
        const active = canvas.getActiveObjects();
        if (!active.length) { toast("先选中要删除的对象", "warn"); return; }
        for (const o of active) canvas.remove(o);
        canvas.discardActiveObject(); canvas.renderAll(); markDirty(); recordHistory(); return;
      }
      setTool(tool);
    });
  }
  // 撤销 / 前进
  if (els.undoBtn) els.undoBtn.addEventListener("click", undo);
  if (els.redoBtn) els.redoBtn.addEventListener("click", redo);
  // 着色面板
  if (els.colorSwatch) els.colorSwatch.style.background = state.drawColor;
  if (els.colorPanel) {
    for (const item of DRAW_COLORS) {
      const sw = document.createElement("button");
      sw.type = "button";
      sw.className = "color-swatch" + (item.value === state.drawColor ? " on" : "");
      sw.style.background = item.value;
      sw.title = item.name;
      sw.dataset.color = item.value;
      sw.addEventListener("click", () => {
        setDrawColor(item.value);
        for (const x of els.colorPanel.querySelectorAll(".color-swatch")) x.classList.toggle("on", x === sw);
      });
      els.colorPanel.appendChild(sw);
    }
    els.colorPanel.addEventListener("click", (ev) => ev.stopPropagation());
    els.colorToggle.addEventListener("click", () => {
      const panel = els.colorPanel;
      panel.hidden = !panel.hidden;
      els.colorToggle.setAttribute("aria-expanded", panel.hidden ? "false" : "true");
    });
  }
  // 基本图形种类
  if (els.shapePanel) {
    for (const btn of els.shapePanel.querySelectorAll("[data-shape]")) {
      btn.addEventListener("click", () => {
        state.shapeType = btn.dataset.shape;
        for (const x of els.shapePanel.querySelectorAll("[data-shape]")) x.classList.toggle("on", x === btn);
        setTool("shape");
      });
    }
  }

  const importPicker = document.createElement("input");
  importPicker.type = "file"; importPicker.accept = "image/png,image/jpeg,image/webp,image/gif"; importPicker.multiple = true; importPicker.hidden = true;
  page.appendChild(importPicker);
  importPicker.addEventListener("change", async () => { await importFiles(importPicker.files); importPicker.value = ""; });
  els.canvasWrap.addEventListener("dragover", (e) => { e.preventDefault(); });
  els.canvasWrap.addEventListener("drop", async (e) => { e.preventDefault(); await importFiles(e.dataTransfer.files); });
  els.toolPanel.querySelector("#noteBtn").addEventListener("click", openNoteModal);
  els.toolPanel.querySelector("#exportBtn").addEventListener("click", exportPng);
  els.toolPanel.querySelector("#eraserRadius").addEventListener("input", (e) => { state.eraserRadius = Number(e.target.value); page.querySelector("#eraserRadiusVal").textContent = e.target.value; });
  els.toolPanel.querySelector("#linkBi").addEventListener("change", (e) => { state.bidirectional = e.target.checked; });
  for (const btn of els.toolPanel.querySelectorAll("[data-align]")) btn.addEventListener("click", () => alignSelection(btn.dataset.align));
  // 标签栏
  page.querySelector("#boardNew").addEventListener("click", newBoard);
  page.querySelector("#boardRename").addEventListener("click", () => renameBoard(state.board));
  page.querySelector("#boardDelete").addEventListener("click", deleteBoard);
  page.querySelector("#exportTop").addEventListener("click", exportPng);
  page.querySelector("#zoomIn").addEventListener("click", () => { const z = Math.min(4, canvas.getZoom() * 1.15); canvas.setZoom(z); els.zoomLabel.textContent = Math.round(z * 100) + "%"; });
  page.querySelector("#zoomOut").addEventListener("click", () => { const z = Math.max(0.2, canvas.getZoom() / 1.15); canvas.setZoom(z); els.zoomLabel.textContent = Math.round(z * 100) + "%"; });
  page.querySelector("#zoomReset").addEventListener("click", () => { canvas.setZoom(1); canvas.viewportTransform = [1, 0, 0, 1, 0, 0]; canvas.requestRenderAll(); els.zoomLabel.textContent = "100%"; });
  els.linkViewBtn.addEventListener("click", () => { state.linkView = !state.linkView; applyLinkView(); updateStatus(); });
  window.addEventListener("keydown", onKeyDown);
  window.addEventListener("keyup", onKeyUp);
  window.addEventListener("pagehide", flushOnExit);
  window.addEventListener("beforeunload", flushOnExit);
  // 首次加载
  const list = await api("/api/boards?type=eval");
  state.boards = list.items || [];
  if (!state.boards.length) {
    const created = await api("/api/boards", { method: "POST", body: { type: "eval" } });
    state.boards = [created.board];
  }
  await selectBoard(state.boards[0].id);
  setTool("select");
  const cleanup = () => {
    clearTimeout(state.saveTimer);
    if (state.linkTimer) clearInterval(state.linkTimer);
    try { saveNow(); } catch (e) { /* ignore */ }
    ro.disconnect();
    window.removeEventListener("keydown", onKeyDown);
    window.removeEventListener("keyup", onKeyUp);
    window.removeEventListener("pagehide", flushOnExit);
    window.removeEventListener("beforeunload", flushOnExit);
    try { canvas.dispose(); } catch (e) { /* ignore */ }
  };
  return cleanup;
}