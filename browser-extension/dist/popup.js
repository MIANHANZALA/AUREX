"use strict";
const statusEl = document.getElementById("status");
const toggleEl = document.getElementById("toggle");
const minSizeEl = document.getElementById("min-size");
const extensionsEl = document.getElementById("extensions");
const pingBtn = document.getElementById("ping");
async function init() {
    const config = await chrome.storage.local.get({ enabled: true, minFileSize: 0, extensions: "" });
    toggleEl.checked = Boolean(config.enabled);
    minSizeEl.value = String(config.minFileSize);
    extensionsEl.value = String(config.extensions);
}
async function save() {
    await chrome.storage.local.set({ enabled: toggleEl.checked, minFileSize: Math.max(0, Number(minSizeEl.value) || 0), extensions: extensionsEl.value });
    statusEl.textContent = "Settings saved.";
}
toggleEl.addEventListener("change", () => void save());
minSizeEl.addEventListener("change", () => void save());
extensionsEl.addEventListener("change", () => void save());
pingBtn.addEventListener("click", () => {
    statusEl.textContent = "Checking AUREX native host…";
    chrome.runtime.sendMessage({ type: "ping_host" }, res => { statusEl.textContent = res?.ok ? `Connected (v${res.response?.payload?.version ?? "0.1.0"})` : "Native host offline or not registered."; });
});
void init();
