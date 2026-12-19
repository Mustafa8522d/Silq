import type { FrameState, ProjectSettings } from "../types/project";
import compositeFragSrc from "./composite.frag.glsl?raw";
import {
  buildCursorAtlasRgba,
  CURSOR_ATLAS_HEIGHT,
  CURSOR_ATLAS_WIDTH,
} from "./cursorAtlas";
import {
  COMPOSITOR_UNIFORM_BYTES,
  COMPOSITOR_UNIFORM_FLOATS,
  packCompositorUniforms,
} from "./types";

const FULLSCREEN_VERT_SRC = `#version 300 es
precision highp float;

void main() {
    vec2 pos = vec2(
        gl_VertexID == 1 ? 3.0 : -1.0,
        gl_VertexID == 2 ? 3.0 : -1.0
    );
    gl_Position = vec4(pos, 0.0, 1.0);
}
`;

export type VideoTextureSource =
  | HTMLVideoElement
  | HTMLCanvasElement
  | HTMLImageElement
  | ImageBitmap;

/**
 * Zero-allocation-per-frame WebGL2 60fps live preview renderer sharing exact
 * 256-byte std140 uniforms, sRGB/linear math, SDF framing, motion blur, and
 * supersampled cursor atlas with the Rust `wgpu` export compositor.
 */
export class CompositeRenderer {
  private readonly canvas: HTMLCanvasElement;
  private readonly gl: WebGL2RenderingContext;
  private readonly program: WebGLProgram;
  private readonly vao: WebGLVertexArrayObject;
  private readonly ubo: WebGLBuffer;
  private readonly sourceTex: WebGLTexture;
  private readonly cursorAtlasTex: WebGLTexture;
  private readonly uniformData = new Float32Array(COMPOSITOR_UNIFORM_FLOATS);
  private sourceWidth = 1;
  private sourceHeight = 1;
  private disposed = false;

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    const gl = canvas.getContext("webgl2", {
      alpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      premultipliedAlpha: false,
      preserveDrawingBuffer: false,
      powerPreference: "high-performance",
    });
    if (!gl) {
      throw new Error("WebGL2 context unavailable in this WebView");
    }
    this.gl = gl;

    const vert = compileShader(gl, gl.VERTEX_SHADER, FULLSCREEN_VERT_SRC);
    const frag = compileShader(gl, gl.FRAGMENT_SHADER, compositeFragSrc);
    this.program = linkProgram(gl, vert, frag);
    gl.deleteShader(vert);
    gl.deleteShader(frag);

    const vao = gl.createVertexArray();
    if (!vao) {
      throw new Error("Failed to create WebGL2 VAO");
    }
    this.vao = vao;

    // Bind 256-byte std140 UBO matching Rust `CompositorUniforms`
    const blockIdx = gl.getUniformBlockIndex(this.program, "CompositorUniforms");
    if (blockIdx === gl.INVALID_INDEX) {
      throw new Error("CompositorUniforms uniform block missing in shader");
    }
    gl.uniformBlockBinding(this.program, blockIdx, 0);

