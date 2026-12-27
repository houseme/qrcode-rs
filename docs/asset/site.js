"use strict";

const $ = selector => document.querySelector(selector);
const $$ = selector => document.querySelectorAll(selector);
const language = $("#language");
const languages = $("#languages");
const menu = $("#menu");
const nav = $("#nav");
const options = $("#options");
const fields = options.elements;
const preview = $("#qr");
const message = $("#message");
const png = $("#png");
const svg = $("#svg");
let chinese = false;
let encoderState = "loading";

function t(en, zh) {
  return chinese ? zh : en;
}

// English is the static page and the default, regardless of browser preferences.
const englishTitle = document.title;
const description = $('meta[name="description"]');
const englishDescription = description.content;
const translations = [];
for (const [suffix, property] of [
  ["", "textContent"], ["-label", "ariaLabel"], ["-placeholder", "placeholder"], ["-alt", "alt"]
]) {
  const attr = "data-zh" + suffix;
  for (const element of $$("[" + attr + "]")) {
    translations.push({ element, property, en: element[property], zh: element.getAttribute(attr) });
  }
}

function setLanguage(lang) {
  chinese = lang === "zh-CN";
  document.documentElement.lang = lang;
  document.title = t(englishTitle, "qrcode-rs — 用 Rust 生成二维码");
  description.content = t(englishDescription, "使用 qrcode-rs 生成、渲染和扫描标准二维码及 Micro QR 码。在浏览器中体验 Rust 编码器，或快速上手 Rust 库与 qrink 命令行工具。");
  for (const { element, property, en, zh } of translations) {
    element[property] = t(en, zh);
  }
  for (const button of languages.children) {
    button.setAttribute("aria-pressed", button.lang === lang);
  }
  updatePreview();
}

function togglePanel(button, open) {
  button.setAttribute("aria-expanded", open);
  if (button === menu) nav.classList.toggle("open", open);
  else languages.hidden = !open;
}

for (const button of [menu, language]) {
  button.addEventListener("click", () => togglePanel(button, button.getAttribute("aria-expanded") === "false"));
}
for (const button of languages.children) {
  button.addEventListener("click", () => {
    setLanguage(button.lang);
    try { localStorage.setItem("qrcode-rs.language", button.lang); } catch { /* Storage is optional. */ }
    language.focus();
  });
}
document.addEventListener("click", event => {
  if (!language.contains(event.target)) togglePanel(language, false);
  if (!menu.contains(event.target)) togglePanel(menu, false);
});
document.addEventListener("keydown", event => {
  if (event.key !== "Escape") return;
  for (const button of [language, menu]) {
    if (button.getAttribute("aria-expanded") === "true") {
      togglePanel(button, false);
      button.focus();
    }
  }
});

let toastTimer;
function notify(text) {
  clearTimeout(toastTimer);
  $("#toast").textContent = text;
  toastTimer = setTimeout(() => { $("#toast").textContent = ""; }, 2200);
}

for (const button of $$("[data-copy]")) {
  button.addEventListener("click", async () => {
    const code = button.querySelector("code") || $(".editor pre:not([hidden]) code");
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.classList.add("copied");
      const icon = button.querySelector("use");
      icon.setAttribute("href", "#check");
      notify(t("Copied to clipboard", "已复制到剪贴板"));
      setTimeout(() => {
        button.classList.remove("copied");
        icon.setAttribute("href", "#copy");
      }, 1600);
    } catch {
      const range = document.createRange();
      range.selectNodeContents(code);
      window.getSelection().removeAllRanges();
      window.getSelection().addRange(range);
      notify(t("Text selected. Use your device’s copy command.", "已选中文本，请手动复制。"));
    }
  });
}

function showExample() {
  const mode = $('input[name="mode"]:checked').value;
  for (const example of ["rust", "cli"]) {
    $("#" + example + "-instructions").hidden = example !== mode;
    $("#" + example + "-code").hidden = example !== mode;
  }
  $("#filename").textContent = mode === "rust" ? "src/main.rs" : "Shell";
}
$(".modes").addEventListener("change", showExample);
showExample();

function clearPreview(reason) {
  if (preview.hasAttribute("src")) {
    URL.revokeObjectURL(preview.src);
    preview.removeAttribute("src");
  }
  preview.hidden = true;
  png.disabled = svg.disabled = true;
  message.textContent = reason;
}

