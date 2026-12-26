// An original score for the film, built from plain waves. 132 beats a minute, in C.
import { writeFileSync } from 'node:fs';
const SR = 48000, LEN = 26, N = SR * LEN, B = 60 / 132, TAU = Math.PI * 2;
const bus = () => [new Float32Array(N), new Float32Array(N)];
const dry = bus(), wet = bus(), soft = bus(); // soft = bass and pad, which duck under the kick
let seed = 7; const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
const hz = (m) => 440 * 2 ** ((m - 69) / 12);
function add(out, t, dur, pan, f, send = 0) {
  const s = Math.round(t * SR), l = Math.cos((pan + 1) * Math.PI / 4), r = Math.sin((pan + 1) * Math.PI / 4);
  for (let i = 0; i < dur * SR && s + i < N; i++) { if (s + i < 0) continue; const v = f(i / SR);
    out[0][s + i] += v * l; out[1][s + i] += v * r; if (send) { wet[0][s + i] += v * l * send; wet[1][s + i] += v * r * send; } }
}
const kicks = [];
const kick = (t, g = .85) => { kicks.push(t); add(dry, t, .32, 0, (x) => g * Math.exp(-x * 11) * Math.sin(TAU * (48 * x + 5.2 * (1 - Math.exp(-x * 32)))) + g * .25 * Math.exp(-x * 400)); };
const noise = (cut) => { let lo = 0; return () => { const n = rnd() * 2 - 1; lo += cut * (n - lo); return n - lo; }; };
const snap = (t, g = .4) => { const n = noise(.22); let bp = 0; add(dry, t, .16, .08, (x) => { const e = Math.exp(-x * 38) + (x > .011 ? .7 * Math.exp(-(x - .011) * 60) : 0); bp += .45 * (n() - bp); return g * e * bp * 1.8; }, .35); };
const hat = (t, g = .1, d = 70) => { const n = noise(.75); add(dry, t, .12, -.25, (x) => g * n() * 3 * Math.exp(-x * d)); };
// A soft wooden mallet.
const pluck = (t, m, g = .24, pan = 0, d = 6) => { const f = hz(m); add(dry, t, 1.3, pan, (x) => g * Math.min(1, x * 900) * (Math.exp(-x * d) * Math.sin(TAU * f * x + 1.5 * Math.exp(-x * 24) * Math.sin(TAU * f * 3 * x)) + .22 * Math.exp(-x * 22) * Math.sin(TAU * f * 4 * x)), .4); };
const bass = (t, m, d, g = .42) => { const f = hz(m); add(soft, t, d, 0, (x) => g * Math.min(1, x * 300) * Math.min(1, (d - x) * 60) * Math.tanh(1.7 * (Math.sin(TAU * f * x) + .45 * Math.sin(TAU * 2 * f * x) * Math.exp(-x * 5) + .2 * Math.sin(TAU * 3 * f * x) * Math.exp(-x * 9)))); };
const pad = (t, d, notes, g = .045) => notes.forEach((m, k) => [-.09, .09].forEach((det) => { const f = hz(m + det), a = 1100 / SR * TAU; let y = 0, z = 0;
  add(soft, t, d, det * 7 * (k % 2 ? 1 : -1), (x) => { const p = (f * x) % 1; y += a * (2 * p - 1 - y); z += a * (y - z); return g * z * Math.min(1, x * 3) * Math.min(1, (d - x) * 5); }, .5); }));
const CH = { F: [53, 57, 60, 64], G: [55, 59, 62, 67], Am: [57, 60, 64, 67], C: [55, 60, 64, 71], Em: [55, 59, 64, 67] }, ROOT = { F: 41, G: 43, Am: 45, C: 36, Em: 40 };
const RIFF = [0, 2, 1, 3, 2, 1, 3, 2]; // sixteenths over two beats
const riff = (t, c, g, oct = 12) => RIFF.forEach((n, k) => pluck(t + k * B / 4, CH[c][n] + oct, g * (k % 4 ? .75 : 1), k % 2 ? .35 : -.35, 8));

const CLICK = 8.2, DROP = CLICK + 6 * B, UP = DROP + 6 * B, GONE = CLICK + 6.7 + 6 * B, LINE = GONE + 6 * B, END = LINE + 8 * B;
// "You download it. You forget it." A lone mallet and a snap.
const lead = .477;
[[0, 72], [1, 76], [1.5, 79], [3, 76]].forEach(([b, m]) => pluck(lead + b * B, m, .3));
[1, 3].forEach((b) => snap(lead + b * B, .26));
// Files flood in: the notes crowd.
for (let k = 0; k < 24; k++) pluck(2.15 + k * .052, [60, 62, 64, 67, 69][k % 5] + 12 * Math.floor(k / 5) * .5 - (Math.floor(k / 5) % 2) * 6 + 12, .1 + k * .006, k % 2 ? .6 : -.6, 12);
pluck(3.5, 57, .3, 0, 4); pluck(3.5, 64, .2, 0, 4);
// "Decide now." The groove starts light.
['F', 'G', 'Am', 'G'].forEach((c, i) => { const t = CLICK - 8 * B + i * 2 * B; pad(t, 2 * B, CH[c], .03 + i * .008); riff(t, c, .1 + i * .015); bass(t, ROOT[c], B * .8, .26); bass(t + 1.5 * B, ROOT[c], B * .4, .22);
  snap(t + B, .3); for (let k = 0; k < 4; k++) hat(t + (k + .5) * B / 2, .05); });
