// num-field.js —— 数值控件：滑块 + 数字输入 + 两侧 ±1 / ±0.1
// 概率字段按 0–1 存值、显示百分比；按钮与方向键以「显示单位」调整。
const clamp = (v, min, max) => Math.min(max, Math.max(min, v));
const roundTo = (v, decimals) => {
  const f = Math.pow(10, decimals);
  return Math.round(v * f) / f;
};

class NumField extends HTMLElement {
  static get observedAttributes() {
    return ["value", "min", "max", "step", "decimals", "unit", "percent", "label", "disabled"];
  }

  constructor() {
    super();
    this._value = 0;
    this._built = false;
    this._attrs = {};
  }

  connectedCallback() {
    if (!this._built) this._build();
    this._readAttrs();
    this._value = this._clamp(parseFloat(this.getAttribute("value") || "0") || 0);
    this._sync();
  }

  attributeChangedCallback() {
    if (!this._built) return;
    this._readAttrs();
    if (this.hasAttribute("value")) {
      const next = this._clamp(parseFloat(this.getAttribute("value")) || 0);
      if (Number.isFinite(next)) this._value = next;
    }
    this._sync();
  }

  get value() { return this._value; }
  set value(v) {
    const next = this._clamp(Number(v));
    if (!Number.isFinite(next)) return;
    this._value = next;
    this._sync();
  }

  _readAttrs() {
    const a = this.attributes;
    const num = (name, fallback) => (a[name] ? parseFloat(a[name].value) : fallback);
    this._attrs = {
      min: num("min", 0),
      max: num("max", 100),
      step: num("step", 1) || 1,
      decimals: a.decimals ? parseInt(a.decimals.value, 10) : 2,
      unit: a.unit ? a.unit.value : "",
      percent: this.hasAttribute("percent"),
      label: a.label ? a.label.value : "",
      disabled: this.hasAttribute("disabled")
    };
  }

  _clamp(v) {
    const { min, max, decimals, percent } = this._attrs || { min: 0, max: 100, decimals: 2, percent: false };
    if (!Number.isFinite(v)) return min;
    // 概率按「显示百分比两位小数」保留 4 位，避免 62.35% 被截成 62.00%
    const precision = percent ? decimals + 2 : decimals;
    return roundTo(clamp(v, min, max), precision);
  }

  _displayDelta(delta) {
    return this._attrs.percent ? delta / 100 : delta;
  }

  _fmt(v) {
    const { percent, decimals } = this._attrs;
    const shown = percent ? v * 100 : v;
    return shown.toFixed(decimals) + (percent ? "%" : "");
  }

  _parse(text) {
    const { percent, unit } = this._attrs;
    let t = String(text).trim().replace(/\s+/g, "").replace(/[%％]/g, "");
    if (unit) t = t.split(unit).join("");
    const n = parseFloat(t.replace(",", "."));
    if (!Number.isFinite(n)) return null;
    return percent ? n / 100 : n;
  }

