<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import type { BitAvatarActivity, BitAvatarState } from './bitAvatarChoreography';

  export type { BitAvatarActivity, BitAvatarState };

  export let size = 36;
  export let state: BitAvatarState = 'idle';
  export let activity: BitAvatarActivity = 'none';
  export let framed = false;
  export let interactive = false;
  export let label = '';

  type Vec3 = [number, number, number];
  type Rgb = [number, number, number];

  interface TriIndex {
    a: number;
    b: number;
    c: number;
    edges: [number, number][];
  }

  let wrapEl: HTMLSpanElement | null = null;
  let canvasEl: HTMLCanvasElement | null = null;
  let rafId = 0;
  let visible = true;
  let docVisible = true;
  let reducedMotion = false;
  let pointerHover = false;
  let targetTiltX = 0;
  let targetTiltY = 0;
  let smoothTiltX = 0;
  let smoothTiltY = 0;

  // Smoothly interpolated state weights
  let mixListening = 0;
  let mixThinking = 0;
  let mixYes = 0;
  let mixNo = 0;

  // Smoothly interpolated activity weights
  const actWeights: Record<Exclude<BitAvatarActivity, 'none'>, number> = {
    searching: 0,
    installing_core: 0,
    syncing_card: 0,
    scanning: 0,
    patching: 0,
    enriching: 0,
    quarantine: 0,
  };

  let animPhase = 0;
  let outerSpinY = 0.55;
  let outerSpinX = 0.42;
  let innerSpinY = -0.3;
  let innerSpinZ = 0.25;
  let lastTime = 0;

  const PHI = (1 + Math.sqrt(5)) / 2;
  const ICO_SCALE = 0.28 / Math.hypot(1, PHI);
  const ICO_VERTS: Vec3[] = (
    [
      [-1, PHI, 0],
      [1, PHI, 0],
      [-1, -PHI, 0],
      [1, -PHI, 0],
      [0, -1, PHI],
      [0, 1, PHI],
      [0, -1, -PHI],
      [0, 1, -PHI],
      [PHI, 0, -1],
      [PHI, 0, 1],
      [-PHI, 0, -1],
      [-PHI, 0, 1],
    ] as Vec3[]
  ).map(([x, y, z]) => [x * ICO_SCALE, y * ICO_SCALE, z * ICO_SCALE]);

  const RAW_ICO_FACES: [number, number, number][] = [
    [0, 11, 5],
    [0, 5, 1],
    [0, 1, 7],
    [0, 7, 10],
    [0, 10, 11],
    [1, 5, 9],
    [5, 11, 4],
    [11, 10, 2],
    [10, 7, 6],
    [7, 1, 8],
    [3, 9, 4],
    [3, 4, 2],
    [3, 2, 6],
    [3, 6, 8],
    [3, 8, 9],
    [4, 9, 5],
    [2, 4, 11],
    [6, 2, 10],
    [8, 6, 7],
    [9, 8, 1],
  ];

  function ensureOutward(
    verts: Vec3[],
    [ia, ib, ic]: [number, number, number],
  ): [number, number, number] {
    const a = verts[ia];
    const b = verts[ib];
    const c = verts[ic];
    const ux = b[0] - a[0],
      uy = b[1] - a[1],
      uz = b[2] - a[2];
    const vx = c[0] - a[0],
      vy = c[1] - a[1],
      vz = c[2] - a[2];
    const nx = uy * vz - uz * vy;
    const ny = uz * vx - ux * vz;
    const nz = ux * vy - uy * vx;
    const cx = (a[0] + b[0] + c[0]) / 3;
    const cy = (a[1] + b[1] + c[1]) / 3;
    const cz = (a[2] + b[2] + c[2]) / 3;
    return nx * cx + ny * cy + nz * cz < 0 ? [ia, ic, ib] : [ia, ib, ic];
  }

  const ICO_FACES = RAW_ICO_FACES.map((f) => ensureOutward(ICO_VERTS, f));

  function buildStellaVerts(baseR: number, spikeS: number): Vec3[] {
    const verts: Vec3[] = [
      [baseR, 0, 0],
      [-baseR, 0, 0],
      [0, baseR, 0],
      [0, -baseR, 0],
      [0, 0, baseR],
      [0, 0, -baseR],
    ];
    for (const sx of [-1, 1]) {
      for (const sy of [-1, 1]) {
        for (const sz of [-1, 1]) {
          verts.push([sx * spikeS, sy * spikeS, sz * spikeS]);
        }
      }
    }
    return verts;
  }

  const STELLA_INIT_VERTS = buildStellaVerts(0.49, 0.47);
  const STELLA_TRIS: TriIndex[] = (() => {
    const tris: TriIndex[] = [];
    let apexIdx = 6;
    for (const sx of [-1, 1]) {
      const ix = sx > 0 ? 0 : 1;
      for (const sy of [-1, 1]) {
        const iy = sy > 0 ? 2 : 3;
        for (const sz of [-1, 1]) {
          const iz = sz > 0 ? 4 : 5;
          const ia = apexIdx++;
          for (const raw of [
            [ia, ix, iy],
            [ia, iy, iz],
            [ia, iz, ix],
          ] as [number, number, number][]) {
            const [a, b, c] = ensureOutward(STELLA_INIT_VERTS, raw);
            tris.push({
              a,
              b,
              c,
              edges: [
                [a, b],
                [b, c],
                [c, a],
              ],
            });
          }
        }
      }
    }
    return tris;
  })();

  function lerp(a: number, b: number, t: number): number {
    return a + (b - a) * t;
  }

  function lerpRgb(a: Rgb, b: Rgb, t: number): Rgb {
    return [
      Math.round(lerp(a[0], b[0], t)),
      Math.round(lerp(a[1], b[1], t)),
      Math.round(lerp(a[2], b[2], t)),
    ];
  }

  function rotateVec(v: Vec3, rx: number, ry: number, rz: number): Vec3 {
    const cx = Math.cos(rx),
      sx = Math.sin(rx);
    const cy = Math.cos(ry),
      sy = Math.sin(ry);
    const cz = Math.cos(rz),
      sz = Math.sin(rz);

    const y1 = v[1] * cx - v[2] * sx;
    const z1 = v[1] * sx + v[2] * cx;
    const x1 = v[0];

    const x2 = x1 * cy + z1 * sy;
    const z2 = -x1 * sy + z1 * cy;

    const x3 = x2 * cz - y1 * sz;
    const y3 = x2 * sz + y1 * cz;
    return [x3, y3, z2];
  }

  function project(v: Vec3, half: number, floatY: number, scalePx: number, camDist: number): [number, number] {
    const p = camDist / (camDist - v[2]);
    return [half + v[0] * scalePx * p, half + floatY - v[1] * scalePx * p];
  }

  function renderFrame(now: number) {
    if (!canvasEl) return;
    const ctx = canvasEl.getContext('2d');
    if (!ctx) return;

    const dt = lastTime ? Math.min(0.05, (now - lastTime) / 1000) : 0.016;
    lastTime = now;

    // Smoothly blend state and activity weights
    const blend = 1 - Math.exp(-dt * 9);
    mixListening = lerp(mixListening, state === 'listening' ? 1 : 0, blend);
    mixThinking = lerp(mixThinking, state === 'thinking' ? 1 : 0, blend);
    mixYes = lerp(mixYes, state === 'yes' ? 1 : 0, blend);
    mixNo = lerp(mixNo, state === 'no' ? 1 : 0, blend);

    (Object.keys(actWeights) as Exclude<BitAvatarActivity, 'none'>[]).forEach((k) => {
      actWeights[k] = lerp(actWeights[k], activity === k ? 1 : 0, blend);
    });

    const wSearch = actWeights.searching;
    const wInstall = actWeights.installing_core;
    const wSync = actWeights.syncing_card;
    const wScan = actWeights.scanning;
    const wPatch = actWeights.patching;
    const wEnrich = actWeights.enriching;
    const wQuarantine = actWeights.quarantine;

    // Dynamics modulation per state + activity
    const spinBoost =
      1 +
      mixThinking * 1.85 +
      mixYes * 1.1 +
      mixNo * 2.2 +
      wSync * 1.15 +
      wPatch * 0.9 -
      mixListening * 0.45 -
      wQuarantine * 0.45;

    if (!reducedMotion) {
      animPhase += dt;
      outerSpinY += dt * 0.55 * Math.max(0.25, spinBoost);
      outerSpinX += dt * 0.24 * Math.max(0.25, spinBoost);
      // Harmonic patching reverses inner rotation direction periodically
      const patchFlip = wPatch > 0.1 ? Math.cos(animPhase * 2.6) : 1;
      innerSpinY -= dt * 0.85 * Math.max(0.3, spinBoost) * lerp(1, patchFlip, wPatch);
      innerSpinZ += dt * 0.45 * Math.max(0.3, spinBoost);
      smoothTiltX = lerp(smoothTiltX, targetTiltX, 1 - Math.exp(-dt * 12));
      smoothTiltY = lerp(smoothTiltY, targetTiltY, 1 - Math.exp(-dt * 12));
    }

    const dpr = typeof window !== 'undefined' ? Math.min(3, window.devicePixelRatio || 1) : 2;
    const targetPx = Math.max(16, Math.round(size * dpr));
    if (canvasEl.width !== targetPx || canvasEl.height !== targetPx) {
      canvasEl.width = targetPx;
      canvasEl.height = targetPx;
    }

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, size, size);

    const half = size * 0.5;
    const micro = size <= 24;
    const hoverPulse = pointerHover ? 0.04 : 0;

    // Vertical float + enriching waltz + yes bounce
    const yesBounce = mixYes > 0.02 ? -Math.abs(Math.sin(animPhase * 7)) * size * 0.03 * mixYes : 0;
    const floatAmp = size * (0.018 + wEnrich * 0.016 - mixListening * 0.008);
    const floatY = reducedMotion ? 0 : Math.sin(animPhase * 2.1) * floatAmp + yesBounce;

    // Shape morphing:
    // - Yes: spikes compress cleanly toward octahedron (sparkly compact diamond burst)
    // - No: spikes flare sharply outward
    // - Installing core: rhythmic stepped snap-in pulse
    const installCycle = Math.sin(animPhase * 4.2);
    const installLock = wInstall * (installCycle > 0 ? -0.06 : 0.04);
    const patchStretch = wPatch * Math.sin(animPhase * 5.2) * 0.04;
    const breathe = Math.sin(animPhase * 4.5) * 0.024 * mixThinking;

    const spikeS =
      0.47 +
      breathe +
      hoverPulse +
      installLock +
      patchStretch -
      mixListening * 0.035 -
      mixYes * 0.14 +
      mixNo * 0.11;

    const yesScale = 1 + mixListening * 0.04 + mixYes * 0.1;
    const stellaVerts = buildStellaVerts(0.49 + mixYes * 0.06, spikeS);

    // Orientation angles per state + activity
    const noShakeX = mixNo > 0.02 ? Math.sin(animPhase * 34) * 0.25 * mixNo : 0;
    const searchSweepY = wSearch > 0.02 ? Math.sin(animPhase * 2.8) * 0.52 * wSearch : 0;
    // Stepped 90-degree indexing feel when installing a core
    const rawStep = Math.floor(animPhase * 1.4);
    const stepFrac = animPhase * 1.4 - rawStep;
    const smoothStep = rawStep + Math.min(1, Math.pow(stepFrac, 2.6));
    const installSnapY = wInstall * (smoothStep * (Math.PI * 0.5));

    const rx =
      outerSpinX * (1 - wSearch * 0.65 - wInstall * 0.5) +
      smoothTiltY * 0.48 -
      mixListening * 0.16 +
      wSync * 0.28 +
      Math.sin(animPhase * 1.1) * 0.12;
    const ry =
      outerSpinY * (1 - wSearch * 0.6 - wInstall * 0.75) +
      smoothTiltX * 0.58 +
      noShakeX +
      searchSweepY +
      installSnapY;
    const rz = Math.sin(animPhase * 0.7) * 0.09 + wSync * 0.22;

    const scalePx = size * (framed ? 0.42 : 0.55) * yesScale;
    const camDist = 3.2;

    const rotOuter = stellaVerts.map((v) => rotateVec(v, rx, ry, rz));
    const projOuter = rotOuter.map((v) => project(v, half, floatY, scalePx, camDist));

    const innerScale = 1 + mixYes * 0.26 + wEnrich * 0.1;
    const rotInner = ICO_VERTS.map((v) =>
      rotateVec(
        [v[0] * innerScale, v[1] * innerScale, v[2] * innerScale],
        -outerSpinX * 0.7 + smoothTiltY * 0.4,
        innerSpinY + noShakeX + searchSweepY * 0.6,
        innerSpinZ,
      ),
    );
    const projInner = rotInner.map((v) => project(v, half, floatY, scalePx, camDist));

    // Palette blending across states & activities
    let edgeRgb: Rgb = [84, 236, 255];
    let coreRgb: Rgb = [240, 178, 72];

    if (mixListening > 0.02) {
      edgeRgb = lerpRgb(edgeRgb, [136, 245, 255], mixListening);
      coreRgb = lerpRgb(coreRgb, [152, 236, 255], mixListening * 0.5);
    }
    if (mixThinking > 0.02) {
      edgeRgb = lerpRgb(edgeRgb, [120, 246, 255], mixThinking);
      coreRgb = lerpRgb(coreRgb, [112, 234, 255], mixThinking * 0.6);
    }
    if (wSearch > 0.02) {
      edgeRgb = lerpRgb(edgeRgb, [90, 244, 255], wSearch);
    }
    if (wInstall > 0.02) {
      edgeRgb = lerpRgb(edgeRgb, [88, 244, 198], wInstall * 0.85);
      coreRgb = lerpRgb(coreRgb, [96, 242, 166], wInstall * 0.85);
    }
    if (wSync > 0.02) {
      edgeRgb = lerpRgb(edgeRgb, [106, 236, 255], wSync);
      coreRgb = lerpRgb(coreRgb, [255, 206, 92], wSync * 0.8);
    }
    if (wScan > 0.02) {
      edgeRgb = lerpRgb(edgeRgb, [82, 212, 255], wScan);
      coreRgb = lerpRgb(coreRgb, [120, 224, 255], wScan * 0.55);
    }
    if (wPatch > 0.02) {
      const shift = 0.5 + 0.5 * Math.sin(animPhase * 4);
      edgeRgb = lerpRgb(edgeRgb, [178, 138, 255], wPatch * (0.45 + shift * 0.35));
      coreRgb = lerpRgb(coreRgb, [152, 130, 255], wPatch * 0.7);
    }
    if (wEnrich > 0.02) {
      edgeRgb = lerpRgb(edgeRgb, [196, 174, 255], wEnrich * 0.55);
      coreRgb = lerpRgb(coreRgb, [255, 206, 118], wEnrich * 0.8);
    }
    if (wQuarantine > 0.02) {
      edgeRgb = lerpRgb(edgeRgb, [255, 178, 84], wQuarantine * 0.8);
      coreRgb = lerpRgb(coreRgb, [255, 148, 62], wQuarantine * 0.85);
    }
    if (mixYes > 0.02) {
      edgeRgb = lerpRgb(edgeRgb, [255, 216, 92], mixYes);
      coreRgb = lerpRgb(coreRgb, [255, 226, 118], mixYes);
    }
    if (mixNo > 0.02) {
      edgeRgb = lerpRgb(edgeRgb, [255, 92, 58], mixNo);
      coreRgb = lerpRgb(coreRgb, [255, 72, 42], mixNo);
    }

    const edgeColor = `rgb(${edgeRgb[0]}, ${edgeRgb[1]}, ${edgeRgb[2]})`;
    const highlightColor = `rgb(${Math.min(255, edgeRgb[0] + 115)}, ${Math.min(255, edgeRgb[1] + 45)}, ${Math.min(255, edgeRgb[2] + 40)})`;

    // Precompute orbital motes (used by Enriching art stardust & Syncing card energy stream)
    interface Mote3D {
      pos: Vec3;
      proj: [number, number];
      rgb: Rgb;
      radius: number;
      alpha: number;
    }
    const motes: Mote3D[] = [];
    if (!micro && wEnrich > 0.04) {
      for (let i = 0; i < 4; i++) {
        const ang = animPhase * 2.2 + (i * Math.PI) / 2;
        const r = 0.66;
        const tilt = i % 2 === 0 ? 0.52 : -0.48;
        const raw: Vec3 = [
          Math.cos(ang) * r,
          Math.sin(ang) * r * Math.sin(tilt) * 1.4,
          Math.sin(ang) * r * Math.cos(tilt),
        ];
        motes.push({
          pos: raw,
          proj: project(raw, half, floatY, scalePx, camDist),
          rgb: i % 2 === 0 ? [255, 218, 128] : [188, 168, 255],
          radius: Math.max(1.3, size * 0.032),
          alpha: wEnrich * 0.9,
        });
      }
    }
    if (!micro && wSync > 0.04) {
      for (let i = 0; i < 4; i++) {
        const phase = (animPhase * 1.45 + i * 0.25) % 1;
        const ang = i * 1.57 + animPhase * 0.8;
        const dist = 0.16 + phase * 0.64;
        const raw: Vec3 = [Math.cos(ang) * dist, Math.sin(phase * Math.PI) * 0.18, Math.sin(ang) * dist];
        motes.push({
          pos: raw,
          proj: project(raw, half, floatY, scalePx, camDist),
          rgb: i % 2 === 0 ? [100, 244, 255] : [255, 206, 92],
          radius: Math.max(1.2, size * 0.028 * (1 - phase * 0.35)),
          alpha: wSync * (1 - phase) * 0.95,
        });
      }
    }

    const drawMotes = (behind: boolean) => {
      for (const m of motes) {
        if ((m.pos[2] < 0) !== behind) continue;
        ctx.save();
        ctx.fillStyle = `rgba(${m.rgb[0]}, ${m.rgb[1]}, ${m.rgb[2]}, ${m.alpha.toFixed(3)})`;
        ctx.shadowColor = `rgb(${m.rgb[0]}, ${m.rgb[1]}, ${m.rgb[2]})`;
        ctx.shadowBlur = m.radius * 2.8;
        ctx.beginPath();
        ctx.arc(m.proj[0], m.proj[1], m.radius, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
      }
    };

    // Background rings for Scanning (expanding sonar), Listening (attentive halo), Install lock, Quarantine
    if (!micro) {
      if (wScan > 0.04) {
        for (let k = 0; k < 2; k++) {
          const t = (animPhase * 0.75 + k * 0.5) % 1;
          const r = size * (0.2 + t * 0.26);
          ctx.beginPath();
          ctx.arc(half, half + floatY, r, 0, Math.PI * 2);
          ctx.strokeStyle = `rgba(${edgeRgb[0]}, ${edgeRgb[1]}, ${edgeRgb[2]}, ${((1 - t) * 0.55 * wScan).toFixed(3)})`;
          ctx.lineWidth = Math.max(1, size * 0.018);
          ctx.stroke();
        }
      }
      if (mixListening > 0.04) {
        const pulse = 1 + Math.sin(animPhase * 3.4) * 0.04;
        ctx.beginPath();
        ctx.arc(half, half + floatY, size * 0.37 * pulse, 0, Math.PI * 2);
        ctx.strokeStyle = `rgba(${edgeRgb[0]}, ${edgeRgb[1]}, ${edgeRgb[2]}, ${(0.24 * mixListening).toFixed(3)})`;
        ctx.lineWidth = Math.max(1, size * 0.014);
        ctx.stroke();
      }
      if (wInstall > 0.04) {
        ctx.save();
        ctx.translate(half, half + floatY);
        ctx.rotate(animPhase * 1.6);
        ctx.setLineDash([size * 0.12, size * 0.08]);
        ctx.beginPath();
        ctx.arc(0, 0, size * 0.4, 0, Math.PI * 2);
        ctx.strokeStyle = `rgba(96, 242, 166, ${(0.55 * wInstall).toFixed(3)})`;
        ctx.lineWidth = Math.max(1, size * 0.018);
        ctx.stroke();
        ctx.restore();
      }
      if (wQuarantine > 0.04) {
        const qPulse = 0.4 + 0.25 * Math.sin(animPhase * 2.5);
        ctx.beginPath();
        ctx.arc(half, half + floatY, size * 0.41, 0, Math.PI * 2);
        ctx.strokeStyle = `rgba(255, 160, 64, ${(qPulse * wQuarantine).toFixed(3)})`;
        ctx.lineWidth = Math.max(1.1, size * 0.02);
        ctx.stroke();
      }
      if (mixYes > 0.04) {
        ctx.beginPath();
        ctx.arc(half, half + floatY, size * (0.34 + 0.08 * mixYes), 0, Math.PI * 2);
        ctx.strokeStyle = `rgba(255, 220, 105, ${(0.45 * mixYes).toFixed(3)})`;
        ctx.lineWidth = Math.max(1, size * 0.02);
        ctx.stroke();
      }
    }

    drawMotes(true);

    // Partition & sort outer shell faces
    interface SortedTri {
      tri: TriIndex;
      z: number;
      nz: number;
      light: number;
    }
    const backFaces: SortedTri[] = [];
    const frontFaces: SortedTri[] = [];
    const Lx = -0.48,
      Ly = 0.62,
      Lz = 0.62;

    for (const tri of STELLA_TRIS) {
      const pa = rotOuter[tri.a],
        pb = rotOuter[tri.b],
        pc = rotOuter[tri.c];
      const ux = pb[0] - pa[0],
        uy = pb[1] - pa[1],
        uz = pb[2] - pa[2];
      const vx = pc[0] - pa[0],
        vy = pc[1] - pa[1],
        vz = pc[2] - pa[2];
      const nx = uy * vz - uz * vy;
      const ny = uz * vx - ux * vz;
      const nz = ux * vy - uy * vx;
      const len = Math.hypot(nx, ny, nz) || 1;
      const nnx = nx / len,
        nny = ny / len,
        nnz = nz / len;
      const entry = {
        tri,
        z: (pa[2] + pb[2] + pc[2]) / 3,
        nz: nnz,
        light: Math.max(0, nnx * Lx + nny * Ly + nnz * Lz),
      };
      if (nnz <= 0) backFaces.push(entry);
      else frontFaces.push(entry);
    }
    backFaces.sort((a, b) => a.z - b.z);
    frontFaces.sort((a, b) => a.z - b.z);

    // Pass 1: Back obsidian facets + muted interior grid bevels
    ctx.lineJoin = 'round';
    ctx.lineCap = 'round';
    for (const f of backFaces) {
      const p0 = projOuter[f.tri.a],
        p1 = projOuter[f.tri.b],
        p2 = projOuter[f.tri.c];
      ctx.beginPath();
      ctx.moveTo(p0[0], p0[1]);
      ctx.lineTo(p1[0], p1[1]);
      ctx.lineTo(p2[0], p2[1]);
      ctx.closePath();
      ctx.fillStyle = 'rgba(13, 18, 26, 0.48)';
      ctx.fill();
      if (!micro) {
        ctx.strokeStyle = `rgba(${edgeRgb[0]}, ${edgeRgb[1]}, ${edgeRgb[2]}, 0.16)`;
        ctx.lineWidth = Math.max(0.6, size * 0.012);
        ctx.stroke();
      }
    }

    // Pass 2: Soft volumetric radial core aura
    const auraR = size * (framed ? 0.25 : 0.29);
    const aura = ctx.createRadialGradient(half, half + floatY, 0, half, half + floatY, auraR);
    aura.addColorStop(
      0,
      `rgba(${coreRgb[0]}, ${coreRgb[1]}, ${coreRgb[2]}, ${0.52 + mixYes * 0.28 + (pointerHover ? 0.12 : 0)})`,
    );
    aura.addColorStop(0.55, `rgba(${coreRgb[0]}, ${coreRgb[1]}, ${coreRgb[2]}, 0.16)`);
    aura.addColorStop(1, 'rgba(0, 0, 0, 0)');
    ctx.fillStyle = aura;
    ctx.beginPath();
    ctx.arc(half, half + floatY, auraR, 0, Math.PI * 2);
    ctx.fill();

    // Pass 3: Inner counter-rotating icosahedron core
    const innerFaces = ICO_FACES.map((face) => {
      const pa = rotInner[face[0]],
        pb = rotInner[face[1]],
        pc = rotInner[face[2]];
      const ux = pb[0] - pa[0],
        uy = pb[1] - pa[1],
        uz = pb[2] - pa[2];
      const vx = pc[0] - pa[0],
        vy = pc[1] - pa[1],
        vz = pc[2] - pa[2];
      const nx = uy * vz - uz * vy;
      const ny = uz * vx - ux * vz;
      const nz = ux * vy - uy * vx;
      const len = Math.hypot(nx, ny, nz) || 1;
      return {
        face,
        z: (pa[2] + pb[2] + pc[2]) / 3,
        nz: nz / len,
        light: Math.max(0, (nx / len) * Lx + (ny / len) * Ly + (nz / len) * Lz),
      };
    })
      .filter((f) => f.nz > 0)
      .sort((a, b) => a.z - b.z);

    for (const f of innerFaces) {
      const p0 = projInner[f.face[0]],
        p1 = projInner[f.face[1]],
        p2 = projInner[f.face[2]];
      const shade = 0.42 + f.light * 0.68;
      const r = Math.min(255, Math.round(coreRgb[0] * shade + f.light * 34));
      const g = Math.min(255, Math.round(coreRgb[1] * shade + f.light * 26));
      const b = Math.min(255, Math.round(coreRgb[2] * shade + f.light * 16));
      ctx.beginPath();
      ctx.moveTo(p0[0], p0[1]);
      ctx.lineTo(p1[0], p1[1]);
      ctx.lineTo(p2[0], p2[1]);
      ctx.closePath();
      ctx.fillStyle = `rgb(${r}, ${g}, ${b})`;
      ctx.fill();
      if (!micro) {
        ctx.strokeStyle = 'rgba(255, 236, 175, 0.35)';
        ctx.lineWidth = Math.max(0.5, size * 0.01);
        ctx.stroke();
      }
    }

    // Pass 4: Front smoked obsidian glass facets + glowing Tron circuit edges
    const frontEdgeKeys = new Set<string>();
    const frontEdges: [number, number][] = [];

    for (const f of frontFaces) {
      const p0 = projOuter[f.tri.a],
        p1 = projOuter[f.tri.b],
        p2 = projOuter[f.tri.c];
      const fresnel = Math.pow(1 - f.nz, 1.7);
      const baseAlpha = 0.24 + fresnel * 0.22;
      const spec = f.light * 0.16;
      const r = Math.round(16 + edgeRgb[0] * (fresnel * 0.14 + spec * 0.55));
      const g = Math.round(24 + edgeRgb[1] * (fresnel * 0.16 + spec * 0.65));
      const b = Math.round(34 + edgeRgb[2] * (fresnel * 0.18 + spec * 0.72));

      ctx.beginPath();
      ctx.moveTo(p0[0], p0[1]);
      ctx.lineTo(p1[0], p1[1]);
      ctx.lineTo(p2[0], p2[1]);
      ctx.closePath();
      ctx.fillStyle = `rgba(${r}, ${g}, ${b}, ${baseAlpha.toFixed(3)})`;
      ctx.fill();

      for (const [u, v] of f.tri.edges) {
        const key = u < v ? `${u}:${v}` : `${v}:${u}`;
        if (!frontEdgeKeys.has(key)) {
          frontEdgeKeys.add(key);
          frontEdges.push([u, v]);
        }
      }
    }

    // Neon bevel glow pass
    ctx.beginPath();
    for (const [u, v] of frontEdges) {
      ctx.moveTo(projOuter[u][0], projOuter[u][1]);
      ctx.lineTo(projOuter[v][0], projOuter[v][1]);
    }
    ctx.save();
    ctx.shadowColor = edgeColor;
    ctx.shadowBlur = micro ? size * 0.18 : Math.max(4, size * 0.11);
    ctx.strokeStyle = edgeColor;
    ctx.lineWidth = Math.max(0.9, size * (micro ? 0.062 : 0.025));
    ctx.stroke();
    ctx.restore();

    ctx.strokeStyle = highlightColor;
    ctx.lineWidth = Math.max(0.5, size * (micro ? 0.028 : 0.011));
    ctx.stroke();

    // Foreground overlays: Searching horizontal radar beam + Thinking telemetry arcs + Front motes
    if (!micro) {
      if (wSearch > 0.04) {
        const sweepY = half + floatY + Math.sin(animPhase * 3.6) * (size * 0.3);
        const span = size * 0.34;
        const grad = ctx.createLinearGradient(half - span, sweepY, half + span, sweepY);
        grad.addColorStop(0, 'rgba(84, 236, 255, 0)');
        grad.addColorStop(0.5, `rgba(180, 252, 255, ${(0.85 * wSearch).toFixed(3)})`);
        grad.addColorStop(1, 'rgba(84, 236, 255, 0)');
        ctx.beginPath();
        ctx.moveTo(half - span, sweepY);
        ctx.lineTo(half + span, sweepY);
        ctx.strokeStyle = grad;
        ctx.lineWidth = Math.max(1.2, size * 0.022);
        ctx.stroke();
      }
      if (mixThinking > 0.04) {
        const arcR = size * 0.42;
        ctx.strokeStyle = `rgba(140, 248, 255, ${(0.6 * mixThinking).toFixed(3)})`;
        ctx.lineWidth = Math.max(1, size * 0.018);
        for (let i = 0; i < 2; i++) {
          const a0 = animPhase * 3.8 + i * Math.PI;
          ctx.beginPath();
          ctx.arc(half, half + floatY, arcR, a0, a0 + 0.9);
          ctx.stroke();
        }
      }
    }

    drawMotes(false);
  }

  function loop(now: number) {
    rafId = 0;
    if (!visible || !docVisible) return;
    renderFrame(now);
    if (!reducedMotion) {
      rafId = requestAnimationFrame(loop);
    }
  }

  function kickLoop() {
    if (rafId) return;
    if (!visible || !docVisible) return;
    lastTime = 0;
    rafId = requestAnimationFrame(loop);
  }

  function onPointerMove(e: PointerEvent) {
    if (!interactive || !wrapEl) return;
    const rect = wrapEl.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    targetTiltX = ((e.clientX - rect.left) / rect.width - 0.5) * 2;
    targetTiltY = ((e.clientY - rect.top) / rect.height - 0.5) * 2;
    pointerHover = true;
  }

  function onPointerLeave() {
    pointerHover = false;
    targetTiltX = 0;
    targetTiltY = 0;
  }

  let io: IntersectionObserver | null = null;
  let mql: MediaQueryList | null = null;

  onMount(() => {
    if (typeof window !== 'undefined' && window.matchMedia) {
      mql = window.matchMedia('(prefers-reduced-motion: reduce)');
      reducedMotion = mql.matches;
    }
    if (typeof IntersectionObserver !== 'undefined' && wrapEl) {
      io = new IntersectionObserver(
        (entries) => {
          visible = entries.some((e) => e.isIntersecting);
          if (visible) kickLoop();
          else if (rafId) {
            cancelAnimationFrame(rafId);
            rafId = 0;
          }
        },
        { threshold: 0.01 },
      );
      io.observe(wrapEl);
    }

    const onVis = () => {
      docVisible = document.visibilityState !== 'hidden';
      if (docVisible) kickLoop();
      else if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
    };
    document.addEventListener('visibilitychange', onVis);
    kickLoop();

    return () => {
      document.removeEventListener('visibilitychange', onVis);
    };
  });

  $: if ((state || activity || size || framed) && reducedMotion && canvasEl) {
    renderFrame(performance.now());
  }

  onDestroy(() => {
    if (rafId) cancelAnimationFrame(rafId);
    io?.disconnect();
  });
</script>

<span
  bind:this={wrapEl}
  class="bit-avatar-3d"
  class:framed
  class:interactive
  style={`width:${size}px;height:${size}px;border-radius:${Math.round(size * 0.24)}px`}
  role={label ? 'img' : undefined}
  aria-label={label || undefined}
  aria-hidden={label ? undefined : 'true'}
  on:pointermove={onPointerMove}
  on:pointerleave={onPointerLeave}
>
  <canvas bind:this={canvasEl}></canvas>
</span>

<style>
  .bit-avatar-3d {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    overflow: hidden;
    user-select: none;
  }
  .bit-avatar-3d.framed {
    background: radial-gradient(circle at 50% 42%, #1a212d 0%, #121318 74%);
    border: 1px solid rgba(86, 238, 255, 0.24);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.06), 0 6px 18px rgba(0, 0, 0, 0.28);
  }
  .bit-avatar-3d.interactive {
    cursor: pointer;
    transition: border-color 0.16s ease, box-shadow 0.16s ease;
  }
  .bit-avatar-3d.interactive:hover {
    border-color: rgba(86, 238, 255, 0.55);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.1), 0 8px 24px rgba(84, 236, 255, 0.16);
  }
  .bit-avatar-3d canvas {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
