// Glyph Studio bootstrap. The full editor is loaded in stages.
(() => {
  "use strict";
  const token = document.body.dataset.token;
  const app = document.getElementById("app");
  const api = async (path, options = {}) => {
    const response = await fetch(path, {
      ...options,
      headers: {
        "X-Glyph-Token": token,
        ...(options.body ? { "Content-Type": "application/json" } : {}),
        ...(options.headers || {}),
      },
    });
    if (!response.ok) {
      let message = response.statusText;
      try { message = (await response.json()).error || message; } catch (_) {}
      throw new Error(message);
    }
    return response;
  };
  api("/api/state")
    .then((response) => response.json())
    .then((state) => {
      app.innerHTML = "";
      const shell = document.createElement("main");
      shell.className = "loading";
      shell.textContent = `${state.family} · ${state.glyphCount} glyphs · ${state.axes.length} axes`;
      app.appendChild(shell);
    })
    .catch((error) => {
      app.textContent = `Glyph Studio could not start: ${error.message}`;
    });
})();
