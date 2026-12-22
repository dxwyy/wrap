// 3D previews on the Perso page: the ball or a car, their own shape read from
// the user's game, drawn with WebGL. A viewer keeps its canvas for the whole
// session. It turns only while the window is in use, so it costs nothing
// during a match.

const VERTEX = `#version 300 es
in vec3 position; in vec3 normal; in vec2 uv;
uniform mat3 turn; uniform vec2 zoom;
out vec3 n; out vec2 t;
void main() {
  vec3 p = turn * position;
  n = turn * normal; t = uv;
  float near = 1. + p.z * .16;
  gl_Position = vec4(p.xy * zoom * near, -p.z * .5, 1.);
}`;
const FRAGMENT = `#version 300 es
precision highp float;
in vec3 n; in vec2 t;
uniform sampler2D picture; uniform float plain;
out vec4 color;
void main() {
  vec3 m = normalize(n);
  if (m.z < 0.) m = -m; // inside of thin parts
  vec3 sun = normalize(vec3(-.45, .65, .6));
  float key = max(dot(m, sun), 0.);
  float shine = pow(max(dot(reflect(vec3(0., 0., -1.), m), sun), 0.), 24.);
  float rim = pow(1. - max(m.z, 0.), 3.);
  vec3 paint = mix(texture(picture, t).rgb, vec3(.22, .22, .24), plain);
  color = vec4(paint * (.5 + .85 * key) + shine * .26 + rim * .24, 1.);
}`;

// Game space has z up and x forward; the screen has y up and z towards us.
const toScreen = (v) => { const o = new Float32Array(v.length); for (let i = 0; i < v.length; i += 3) { o[i] = v[i]; o[i + 1] = v[i + 2]; o[i + 2] = v[i + 1]; } return o; };

/** `width`×`height` in screen pixels; `size` is how much of the height the shape fills. */
export function viewer({ label, width, height, size, yaw = 0.6, pitch = 0.35 }) {
  const canvas = document.createElement('canvas');
  canvas.width = width * 2;
  canvas.height = height * 2;
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', label);
  let gl, at, mesh = null, speed = 0, last = 0, frame = 0, still = false, held = null;

  function start() {
    gl = canvas.getContext('webgl2', { antialias: true });
    if (!gl) throw new Error('WebGL absent');
    const program = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source); gl.compileShader(shader); gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    at = { turn: gl.getUniformLocation(program, 'turn'), plain: gl.getUniformLocation(program, 'plain'), buffers: {} };
    for (const [name, n] of [['position', 3], ['normal', 3], ['uv', 2]]) {
      gl.bindBuffer(gl.ARRAY_BUFFER, at.buffers[name] = gl.createBuffer());
      const place = gl.getAttribLocation(program, name);
      gl.enableVertexAttribArray(place); gl.vertexAttribPointer(place, n, gl.FLOAT, false, 0, 0);
    }
    gl.uniform2f(gl.getUniformLocation(program, 'zoom'), size * height / width, size);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.enable(gl.DEPTH_TEST);
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  }

  function load(shape) {
    for (const [name, data] of [['position', toScreen(shape.positions)], ['normal', toScreen(shape.normals)], ['uv', new Float32Array(shape.uvs)]]) {
      gl.bindBuffer(gl.ARRAY_BUFFER, at.buffers[name]);
      gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    }
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(shape.indices), gl.STATIC_DRAW);
    mesh = shape;
  }

  function draw() {
    const [cy, sy, cp, sp] = [Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch)];
    // Turn around the vertical, then tilt towards us (columns first).
    gl.uniformMatrix3fv(at.turn, false, [cy, sp * sy, -cp * sy, 0, cp, sp, sy, -sp * cy, cp * cy]);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    // The plain parts, then the ones that show the picture.
    let from = 0;
    const part = (first, count, plain) => { if (count > 0) { gl.uniform1f(at.plain, plain); gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_INT, first * 4); } };
    for (const [first, count] of mesh.shown) { part(from, first - from, 1); part(first, count, 0); from = first + count; }
    part(from, mesh.indices.length - from, 1);
  }

  function step(now) {
    frame = 0;
    if (!canvas.isConnected) { canvas.width = canvas.height = 1; return; } // off the page: no picture to keep
    if (!document.hasFocus()) return;
    const dt = Math.min(now - last, 50);
    last = now;
    if (!held) {
      // A throw slows down to the usual pace.
      speed += (0.0006 - speed) * Math.min(1, dt * 0.004);
      yaw += speed * dt;
    }
    draw();
    frame = requestAnimationFrame(step);
  }
  const run = () => { if (mesh && !still && !frame && canvas.isConnected) { last = performance.now(); frame = requestAnimationFrame(step); } };
  addEventListener('focus', run);

  canvas.addEventListener('pointerdown', (e) => { held = { x: e.clientX, y: e.clientY, t: e.timeStamp }; speed = 0; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener('pointermove', (e) => {
    if (!held || !mesh) return;
    const dx = (e.clientX - held.x) * 0.012;
    yaw += dx;
    speed = dx / Math.max(e.timeStamp - held.t, 8);
    pitch = Math.max(-1.4, Math.min(1.4, pitch + (e.clientY - held.y) * 0.012));
    held = { x: e.clientX, y: e.clientY, t: e.timeStamp };
    draw();
  });
  for (const end of ['pointerup', 'pointercancel']) canvas.addEventListener(end, () => { held = null; });

  /** Shows a shape in `stage`. `calm`: it does not turn by itself. */
  return async function show(stage, shape, picture, calm) {
    const img = new Image();
    img.src = picture;
    await img.decode();
    if (canvas.width === 1) { canvas.width = width * 2; canvas.height = height * 2; }
    if (!gl) start();
    if (mesh !== shape) load(shape);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
    gl.generateMipmap(gl.TEXTURE_2D);
    still = calm;
    if (canvas.parentElement !== stage) stage.replaceChildren(canvas);
    draw();
    run();
  };
}