[0, 2, 4].forEach((b) => kick(CLICK + (b - 8) * B, .5));
// "Now forget it." Everything lets go: one long chord and a few slow notes.
kick(CLICK, .5); bass(CLICK, 36, .5, .2); pad(CLICK, 6 * B, [60, 64, 67, 71], .06);
[[0, 84], [1.5, 79], [3, 76], [4, 72]].forEach(([b, m], k) => pluck(CLICK + b * B, m, .2 - k * .025, k % 2 ? .3 : -.3, 2.6));
[5, 5.5, 5.75].forEach((b, k) => snap(CLICK + b * B, .12 + k * .06));
const groove = (t, chords, g = 1) => chords.forEach((c, i) => { const s = t + i * 2 * B; pad(s, 2 * B, CH[c], .06 * g); riff(s, c, .2 * g);
  [[0, .7, 0], [.75, .2, 12], [1, .4, 0], [1.5, .4, 7]].forEach(([b, d, up]) => bass(s + b * B, ROOT[c] + up, d * B, .44 * g));
  kick(s); kick(s + B); snap(s + B, .5); for (let k = 0; k < 4; k++) hat(s + (k + .5) * B / 2, .1 * g, k % 2 ? 40 : 80); });
// Seven days run out: six beats, then a stop on "Lapse remembers."
groove(DROP, ['F', 'G', 'Am']);
[0, 2, 3, 4, 4.5, 5, 5.5].forEach((b, k) => pluck(DROP + b * B, [72, 74, 76, 79, 81, 84, 88][k], .2 + k * .015, 0, 5));
[4.5, 5.5, 5.75].forEach((b) => snap(DROP + b * B, .28));
kick(UP, 1); bass(UP, 36, 1, .5); [60, 64, 67].forEach((m) => pluck(UP, m, .22, 0, 3)); snap(UP, .4);
// The file falls apart: loose notes tumble down over a held chord.
pad(UP + .82, 1.7, [57, 60, 64, 67], .05); 
const fall = [96, 93, 91, 88, 91, 86, 84, 88, 84, 81, 79, 84, 79, 76, 74, 72, 76, 69, 72, 67];
fall.forEach((m, k) => pluck(UP + 1.47 + k * .105 + rnd() * .03, m, .17 - k * .003, Math.sin(k * 2.1) * .7, 5));
// "You never thought about it again." The same calm as before.
pad(GONE - .3, 6 * B + .3, [53, 57, 60, 64], .06); [[.2, 81], [1.5, 76], [3, 72], [4, 79]].forEach(([b, m]) => pluck(GONE + b * B, m, .17, 0, 2.6));
[4, 3, 2, 1].forEach((k) => snap(LINE - k * B / 4, .3 - k * .05));
// "Decide now. Forget it later." Then one last hit as the logo lands.
groove(LINE, ['F', 'G', 'Em', 'Am'], 1.08);
[[0, 84], [.75, 83], [1.5, 79], [2, 79], [2.75, 81], [3.5, 83], [4, 84], [5, 88], [6, 86], [7, 83]].forEach(([b, m]) => pluck(LINE + b * B, m, .2, .1, 4.5));
kick(END, 1); snap(END, .45); bass(END, 36, 2.2, .46); pad(END, 3, [60, 64, 67, 71], .055); [60, 67, 72, 76, 84].forEach((m, k) => pluck(END + k * .018, m, .22, (k - 2) * .25, 2));
[[1.5, 79], [2, 84]].forEach(([b, m]) => pluck(END + b * B, m, .14, 0, 4));

// Echo and room, then the mix.
for (const c of [0, 1]) for (let i = 0, d = Math.round(B * .75 * SR); i + d < N; i++) wet[c][i + d] += wet[1 - c][i] * .28;
const room = wet.map((w, c) => { const o = new Float32Array(N);
  for (const [ms, fb] of [[29.7, .74], [37.1, .72], [41.1, .7], [43.7, .69]]) { const d = Math.round((ms + c * .7) * SR / 1000), b = new Float32Array(N); let lp = 0; for (let i = 0; i < N; i++) { lp += .45 * ((i >= d ? b[i - d] : 0) - lp); b[i] = w[i] + fb * lp; o[i] += b[i] * .25; } }
  for (const ms of [5, 1.7]) { const d = Math.round(ms * SR / 1000), x = o.slice(); for (let i = d; i < N; i++) o[i] = -.7 * x[i] + x[i - d] + .7 * o[i - d]; } return o; });
const duck = new Float32Array(N).fill(1);
for (const t of kicks) for (let i = 0, s = Math.round(t * SR); i < .24 * SR && s + i < N; i++) duck[s + i] = Math.min(duck[s + i], .35 + .65 * (i / (.24 * SR)));
const out = Buffer.alloc(44 + N * 4); let peak = 0;
const mix = [0, 1].map((c) => Float32Array.from({ length: N }, (_, i) => { const v = Math.tanh(.95 * (dry[c][i] + soft[c][i] * duck[i] + room[c][i] * .3)) * Math.min(1, (N - i) / (SR * .8)); if (!Number.isFinite(v)) throw Error('bad sample'); peak = Math.max(peak, Math.abs(v)); return v; }));
out.write('RIFF', 0); out.writeUInt32LE(36 + N * 4, 4); out.write('WAVEfmt ', 8); out.writeUInt32LE(16, 16); out.writeUInt16LE(1, 20); out.writeUInt16LE(2, 22); out.writeUInt32LE(SR, 24); out.writeUInt32LE(SR * 4, 28); out.writeUInt16LE(4, 32); out.writeUInt16LE(16, 34); out.write('data', 36); out.writeUInt32LE(N * 4, 40);
for (let i = 0; i < N; i++) for (const c of [0, 1]) out.writeInt16LE(Math.round(mix[c][i] / peak * .89 * 32767), 44 + i * 4 + c * 2);
writeFileSync('assets/music.wav', out); console.log('peak', peak.toFixed(2), 'last hit', END.toFixed(2));