function updatePreview() {
  const kind = fields.kind.value;
  for (const panel of $$(".fields")) panel.hidden = panel.id !== kind + "-fields";
  // The Wi-Fi and vCard payloads exceed the Micro QR byte capacity.
  fields.symbol.querySelector('[value="micro"]').disabled = kind !== "text";
  if (kind !== "text") fields.symbol.value = "normal";
  const micro = fields.symbol.value === "micro";
  const high = $('input[name="level"][value="H"]');
  high.disabled = micro;
  if (micro && high.checked) fields.level.value = "M";
  fields.password.disabled = fields.auth.value === "nopass";
  const text = fields.content.value;
  const size = new TextEncoder().encode(text).length;
  $(".count").textContent = size + t(size === 1 ? " byte" : " bytes", " 字节");
  if (encoderState === "loading") return;
  if (encoderState === "failed") {
    return clearPreview(t("Could not load the encoder. Check that WebAssembly is enabled.", "无法加载编码器，请检查浏览器是否支持并启用了 WebAssembly。"));
  }

  let payload = text;
  if (kind === "wifi") {
    if (!fields.ssid.value || (!fields.password.disabled && !fields.password.value)) {
      return clearPreview(t("Enter the network name and password.", "请填写网络名称和密码。"));
    }
    payload = qrEncoder.wifi(fields.ssid.value, fields.password.disabled ? "" : fields.password.value, fields.auth.value);
  } else if (kind === "vcard") {
    if (!fields.fullName.value.trim()) return clearPreview(t("Enter a contact name.", "请输入联系人姓名。"));
    payload = qrEncoder.vcard(fields.fullName.value, fields.phone.value, fields.email.value);
  }
  if (!payload) return clearPreview(t("Enter text or a URL to generate a code.", "输入文本或网址，即可生成二维码。"));

  const source = qrEncoder.render(payload, micro, fields.level.value, fields.ink.value);
  if (!source) {
    return clearPreview(micro
      ? t("Too much data for Micro QR. Try a short value such as 12345, or select QR Code.", "内容超出 Micro QR 容量。请尝试 12345 等短文本，或切换到标准二维码。")
      : t("Shorten the content or choose a lower error correction level.", "请缩短内容或降低纠错级别。"));
  }
  clearPreview("");
  preview.src = URL.createObjectURL(new Blob([source], { type: "image/svg+xml" }));
}

preview.addEventListener("load", () => {
  preview.hidden = false;
  png.disabled = svg.disabled = false;
});
preview.addEventListener("error", () => clearPreview(t("Could not display this code.", "无法显示二维码。")));
options.addEventListener("submit", event => event.preventDefault());
let usingExample = fields.content.value === fields.content.defaultValue;
options.addEventListener("input", event => {
  if (event.target === fields.content) usingExample = false;
  if (usingExample && fields.kind.value === "text") {
    fields.content.value = fields.symbol.value === "micro" ? "12345" : fields.content.defaultValue;
  }
  updatePreview();
});
options.addEventListener("reset", () => {
  usingExample = true;
  clearPreview("");
  requestAnimationFrame(updatePreview);
});

function download(url, extension) {
  const link = document.createElement("a");
  link.href = url;
  link.download = "qrcode." + extension;
  link.click();
}
svg.addEventListener("click", () => download(preview.src, "svg"));
png.addEventListener("click", () => {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = preview.naturalWidth;
  canvas.getContext("2d").drawImage(preview, 0, 0);
  canvas.toBlob(blob => {
    if (!blob) return notify(t("PNG export failed. Try SVG.", "PNG 导出失败，请尝试 SVG。"));
    const url = URL.createObjectURL(blob);
    download(url, "png");
    setTimeout(() => URL.revokeObjectURL(url), 30000);
  }, "image/png");
});

try {
  if (localStorage.getItem("qrcode-rs.language") === "zh-CN") setLanguage("zh-CN");
} catch { /* Local previews may have storage disabled. */ }

async function loadEncoder() {
  try {
    await qrEncoder({ module_or_path: Uint8Array.from(atob(qrModule), char => char.charCodeAt(0)) });
    encoderState = "ready";
  } catch {
    encoderState = "failed";
  }
  updatePreview();
}
loadEncoder();
