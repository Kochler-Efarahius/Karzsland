// empty.js —— DOM 元素构造（统一空态/列表项等元素创建）
export function el(tag, cls, text) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined) node.textContent = text;
  return node;
}