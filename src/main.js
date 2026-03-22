const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const listEl = document.querySelector("#clipboard-list");
const emptyEl = document.querySelector("#empty-state");

function truncate(value, max = 140) {
  return value.length > max ? `${value.slice(0, max)}...` : value;
}

async function renderClipboard() {
  const entries = await invoke("get_clipboard_history");
  listEl.innerHTML = "";

  if (!entries.length) {
    emptyEl.hidden = false;
    return;
  }

  emptyEl.hidden = true;

  entries.forEach((entry, index) => {
    const button = document.createElement("button");
    button.className = "clip-item";
    button.type = "button";
    button.title = entry;
    button.innerHTML = `
      <span class="clip-index">${index + 1}</span>
      <span class="clip-text">${truncate(entry)}</span>
    `;

    button.addEventListener("click", async () => {
      await invoke("select_clipboard_entry", { index });
    });

    listEl.appendChild(button);
  });
}

window.addEventListener("keydown", async (event) => {
  if (event.key === "Escape") {
    await invoke("hide_popup");
  }
});

window.addEventListener("DOMContentLoaded", async () => {
  await renderClipboard();
  await listen("clipboard-updated", async () => {
    await renderClipboard();
  });
});
