// modal.js —— 轻量模态框 / 确认框（无第三方）
import { el } from "./empty.js";

export function openModal({ title, body, footer, className = "", onClose = null }) {
  const backdrop = el("div", "modal-backdrop");
  const panel = el("div", "modal " + className);
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-modal", "true");
  panel.setAttribute("aria-label", title || "对话框");
  panel.tabIndex = -1;
  const head = el("div", "modal-head");
  head.appendChild(el("h2", "", title || ""));
  const close = el("button", "iconbtn", "×");
  close.type = "button";
  close.setAttribute("aria-label", "关闭");
  head.appendChild(close);
  panel.appendChild(head);
  const bodyNode = el("div", "modal-body");
  if (body) bodyNode.appendChild(body);
  panel.appendChild(bodyNode);
  const foot = el("div", "modal-foot");
  for (const item of footer || []) {
    const btn = el("button", "btn" + (item.primary ? " primary" : ""), item.label);
    btn.type = "button";
    if (item.onClick) btn.addEventListener("click", () => item.onClick(closeAll));
    foot.appendChild(btn);
  }
  panel.appendChild(foot);
  backdrop.appendChild(panel);
  document.body.appendChild(backdrop);
  const onKey = (ev) => { if (ev.key === "Escape") closeAll(); };
  document.addEventListener("keydown", onKey);
  function closeAll() {
    document.removeEventListener("keydown", onKey);
    backdrop.remove();
    if (onClose) onClose();
  }
  close.addEventListener("click", closeAll);
  backdrop.addEventListener("click", (ev) => { if (ev.target === backdrop) closeAll(); });
  requestAnimationFrame(() => {
    const focusable = panel.querySelector("button, [href], input, textarea, select");
    (focusable || panel).focus();
  });
  return { root: backdrop, body: bodyNode, close: closeAll };
}

export function confirmDialog({ title = "确认", message = "", okText = "确定", cancelText = "取消", danger = false }) {
  return new Promise((resolve) => {
    let settled = false;
    const finish = (value, close) => {
      if (settled) return;
      settled = true;
      close();
      resolve(value);
    };
    const body = el("div", "confirm-body", message);
    openModal({
      title,
      body,
      footer: [
        { label: cancelText, onClick: (close) => finish(false, close) },
        { label: okText, primary: !danger, onClick: (close) => finish(true, close) },
      ],
      onClose: () => {
        if (!settled) {
          settled = true;
          resolve(false);
        }
      },
    });
  });
}