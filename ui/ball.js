// The ball turning on the Perso page: its own shape and picture, read from
// the user's game, drawn with WebGL. One canvas serves the whole session.
// It turns only while the window is in use, so it costs nothing in a match.

const VERTEX = `#version 300 es
in vec3 position; in vec3 normal; in vec2 uv;
uniform mat3 turn;
out vec3 n; out vec2 t;
void main() {
  vec3 p = turn * position;
  n = turn * normal; t = uv;
  gl_Position = vec4(p.xy * .94, -p.z * .5, 1.);
}`;
const FRAGMENT = `#version 300 es
precision highp float;
in vec3 n; in vec2 t;
uniform sampler2D picture;
out vec4 color;
void main() {
  vec3 m = normalize(n);
  float key = max(dot(m, normalize(vec3(-.45, .65, .6))), 0.);
  float shine = pow(max(dot(reflect(vec3(0., 0., -1.), m), normalize(vec3(-.45, .65, .6))), 0.), 24.);
  float rim = pow(1. - max(m.z, 0.), 3.);
  color = vec4(texture(picture, t).rgb * (.38 + .9 * key) + shine * .22 + rim * .16, 1.);
}`;

const canvas = document.createElement('canvas');
canvas.width = canvas.height = 264;
canvas.setAttribute('role', 'img');
canvas.setAttribute('aria-label', 'Aperçu du ballon, à faire tourner à la souris');

let gl, turnAt, count = 0;
let yaw = 0.6, pitch = 0.35, last = 0, frame = 0;

// Game space has z up and x forward; the screen has y up and z towards us.
const toScreen = (v) => { const o = new Float32Array(v.length); for (let i = 0; i < v.length; i += 3) { o[i] = v[i]; o[i + 1] = v[i + 2]; o[i + 2] = v[i + 1]; } return o; };

function setup(mesh) {
  gl = canvas.getContext('webgl2', { antialias: true, alpha: true });
  if (!gl) throw new Error('WebGL absent');
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source); gl.compileShader(shader); gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  const attribute = (name, data, size) => {
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    const at = gl.getAttribLocation(program, name);
    gl.enableVertexAttribArray(at); gl.vertexAttribPointer(at, size, gl.FLOAT, false, 0, 0);
  };
  attribute('position', toScreen(mesh.positions), 3);
  attribute('normal', toScreen(mesh.normals), 3);
  attribute('uv', new Float32Array(mesh.uvs), 2);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(mesh.indices), gl.STATIC_DRAW);
  count = mesh.indices.length;
  turnAt = gl.getUniformLocation(program, 'turn');
  gl.enable(gl.DEPTH_TEST);
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
}

function draw() {
  const [cy, sy, cp, sp] = [Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch)];
  // Turn around the vertical, then tilt towards us (columns first).
  gl.uniformMatrix3fv(turnAt, false, [cy, sp * sy, -cp * sy, 0, cp, sp, sy, -sp * cy, cp * cy]);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0);
}

function step(now) {
  frame = 0;
  if (!canvas.isConnected || !document.hasFocus()) return;
  if (!held) yaw += Math.min(now - last, 50) * 0.0006;
  last = now;
  draw();
  frame = requestAnimationFrame(step);
}
let still = false;
const run = () => { if (count && !still && !frame && canvas.isConnected) { last = performance.now(); frame = requestAnimationFrame(step); } };
addEventListener('focus', run);

let held = null;
canvas.addEventListener('pointerdown', (e) => { held = [e.clientX, e.clientY]; canvas.setPointerCapture(e.pointerId); });
canvas.addEventListener('pointermove', (e) => {
  if (!held || !count) return;
  yaw += (e.clientX - held[0]) * 0.012;
  pitch = Math.max(-1.4, Math.min(1.4, pitch + (e.clientY - held[1]) * 0.012));
  held = [e.clientX, e.clientY];
  draw();
});
for (const end of ['pointerup', 'pointercancel']) canvas.addEventListener(end, () => { held = null; });

/** Shows the ball in `stage`. `calm`: it does not turn by itself. */
export async function showBall(stage, mesh, picture, calm) {
  const img = new Image();
  img.src = picture;
  await img.decode();
  if (!count) setup(mesh);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
  gl.generateMipmap(gl.TEXTURE_2D);
  still = calm;
  stage.replaceChildren(canvas);
  draw();
  run();
}