    const ubo = gl.createBuffer();
    if (!ubo) {
      throw new Error("Failed to create WebGL2 UBO");
    }
    this.ubo = ubo;
    gl.bindBuffer(gl.UNIFORM_BUFFER, this.ubo);
    gl.bufferData(gl.UNIFORM_BUFFER, COMPOSITOR_UNIFORM_BYTES, gl.DYNAMIC_DRAW);
    gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, this.ubo);

    // Pre-allocate source video texture (top-left UV origin via UNPACK_FLIP_Y_WEBGL = false)
    this.sourceTex = createLinearClampTexture(gl);
    gl.bindTexture(gl.TEXTURE_2D, this.sourceTex);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA,
      1,
      1,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      new Uint8Array([11, 12, 14, 255])
    );

    // Upload supersampled 384x128 premultiplied linear cursor atlas once
    this.cursorAtlasTex = createLinearClampTexture(gl);
    const atlasPixels = buildCursorAtlasRgba();
    gl.bindTexture(gl.TEXTURE_2D, this.cursorAtlasTex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, 0);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA,
      CURSOR_ATLAS_WIDTH,
      CURSOR_ATLAS_HEIGHT,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      atlasPixels
    );

    gl.useProgram(this.program);
    gl.uniform1i(gl.getUniformLocation(this.program, "u_source_tex"), 0);
    gl.uniform1i(gl.getUniformLocation(this.program, "u_cursor_atlas_tex"), 1);
  }

  public resize(width: number, height: number): void {
    const w = Math.max(2, Math.round(width));
    const h = Math.max(2, Math.round(height));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    this.gl.viewport(0, 0, w, h);
  }

  /**
   * Uploads the current frame of an HTMLVideoElement, canvas, image, or ImageBitmap
   * directly to GPU memory (zero IPC / zero base64 conversion).
   */
  public uploadSource(source: VideoTextureSource): boolean {
    if (this.disposed) {
      return false;
    }
    let w = 0;
    let h = 0;
    if (source instanceof HTMLVideoElement) {
      if (source.readyState < 2 || source.videoWidth === 0 || source.videoHeight === 0) {
        return false;
      }
      w = source.videoWidth;
      h = source.videoHeight;
    } else if (source instanceof HTMLImageElement) {
      if (!source.complete || source.naturalWidth === 0) {
        return false;
      }
      w = source.naturalWidth;
      h = source.naturalHeight;
    } else {
      w = source.width;
      h = source.height;
    }

    if (w <= 0 || h <= 0) {
      return false;
    }

    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.sourceTex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, 0);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);

    if (this.sourceWidth !== w || this.sourceHeight !== h) {
      this.sourceWidth = w;
      this.sourceHeight = h;
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
    } else {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, source);
    }
    return true;
  }

  /** Uploads raw tightly-packed RGBA bytes (useful for synthetic test canvases). */
  public uploadRawRgba(rgba: Uint8Array, width: number, height: number): void {
    if (this.disposed || width <= 0 || height <= 0) {
      return;
    }
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.sourceTex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, 0);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
    if (this.sourceWidth !== width || this.sourceHeight !== height) {
      this.sourceWidth = width;
      this.sourceHeight = height;
      gl.texImage2D(
        gl.TEXTURE_2D,
        0,
        gl.RGBA,
        width,
        height,
        0,
        gl.RGBA,
        gl.UNSIGNED_BYTE,
        rgba
      );
    } else {
      gl.texSubImage2D(
        gl.TEXTURE_2D,
        0,
        0,
        0,
        width,
        height,
        gl.RGBA,
        gl.UNSIGNED_BYTE,
        rgba
      );
    }
  }

  /** Renders a single composited frame at 60fps driven directly by Rust `FrameState`. */
  public render(frame: FrameState, project: ProjectSettings): void {
    if (this.disposed) {
      return;
    }
    const gl = this.gl;
    const outW = this.canvas.width;
    const outH = this.canvas.height;
    if (outW <= 0 || outH <= 0) {
      return;
    }

    packCompositorUniforms(
      this.uniformData,
      outW,
      outH,
      this.sourceWidth,
      this.sourceHeight,
      frame,
      project
    );

    gl.viewport(0, 0, outW, outH);
    gl.useProgram(this.program);

    gl.bindBuffer(gl.UNIFORM_BUFFER, this.ubo);
    gl.bufferSubData(gl.UNIFORM_BUFFER, 0, this.uniformData);

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.sourceTex);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.cursorAtlasTex);

    gl.bindVertexArray(this.vao);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  public dispose(): void {
    if (this.disposed) {
      return;
    }
    this.disposed = true;
    const gl = this.gl;
    gl.deleteTexture(this.sourceTex);
    gl.deleteTexture(this.cursorAtlasTex);
    gl.deleteBuffer(this.ubo);
    gl.deleteVertexArray(this.vao);
    gl.deleteProgram(this.program);
  }
}

function createLinearClampTexture(gl: WebGL2RenderingContext): WebGLTexture {
  const tex = gl.createTexture();
  if (!tex) {
    throw new Error("Failed to create WebGL2 texture");
  }
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  return tex;
}

function compileShader(
  gl: WebGL2RenderingContext,
  type: number,
  source: string
): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) {
    throw new Error("Failed to create WebGL2 shader");
  }
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(shader) ?? "unknown error";
    gl.deleteShader(shader);
    throw new Error(`WebGL2 shader compile failed: ${log}`);
  }
  return shader;
}

function linkProgram(
  gl: WebGL2RenderingContext,
  vert: WebGLShader,
  frag: WebGLShader
): WebGLProgram {
  const program = gl.createProgram();
  if (!program) {
    throw new Error("Failed to create WebGL2 program");
  }
  gl.attachShader(program, vert);
  gl.attachShader(program, frag);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(program) ?? "unknown error";
    gl.deleteProgram(program);
    throw new Error(`WebGL2 program link failed: ${log}`);
  }
  return program;
}
