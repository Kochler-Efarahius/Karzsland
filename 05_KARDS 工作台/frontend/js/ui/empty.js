// empty.js —— 页面骨架与占位（统一留白与空态）
export function el(tag, cls, text) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined) node.textContent = text;
  return node;
}

export function renderScaffold(view, { eyebrow, title, desc, actions = [], body }) {
  view.innerHTML = "";
  const page = el("section", "page");
  const head = el("div", "page-head");
  if (eyebrow) head.appendChild(el("div", "eyebrow", eyebrow));
  head.appendChild(el("h1", "", title));
  if (desc) head.appendChild(el("p", "desc", desc));
  if (actions.length) {
    const box = el("div", "actions");
    for (const a of actions) {
      const btn = el("button", "btn" + (a.primary ? " primary" : ""), a.label);
      if (a.disabled) btn.disabled = true;
      if (a.onClick) btn.addEventListener("click", a.onClick);
      box.appendChild(btn);
    }
    head.appendChild(box);
  }
  page.appendChild(head);
  if (body) page.appendChild(body);
  view.appendChild(page);
  return page;
}

export function renderPlaceholder(view, { eyebrow, title, desc, stage, bullets = [] }) {
  const body = el("div", "panel");
  const head = el("div", "panel-head");
  head.appendChild(el("h2", "", stage + " 待实现"));
  head.appendChild(el("span", "hint", "P1 已建立页面骨架与路由"));
  body.appendChild(head);
  const list = el("div", "statuslist");
  for (const line of bullets) {
    const row = el("div", "row");
    row.appendChild(el("span", "", line));
    row.appendChild(el("span", "pill", "计划"));
    list.appendChild(row);
  }
  body.appendChild(list);
  return renderScaffold(view, { eyebrow, title, desc, body });
}