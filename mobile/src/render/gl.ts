// WebGL2 instanced-quad sprite batcher. One instance = one textured quad:
// a world rectangle, a texel rectangle and a layer of a 2D-array texture.
// A batch is drawn with a single drawArraysInstanced call, so a whole draw
// layer (ground chunks, Y-sorted scenery + actors) is one draw call per
// bound texture array instead of one per image.

const VS = `#version 300 es
layout(location = 0) in vec4 a_dst;   // world x, y, w, h
layout(location = 1) in vec4 a_src;   // texel u, v, w, h
layout(location = 2) in vec2 a_la;    // array layer, alpha
uniform vec4 u_view;   // world origin x, y; clip scale x, y
uniform vec2 u_off;    // clip offset x, y
uniform vec2 u_texel;  // 1 / texture width, 1 / texture height
out highp vec3 v_uv;
out mediump float v_alpha;
void main() {
  vec2 c = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1));
  vec2 p = a_dst.xy + c * a_dst.zw;
  gl_Position = vec4((p - u_view.xy) * u_view.zw + u_off, 0.0, 1.0);
  v_uv = vec3((a_src.xy + c * a_src.zw) * u_texel, a_la.x);
  v_alpha = a_la.y;
}`;

const FS = `#version 300 es
precision mediump float;
precision mediump sampler2DArray;
uniform sampler2DArray u_tex;
in highp vec3 v_uv;
in mediump float v_alpha;
out vec4 o_color;
void main() {
  o_color = texture(u_tex, v_uv) * v_alpha;   // premultiplied alpha
}`;

export const INSTANCE_FLOATS = 10;

function compile(gl: WebGL2RenderingContext, type: number, source: string): WebGLShader {
  const shader = gl.createShader(type)!;
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    throw new Error(`shader: ${gl.getShaderInfoLog(shader)}`);
  }
  return shader;
}

/** Projection of a world rectangle onto the current render target. */
export interface View {
  x: number;
  y: number;
  /** World pixels covered horizontally / vertically. */
  w: number;
  h: number;
  /** true when drawing into a framebuffer texture (row 0 = world y). */
  offscreen: boolean;
}

export class SpriteBatch {
  private readonly program: WebGLProgram;
  private readonly vao: WebGLVertexArrayObject;
  private readonly buffer: WebGLBuffer;
  private data: Float32Array;
  private readonly uView: WebGLUniformLocation;
  private readonly uOff: WebGLUniformLocation;
  private readonly uTexel: WebGLUniformLocation;
  count = 0;
  /** Draw calls and instances since the last `resetStats`. */
  draws = 0;
  instances = 0;

  constructor(private readonly gl: WebGL2RenderingContext, capacity = 4096) {
    const program = gl.createProgram()!;
    gl.attachShader(program, compile(gl, gl.VERTEX_SHADER, VS));
    gl.attachShader(program, compile(gl, gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(`program: ${gl.getProgramInfoLog(program)}`);
    this.program = program;
    this.uView = gl.getUniformLocation(program, 'u_view')!;
    this.uOff = gl.getUniformLocation(program, 'u_off')!;
    this.uTexel = gl.getUniformLocation(program, 'u_texel')!;
    gl.useProgram(program);
    gl.uniform1i(gl.getUniformLocation(program, 'u_tex'), 0);
    this.data = new Float32Array(capacity * INSTANCE_FLOATS);
    this.vao = gl.createVertexArray()!;
    this.buffer = gl.createBuffer()!;
    gl.bindVertexArray(this.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.data.byteLength, gl.DYNAMIC_DRAW);
    const stride = INSTANCE_FLOATS * 4;
    const attrib = (loc: number, size: number, offset: number) => {
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, size, gl.FLOAT, false, stride, offset);
      gl.vertexAttribDivisor(loc, 1);
    };
    attrib(0, 4, 0);
    attrib(1, 4, 16);
    attrib(2, 2, 32);
    gl.bindVertexArray(null);
  }

  /** Append one quad. */
  push(x: number, y: number, w: number, h: number, u: number, v: number, tw: number, th: number, layer: number, alpha = 1): void {
    if ((this.count + 1) * INSTANCE_FLOATS > this.data.length) this.grow();
    const d = this.data;
    let o = this.count * INSTANCE_FLOATS;
    d[o++] = x;
    d[o++] = y;
    d[o++] = w;
    d[o++] = h;
    d[o++] = u;
    d[o++] = v;
    d[o++] = tw;
    d[o++] = th;
    d[o++] = layer;
    d[o] = alpha;
    this.count += 1;
  }

  /** Append `n` prepared instances from `src` (INSTANCE_FLOATS each) in `order`. */
  pushOrdered(src: Float32Array, order: Uint32Array, n: number): void {
    while ((this.count + n) * INSTANCE_FLOATS > this.data.length) this.grow();
    const d = this.data;
    let o = this.count * INSTANCE_FLOATS;
    for (let i = 0; i < n; i += 1) {
      const s = (order[i] & 0xffff) * INSTANCE_FLOATS;
      for (let k = 0; k < INSTANCE_FLOATS; k += 1) d[o++] = src[s + k];
    }
    this.count += n;
  }

  /** Draw the pending quads with `texture` (a 2D array of `texW` x `texH` layers). */
  flush(texture: WebGLTexture, texW: number, texH: number, view: View): void {
    if (this.count === 0) return;
    const gl = this.gl;
    gl.useProgram(this.program);
    const sx = 2 / view.w;
    const sy = view.offscreen ? 2 / view.h : -2 / view.h;
    gl.uniform4f(this.uView, view.x, view.y, sx, sy);
    gl.uniform2f(this.uOff, -1, view.offscreen ? -1 : 1);
    gl.uniform2f(this.uTexel, 1 / texW, 1 / texH);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, texture);
    gl.bindVertexArray(this.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.data, 0, this.count * INSTANCE_FLOATS);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, this.count);
    gl.bindVertexArray(null);
    this.draws += 1;
    this.instances += this.count;
    this.count = 0;
  }

  resetStats(): void {
    this.draws = 0;
    this.instances = 0;
  }

  private grow(): void {
    const gl = this.gl;
    const next = new Float32Array(this.data.length * 2);
    next.set(this.data);
    this.data = next;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, next.byteLength, gl.DYNAMIC_DRAW);
  }
}

/** A `layers`-deep RGBA8 2D-array texture with linear filtering. */
export function createArrayTexture(gl: WebGL2RenderingContext, w: number, h: number, layers: number): WebGLTexture {
  const tex = gl.createTexture()!;
  gl.bindTexture(gl.TEXTURE_2D_ARRAY, tex);
  gl.texStorage3D(gl.TEXTURE_2D_ARRAY, 1, gl.RGBA8, w, h, layers);
  gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  return tex;
}
