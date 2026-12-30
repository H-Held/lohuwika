// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
// LoHuWiKa#046: current field viewer. Plain JavaScript, no libraries, no network.
// Board axes: x right, y down (as KiCad). Direction in degrees: 0 = +x, 90 = up on
// screen (-y), counter-clockwise.
"use strict";
(function () {
  const D = JSON.parse(document.getElementById("data").textContent);
  const NX = D.nx, NY = D.ny, NL = D.layers.length, H = D.h;
  const PER = NX * NY;

  function bytes(b64) {
    const s = atob(b64);
    const u = new Uint8Array(s.length);
    for (let i = 0; i < s.length; i++) u[i] = s.charCodeAt(i);
    return new DataView(u.buffer);
  }
  function f32(b64) {
    const d = bytes(b64), n = d.byteLength / 4, out = new Float64Array(n);
    for (let i = 0; i < n; i++) out[i] = d.getFloat32(i * 4, true);
    return out;
  }
  function i32(b64) {
    const d = bytes(b64), n = d.byteLength / 4, out = new Int32Array(n);
    for (let i = 0; i < n; i++) out[i] = d.getInt32(i * 4, true);
    return out;
  }
  const V = f32(D.v), JX = f32(D.jx), JY = f32(D.jy);
  const NET = i32(D.net), GRP = i32(D.group);
  // LoHuWiKa#037: temperature per cell and saved time; null in the tool `field`.
  const TH = D.thermal;
  const TEMP = TH ? TH.t.map(f32) : [];

  const idx = (l, ix, iy) => l * PER + iy * NX + ix;
  // Layer, column and row of cell c (inverse of idx).
  const cellXY = (c) => [Math.floor(c / PER), (c % PER) % NX, Math.floor((c % PER) / NX)];
  const cx = (ix) => D.origin[0] + (ix + 0.5) * H;
  const cy = (iy) => D.origin[1] + (iy + 0.5) * H;
  const solved = (c) => NET[c] >= 0 && !Number.isNaN(V[c]);
  const isFree = (c) => solved(c) && GRP[c] < 0;
  const mag = (c) => Math.hypot(JX[c], JY[c]);

  function cellAt(x, y) {
    const ix = Math.floor((x - D.origin[0]) / H), iy = Math.floor((y - D.origin[1]) / H);
    if (ix < 0 || iy < 0 || ix >= NX || iy >= NY) return null;
    return [ix, iy];
  }

  function segDist(px, py, x1, y1, x2, y2) {
    const dx = x2 - x1, dy = y2 - y1, L = dx * dx + dy * dy;
    let t = L > 0 ? ((px - x1) * dx + (py - y1) * dy) / L : 0;
    t = Math.max(0, Math.min(1, t));
    return Math.hypot(px - x1 - t * dx, py - y1 - t * dy);
  }

  function round(x, n) {
    const k = Math.pow(10, n);
    return Math.round(x * k) / k;
  }

  // R3: what is at (x, y) on layer l.
  function probe(l, x, y) {
    const at = cellAt(x, y);
    const out = { layer: D.layers[l], x_mm: round(x, 4), y_mm: round(y, 4), copper: false };
    if (!at) return out;
    const c = idx(l, at[0], at[1]);
    if (TH) {
      const t = TEMP[time][c];
      out.t_s = TH.times[time];
      out.t_c = Number.isNaN(t) ? null : round(t, 3);
      out.parts = TH.parts
        .filter((p) => p.layer === l && x >= p.box[0] && y >= p.box[1] && x <= p.box[2] && y <= p.box[3])
        .map((p) => ({ name: p.name, t_c: p.t_c[time] }));
    }
    if (NET[c] < 0) return out;
    out.copper = true;
    out.net = D.nets[NET[c]];
    out.v_mv = solved(c) ? round(V[c], 6) : null;
    const j = mag(c);
    out.j_a_mm2 = solved(c) ? round(j, 6) : null;
    out.dir_deg = solved(c) && j > 0
      ? round((Math.atan2(-JY[c], JX[c]) * 180 / Math.PI + 360) % 360, 3) : null;
    let width = null;
    for (const t of D.tracks) {
      if (t[0] !== l) continue;
      if (segDist(x, y, t[1], t[2], t[3], t[4]) <= t[5] / 2 + 1e-9) {
        width = width === null ? t[5] : Math.max(width, t[5]);
      }
    }
    out.track_width_mm = width;
    if (GRP[c] >= 0) {
      const g = D.groups[GRP[c]];
      out.group = { index: GRP[c], name: g.name, current_a: g.current_a };
    }
    return out;
  }

  // Free cells next to group g with the current that leaves g into them (sign: +1
  // along J, -1 against J). Sorted by cell index.
  function boundary(g, sign) {
    const flux = new Map();
    for (let c = 0; c < NL * PER; c++) {
      if (GRP[c] !== g) continue;
      const [l, ix, iy] = cellXY(c);
      const nb = [[ix + 1, iy, 1, 0], [ix - 1, iy, -1, 0], [ix, iy + 1, 0, 1], [ix, iy - 1, 0, -1]];
      for (const [jx, jy, nx, ny] of nb) {
        if (jx < 0 || jy < 0 || jx >= NX || jy >= NY) continue;
        const d = idx(l, jx, jy);
        if (!isFree(d)) continue;
        const f = Math.max(0, sign * (JX[d] * nx + JY[d] * ny)) * H * D.thickness_mm[l];
        flux.set(d, (flux.get(d) || 0) + f);
      }
    }
    return Array.from(flux.entries()).sort((a, b) => a[0] - b[0]);
  }

  // One streamline from free cell c0, along J (sign +1) or against it (-1). Ends in a pad
  // or area group (its name), or null when the flow stops or leaves the copper. Through
  // via lands it goes on to the land on another layer that passes the current on.
  function trace(c0, start, sign) {
    const [l0, x0, y0] = cellXY(c0);
    let l = l0, px = x0 + 0.5, py = y0 + 0.5;
    const pts = [[l, round(cx(px - 0.5), 4), round(cy(py - 0.5), 4)]];
    const layers = [D.layers[l]];
    const usedVias = new Set();
    const maxSteps = 8 * (NX + NY) * NL;
    for (let step = 0; step < maxSteps; step++) {
      const ix = Math.floor(px), iy = Math.floor(py);
      if (ix < 0 || iy < 0 || ix >= NX || iy >= NY) return { end: null, pts, layers };
      const c = idx(l, ix, iy);
      if (!solved(c)) return { end: null, pts, layers };
      const g = GRP[c];
      if (g >= 0 && g !== start) {
        const G = D.groups[g];
        if (G.via === null) {
          pts.push([l, round(cx(ix), 4), round(cy(iy), 4)]);
          return { end: G.name, pts, layers };
        }
        // Via: go on where the barrel feeds copper in the direction of travel.
        usedVias.add(G.via);
        let best = -1, bestI = 0;
        D.groups.forEach((o, k) => {
          if (o.via === G.via && o.layer !== G.layer && sign * o.current_a > bestI) {
            best = k;
            bestI = sign * o.current_a;
          }
        });
        if (best < 0) return { end: G.name, pts, layers };
        const out = boundary(best, sign);
        if (out.length === 0) return { end: G.name, pts, layers };
        let top = out[0];
        for (const e of out) if (e[1] > top[1]) top = e;
        const [tl, tx, ty] = cellXY(top[0]);
        l = tl;
        px = tx + 0.5;
        py = ty + 0.5;
        if (layers[layers.length - 1] !== D.layers[l]) layers.push(D.layers[l]);
        pts.push([l, round(cx(px - 0.5), 4), round(cy(py - 0.5), 4)]);
        if (usedVias.size > 16) return { end: null, pts, layers };
        continue;
      }
      // Back on the start group: the flow turned round.
      if (g === start) return { end: null, pts, layers };
      const j = mag(c);
      if (!(j > 1e-9 * D.j_max)) return { end: null, pts, layers };
      const qx = px + 0.5 * sign * JX[c] / j, qy = py + 0.5 * sign * JY[c] / j;
      const kx = Math.floor(qx), ky = Math.floor(qy);
      const inside = kx >= 0 && ky >= 0 && kx < NX && ky < NY;
      const q = inside ? idx(l, kx, ky) : -1;
      if (q >= 0 && solved(q) && NET[q] === NET[c]) {
        px = qx;
        py = qy;
      } else {
        // The step leaves the copper (corner of a track): go to the neighbour cell
        // with the largest flow out of this cell instead.
        let best = -1, bestF = 0;
        for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
          const ex = ix + dx, ey = iy + dy;
          if (ex < 0 || ey < 0 || ex >= NX || ey >= NY) continue;
          const d = idx(l, ex, ey);
          if (!solved(d) || NET[d] !== NET[c] || GRP[d] === start) continue;
          const f = sign * ((JX[c] + JX[d]) * dx + (JY[c] + JY[d]) * dy) / 2;
          if (f > bestF) { best = d; bestF = f; }
        }
        if (best < 0) return { end: null, pts, layers };
        const [, bx, by] = cellXY(best);
        px = bx + 0.5;
        py = by + 0.5;
      }
      if (step % 2 === 1) pts.push([l, round(D.origin[0] + px * H, 4), round(D.origin[1] + py * H, 4)]);
    }
    return { end: null, pts, layers };
  }

  // R4: streamlines from (current into the copper) or to (current out of it) group g,
  // seeds spread by current.
  function streamlines(g) {
    const G = D.groups[g];
    if (!(Math.abs(G.current_a) > 1e-12)) return [];
    const sign = G.current_a > 0 ? 1 : -1;
    const b = boundary(g, sign);
    const total = b.reduce((s, e) => s + e[1], 0);
    if (!(total > 0)) return [];
    const lines = [];
    let k = 0, acc = 0;
    for (let n = 0; n < D.streamlines; n++) {
      const target = (n + 0.5) / D.streamlines * total;
      while (k < b.length - 1 && acc + b[k][1] < target) { acc += b[k][1]; k++; }
      lines.push(trace(b[k][0], g, sign));
    }
    return lines;
  }

  // Drawing.
  const canvas = document.getElementById("view");
  const ctx = canvas.getContext("2d");
  const tip = document.getElementById("tip");
  let layer = Math.max(0, D.layer_current.indexOf(true));
  let logScale = true;
  // Shown state, and whether its temperature is the colour.
  let time = TH ? TH.times.length - 1 : 0;
  let showT = !!TH;
  let lines = [];
  const S = Math.max(1, Math.floor(Math.min(1200 / NX, 800 / NY)));
  canvas.width = NX * S;
  canvas.height = NY * S;
  const X = (x) => (x - D.origin[0]) / H * S;
  const Y = (y) => (y - D.origin[1]) / H * S;

  function colour(t) {
    t = Math.max(0, Math.min(1, t));
    if (t < 0.5) { const u = t * 2; return [40 + 215 * u, 90 + 165 * u, 220 + 35 * u]; }
    const u = (t - 0.5) * 2;
    return [255, 255 - 175 * u, 255 - 205 * u];
  }

  function draw() {
    const img = ctx.createImageData(NX, NY);
    const span = D.v_max_mv - D.v_min_mv;
    for (let iy = 0; iy < NY; iy++) {
      for (let ix = 0; ix < NX; ix++) {
        const c = idx(layer, ix, iy), p = (iy * NX + ix) * 4;
        let rgb;
        if (showT) {
          const t = TEMP[time][c], range = TH.max_c - TH.min_c;
          rgb = Number.isNaN(t) ? [200, 200, 200] : colour(range > 0 ? (t - TH.min_c) / range : 0.5);
        } else if (NET[c] < 0) rgb = [200, 200, 200];
        else if (!solved(c)) rgb = [150, 150, 150];
        else if (GRP[c] >= 0) rgb = [70, 70, 70];
        else rgb = colour(span > 0 ? (V[c] - D.v_min_mv) / span : 0.5);
        img.data[p] = rgb[0]; img.data[p + 1] = rgb[1]; img.data[p + 2] = rgb[2]; img.data[p + 3] = 255;
      }
    }
    const off = document.createElement("canvas");
    off.width = NX; off.height = NY;
    off.getContext("2d").putImageData(img, 0, 0);
    ctx.imageSmoothingEnabled = false;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(off, 0, 0, NX * S, NY * S);
    // Outline, zones, vias.
    ctx.lineWidth = 1;
    if (D.outline) {
      ctx.strokeStyle = "#e0c000";
      ctx.strokeRect(X(D.outline[0]), Y(D.outline[1]), X(D.outline[2]) - X(D.outline[0]), Y(D.outline[3]) - Y(D.outline[1]));
    }
    ctx.strokeStyle = "#555";
    for (const z of D.zones) {
      if (z.layer !== layer || z.points.length < 4) continue;
      ctx.beginPath();
      ctx.moveTo(X(z.points[0]), Y(z.points[1]));
      for (let i = 2; i < z.points.length; i += 2) ctx.lineTo(X(z.points[i]), Y(z.points[i + 1]));
      ctx.closePath();
      ctx.stroke();
    }
    ctx.strokeStyle = "#000";
    for (const v of D.vias) {
      ctx.beginPath();
      ctx.arc(X(v.x), Y(v.y), Math.max(2, v.size / 2 / H * S), 0, 2 * Math.PI);
      ctx.stroke();
    }
    // Arrows, thinned to one per about 14 px.
    const k = Math.max(1, Math.ceil(14 / S));
    ctx.strokeStyle = "#111";
    for (let iy = Math.floor(k / 2); iy < NY; iy += k) {
      for (let ix = Math.floor(k / 2); ix < NX; ix += k) {
        const c = idx(layer, ix, iy);
        if (!isFree(c)) continue;
        const j = mag(c);
        if (!(j > 0) || !(D.j_max > 0)) continue;
        let r = logScale ? (Math.log10(j / D.j_max) + 3) / 3 : j / D.j_max;
        r = Math.max(0, Math.min(1, r));
        if (r <= 0) continue;
        const len = r * k * S * 0.9, ux = JX[c] / j, uy = JY[c] / j;
        const x0 = (ix + 0.5) * S, y0 = (iy + 0.5) * S, x1 = x0 + ux * len, y1 = y0 + uy * len;
        ctx.beginPath();
        ctx.moveTo(x0, y0); ctx.lineTo(x1, y1);
        const hl = Math.max(2, len * 0.35);
        ctx.lineTo(x1 - hl * (ux * 0.866 - uy * 0.5), y1 - hl * (uy * 0.866 + ux * 0.5));
        ctx.moveTo(x1, y1);
        ctx.lineTo(x1 - hl * (ux * 0.866 + uy * 0.5), y1 - hl * (uy * 0.866 - ux * 0.5));
        ctx.stroke();
      }
    }
    // Streamlines: solid on this layer, dashed on others.
    ctx.lineWidth = 1.5;
    for (const ln of lines) {
      for (let i = 1; i < ln.pts.length; i++) {
        const a = ln.pts[i - 1], b = ln.pts[i];
        ctx.setLineDash(a[0] === layer && b[0] === layer ? [] : [3, 3]);
        ctx.strokeStyle = a[0] === layer ? "#00a000" : "#80c080";
        ctx.beginPath();
        ctx.moveTo(X(a[1]), Y(a[2]));
        ctx.lineTo(X(b[1]), Y(b[2]));
        ctx.stroke();
      }
    }
    ctx.setLineDash([]);
    document.getElementById("note").textContent =
      D.layer_current[layer] ? "" : "no current on " + D.layers[layer];
  }

  // Controls.
  const bar = document.getElementById("layers");
  D.layers.forEach((name, l) => {
    const b = document.createElement("button");
    b.textContent = name;
    b.className = "layer" + (l === layer ? " on" : "") + (D.layer_current[l] ? "" : " idle");
    b.addEventListener("click", () => {
      layer = l;
      Array.from(bar.children).forEach((x, i) => x.classList.toggle("on", i === l));
      draw();
    });
    bar.appendChild(b);
  });
  document.getElementById("log").addEventListener("change", (e) => { logScale = e.target.checked; draw(); });
  function legend() {
    const text = (id, s) => { document.getElementById(id).textContent = s; };
    text("lo", showT ? round(TH.min_c, 2) + " °C" : round(D.v_min_mv, 4) + " mV");
    text("hi", showT ? round(TH.max_c, 2) + " °C" : round(D.v_max_mv, 4) + " mV");
    text("ref", showT ? "" : "(0 mV: " + D.ref + ")");
    if (TH) text("time-text", timeText());
  }
  const timeText = () => (TH.times[time] === null ? "steady state" : "t = " + TH.times[time] + " s");
  let last = null;
  if (TH) {
    const slider = document.getElementById("time");
    document.getElementById("thermal").hidden = false;
    slider.max = String(TH.times.length - 1);
    slider.value = String(time);
    slider.addEventListener("input", () => {
      time = Number(slider.value);
      legend();
      // The text of the last click follows the time.
      if (last) tip.textContent = describe(probe(last[0], last[1], last[2]), lines.length);
      draw();
    });
    document.getElementById("show-t").addEventListener("change", (e) => {
      showT = e.target.checked;
      legend();
      draw();
    });
  }
  legend();

  function describe(p, n) {
    let s = p.layer + " " + p.x_mm + ", " + p.y_mm + " mm";
    if (TH && p.t_c !== undefined && p.t_c !== null) {
      s += "\nT " + p.t_c + " °C (" + timeText() + ")";
      for (const q of p.parts) s += "\n" + q.name + ": " + round(q.t_c, 3) + " °C";
    }
    if (!p.copper) return s + "\nno copper";
    s += "\nnet " + p.net;
    if (p.v_mv === null) return s + "\nnot solved (no path to a sink)";
    s += "\nV " + p.v_mv + " mV\n|J| " + p.j_a_mm2 + " A/mm²";
    if (p.dir_deg !== null) s += "\ndirection " + p.dir_deg + "°";
    if (p.track_width_mm !== null) s += "\ntrack width " + p.track_width_mm + " mm";
    if (p.group) {
      s += "\n" + p.group.name + ": " + Math.abs(p.group.current_a).toFixed(4) + " A " +
        (p.group.current_a >= 0 ? "into" : "out of") + " the copper";
      s += "\n" + n + " streamlines";
    }
    return s;
  }

  function click(l, x, y) {
    const p = probe(l, x, y);
    lines = p.group ? streamlines(p.group.index) : [];
    last = [l, x, y];
    return p;
  }

  canvas.addEventListener("click", (e) => {
    const r = canvas.getBoundingClientRect();
    const x = D.origin[0] + (e.clientX - r.left) / S * H;
    const y = D.origin[1] + (e.clientY - r.top) / S * H;
    const p = click(layer, x, y);
    draw();
    tip.textContent = describe(p, lines.length);
    tip.style.left = (e.clientX - r.left + 24) + "px";
    tip.style.top = (e.clientY - r.top + 14) + "px";
    tip.style.display = "block";
  });

  draw();

  // Scripted checks: #test=time:<index>;click:<layer>:<x>:<y>;... writes JSON into #test-out.
  const m = /^#test=(.*)$/.exec(decodeURIComponent(location.hash || ""));
  if (m) {
    const out = { layers: D.layers, clicks: [] };
    for (const cmd of m[1].split(";")) {
      const a = cmd.split(":");
      if (a[0] === "time" && TH) { time = Number(a[1]); legend(); }
      if (a[0] !== "click") continue;
      const l = D.layers.indexOf(a[1]);
      const p = click(l, Number(a[2]), Number(a[3]));
      p.lines = lines.map((ln) => ({ end: ln.end, layers: ln.layers, points: ln.pts.length }));
      p.tooltip = describe(p, lines.length);
      out.clicks.push(p);
    }
    document.getElementById("test-out").textContent = JSON.stringify(out);
    draw();
  }
})();