  _build() {
    this.innerHTML =
      '<div class="nf">' +
        '<div class="nf-head"><span class="nf-label"></span><span class="nf-unit"></span></div>' +
        '<div class="nf-row">' +
          '<button type="button" class="nf-step" data-delta="-1" aria-label="减 1">−1</button>' +
          '<button type="button" class="nf-step" data-delta="-0.1" aria-label="减 0.1">−.1</button>' +
          '<input class="nf-slider" type="range">' +
          '<button type="button" class="nf-step" data-delta="0.1" aria-label="加 0.1">+.1</button>' +
          '<button type="button" class="nf-step" data-delta="1" aria-label="加 1">+1</button>' +
          '<input class="nf-num" type="text" inputmode="decimal" spellcheck="false">' +
        '</div>' +
      '</div>';

    this._root = this.querySelector(".nf");
    this._label = this.querySelector(".nf-label");
    this._unit = this.querySelector(".nf-unit");
    this._slider = this.querySelector(".nf-slider");
    this._num = this.querySelector(".nf-num");

    for (const btn of this.querySelectorAll(".nf-step")) {
      const delta = parseFloat(btn.dataset.delta);
      const apply = () => this._commit(this._value + this._displayDelta(delta));
      let holdTimer = null;
      let repeatTimer = null;
      const stopHold = () => {
        if (holdTimer) { clearTimeout(holdTimer); holdTimer = null; }
        if (repeatTimer) { clearInterval(repeatTimer); repeatTimer = null; }
      };
      // 长按：先单步，380ms 后以 70ms 间隔连续调整
      btn.addEventListener("pointerdown", (ev) => {
        if (btn.disabled) return;
        ev.preventDefault();
        apply();
        holdTimer = setTimeout(() => { repeatTimer = setInterval(apply, 70); }, 380);
      });
      btn.addEventListener("pointerup", stopHold);
      btn.addEventListener("pointerleave", stopHold);
      btn.addEventListener("pointercancel", stopHold);
      // 键盘触发（Enter/Space）不会触发 pointerdown
      btn.addEventListener("click", (ev) => {
        if (ev.detail === 0) apply();
      });
    }
    this._slider.addEventListener("input", () => {
      this._value = this._clamp(parseFloat(this._slider.value));
      this._num.value = this._fmt(this._value);
      this.dispatchEvent(new CustomEvent("input", { detail: { value: this._value }, bubbles: true }));
    });
    this._slider.addEventListener("change", () => this._commit(this._value));
    this._num.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") { this._commit(this._parse(this._num.value)); this._num.blur(); }
      else if (ev.key === "Escape") { this._num.value = this._fmt(this._value); this._num.blur(); }
      else if (ev.key === "ArrowUp" || ev.key === "ArrowDown") {
        ev.preventDefault();
        const dir = ev.key === "ArrowUp" ? 1 : -1;
        const displayedStep = ev.shiftKey ? this._attrs.step : 0.1;
        this._commit(this._value + dir * this._displayDelta(displayedStep));
      }
    });
    this._num.addEventListener("blur", () => this._commit(this._parse(this._num.value)));
    this._built = true;
  }

  _flashInvalid() {
    if (!this._root) return;
    this._root.classList.add("nf-error");
    clearTimeout(this._errorTimer);
    this._errorTimer = setTimeout(() => this._root.classList.remove("nf-error"), 900);
    this.dispatchEvent(new CustomEvent("invalid", { detail: { value: this._value }, bubbles: true }));
  }

  _commit(next) {
    if (next === null || !Number.isFinite(next)) {
      this._num.value = this._fmt(this._value);
      this._flashInvalid();
      return;
    }
    const value = this._clamp(next);
    const changed = value !== this._value;
    this._value = value;
    this._sync();
    if (changed) {
      this.setAttribute("value", String(value));
      this.dispatchEvent(new CustomEvent("change", { detail: { value }, bubbles: true }));
    }
  }

  _sync() {
    const { min, max, step, percent, label, unit, disabled } = this._attrs;
    if (!this._root) return;
    this._label.textContent = label;
    this._label.style.display = label ? "" : "none";
    this._unit.textContent = unit;
    this._unit.style.display = unit ? "" : "none";
    this._slider.min = String(min);
    this._slider.max = String(max);
    this._slider.step = String(percent ? Math.pow(10, -(this._attrs.decimals + 2)) : step);
    this._slider.value = String(this._value);
    this._num.value = this._fmt(this._value);
    this._num.disabled = !!disabled;
    this._slider.disabled = !!disabled;
    for (const btn of this.querySelectorAll(".nf-step")) btn.disabled = !!disabled;
    this._root.setAttribute("aria-label", label || "数值");
  }
}

if (!customElements.get("num-field")) {
  customElements.define("num-field", NumField);
}

export { NumField };