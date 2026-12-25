// Section colours and the live 3D objects. Without this script the page keeps its first gradient and still pictures.
const shader = new URL("scene.frag", document.currentScript.src);
const still = matchMedia("(prefers-reduced-motion:reduce)");

// The language links keep the reader's place and remember the choice.
for (const a of document.querySelectorAll(".lang a")) a.addEventListener("click", () => {
  try { localStorage.setItem("bahasa", a.lang); } catch {}
  a.hash = place === sections[0].id ? "" : place;
});

const links = new Map([...document.querySelectorAll("aside li a")].map(a => [a.dataset.for ?? a.hash.slice(1), a]));
const skins = new Map([...document.querySelectorAll(".skins div")].map(d => [d.dataset.for, d]));
const sections = [...document.querySelectorAll("main section")];
const tabs = [...document.querySelectorAll(".tabs a")];
let current, place = "";
const mark = (a, on) => on ? a.setAttribute("aria-current", "true") : a.removeAttribute("aria-current");
function follow() {
  const line = innerHeight * .45, end = scrollY + innerHeight >= document.documentElement.scrollHeight - 4;
  const at = end ? sections.at(-1) : sections.findLast(s => s.getBoundingClientRect().top <= line) ?? sections[0];
  const id = at.dataset.skin ?? at.id;
  if (at.id !== place) {
    place = at.id;
    for (const a of tabs) mark(a, a.hash.slice(1) === place);
  }
  if (id === current) return;
  current = id;
  for (const [k, d] of skins) d.classList.toggle("on", k === id);
  for (const [k, a] of links) mark(a, k === id);
  center();
}
// On narrow screens the sidebar is a strip that scrolls sideways.
function center() {
  const nav = document.querySelector("aside nav"), a = links.get(current);
  if (nav.scrollWidth > nav.clientWidth) nav.scrollTo({ left: a.offsetLeft - nav.clientWidth / 2 + a.offsetWidth / 2, behavior: still.matches ? "auto" : "smooth" });
}
addEventListener("scroll", follow, { passive: true });
addEventListener("resize", follow);
follow();
document.fonts.ready.then(center);

// The app's own shader (docs/scene.frag is a copy of crates/app/src/scene.frag), drawn by one shared
// WebGL canvas and copied to each object in view.
async function objects() {
  if (still.matches) return;
  const gl = new OffscreenCanvas(1, 1).getContext("webgl2", { failIfMajorPerformanceCaveat: true });
  if (!gl) return;
  const answer = await fetch(shader);
  if (!answer.ok) return;
  const source = await answer.text();
  const head = "#version 300 es\nprecision highp float;\nprecision highp int;\n";
  const build = kind => {
    const program = gl.createProgram();
    for (const [type, text] of [
      [gl.VERTEX_SHADER, head + "out vec2 uv; void main() { uv = vec2(gl_VertexID % 2, gl_VertexID / 2) * 2. - 1.; gl_Position = vec4(uv, 0., 1.); }"],
      [gl.FRAGMENT_SHADER, head + `#define KIND ${kind}\n` + source],
    ]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, text);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    return gl.getProgramParameter(program, gl.LINK_STATUS) ? program : null;
  };

  const all = [...document.querySelectorAll(".obj")].map(box => ({ box, seen: false, program: undefined, yaw: 0, pitch: 0, work: 0, hot: false }));
  const watch = new IntersectionObserver(list => {
    for (const e of list) all.find(o => o.box === e.target).seen = e.isIntersecting;
    wake();
  });
  for (const o of all) {
    watch.observe(o.box);
    o.box.addEventListener("pointerenter", () => o.hot = true);
    o.box.addEventListener("pointerleave", () => o.hot = false);
  }
  let pointer = null, frame = 0, last = 0, slow = 0;
  addEventListener("pointermove", e => { if (e.pointerType === "mouse") pointer = [e.clientX, e.clientY]; }, { passive: true });

  function paint(o, now) {
    o.program ??= build(o.box.dataset.kind);
    if (!o.program) return;
    const place = o.box.getBoundingClientRect(), size = Math.min(Math.round(place.width * Math.min(devicePixelRatio, 2)), 640);
    if (!o.canvas) {
      o.canvas = document.createElement("canvas");
      o.canvas.setAttribute("aria-hidden", "true");
      o.box.append(o.canvas);
      o.to = o.canvas.getContext("2d");
    }
    if (o.canvas.width !== size) o.canvas.width = o.canvas.height = size;
    if (gl.canvas.width !== size) gl.canvas.width = gl.canvas.height = size;
    const limit = v => Math.max(-1, Math.min(1, v));
    const x = pointer ? limit((pointer[0] - place.x - place.width / 2) / 500) : 0, y = pointer ? limit((pointer[1] - place.y - place.height / 2) / 500) : 0;
    o.yaw += (Math.sin(now * .5) * .3 - x * .55 - o.yaw) * .1;
    o.pitch += (.14 + y * .35 - o.pitch) * .1;
    o.work += ((o.hot ? 1 : 0) - o.work) * .08;
    const at = name => gl.getUniformLocation(o.program, name);
    gl.viewport(0, 0, size, size);
    gl.useProgram(o.program);
    gl.uniform1f(at("time"), now + 5);
    gl.uniform1f(at("work"), o.work);
    gl.uniform1f(at("grow"), 1);
    gl.uniform1f(at("fade"), 1);
    gl.uniform1f(at("pixel"), 2 / size);
    gl.uniform2f(at("turn"), o.yaw, o.pitch);
    gl.uniform3f(at("accent"), ...o.box.dataset.accent.split(",").map(Number));
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    o.to.clearRect(0, 0, size, size);
    o.to.drawImage(gl.canvas, 0, 0);
    o.box.classList.add("live");
  }
  function stop() {
    watch.disconnect();
    for (const o of all) { o.box.classList.remove("live"); o.canvas?.remove(); o.seen = false; }
  }
  function tick(ms) {
    frame = 0;
    const seen = all.filter(o => o.seen);
    if (!seen.length || still.matches) { if (still.matches) stop(); last = 0; return; }
    // Machines that cannot keep up go back to the still pictures.
    if (last && !document.hidden) slow = ms - last > 42 ? slow + 1 : Math.max(0, slow - .5);
    last = ms;
    if (slow > 12 || gl.isContextLost()) return stop();
    for (const o of seen) paint(o, ms / 1000);
    wake();
  }
  function wake() { frame ||= requestAnimationFrame(tick); }
}
objects().catch(() => {});
