// Glyph Studio — original vanilla JavaScript editor. No external libraries.
(() => {
  "use strict";

  const $ = (id) => document.getElementById(id);
  const token = document.body.dataset.token || "";
  const DEFAULT_FEATURES = ["liga", "kern", "mark"];
  const FEATURE_CHOICES = ["liga", "kern", "mark", "salt"];
  const MAX_TABLE_ROWS = 600;

  const state = {
    font: null,
    glyphsByGid: new Map(),
    glyph: null,
    currentGid: null,
    layout: null,
    variations: {},
    features: new Set(DEFAULT_FEATURES),
    tool: "select",
    pointRefs: [],
    selectedPoint: -1,
    view: null,
    drag: null,
    penClick: null,
    pen: null,
    saving: false,
    saveQueued: false,
    needsRefresh: false,
    filter: "",
    lastShape: null,
  };

  const els = {
    familyName: $("family-name"),
    revisionPill: $("revision-pill"),
    saveState: $("save-state"),
    undo: $("undo"),
    redo: $("redo"),
    exportFont: $("export-font"),
    glyphList: $("glyph-list"),
    glyphCount: $("glyph-count"),
    glyphFilter: $("glyph-filter"),
    newGlyphOpen: $("new-glyph-open"),
    newGlyphForm: $("new-glyph-form"),
    newGlyphChar: $("new-glyph-char"),
    newGlyphCancel: $("new-glyph-cancel"),
    toolSelect: $("tool-select"),
    toolPen: $("tool-pen"),
    glyphTitle: $("glyph-title"),
    glyphSubtitle: $("glyph-subtitle"),
    advanceInput: $("advance-input"),
    lsbInput: $("lsb-input"),
    applyGlyphMetrics: $("apply-metrics-glyph"),
    resetGlyph: $("reset-glyph"),
    canvas: $("glyph-canvas"),
    canvasWrap: $("canvas-wrap"),
    penHint: $("pen-hint"),
    specimenText: $("specimen-text"),
    specimenSize: $("specimen-size"),
    specimenWidth: $("specimen-width"),
    specimenLeading: $("specimen-leading"),
    specimenAlign: $("specimen-align"),
    featureRow: $("feature-row"),
    specimenCanvas: $("specimen-canvas"),
    metricUpm: $("metric-upm"),
    metricAscender: $("metric-ascender"),
    metricDescender: $("metric-descender"),
    metricLinegap: $("metric-linegap"),
    metricXheight: $("metric-xheight"),
    metricCapheight: $("metric-capheight"),
    applyFontMetrics: $("apply-font-metrics"),
    axisList: $("axis-list"),
    instanceList: $("instance-list"),
    pointSelect: $("point-select"),
    pointX: $("point-x"),
    pointY: $("point-y"),
    applyPoint: $("apply-point"),
    shapingSummary: $("shaping-summary"),
    shapingBody: $("shaping-table").querySelector("tbody"),
    toast: $("toast"),
  };

  let toastTimer = 0;
  let shapeTimer = 0;
  let shapeSequence = 0;
  let refreshTimer = 0;
  let refreshing = false;

  async function api(path, options = {}) {
    const response = await fetch(path, {
      ...options,
      headers: {
        "X-Glyph-Token": token,
        ...(options.body ? { "Content-Type": "application/json" } : {}),
        ...(options.headers || {}),
      },
    });
    if (!response.ok) {
      let message = response.statusText || `HTTP ${response.status}`;
      try {
        const body = await response.json();
        if (body && typeof body.error === "string") message = body.error;
      } catch (_) {
        /* non-JSON error */
      }
      throw new Error(message);
    }
    return response;
  }

  function toast(message, isError = false) {
    els.toast.textContent = message;
    els.toast.classList.toggle("error", isError);
    els.toast.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      els.toast.hidden = true;
    }, 4200);
  }

  function setSaveState(text, mode = "quiet") {
    els.saveState.textContent = text;
    els.saveState.className = `pill ${mode}`;
  }

  function updateRevision(revision) {
    els.revisionPill.textContent = `revision ${revision}`;
  }

  async function loadState() {
    const data = await api("/api/state").then((response) => response.json());
    state.font = data;
    state.glyphsByGid = new Map(data.glyphs.map((glyph) => [glyph.gid, glyph]));
    els.familyName.textContent = `${data.family} · ${data.unitsPerEm} upm`;
    updateRevision(data.revision);
    els.undo.disabled = !data.canUndo;
    els.redo.disabled = !data.canRedo;
    els.metricUpm.value = data.unitsPerEm;
    els.metricAscender.value = data.metrics.ascender;
    els.metricDescender.value = data.metrics.descender;
    els.metricLinegap.value = data.metrics.lineGap;
    els.metricXheight.value = data.metrics.xHeight;
    els.metricCapheight.value = data.metrics.capHeight;
    renderGlyphList();
    renderAxes();
    renderInstances();
    if (state.currentGid === null || !state.glyphsByGid.has(state.currentGid)) {
      const preferred =
        data.glyphs.find((glyph) => glyph.name === "A") ||
        data.glyphs.find((glyph) => glyph.gid > 0) ||
        data.glyphs[0];
      if (preferred) await selectGlyph(preferred.gid);
    }
  }

  function renderGlyphList() {
    if (!state.font) return;
    const filter = state.filter.trim().toLowerCase();
    const items = state.font.glyphs.filter((glyph) => {
      if (!filter) return true;
      const haystack = `${glyph.gid} ${glyph.name} ${glyph.char || ""} ${glyph.codepoint || ""}`.toLowerCase();
      return haystack.includes(filter);
    });
    const fragment = document.createDocumentFragment();
    for (const glyph of items) {
      const item = document.createElement("div");
      item.className = "glyph-item";
      item.setAttribute("role", "option");
      item.tabIndex = 0;
      item.dataset.gid = String(glyph.gid);
      item.dataset.name = glyph.name;
      if (glyph.gid === state.currentGid) {
        item.classList.add("active");
        item.setAttribute("aria-selected", "true");
      }
      const char = document.createElement("span");
      char.className = "char";
      char.textContent = glyph.char && glyph.char !== " " ? glyph.char : glyph.name === "space" ? "·" : "◇";
      const gname = document.createElement("span");
      gname.className = "gname";
      gname.textContent = glyph.name;
      gname.title = glyph.name;
      const gid = document.createElement("span");
      gid.className = "gid";
      gid.textContent = `#${glyph.gid} · ${glyph.points}p`;
      item.append(char, gname, gid);
      item.addEventListener("click", () => {
        void selectGlyph(glyph.gid);
      });
      item.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          void selectGlyph(glyph.gid);
        }
      });
      fragment.appendChild(item);
    }
    els.glyphList.replaceChildren(fragment);
    els.glyphCount.textContent = `${items.length} of ${state.font.glyphs.length} glyphs`;
    const active = els.glyphList.querySelector(".glyph-item.active");
    if (active) active.scrollIntoView({ block: "nearest" });
  }

  async function selectGlyph(gid, force = false) {
    if (!force && gid === state.currentGid && state.glyph) return;
    cancelPen();
    try {
      const glyph = await api(`/api/glyph?gid=${encodeURIComponent(gid)}`).then((response) => response.json());
      state.currentGid = gid;
      state.glyph = glyph;
      state.selectedPoint = 0;
      state.drag = null;
      els.glyphTitle.textContent = glyph.name;
      const summary = state.glyphsByGid.get(gid);
      els.glyphSubtitle.textContent = summary
        ? `gid ${gid}${summary.codepoint ? ` · U+${summary.codepoint.toString(16).toUpperCase().padStart(4, "0")}` : ""}`
        : `gid ${gid}`;
      els.advanceInput.value = glyph.advance;
      els.lsbInput.value = glyph.lsb;
      refreshPointList();
      drawGlyph();
      renderGlyphList();
    } catch (error) {
      toast(`Could not load glyph: ${error.message}`, true);
    }
  }

  function refsFor(glyph) {
    const refs = [];
    (glyph.contours || []).forEach((contour, ci) => {
      refs.push({ ci, si: -1, key: "start", label: `C${ci + 1} start` });
      (contour.segments || []).forEach((segment, si) => {
        if (segment.type === "quad") {
          refs.push({ ci, si, key: "control", label: `C${ci + 1} S${si + 1} control` });
        } else if (segment.type === "cubic") {
          refs.push({ ci, si, key: "c1", label: `C${ci + 1} S${si + 1} handle 1` });
          refs.push({ ci, si, key: "c2", label: `C${ci + 1} S${si + 1} handle 2` });
        }
        refs.push({ ci, si, key: "to", label: `C${ci + 1} S${si + 1} ${segment.type} end` });
      });
    });
    return refs;
  }

  function pointOf(ref) {
    if (!state.glyph || !ref) return null;
    const contour = state.glyph.contours[ref.ci];
    if (!contour) return null;
    if (ref.key === "start") return contour.start;
    const segment = contour.segments[ref.si];
    if (!segment) return null;
    return segment[ref.key];
  }

  function setPointOf(ref, x, y) {
    if (!state.glyph || !ref) return;
    const contour = state.glyph.contours[ref.ci];
    if (!contour) return;
    if (ref.key === "start") contour.start = [x, y];
    else if (contour.segments[ref.si]) contour.segments[ref.si][ref.key] = [x, y];
  }

  function refreshPointList() {
    state.pointRefs = state.glyph ? refsFor(state.glyph) : [];
    if (state.pointRefs.length === 0) {
      state.selectedPoint = -1;
      els.pointSelect.replaceChildren(new Option("No points", ""));
      els.pointSelect.disabled = true;
      syncPointInputs();
      return;
    }
    if (state.selectedPoint < 0 || state.selectedPoint >= state.pointRefs.length) {
      state.selectedPoint = 0;
    }
    const options = state.pointRefs.map((ref, index) => new Option(ref.label, String(index)));
    els.pointSelect.replaceChildren(...options);
    els.pointSelect.disabled = false;
    els.pointSelect.value = String(state.selectedPoint);
    syncPointInputs();
  }

  function syncPointInputs() {
    const ref = state.pointRefs[state.selectedPoint];
    const point = pointOf(ref);
    if (!point) {
      els.pointX.value = "";
      els.pointY.value = "";
      els.pointX.disabled = true;
      els.pointY.disabled = true;
      els.applyPoint.disabled = true;
      return;
    }
    els.pointX.disabled = false;
    els.pointY.disabled = false;
    els.applyPoint.disabled = false;
    els.pointX.value = Math.round(point[0]);
    els.pointY.value = Math.round(point[1]);
  }

  function selectPoint(index) {
    if (index < 0 || index >= state.pointRefs.length) return;
    state.selectedPoint = index;
    els.pointSelect.value = String(index);
    syncPointInputs();
    drawGlyph();
  }

  function ensureCanvas(canvas) {
    const dpr = window.devicePixelRatio || 1;
    const width = Math.max(1, canvas.clientWidth);
    const height = Math.max(1, canvas.clientHeight);
    if (canvas.width !== Math.round(width * dpr) || canvas.height !== Math.round(height * dpr)) {
      canvas.width = Math.round(width * dpr);
      canvas.height = Math.round(height * dpr);
    }
    const ctx = canvas.getContext("2d");
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    return { ctx, width, height };
  }

  function makeGlyphView() {
    const metrics = state.font.metrics;
    const upm = state.font.unitsPerEm || 1000;
    const advance = Number(state.glyph.advance) || upm * 0.6;
    const { ctx, width, height } = ensureCanvas(els.canvas);
    const xMin = -0.12 * upm;
    const xMax = Math.max(advance + 0.14 * upm, 1.08 * upm);
    const yMin = (metrics.descender ?? -200) - 0.16 * upm;
    const yMax = (metrics.ascender ?? 800) + 0.16 * upm;
    const scale = Math.min(width / (xMax - xMin), height / (yMax - yMin)) * 0.94;
    const offsetX = (width - (xMax - xMin) * scale) / 2 - xMin * scale;
    const offsetY = (height - (yMax - yMin) * scale) / 2 + yMax * scale;
    return { ctx, width, height, scale, offsetX, offsetY, xMin, xMax, yMin, yMax };
  }

  function screenX(view, x) {
    return view.offsetX + x * view.scale;
  }
  function screenY(view, y) {
    return view.offsetY - y * view.scale;
  }
  function worldFromEvent(event) {
    const view = state.view;
    if (!view) return { x: 0, y: 0 };
    const rect = els.canvas.getBoundingClientRect();
    const sx = event.clientX - rect.left;
    const sy = event.clientY - rect.top;
    return {
      x: (sx - view.offsetX) / view.scale,
      y: (view.offsetY - sy) / view.scale,
      sx,
      sy,
    };
  }

  function traceContour(ctx, view, contour) {
    const start = contour.start;
    ctx.moveTo(screenX(view, start[0]), screenY(view, start[1]));
    for (const segment of contour.segments || []) {
      if (segment.type === "line") {
        ctx.lineTo(screenX(view, segment.to[0]), screenY(view, segment.to[1]));
      } else if (segment.type === "quad") {
        ctx.quadraticCurveTo(
          screenX(view, segment.control[0]), screenY(view, segment.control[1]),
          screenX(view, segment.to[0]), screenY(view, segment.to[1]),
        );
      } else if (segment.type === "cubic") {
        ctx.bezierCurveTo(
          screenX(view, segment.c1[0]), screenY(view, segment.c1[1]),
          screenX(view, segment.c2[0]), screenY(view, segment.c2[1]),
          screenX(view, segment.to[0]), screenY(view, segment.to[1]),
        );
      }
    }
    if (contour.closed) ctx.closePath();
  }

  function drawGlyph() {
    if (!state.font || !state.glyph) return;
    const view = makeGlyphView();
    state.view = view;
    const { ctx, width, height } = view;
    ctx.clearRect(0, 0, width, height);
    const metrics = state.font.metrics;
    const upm = state.font.unitsPerEm;

    // Fine grid every 100 units.
    ctx.lineWidth = 1;
    ctx.strokeStyle = "#161d27";
    ctx.beginPath();
    const startX = Math.ceil(view.xMin / 100) * 100;
    for (let x = startX; x <= view.xMax; x += 100) {
      const sx = Math.round(screenX(view, x)) + 0.5;
      ctx.moveTo(sx, 0);
      ctx.lineTo(sx, height);
    }
    const startY = Math.ceil(view.yMin / 100) * 100;
    for (let y = startY; y <= view.yMax; y += 100) {
      const sy = Math.round(screenY(view, y)) + 0.5;
      ctx.moveTo(0, sy);
      ctx.lineTo(width, sy);
    }
    ctx.stroke();

    // Metric guidelines.
    const guides = [
      { y: metrics.ascender, label: "asc", color: "#243044" },
      { y: metrics.capHeight, label: "cap", color: "#223040" },
      { y: metrics.xHeight, label: "x", color: "#223040" },
      { y: 0, label: "0", color: "#3a4d66" },
      { y: metrics.descender, label: "desc", color: "#243044" },
    ];
    ctx.font = "9px ui-monospace, monospace";
    ctx.textBaseline = "bottom";
    for (const guide of guides) {
      const sy = Math.round(screenY(view, guide.y)) + 0.5;
      ctx.strokeStyle = guide.color;
      ctx.beginPath();
      ctx.moveTo(0, sy);
      ctx.lineTo(width, sy);
      ctx.stroke();
      ctx.fillStyle = guide.color;
      ctx.fillText(guide.label, 5, sy - 2);
    }
    // Origin and advance.
    ctx.setLineDash([4, 4]);
    ctx.strokeStyle = "#31435a";
    ctx.beginPath();
    ctx.moveTo(screenX(view, 0), 0);
    ctx.lineTo(screenX(view, 0), height);
    ctx.moveTo(screenX(view, state.glyph.advance), 0);
    ctx.lineTo(screenX(view, state.glyph.advance), height);
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.fillStyle = "#4b5d75";
    ctx.fillText("advance", screenX(view, state.glyph.advance) + 4, 12);
    ctx.fillText("0", screenX(view, 0) + 4, height - 5);

    // Glyph outline.
    ctx.beginPath();
    for (const contour of state.glyph.contours) traceContour(ctx, view, contour);
    if (state.glyph.contours.length) {
      ctx.fillStyle = "rgba(240, 180, 41, 0.14)";
      ctx.fill();
      ctx.strokeStyle = "#f0b429";
      ctx.lineWidth = 1.4;
      ctx.stroke();
    } else {
      ctx.fillStyle = "#566274";
      ctx.font = "11px ui-monospace, monospace";
      ctx.fillText("Empty glyph — use the Pen tool to draw.", 14, height - 14);
    }

    // Control points and handles.
    ctx.lineWidth = 1;
    state.pointRefs.forEach((ref, index) => {
      const point = pointOf(ref);
      if (!point) return;
      const sx = screenX(view, point[0]);
      const sy = screenY(view, point[1]);
      const selected = index === state.selectedPoint;
      if (ref.key !== "start" && ref.key !== "to") {
        const contour = state.glyph.contours[ref.ci];
        const segment = contour.segments[ref.si];
        const segmentStart = ref.si === 0 ? contour.start : contour.segments[ref.si - 1].to;
        const from = ref.key === "c2" ? segment.to : segmentStart;
        ctx.strokeStyle = "#54647b";
        ctx.beginPath();
        ctx.moveTo(screenX(view, from[0]), screenY(view, from[1]));
        ctx.lineTo(sx, sy);
        ctx.stroke();
        ctx.fillStyle = selected ? "#f0b429" : "#6f819b";
        ctx.fillRect(sx - 3, sy - 3, 6, 6);
      } else {
        ctx.beginPath();
        ctx.arc(sx, sy, selected ? 5 : 3.5, 0, Math.PI * 2);
        ctx.fillStyle = selected ? "#f0b429" : "#9fb1c8";
        ctx.fill();
        ctx.strokeStyle = "#0d1117";
        ctx.stroke();
      }
      if (selected) {
        ctx.strokeStyle = "#ffffff";
        ctx.beginPath();
        ctx.arc(sx, sy, 7, 0, Math.PI * 2);
        ctx.stroke();
      }
    });

    // Pen preview.
    if (state.pen) {
      const contour = state.glyph.contours[state.pen.ci];
      if (contour) {
        const last = contour.segments.length
          ? contour.segments[contour.segments.length - 1].to
          : contour.start;
        ctx.setLineDash([3, 4]);
        ctx.strokeStyle = "#7aa7ff";
        ctx.beginPath();
        ctx.arc(screenX(view, contour.start[0]), screenY(view, contour.start[1]), 8, 0, Math.PI * 2);
        ctx.stroke();
        if (state.penPreview) {
          ctx.beginPath();
          ctx.moveTo(screenX(view, last[0]), screenY(view, last[1]));
          ctx.lineTo(screenX(view, state.penPreview.x), screenY(view, state.penPreview.y));
          ctx.stroke();
        }
        ctx.setLineDash([]);
      }
    }
  }

  function hitTestPoint(sx, sy) {
    const view = state.view;
    if (!view) return -1;
    let best = -1;
    let bestDistance = 12 * 12;
    state.pointRefs.forEach((ref, index) => {
      const point = pointOf(ref);
      if (!point) return;
      const dx = sx - screenX(view, point[0]);
      const dy = sy - screenY(view, point[1]);
      const distance = dx * dx + dy * dy;
      if (distance < bestDistance) {
        bestDistance = distance;
        best = index;
      }
    });
    return best;
  }

  function setTool(tool) {
    if (state.tool === "pen" && tool !== "pen") cancelPen();
    state.tool = tool;
    els.toolSelect.classList.toggle("active", tool === "select");
    els.toolPen.classList.toggle("active", tool === "pen");
    els.penHint.hidden = tool !== "pen";
    els.canvas.style.cursor = tool === "pen" ? "crosshair" : "default";
  }

  function cancelPen() {
    if (state.pen && state.glyph) {
      const contour = state.glyph.contours[state.pen.ci];
      if (contour && contour.segments.length === 0) {
        state.glyph.contours.splice(state.pen.ci, 1);
      } else if (state.pen.unsaved) {
        state.glyph.contours.splice(state.pen.ci, 1);
      }
      state.pen = null;
      state.penPreview = null;
      state.penClick = null;
      refreshPointList();
      drawGlyph();
    }
  }

  async function handlePenClick(point, drag, screenPoint) {
    if (!state.glyph) return;
    const rounded = [Math.round(point.x), Math.round(point.y)];
    if (!state.pen) {
      const contour = { start: rounded, closed: true, segments: [] };
      state.glyph.contours.push(contour);
      state.pen = {
        ci: state.glyph.contours.length - 1,
        unsaved: true,
      };
      refreshPointList();
      drawGlyph();
      return;
    }
    const contour = state.glyph.contours[state.pen.ci];
    if (!contour) {
      state.pen = null;
      return;
    }
    const last = contour.segments.length
      ? contour.segments[contour.segments.length - 1].to
      : contour.start;
    const view = state.view;
    const distanceToStart = view
      ? Math.hypot(
          screenX(view, contour.start[0]) - screenX(view, rounded[0]),
          screenY(view, contour.start[1]) - screenY(view, rounded[1]),
        )
      : Infinity;
    if (distanceToStart < 13 && contour.segments.length >= 2) {
      contour.closed = true;
      state.pen = null;
      state.penPreview = null;
      await saveGlyph();
      return;
    }
    const dragged = Math.hypot(drag.x, drag.y) > 6;
    let segment;
    if (dragged) {
      const c1 = [
        Math.round(last[0] + (rounded[0] - last[0]) * 0.25 + drag.x * 0.55),
        Math.round(last[1] + (rounded[1] - last[1]) * 0.25 + drag.y * 0.55),
      ];
      const c2 = [
        Math.round(rounded[0] - (rounded[0] - last[0]) * 0.1 + drag.x * 0.55),
        Math.round(rounded[1] - (rounded[1] - last[1]) * 0.1 + drag.y * 0.55),
      ];
      segment = { type: "cubic", c1, c2, to: rounded };
    } else {
      segment = { type: "line", to: rounded };
    }
    contour.segments.push(segment);
    contour.closed = true;
    state.pen.unsaved = true;
    refreshPointList();
    state.selectedPoint = state.pointRefs.length - 1;
    els.pointSelect.value = String(state.selectedPoint);
    syncPointInputs();
    drawGlyph();
    void screenPoint;
  }

  function attachCanvasEvents() {
    els.canvas.addEventListener("pointerdown", (event) => {
      if (!state.glyph) return;
      event.preventDefault();
      els.canvas.setPointerCapture(event.pointerId);
      const world = worldFromEvent(event);
      if (state.tool === "pen") {
        state.penClick = {
          world: { x: world.x, y: world.y },
          screen: { x: world.sx, y: world.sy },
        };
        return;
      }
      const hit = hitTestPoint(world.sx, world.sy);
      if (hit >= 0) {
        selectPoint(hit);
        state.drag = { index: hit, moved: false, pointer: event.pointerId };
      } else {
        state.selectedPoint = -1;
        els.pointSelect.value = "";
        syncPointInputs();
        drawGlyph();
      }
    });
    els.canvas.addEventListener("pointermove", (event) => {
      if (state.drag) {
        const world = worldFromEvent(event);
        const ref = state.pointRefs[state.drag.index];
        setPointOf(ref, Math.round(world.x), Math.round(world.y));
        state.drag.moved = true;
        syncPointInputs();
        drawGlyph();
      } else if (state.penClick) {
        const world = worldFromEvent(event);
        state.penPreview = { x: world.x, y: world.y };
        drawGlyph();
      }
    });
    els.canvas.addEventListener("pointerup", (event) => {
      if (state.drag) {
        const moved = state.drag.moved;
        state.drag = null;
        if (moved) void saveGlyph();
        return;
      }
      if (state.penClick) {
        const click = state.penClick;
        state.penClick = null;
        state.penPreview = null;
        const world = worldFromEvent(event);
        const drag = { x: world.x - click.world.x, y: world.y - click.world.y };
        void handlePenClick(click.world, drag, click.screen);
      }
    });
    els.canvas.addEventListener("pointercancel", () => {
      state.drag = null;
      state.penClick = null;
      state.penPreview = null;
      drawGlyph();
    });
    els.canvas.addEventListener("pointerleave", () => {
      if (state.penClick) {
        state.penPreview = null;
        drawGlyph();
      }
    });
  }

  async function saveGlyph() {
    if (!state.glyph) return;
    if (state.saving) {
      state.saveQueued = true;
      return;
    }
    state.saving = true;
    state.saveQueued = false;
    setSaveState("saving…", "warm");
    const body = {
      gid: state.currentGid,
      advance: Number(els.advanceInput.value) || 0,
      lsb: Number(els.lsbInput.value) || 0,
      contours: state.glyph.contours,
    };
    try {
      const updated = await api("/api/glyph", {
        method: "POST",
        body: JSON.stringify(body),
      }).then((response) => response.json());
      state.glyph = updated;
      state.pen = null;
      refreshPointList();
      drawGlyph();
      setSaveState("saved");
      await loadState();
      scheduleShape();
    } catch (error) {
      setSaveState("error", "warm");
      toast(`Save failed: ${error.message}`, true);
    } finally {
      state.saving = false;
      if (state.saveQueued) {
        state.saveQueued = false;
        await saveGlyph();
      }
    }
  }

  function updateFeatureRow() {
    const fragment = document.createDocumentFragment();
    for (const tag of FEATURE_CHOICES) {
      const label = document.createElement("label");
      label.className = "feature-chip";
      const input = document.createElement("input");
      input.type = "checkbox";
      input.checked = state.features.has(tag);
      input.dataset.feature = tag;
      label.classList.toggle("checked", input.checked);
      const text = document.createElement("span");
      text.textContent = tag;
      label.append(input, text);
      input.addEventListener("change", () => {
        if (input.checked) state.features.add(tag);
        else state.features.delete(tag);
        label.classList.toggle("checked", input.checked);
        scheduleShape();
      });
      fragment.appendChild(label);
    }
    els.featureRow.replaceChildren(fragment);
  }

  function renderAxes() {
    if (!state.font) return;
    const previous = state.variations;
    const variations = {};
    const fragment = document.createDocumentFragment();
    for (const axis of state.font.axes) {
      let value = previous[axis.tag];
      if (typeof value !== "number" || !Number.isFinite(value)) value = axis.default;
      value = Math.min(axis.max, Math.max(axis.min, value));
      variations[axis.tag] = value;
      const row = document.createElement("div");
      row.className = "axis-row";
      const name = document.createElement("span");
      name.className = "axis-name";
      name.textContent = axis.name;
      const input = document.createElement("input");
      input.type = "range";
      input.min = String(axis.min);
      input.max = String(axis.max);
      input.step = String(Math.max(0.001, (axis.max - axis.min) / 500));
      input.value = String(value);
      input.setAttribute("aria-label", axis.name);
      const display = document.createElement("span");
      display.className = "axis-value";
      display.textContent = formatAxisValue(value);
      input.addEventListener("input", () => {
        const next = Number(input.value);
        state.variations[axis.tag] = next;
        display.textContent = formatAxisValue(next);
        scheduleShape();
      });
      row.append(name, input, display);
      fragment.appendChild(row);
    }
    state.variations = variations;
    els.axisList.replaceChildren(fragment);
    if (state.font.axes.length === 0) {
      const empty = document.createElement("p");
      empty.className = "muted small";
      empty.textContent = "This font has no variable axes.";
      els.axisList.appendChild(empty);
    }
  }

  function renderInstances() {
    if (!state.font) return;
    const fragment = document.createDocumentFragment();
    for (const instance of state.font.instances || []) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = instance.name;
      button.addEventListener("click", () => {
        for (const coordinate of instance.coordinates) {
          state.variations[coordinate.tag] = coordinate.value;
        }
        renderAxes();
        scheduleShape();
      });
      fragment.appendChild(button);
    }
    els.instanceList.replaceChildren(fragment);
  }

  function formatAxisValue(value) {
    return Math.abs(value) >= 10 ? String(Math.round(value)) : value.toFixed(2);
  }

  function scheduleShape() {
    clearTimeout(shapeTimer);
    shapeTimer = window.setTimeout(() => {
      void shapeSpecimen();
    }, 90);
  }

  async function shapeSpecimen() {
    if (!state.font) return;
    const sequence = ++shapeSequence;
    const size = Number(els.specimenSize.value) || 42;
    const width = Number(els.specimenWidth.value) || 760;
    const leading = Number(els.specimenLeading.value) || 1.2;
    const align = els.specimenAlign.value;
    const features = [...state.features];
    const disabledFeatures = FEATURE_CHOICES.filter((tag) => !state.features.has(tag));
    try {
      const result = await api("/api/shape", {
        method: "POST",
        body: JSON.stringify({
          text: els.specimenText.value,
          size,
          width,
          lineHeight: leading,
          align,
          features,
          disabledFeatures,
          variations: state.variations,
        }),
      }).then((response) => response.json());
      if (sequence !== shapeSequence) return;
      state.layout = result;
      state.lastShape = { size, width };
      drawSpecimen();
      updateShapingInspector();
    } catch (error) {
      if (sequence === shapeSequence) toast(`Shaping failed: ${error.message}`, true);
    }
  }

  function drawSpecimen() {
    const canvas = els.specimenCanvas;
    const layout = state.layout;
    if (!layout) {
      const { ctx, width, height } = ensureCanvas(canvas);
      ctx.clearRect(0, 0, width, height);
      return;
    }
    const desiredHeight = Math.max(190, Math.min(900, layout.height + 26));
    canvas.style.height = `${desiredHeight}px`;
    const { ctx, width, height } = ensureCanvas(canvas);
    ctx.clearRect(0, 0, width, height);
    ctx.fillStyle = "#0c1016";
    ctx.fillRect(0, 0, width, height);
    ctx.strokeStyle = "#1b2430";
    ctx.lineWidth = 1;
    const scale = (state.lastShape?.size || 42) / (state.font.unitsPerEm || 1000);
    for (const line of layout.lines) {
      ctx.setLineDash([3, 5]);
      ctx.beginPath();
      ctx.moveTo(0, Math.round(line.baseline) + 0.5);
      ctx.lineTo(width, Math.round(line.baseline) + 0.5);
      ctx.stroke();
    }
    ctx.setLineDash([]);
    let drawn = 0;
    for (const line of layout.lines) {
      for (const glyph of line.glyphs) {
        const outline = layout.outlines[String(glyph.gid)];
        if (!outline || !outline.contours || outline.contours.length === 0) continue;
        const summary = state.glyphsByGid.get(glyph.gid);
        ctx.beginPath();
        for (const contour of outline.contours) {
          ctx.moveTo(glyph.x + contour.start[0] * scale, glyph.y - contour.start[1] * scale);
          for (const segment of contour.segments) {
            if (segment.type === "line") {
              ctx.lineTo(glyph.x + segment.to[0] * scale, glyph.y - segment.to[1] * scale);
            } else if (segment.type === "quad") {
              ctx.quadraticCurveTo(
                glyph.x + segment.control[0] * scale, glyph.y - segment.control[1] * scale,
                glyph.x + segment.to[0] * scale, glyph.y - segment.to[1] * scale,
              );
            } else if (segment.type === "cubic") {
              ctx.bezierCurveTo(
                glyph.x + segment.c1[0] * scale, glyph.y - segment.c1[1] * scale,
                glyph.x + segment.c2[0] * scale, glyph.y - segment.c2[1] * scale,
                glyph.x + segment.to[0] * scale, glyph.y - segment.to[1] * scale,
              );
            }
          }
          if (contour.closed) ctx.closePath();
        }
        ctx.fillStyle = summary?.mark
          ? "#6be0b0"
          : glyph.gid === state.currentGid
            ? "#f0b429"
            : "#e6ecf5";
        ctx.fill();
        drawn += 1;
      }
    }
    if (drawn === 0) {
      ctx.fillStyle = "#6b7789";
      ctx.font = "12px ui-monospace, monospace";
      ctx.fillText("Type something, or enable a feature, to shape text.", 14, 30);
    }
    ctx.fillStyle = "#607089";
    ctx.font = "9px ui-monospace, monospace";
    ctx.fillText(
      `${layout.glyphCount} glyphs · ${layout.script} · ${layout.direction} · ${Math.round(layout.contentWidth)}px`,
      10,
      height - 8,
    );
  }

  function updateShapingInspector() {
    const layout = state.layout;
    els.shapingBody.replaceChildren();
    els.shapingSummary.replaceChildren();
    if (!layout) return;
    const chips = [
      `script ${layout.script}`,
      layout.direction,
      `${layout.glyphCount} glyphs`,
      `${Math.round(layout.contentWidth)}px wide`,
      `${Math.round(layout.height)}px tall`,
    ];
    for (const text of chips) {
      const span = document.createElement("span");
      span.className = "pill";
      span.textContent = text;
      els.shapingSummary.appendChild(span);
    }
    for (const feature of state.features) {
      const span = document.createElement("span");
      span.className = "pill quiet";
      span.textContent = feature;
      els.shapingSummary.appendChild(span);
    }
    const fragment = document.createDocumentFragment();
    let rendered = 0;
    let hidden = 0;
    for (const line of layout.lines) {
      for (const glyph of line.glyphs) {
        if (rendered >= MAX_TABLE_ROWS) {
          hidden += 1;
          continue;
        }
        const summary = state.glyphsByGid.get(glyph.gid);
        const row = document.createElement("tr");
        if (summary?.mark) row.className = "mark";
        const cells = [
          String(rendered),
          String(glyph.gid),
          summary?.name || "?",
          String(glyph.cluster),
          String(Math.round(glyph.advance * 100) / 100),
          String(Math.round(glyph.x * 100) / 100),
        ];
        for (const value of cells) {
          const td = document.createElement("td");
          td.textContent = value;
          row.appendChild(td);
        }
        fragment.appendChild(row);
        rendered += 1;
      }
    }
    if (hidden > 0) {
      const note = document.createElement("p");
      note.className = "muted small";
      note.textContent = `${hidden} more glyphs not shown`;
      els.shapingSummary.appendChild(note);
    }
    els.shapingBody.replaceChildren(fragment);
  }

  async function refreshStateAndGlyph() {
    if (refreshing) return;
    refreshing = true;
    try {
      await loadState();
      if (state.currentGid !== null) {
        const glyph = await api(`/api/glyph?gid=${state.currentGid}`).then((response) => response.json());
        state.glyph = glyph;
        refreshPointList();
        drawGlyph();
      }
    } catch (error) {
      setSaveState("offline", "warm");
      void error;
    } finally {
      refreshing = false;
    }
  }

  function scheduleRefresh() {
    if (state.drag || state.penClick || state.pen || state.saving) {
      state.needsRefresh = true;
      return;
    }
    clearTimeout(refreshTimer);
    refreshTimer = window.setTimeout(() => {
      if (state.needsRefresh) state.needsRefresh = false;
      void refreshStateAndGlyph();
    }, 120);
  }

  function attachUiEvents() {
    els.glyphFilter.addEventListener("input", () => {
      state.filter = els.glyphFilter.value;
      renderGlyphList();
    });
    els.newGlyphOpen.addEventListener("click", () => {
      els.newGlyphForm.hidden = !els.newGlyphForm.hidden;
      if (!els.newGlyphForm.hidden) els.newGlyphChar.focus();
    });
    els.newGlyphCancel.addEventListener("click", () => {
      els.newGlyphForm.hidden = true;
    });
    els.newGlyphForm.addEventListener("submit", async (event) => {
      event.preventDefault();
      const chars = Array.from(els.newGlyphChar.value);
      if (chars.length !== 1) {
        toast("Enter exactly one character", true);
        return;
      }
      try {
        const glyph = await api("/api/glyph/new", {
          method: "POST",
          body: JSON.stringify({ char: chars[0] }),
        }).then((response) => response.json());
        els.newGlyphForm.hidden = true;
        els.newGlyphChar.value = "";
        await loadState();
        await selectGlyph(glyph.gid);
        toast(`Added ${glyph.name}`);
        scheduleShape();
      } catch (error) {
        toast(`Add glyph failed: ${error.message}`, true);
      }
    });
    els.toolSelect.addEventListener("click", () => setTool("select"));
    els.toolPen.addEventListener("click", () => setTool("pen"));
    els.applyGlyphMetrics.addEventListener("click", () => {
      if (!state.glyph) return;
      state.glyph.advance = Math.max(0, Math.min(65535, Number(els.advanceInput.value) || 0));
      state.glyph.lsb = Math.max(-32768, Math.min(32767, Number(els.lsbInput.value) || 0));
      els.advanceInput.value = state.glyph.advance;
      els.lsbInput.value = state.glyph.lsb;
      void saveGlyph();
    });
    els.resetGlyph.addEventListener("click", () => {
      cancelPen();
      if (state.currentGid !== null) void selectGlyph(state.currentGid, true);
    });
    els.pointSelect.addEventListener("change", () => {
      selectPoint(Number(els.pointSelect.value));
    });
    els.applyPoint.addEventListener("click", () => {
      const ref = state.pointRefs[state.selectedPoint];
      if (!ref) return;
      const x = Math.max(-32767, Math.min(32767, Number(els.pointX.value) || 0));
      const y = Math.max(-32767, Math.min(32767, Number(els.pointY.value) || 0));
      setPointOf(ref, x, y);
      drawGlyph();
      void saveGlyph();
    });
    els.applyFontMetrics.addEventListener("click", async () => {
      const body = {
        unitsPerEm: Number(els.metricUpm.value),
        ascender: Number(els.metricAscender.value),
        descender: Number(els.metricDescender.value),
        lineGap: Number(els.metricLinegap.value),
        xHeight: Number(els.metricXheight.value),
        capHeight: Number(els.metricCapheight.value),
      };
      try {
        await api("/api/metrics", { method: "POST", body: JSON.stringify(body) });
        toast("Font metrics updated");
        await loadState();
        drawGlyph();
        scheduleShape();
      } catch (error) {
        toast(`Metrics failed: ${error.message}`, true);
      }
    });
    for (const input of [els.specimenText, els.specimenSize, els.specimenWidth, els.specimenLeading]) {
      input.addEventListener("input", scheduleShape);
    }
    els.specimenAlign.addEventListener("change", scheduleShape);
    const historyAction = async (path) => {
      try {
        await api(path, { method: "POST", body: "{}" });
        await loadState();
        if (state.currentGid !== null) await selectGlyph(state.currentGid, true);
        scheduleShape();
      } catch (error) {
        toast(`History failed: ${error.message}`, true);
      }
    };
    els.undo.addEventListener("click", () => historyAction("/api/undo"));
    els.redo.addEventListener("click", () => historyAction("/api/redo"));
    els.exportFont.addEventListener("click", async () => {
      try {
        const response = await api("/api/export.ttf");
        const blob = await response.blob();
        const url = URL.createObjectURL(blob);
        const anchor = document.createElement("a");
        anchor.href = url;
        anchor.download = "GlyphSans.ttf";
        document.body.appendChild(anchor);
        anchor.click();
        anchor.remove();
        window.setTimeout(() => URL.revokeObjectURL(url), 2000);
        toast("Exported GlyphSans.ttf");
      } catch (error) {
        toast(`Export failed: ${error.message}`, true);
      }
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        cancelPen();
        setTool("select");
      }
      const modifier = event.metaKey || event.ctrlKey;
      if (modifier && event.key.toLowerCase() === "z") {
        event.preventDefault();
        if (event.shiftKey) void historyAction("/api/redo");
        else void historyAction("/api/undo");
      }
    });
    const observer = new ResizeObserver(() => {
      drawGlyph();
      if (state.layout) drawSpecimen();
    });
    observer.observe(els.canvasWrap);
    observer.observe(els.specimenCanvas.parentElement);
  }

  function attachEvents() {
    const source = new EventSource(`/api/events?token=${encodeURIComponent(token)}`);
    source.addEventListener("state", () => scheduleRefresh());
    source.addEventListener("hello", () => undefined);
    source.onerror = () => {
      setSaveState("reconnecting…", "quiet");
    };
    source.onopen = () => {
      setSaveState("live", "quiet");
    };
  }

  async function boot() {
    try {
      updateFeatureRow();
      attachUiEvents();
      attachCanvasEvents();
      await loadState();
      if (state.currentGid === null) {
        await selectGlyph(0);
      }
      await shapeSpecimen();
      attachEvents();
      setSaveState("ready");
      setTool("select");
    } catch (error) {
      const app = $("app");
      app.textContent = `Glyph Studio could not start: ${error.message}`;
      app.className = "loading";
    }
  }

  void boot();
})();
