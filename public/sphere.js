// Chrome's speech output cannot be analysed, so each spoken word sends a kick and syllables are simulated.
(function () {
  const TAU = Math.PI * 2;
  const NB = 8;
  const FLAT = new Float32Array(NB);

  const STOPS = [
    [0.00, [108, 63, 232]],
    [0.45, [176, 76, 214]],
    [0.72, [236, 96, 142]],
    [1.00, [255, 146, 64]],
  ];
  function grad(t) {
    t = Math.max(0, Math.min(1, t));
    for (let i = 1; i < STOPS.length; i++) {
      if (t <= STOPS[i][0]) {
        const [t0, c0] = STOPS[i - 1], [t1, c1] = STOPS[i];
        const k = (t - t0) / (t1 - t0);
        return [c0[0] + (c1[0] - c0[0]) * k, c0[1] + (c1[1] - c0[1]) * k, c0[2] + (c1[2] - c0[2]) * k];
      }
    }
    return STOPS[STOPS.length - 1][1];
  }

  // The sphere's mood (#523): the AI picks one in its answer; the colours lean towards it for a while, then come back.
  const MOOD_TINTS = { calm: [78, 190, 170], happy: [255, 202, 72], curious: [96, 156, 255], sorry: [132, 132, 164], alert: [255, 84, 84] };
  const MOOD_MS = 20000;

  class Sphere {
    constructor(canvas, count = 380) {
      this.canvas = canvas;
      this.ctx = canvas.getContext("2d");
      this.mode = "idle";
      this.rotY = 0.6; this.rotX = 0.38;
      this.velY = 0; this.velX = 0;
      this.vol = 0; this.volT = 0;
      this.cent = 0.5; this.centT = 0.5;
      this.mood = ""; this.moodUntil = 0;
      this.bands = new Float32Array(NB); this.bandsT = new Float32Array(NB);
      this.mic = null;
      this.dragging = false; this.dragged = false;
      this.dirty = true;
      // "reduce animations" of the system (#521): the sphere stays still, its colour alone follows the voice, gently
      this.still = window.matchMedia ? window.matchMedia("(prefers-reduced-motion: reduce)") : { matches: false };
      this.last = performance.now();

      this.points = [];
      const golden = Math.PI * (3 - Math.sqrt(5));
      for (let i = 0; i < count; i++) {
        const y = 1 - (i / (count - 1)) * 2;
        const r = Math.sqrt(1 - y * y);
        const th = golden * i;
        this.points.push([Math.cos(th) * r, y, Math.sin(th) * r]);
      }
      this.proj = new Float32Array(count * 5);
      this.order = new Uint16Array(count).map((_, i) => i);

      this.resize = this.resize.bind(this);
      window.addEventListener("resize", this.resize);
      if (window.ResizeObserver) new ResizeObserver(this.resize).observe(this.canvas);
      this.resize();
      this.loop = this.loop.bind(this);
      requestAnimationFrame(this.loop);
    }

    resize() {
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const rect = this.canvas.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      this.canvas.width = Math.max(1, rect.width * dpr);
      this.canvas.height = Math.max(1, rect.height * dpr);
      this.dirty = true;
    }

    setMode(mode) {
      this.mode = mode;
      if (mode !== "speaking" && !this.mic) { this.volT = 0; this.bandsT.fill(0); }
      this.dirty = true;
    }

    // mood: calm | happy | curious | sorry | alert (anything else clears the mood without error)
    setMood(mood) {
      const m = typeof mood === "string" ? mood.toLowerCase() : "";
      this.mood = MOOD_TINTS[m] ? m : "";
      this.moodUntil = this.mood ? performance.now() + MOOD_MS : 0;
      this.dirty = true;
    }

    kick(strength = 1) {
      this.volT = Math.min(1, (0.45 + 0.45 * Math.random()) * strength);
      this.centT = 0.2 + 0.6 * Math.random();
      for (let b = 0; b < NB; b++) {
        const center = this.centT * (NB - 1);
        this.bandsT[b] = Math.max(0, 1 - Math.abs(b - center) / 3.2) * (0.6 + 0.4 * Math.random());
      }
    }

    async useMic() {
      if (this.mic) return true;
      try {
        const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true } });
        const ac = new AudioContext();
        const an = ac.createAnalyser();
        an.fftSize = 1024;
        an.smoothingTimeConstant = 0.55;
        ac.createMediaStreamSource(stream).connect(an);
        this.mic = { stream, ac, an, buf: new Uint8Array(an.frequencyBinCount) };
        return true;
      } catch (_) { return false; }
    }
    stopMic() {
      if (!this.mic) return;
      this.mic.stream.getTracks().forEach((t) => t.stop());
      try { this.mic.ac.close(); } catch (_) {}
      this.mic = null;
      this.volT = 0; this.bandsT.fill(0);
    }
    readMic() {
      const { an, ac, buf } = this.mic;
      an.getByteFrequencyData(buf);
      const hz = ac.sampleRate / an.fftSize;
      const lo = Math.max(1, Math.round(90 / hz)), hi = Math.min(buf.length - 1, Math.round(4500 / hz));
      let sum = 0, wsum = 0;
      for (let i = lo; i <= hi; i++) { sum += buf[i]; wsum += buf[i] * (i - lo); }
      const mean = sum / (hi - lo + 1) / 255;
      this.volT = Math.max(0, Math.min(1, (mean - 0.06) * 3.2));
      if (sum > 0) this.centT = Math.min(1, (wsum / sum) / (hi - lo) * 2.2);
      for (let b = 0; b < NB; b++) {
        const a = Math.round(lo * Math.pow(hi / lo, b / NB)), z = Math.max(a + 1, Math.round(lo * Math.pow(hi / lo, (b + 1) / NB)));
        let m = 0;
        for (let i = a; i < z; i++) m = Math.max(m, buf[i]);
        this.bandsT[b] = Math.max(0, (m / 255 - 0.25) * 1.6);
      }
    }

    attachDrag(el) {
      let lx = 0, ly = 0, sx = 0, sy = 0, lt = 0;
      el.addEventListener("pointerdown", (e) => {
        this.dragging = true; this.dragged = false;
        sx = lx = e.clientX; sy = ly = e.clientY; lt = performance.now();
        this.velX = this.velY = 0;
        el.setPointerCapture(e.pointerId);
      });
      el.addEventListener("pointermove", (e) => {
        if (!this.dragging) return;
        const now = performance.now(), dt = Math.max(1, now - lt) / 1000;
        const dx = e.clientX - lx, dy = e.clientY - ly;
        this.rotY -= dx * 0.01;
        this.rotX = Math.max(-1.3, Math.min(1.3, this.rotX + dy * 0.01));
        const cap = (v) => Math.max(-6, Math.min(6, v));
        this.velY = cap((-dx * 0.01) / dt); this.velX = cap((dy * 0.01) / dt);
        lx = e.clientX; ly = e.clientY; lt = now;
        if (Math.abs(e.clientX - sx) + Math.abs(e.clientY - sy) > 5) this.dragged = true;
        this.dirty = true;
      });
      const end = () => {
        this.dragging = false;
        if (performance.now() - lt > 80) this.velX = this.velY = 0;
      };
      el.addEventListener("pointerup", end);
      el.addEventListener("pointercancel", end);
    }
    consumeDrag() { const d = this.dragged; this.dragged = false; return d; }

    loop(now) {
      requestAnimationFrame(this.loop);
      const dt = Math.min(0.05, (now - this.last) / 1000);
      this.last = now;
      if (document.hidden) return;
      if (this.mood && now > this.moodUntil) { this.mood = ""; this.dirty = true; }

      if (this.mic) this.readMic();
      else {
        this.volT *= Math.pow(0.02, dt);
        for (let b = 0; b < NB; b++) this.bandsT[b] *= Math.pow(0.03, dt);
        if (this.mode === "speaking" && Math.random() < dt * 7) this.kick(0.55);
      }

      const before = this.vol + this.cent + this.rotX + this.rotY;
      const ease = (v, t, up, down) => v + (t - v) * Math.min(1, dt * (t > v ? up : down));
      this.vol = ease(this.vol, this.volT, 20, 8);
      this.cent = ease(this.cent, this.centT, 6, 6);
      let bandMove = 0;
      for (let b = 0; b < NB; b++) {
        const nb = ease(this.bands[b], this.bandsT[b], 18, 7);
        bandMove += Math.abs(nb - this.bands[b]);
        this.bands[b] = nb;
      }
      if (this.still.matches) this.velX = this.velY = 0;
      if (!this.dragging && (Math.abs(this.velY) > 0.01 || Math.abs(this.velX) > 0.01)) {
        this.rotY += this.velY * dt;
        this.rotX = Math.max(-1.3, Math.min(1.3, this.rotX + this.velX * dt));
        const f = Math.pow(0.05, dt);
        this.velY *= f; this.velX *= f;
      }
      const moved = Math.abs(this.vol + this.cent + this.rotX + this.rotY - before) > 1e-4 || bandMove > 1e-4;
      if (moved || this.dirty) { this.dirty = false; this.draw(); } // No redraw while still, to save CPU.
    }

    draw() {
      const { ctx, canvas, points, proj, order } = this;
      const still = this.still.matches, bands = still ? FLAT : this.bands;
      const W = canvas.width, H = canvas.height;
      ctx.clearRect(0, 0, W, H);
      const v = this.vol;
      const R0 = Math.min(W, H) * 0.34;
      const R = R0 * (still ? 1 : 1 + 0.13 * v);
      const cx = W / 2, cy = H / 2;
      const cosY = Math.cos(this.rotY), sinY = Math.sin(this.rotY);
      const cosX = Math.cos(this.rotX), sinX = Math.sin(this.rotX);

      const tint = this.mood ? MOOD_TINTS[this.mood] : null;
      const mix = (c) => tint ? [c[0] + (tint[0] - c[0]) * 0.6, c[1] + (tint[1] - c[1]) * 0.6, c[2] + (tint[2] - c[2]) * 0.6] : c;
      const halo = ctx.createRadialGradient(cx, cy, 0, cx, cy, R * 1.1);
      const [hr, hg, hb] = mix(grad(this.cent));
      const hA = 0.08 + 0.18 * v;
      halo.addColorStop(0, `rgba(${hr | 0},${hg | 0},${hb | 0},${hA})`);
      halo.addColorStop(1, "rgba(255,255,255,0)");
      ctx.fillStyle = halo;
      ctx.beginPath(); ctx.arc(cx, cy, R * 1.1, 0, TAU); ctx.fill();

      for (let i = 0; i < points.length; i++) {
        const [x, y, z] = points[i];
        const rx = x * cosY + z * sinY;
        const rz = -x * sinY + z * cosY;
        const ry = y * cosX - rz * sinX;
        const rz2 = y * sinX + rz * cosX;
        const persp = 1 / (1 + rz2 / 3.2);
        const k = i * 5;
        proj[k] = rx * persp; proj[k + 1] = ry * persp; proj[k + 2] = rz2; proj[k + 3] = persp; proj[k + 4] = Math.abs(rz2);
      }
      order.sort((i, j) => proj[j * 5 + 2] - proj[i * 5 + 2]);

      const base = R0 * 0.05;
      for (let n = 0; n < order.length; n++) {
        const k = order[n] * 5;
        const ux = proj[k], uy = proj[k + 1];
        const front = Math.min(1, Math.max(0, 0.5 - proj[k + 2] / 2));
        const rim = Math.min(1, Math.sqrt(ux * ux + uy * uy));
        const bp = Math.max(0, Math.min(NB - 1.001, (0.5 - uy / 2) * (NB - 1)));
        const b0 = bp | 0, bf = bp - b0;
        const band = bands[b0] * (1 - bf) + bands[b0 + 1] * bf;

        const x = cx + ux * R, y = cy + uy * R;
        const len = base * proj[k + 3] * (0.4 + 0.8 * rim) * (1 + 0.8 * band);
        const wid = len * (0.34 + (still ? 0 : 0.1 * v)) * (0.55 + 0.45 * proj[k + 4]);
        const ang = Math.atan2(uy, ux);

        const g = 0.5 + 0.7 * (ux - uy) / 2;
        const [cr, cg, cb] = mix(grad(g + (this.cent - g) * 0.6 * v + 0.25 * band));
        ctx.globalAlpha = (0.12 + 0.88 * front) * (0.2 + 0.8 * rim * rim) * (0.88 + 0.12 * v);
        ctx.fillStyle = `rgb(${cr | 0},${cg | 0},${cb | 0})`;
        ctx.beginPath();
        ctx.ellipse(x, y, len, Math.max(0.6, wid), ang, 0, TAU);
        ctx.fill();
      }
      ctx.globalAlpha = 1;
    }
  }

  window.JarvisSphere = Sphere;
})();
