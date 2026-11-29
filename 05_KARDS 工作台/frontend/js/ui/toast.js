// toast.js —— 顶部/底部状态提示（本地实现，无第三方）
let seq = 0;

export function toast(message, type = "ok", ms = 3400) {
  const wrap = document.getElementById("toasts");
  if (!wrap) return null;
  const id = "t" + ++seq;
  const node = document.createElement("div");
  node.className = "toast" + (type === "ok" ? "" : " " + type);
  node.id = id;
  node.innerHTML = '<span class="t-dot"></span><span class="t-msg"></span>';
  node.querySelector(".t-msg").textContent = String(message);
  wrap.appendChild(node);
  const timer = setTimeout(() => {
    node.style.opacity = "0";
    node.style.transform = "translateY(4px)";
    setTimeout(() => node.remove(), 160);
  }, Math.max(1200, ms));
  node.addEventListener("click", () => { clearTimeout(timer); node.remove(); });
  return id;
}
