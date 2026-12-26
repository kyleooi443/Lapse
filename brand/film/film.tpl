<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Lapse film</title>
<script src="assets/gsap.min.js"></script>
<style>
@font-face { font-family: "Lapse Dots"; src: url("assets/fonts/dots.ttf") format("truetype"); }
* { box-sizing: border-box; margin: 0; }
html, body { width: 1920px; height: 1080px; overflow: hidden; background: #fff; }
#root { position: relative; width: 1920px; height: 1080px; overflow: hidden; background: #fff; color: #0a0a0c; font-family: -apple-system, system-ui, sans-serif; }
section { position: absolute; inset: 0; overflow: hidden; }
#count { z-index: 2; } #pointer { z-index: 3; }
canvas { position: absolute; inset: 0; }
h2 { position: absolute; left: 0; width: 100%; text-align: center; font: 400 96px/1.1 "Lapse Dots"; white-space: nowrap; }
.w { display: inline-block; }
#cam { position: absolute; inset: 0; }
.tile { position: absolute; width: 276px; height: 250px; text-align: center; opacity: 0; }
.tile svg { display: block; height: 140px; margin: 24px auto 16px; }
.tile b { font-weight: 500; font-size: 26px; color: #1d1d1f; }
#t1, #t2 { top: 710px; } #t3 { top: 485px; font-size: 104px; }
#t4 { top: 270px; }
#t8 { top: 520px; font-size: 128px; } #t9 { top: 395px; font-size: 128px; } #t10 { top: 540px; font-size: 128px; }
#zoom, #follow { position: absolute; inset: 0; }
#popup { position: absolute; left: 337px; top: 440px; width: 1245px; height: 336px; border-radius: 54px; background: #fdfdfd; box-shadow: 0 0 0 1.5px rgb(0 0 0 / .16), 0 36px 80px -12px rgb(0 0 0 / .28); font-size: 39px; color: #1f1f21; }
#popup svg { position: absolute; left: 70px; top: 56px; height: 112px; }
#popup b, #popup p { position: absolute; left: 208px; top: 62px; font-weight: 700; line-height: 1.25; white-space: nowrap; }
#popup p { top: 118px; font-weight: 400; color: #7c7c80; }
#popup i { position: absolute; top: 216px; height: 72px; border-radius: 20px; background: #ebebec; font-style: normal; line-height: 72px; text-align: center; }
#popup em { position: absolute; left: 1030px; top: 216px; line-height: 72px; font-style: normal; color: #7c7c80; }
#flood { position: absolute; inset: 0; background: #f07d14; color: #0a0a0c; overflow: hidden; box-shadow: 0 80px 200px -20px rgb(0 0 0 / .4); }
#roll { position: absolute; left: 0; top: 230px; width: 100%; height: 460px; overflow: hidden; }
.n { position: absolute; inset: 0; text-align: center; font: 400 500px/460px "Lapse Dots"; }
#left, #left1 { top: 735px; font-size: 68px; } #up { top: 470px; font-size: 128px; }
#cursor { position: absolute; left: 0; top: 0; height: 66px; }
#t5, #bins { left: 1040px; } #t5 { top: 395px; width: auto; font-size: 92px; text-align: left; }
#bins { position: absolute; top: 505px; width: 700px; height: 120px; overflow: hidden; }
#bins h2 { top: 6px; width: auto; font-size: 92px; text-align: left; }
#m1, #m2 { position: absolute; left: 1044px; top: 645px; font-size: 30px; color: #55585f; }
#t6 { top: 395px; font-size: 128px; } #t7 { top: 540px; font-size: 128px; }
#logo { position: absolute; left: 720px; top: 465px; width: 480px; }
</style>
</head>
<body>
<div id="root" data-composition-id="main" data-start="0" data-duration="@@END" data-width="1920" data-height="1080">
@@BODY
</div>
<script>
const tl = gsap.timeline({ paused: true });
let late = 0; // Seconds added to the times of the scene below it.
const LATE = @@LATE, FORGET = @@FORGET, NOTHING = @@NOTHING;
const go = (el, from, to, at) => tl.fromTo(el, from, { immediateRender: false, ...to }, at + late);
const put = (el, to, at) => tl.set(el, to, at + late);
// Everything starts in its first state, so any frame can be drawn on its own.
gsap.set('h2 .w, #t6, #up, #left, #left1, #m1, #m2, .n, #lp, #lt', { opacity: 0 });
gsap.set('#popup', { x: 2400 }); gsap.set('#cursor', { x: 2260, y: 1290 }); gsap.set('#zoom, #follow', { x: 192, y: 124, scale: .8, transformOrigin: '0 0' }); gsap.set('#b1, #b2', { yPercent: 130 }); gsap.set('#lw', { clipPath: 'inset(0% 100% -30% 0%)' });
gsap.set('#lt', { svgOrigin: '26 17' });
const words = (id, at, gap = .08) => go(`${id} .w`, { opacity: 0, filter: 'blur(14px)' }, { opacity: 1, filter: 'blur(0px)', duration: .15, stagger: gap, ease: 'power2.out' }, at);
const gone = (el, at) => go(el, { opacity: 1, filter: 'blur(0px)' }, { opacity: 0, filter: 'blur(14px)', duration: .15, ease: 'power2.in' }, at);

// 1. One file, then all of them.
const tiles = [...document.querySelectorAll('.tile')], mid = 172; // the middle of 23 x 15
const far = (n) => Math.hypot((n % 23 - 11) / 11, (Math.floor(n / 23) - 7) / 7) / Math.SQRT2;
const wobble = (n) => (Math.sin(n * 91.7) + 1) / 2;
gsap.set('#cam', { transformOrigin: '960px 590px', scale: 1.8, y: -120 });
go(tiles[mid], { opacity: 0, y: -170, filter: 'blur(10px)' }, { opacity: 1, y: 0, filter: 'blur(0px)', duration: .4, ease: 'back.out(1.3)' }, 0);
words('#t1', .1); gone('#t1 .w', 1.15);
words('#t2', 1.3); gone('#t2 .w', 2.1);
go('#cam', { scale: 1.8, y: -120 }, { scale: .34, y: -50, duration: 1.2, ease: 'power2.inOut' }, 2.12);
// Each file pops in just before the camera pulls back far enough to see it.
tiles.forEach((el, n) => n === mid || go(el, { opacity: 0, scale: .2 }, { opacity: 1, scale: 1, duration: .26, ease: 'back.out(1.8)' }, 2.14 + .86 * far(n) ** .75 + .1 * wobble(n)));
go('#cam', { opacity: 1 }, { opacity: .1, duration: .15, ease: 'none' }, 3.45);
words('#t3', 3.48, .07); gone('#t3 .w', 4.43);
go('#cam', { scale: .34 }, { scale: 6, duration: .4, ease: 'power3.in' }, 4.35);
go('#cam', { opacity: .1, filter: 'blur(0px)' }, { opacity: 0, filter: 'blur(16px)', duration: .3, ease: 'power2.in' }, 4.45);

// 2. The real popup swings in. The cursor passes "30 days", settles on "7 days", and the camera follows it.
late = LATE;
words('#t4', 3.85, .1);
gsap.set('#popup', { transformPerspective: 1600, transformOrigin: '339px 252px' });
go('#popup', { x: 2400, rotationY: -46, filter: 'blur(16px)' }, { x: 0, filter: 'blur(0px)', duration: .6, ease: 'expo.out' }, 4.55);
go('#popup', { rotationY: -46 }, { rotationY: 0, duration: .95, ease: 'power3.out' }, 4.55);
gone('#t4 .w', 6.25);
// Cursor and camera share one space, so the pointer stays on the button while the view moves.
const S = 1.5, bx = 337 + 244 + 95, by = 440 + 216 + 36, hover = '#dadadd', plain = '#ebebec';
go('#cursor', { x: 2260 }, { x: 912, duration: .65, ease: 'power3.out' }, 5.75);
go('#cursor', { y: 1290 }, { y: 702, duration: .65, ease: 'power2.out' }, 5.75);
go('#other', { backgroundColor: plain }, { backgroundColor: hover, duration: .08 }, 6.15);
go('#other', { backgroundColor: hover }, { backgroundColor: plain, duration: .14 }, 6.62);
go('#cursor', { x: 912, y: 702 }, { x: 690, y: 698, duration: .42, ease: 'power3.inOut' }, 6.5);
go('#pick', { backgroundColor: plain }, { backgroundColor: hover, duration: .08 }, 6.76);
go('#zoom, #follow', { x: 192, y: 124, scale: .8 }, { x: 960 - S * bx, y: 540 - S * by, scale: S, duration: .72, ease: 'power3.inOut' }, 6.4);
go('#popup > :not(#pick)', { opacity: 1 }, { opacity: .3, duration: .3, ease: 'power2.inOut' }, 6.78);
go('#cursor', { scale: 1 }, { scale: .84, duration: .07, transformOrigin: '0 0' }, 7.13);
go('#pick', { scale: 1 }, { scale: .94, duration: .07 }, 7.13);
go('#cursor', { scale: .84 }, { scale: 1, duration: .12 }, 7.2);
go('#cursor', { opacity: 1 }, { opacity: 0, duration: .16 }, 7.3);

// 3. The button leaves as a small card and drifts out of mind. Then, every day, on the beat, it swings and lands closer.
const beat = 60 / 132, out = 7.2 + 6 * beat;
const at = [0, 2, 3, 4, 4.5, 5, 5.5].map((n) => 7.2 + n * beat);
const pose = [[.25, 24, -42, 9], [.33, -16, 36, -8], [.43, 16, -31, 7], [.54, -12, 25, -5], [.65, 9, -19, 4], [.77, -6, 13, -3], [.89, 4, -7, 1.5]]
  .map(([size, rotationX, rotationY, rotationZ]) => ({ scaleX: size, scaleY: size, rotationX, rotationY, rotationZ, borderRadius: 100 }));
const flat = { y: 0, rotationX: 0, rotationY: 0, rotationZ: 0 };
pose.forEach((p) => { p.y = 0; });
gsap.set('#flood', { transformPerspective: 1700 });
put('#pick', { opacity: 0 }, 7.2);
go('#popup', { scale: 1, opacity: 1, filter: 'blur(0px)' }, { scale: .8, opacity: 0, filter: 'blur(14px)', duration: .28, ease: 'power2.out' }, 7.2);
const born = { scaleX: 190 * S * .94 / 1920, scaleY: 72 * S * .94 / 1080, ...flat, borderRadius: 220 };
const away = { scaleX: .12, scaleY: .12, y: -170, rotationX: 10, rotationY: -26, rotationZ: 5, borderRadius: 160 };
const asleep = { scaleX: .06, scaleY: .06, y: -215, rotationX: -6, rotationY: 22, rotationZ: -4, borderRadius: 160 };
put('#n7', { opacity: 1 }, 7.2);
put('#level', { opacity: 0 }, 7.2); // The characters turn to stripes on a card this small.
go('#flood', born, { ...away, duration: .75, ease: 'power3.out' }, 7.2);
go('#flood', away, { ...asleep, duration: FORGET - .75, ease: 'sine.inOut' }, 7.95);
words('#t8', 7.65, .16); gone('#t8 .w', 7.2 + FORGET - .2);
late = LATE + FORGET;
go('#level', { opacity: 0 }, { opacity: 1, duration: .3, ease: 'none' }, 7.3);
at.forEach((t, k) => {
  const el = `#n${7 - k}`, end = at[k + 1] ?? out;
  go('#flood', k ? pose[k - 1] : asleep, { ...pose[k], duration: end - t, ease: k ? 'expo.out' : 'power4.out' }, t);
  go(el, { opacity: 1, yPercent: k ? 100 : 0, filter: `blur(${k ? 12 : 0}px)` }, { opacity: 1, yPercent: 0, filter: 'blur(0px)', duration: .14, ease: 'power4.out' }, t);
  if (k < 6) go(el, { yPercent: 0, filter: 'blur(0px)' }, { yPercent: -100, filter: 'blur(12px)', duration: .14, ease: 'power4.out' }, end);
  else put(el, { opacity: 0 }, end);
});
go('#flood', pose[6], { scaleX: 1, scaleY: 1, ...flat, borderRadius: 0, duration: .13, ease: 'power3.out' }, out);
go('#left', { opacity: 0 }, { opacity: 1, duration: .15 }, 7.4); put('#left', { opacity: 0 }, at[6] + .07);
put('#left1', { opacity: 1 }, at[6] + .07); put('#left1', { opacity: 0 }, out);
go('#up', { opacity: 1, scale: 1.35, filter: 'blur(16px)' }, { opacity: 1, scale: 1, filter: 'blur(0px)', duration: .18, ease: 'power4.out' }, out);
go('#flood', { clipPath: 'inset(0px 0px 0px 0px round 0px)' }, { clipPath: 'inset(1080px 0px 0px 0px round 0px)', duration: .42, ease: 'power3.in' }, 10.8);

// 4. The file comes apart into characters. The word rolls from Mac to Windows.
words('#t5', 11.3);
go('#b1', { yPercent: 130 }, { yPercent: 0, duration: .3, ease: 'power4.out' }, 11.55);
go('#m1', { opacity: 0 }, { opacity: 1, duration: .15 }, 11.65); put('#m1', { opacity: 0 }, 12.6);
go('#b1', { yPercent: 0 }, { yPercent: -130, duration: .25, ease: 'power3.inOut' }, 12.55);
go('#b2', { yPercent: 130 }, { yPercent: 0, duration: .3, ease: 'power4.out' }, 12.6);
put('#m2', { opacity: 1 }, 12.76);
gone('#t5 .w, #bins, #m2', 13.75);

// Out of mind.
words('#t9', 14, .12); words('#t10', 14.4, .12); gone('#t9 .w, #t10 .w', 13.9 + NOTHING - .2);
late += NOTHING;

// 5. The line, then the logo. Its orange corner turns into place like a clock hand.
go('#t6', { opacity: 1, scale: 1.3, filter: 'blur(18px)' }, { opacity: 1, scale: 1, filter: 'blur(0px)', duration: .2, ease: 'power4.out' }, 13.9);
words('#t7', 14.8, .1);
gone('#t6', 16.75); gone('#t7 .w', 16.75);
go('#lp', { opacity: 0, y: 10 }, { opacity: 1, y: 0, duration: .25, ease: 'power3.out' }, 16.95);
go('#lt', { opacity: 1, rotation: -270 }, { opacity: 1, rotation: 0, duration: .55, ease: 'power3.inOut' }, 16.95);
go('#lw', { clipPath: 'inset(0% 100% -30% 0%)' }, { clipPath: 'inset(0% 0% -30% 0%)', duration: .4, ease: 'power3.out' }, 17.3);

// The characters. Every one is worked out from the time alone.
const CHARS = '.:-=+*08S#', W = 15, H = 25, COLS = 128, ROWS = 44;
const ease = (a, b, v) => { const t = Math.min(1, Math.max(0, (v - a) / (b - a))); return t * t * (3 - 2 * t); };
const rand = (a, b) => { const r = Math.sin(a * 12.9898 + b * 78.233) * 43758.5453; return r - Math.floor(r); };
const pens = ['chars', 'level'].map((id) => { const p = document.getElementById(id).getContext('2d'); p.font = '19px Menlo, monospace'; p.textBaseline = 'top'; return p; });

// basura.png as flat shapes on a 100 x 100 sheet: [darkness, path].
const PHOTO = [[.45, 'M4 16h92v68H4Z'], [.14, 'M11 23h78v54H11Z'], [1, 'm11 77v-12l22-24 18 20 13-12 25 24v4Z'], [1, 'M64 34h12v10H64Z']];
const bits = (() => {
  const w = 60, h = 36, p = new OffscreenCanvas(w, h).getContext('2d', { willReadFrequently: true });
  p.scale(w / 100, h / 100); p.translate(50, 50); p.rotate(-.12); p.scale(.95, .95); p.translate(-50, -50);
  for (const [d, path] of PHOTO) { p.fillStyle = `rgb(${255 * d} ${255 * d} ${255 * d})`; p.fill(new Path2D(path)); }
  const px = p.getImageData(0, 0, w, h).data, list = [];
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const tone = px[(y * w + x) * 4] / 255; if (tone > .06) list.push([x, y, tone]); }
  return list;
})();

function draw(now) {
  // The scenes' own time, which stands still during the two quiet stops. Movement keeps following `now`.
  let t = now - LATE;
  for (const [stop, length] of [[7.2, FORGET], [13.8, NOTHING]]) if (t > stop) t = Math.max(stop, t - length);
  const [pen, lev] = pens;
  pen.clearRect(0, 0, 1920, 1080);
  pen.font = '19px Menlo, monospace';
  // Ground: low during the popup, high for the line, low again at the end.
  const lift = ease(3.7, 4.4, t) * (.13 + .17 * ease(13.8, 14.3, t) - .3 * ease(16.65, 17.35, t));
  const spot = -300 + 2500 * ease(13.9, 16.3, t), heat = ease(13.9, 14.2, t) * (1 - ease(16.1, 16.4, t));
  if (lift) for (let c = 0; c < COLS; c++) {
    const x = c * W, side = Math.abs(x / 1920 - .5) * 2, near = Math.exp(-(((x - spot) / 260) ** 2)) * heat;
    const pile = .16 * Math.exp(-(((x - 630) / 330) ** 2)) * ease(12, 13.4, t) * (1 - ease(13.8, 14.3, t));
    const tall = 1080 * (lift * (.45 + .75 * side * side + .2 * Math.sin(x * .004 + now * 1.3)) + pile + .16 * near);
    for (let r = ROWS - 1; r > 0 && 1080 - r * H < tall; r--) {
      const depth = 1 - (1080 - r * H) / tall, grain = Math.sin(rand(c, r) * 6.283 + now * 2.5) * .5 + .5;
      if (grain > depth * 1.9) continue;
      pen.fillStyle = `rgb(${70 + 170 * near} ${72 + 53 * near} ${80 - 60 * near} / ${Math.min(1, depth * 1.2) * (.45 + .5 * near)})`;
      pen.fillText(CHARS[Math.min(9, Math.floor(depth * 8 + grain * 2.5))], x, r * H);
    }
  }
  pen.font = '15px Menlo, monospace';
  if (t > 10.9 && t < 14.3) for (const [x, y, tone] of bits) {
    const n = rand(x, y), start = 11.75 + (1 - y / 36) * .75 + n * .5, f = Math.max(0, t - start);
    const px = 330 + x * 10, py = 250 + y * 15.5 + 1500 * f * f, sway = Math.sin(n * 40 + f * 9) * 26 * Math.min(1, f * 3);
    if (py > 1060) continue;
    pen.fillStyle = `rgb(40 42 48 / ${.3 + tone * .65})`;
    pen.fillText(CHARS[Math.min(9, Math.floor(tone * 8 + n * 2 + f * 8) % 10)], px + sway, py);
  }
  // The days left, as a level that drops with each day.
  if (t > 7.1 && t < 11.3) {
    let full = 1;
    [...at.slice(1), out].forEach((d) => { full -= ease(d, d + .16, t) / 7; });
    lev.clearRect(0, 0, 1920, 1080);
    for (let c = 0; c < COLS; c++) {
      const top = 1080 * (1 - full) + 22 * Math.sin(c * .13 + now * 5) * Math.min(1, full * 7);
      for (let r = 0; r < ROWS; r++) {
        if (r * H < top || full < .01) continue;
        const depth = Math.min(1, (r * H - top) / 420 + .15), grain = Math.sin(rand(c, r) * 6.283 + now * 6) * .5 + .5;
        if (grain > depth * 1.6) continue;
        lev.fillStyle = `rgb(110 40 0 / ${.2 + .42 * depth})`;
        lev.fillText(CHARS[Math.min(9, Math.floor(depth * 7 + grain * 2.5))], c * W, r * H);
      }
    }
  }
}
const clock = { t: 0 };
tl.fromTo(clock, { t: 0 }, { t: @@END, duration: @@END, ease: 'none', onUpdate: () => draw(clock.t) }, 0);
draw(0);
window.__timelines = window.__timelines || {};
window.__timelines.main = tl;
</script>
</body>
</html>
