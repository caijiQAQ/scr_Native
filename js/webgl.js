(function (G) {
  'use strict';
  var C = {
    DEPTH_BUFFER_BIT: 0x100, STENCIL_BUFFER_BIT: 0x400, COLOR_BUFFER_BIT: 0x4000,
    POINTS: 0, LINES: 1, LINE_LOOP: 2, LINE_STRIP: 3, TRIANGLES: 4, TRIANGLE_STRIP: 5, TRIANGLE_FAN: 6,
    ZERO: 0, ONE: 1, SRC_COLOR: 0x300, ONE_MINUS_SRC_COLOR: 0x301, SRC_ALPHA: 0x302, ONE_MINUS_SRC_ALPHA: 0x303,
    DST_ALPHA: 0x304, ONE_MINUS_DST_ALPHA: 0x305, DST_COLOR: 0x306, ONE_MINUS_DST_COLOR: 0x307, SRC_ALPHA_SATURATE: 0x308,
    FUNC_ADD: 0x8006, FUNC_SUBTRACT: 0x800a, FUNC_REVERSE_SUBTRACT: 0x800b,
    ARRAY_BUFFER: 0x8892, ELEMENT_ARRAY_BUFFER: 0x8893, STREAM_DRAW: 0x88e0, STATIC_DRAW: 0x88e4, DYNAMIC_DRAW: 0x88e8,
    CULL_FACE: 0xb44, BLEND: 0xbe2, DITHER: 0xbd0, STENCIL_TEST: 0xb90, DEPTH_TEST: 0xb71, SCISSOR_TEST: 0xc11,
    POLYGON_OFFSET_FILL: 0x8037, SAMPLE_ALPHA_TO_COVERAGE: 0x809e, SAMPLE_COVERAGE: 0x80a0,
    NO_ERROR: 0, INVALID_ENUM: 0x500, INVALID_VALUE: 0x501, INVALID_OPERATION: 0x502, OUT_OF_MEMORY: 0x505,
    CW: 0x900, CCW: 0x901, FRONT: 0x404, BACK: 0x405, FRONT_AND_BACK: 0x408,
    BYTE: 0x1400, UNSIGNED_BYTE: 0x1401, SHORT: 0x1402, UNSIGNED_SHORT: 0x1403, INT: 0x1404, UNSIGNED_INT: 0x1405, FLOAT: 0x1406,
    DEPTH_COMPONENT: 0x1902, ALPHA: 0x1906, RGB: 0x1907, RGBA: 0x1908, LUMINANCE: 0x1909, LUMINANCE_ALPHA: 0x190a,
    RGBA8: 0x8058, UNSIGNED_SHORT_4_4_4_4: 0x8033, UNSIGNED_SHORT_5_5_5_1: 0x8034, UNSIGNED_SHORT_5_6_5: 0x8363,
    FRAGMENT_SHADER: 0x8b30, VERTEX_SHADER: 0x8b31, COMPILE_STATUS: 0x8b81, LINK_STATUS: 0x8b82, DELETE_STATUS: 0x8b80,
    VALIDATE_STATUS: 0x8b83, ATTACHED_SHADERS: 0x8b85, ACTIVE_UNIFORMS: 0x8b86, ACTIVE_ATTRIBUTES: 0x8b89, SHADER_TYPE: 0x8b4f,
    NEVER: 0x200, LESS: 0x201, EQUAL: 0x202, LEQUAL: 0x203, GREATER: 0x204, NOTEQUAL: 0x205, GEQUAL: 0x206, ALWAYS: 0x207,
    KEEP: 0x1e00, REPLACE: 0x1e01, INCR: 0x1e02, DECR: 0x1e03, INVERT: 0x150a,
    VENDOR: 0x1f00, RENDERER: 0x1f01, VERSION: 0x1f02, SHADING_LANGUAGE_VERSION: 0x8b8c,
    NEAREST: 0x2600, LINEAR: 0x2601, NEAREST_MIPMAP_NEAREST: 0x2700, LINEAR_MIPMAP_NEAREST: 0x2701,
    NEAREST_MIPMAP_LINEAR: 0x2702, LINEAR_MIPMAP_LINEAR: 0x2703,
    TEXTURE_MAG_FILTER: 0x2800, TEXTURE_MIN_FILTER: 0x2801, TEXTURE_WRAP_S: 0x2802, TEXTURE_WRAP_T: 0x2803,
    TEXTURE_2D: 0xde1, TEXTURE: 0x1702, TEXTURE_CUBE_MAP: 0x8513, MAX_TEXTURE_SIZE: 0xd33, MAX_VIEWPORT_DIMS: 0xd3a,
    MAX_TEXTURE_IMAGE_UNITS: 0x8872, MAX_VERTEX_ATTRIBS: 0x8869, MAX_COMBINED_TEXTURE_IMAGE_UNITS: 0x8b4d,
    MAX_RENDERBUFFER_SIZE: 0x84e8, ALIASED_POINT_SIZE_RANGE: 0x846d, ALIASED_LINE_WIDTH_RANGE: 0x846e,
    TEXTURE0: 0x84c0, TEXTURE1: 0x84c1, TEXTURE2: 0x84c2, TEXTURE3: 0x84c3, ACTIVE_TEXTURE: 0x84e0,
    REPEAT: 0x2901, CLAMP_TO_EDGE: 0x812f, MIRRORED_REPEAT: 0x8370,
    FRAMEBUFFER: 0x8d40, RENDERBUFFER: 0x8d41, COLOR_ATTACHMENT0: 0x8ce0, DEPTH_ATTACHMENT: 0x8d00,
    STENCIL_ATTACHMENT: 0x8d20, DEPTH_STENCIL_ATTACHMENT: 0x821a, DEPTH_COMPONENT16: 0x81a5, STENCIL_INDEX8: 0x8d48,
    DEPTH_STENCIL: 0x84f9, FRAMEBUFFER_COMPLETE: 0x8cd5, FRAMEBUFFER_BINDING: 0x8ca6,
    UNPACK_FLIP_Y_WEBGL: 0x9240, UNPACK_PREMULTIPLY_ALPHA_WEBGL: 0x9241, UNPACK_COLORSPACE_CONVERSION_WEBGL: 0x9243,
    UNPACK_ALIGNMENT: 0xcf5, PACK_ALIGNMENT: 0xd05, CONTEXT_LOST_WEBGL: 0x9242, BROWSER_DEFAULT_WEBGL: 0x9244,
    FLOAT_VEC2: 0x8b50, FLOAT_VEC3: 0x8b51, FLOAT_VEC4: 0x8b52, SAMPLER_2D: 0x8b5e, FLOAT_MAT4: 0x8b5c,
    HIGH_FLOAT: 0x8df2, MEDIUM_FLOAT: 0x8df1, LOW_FLOAT: 0x8df0,
    // --- additive enums (TurboWarp / twgl); unused by Construct 2 ---
    BUFFER_SIZE: 0x8764, BUFFER_USAGE: 0x8765,
    FLOAT_MAT2: 0x8b5a, FLOAT_MAT3: 0x8b5b, INT_VEC2: 0x8b53, INT_VEC3: 0x8b54, INT_VEC4: 0x8b55,
    BOOL: 0x8b56, BOOL_VEC2: 0x8b57, BOOL_VEC3: 0x8b58, BOOL_VEC4: 0x8b59, SAMPLER_CUBE: 0x8b60,
    ACTIVE_UNIFORM_MAX_LENGTH: 0x8b87, ACTIVE_ATTRIBUTE_MAX_LENGTH: 0x8b8a,
    CURRENT_VERTEX_ATTRIB: 0x8626, VERTEX_ATTRIB_ARRAY_ENABLED: 0x8622, VERTEX_ATTRIB_ARRAY_SIZE: 0x8623,
    VERTEX_ATTRIB_ARRAY_STRIDE: 0x8624, VERTEX_ATTRIB_ARRAY_TYPE: 0x8625, VERTEX_ATTRIB_ARRAY_NORMALIZED: 0x886a,
    VERTEX_ATTRIB_ARRAY_BUFFER_BINDING: 0x889f, VERTEX_ATTRIB_ARRAY_POINTER: 0x8645,
    FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE: 0x8cd0, FRAMEBUFFER_ATTACHMENT_OBJECT_NAME: 0x8cd1,
    FRAMEBUFFER_ATTACHMENT_TEXTURE_LEVEL: 0x8cd2, FRAMEBUFFER_ATTACHMENT_TEXTURE_CUBE_MAP_FACE: 0x8cd3,
    RENDERBUFFER_WIDTH: 0x8d42, RENDERBUFFER_HEIGHT: 0x8d43, RENDERBUFFER_INTERNAL_FORMAT: 0x8d44,
    RENDERBUFFER_RED_SIZE: 0x8d50, RENDERBUFFER_GREEN_SIZE: 0x8d51, RENDERBUFFER_BLUE_SIZE: 0x8d52,
    RENDERBUFFER_ALPHA_SIZE: 0x8d53, RENDERBUFFER_DEPTH_SIZE: 0x8d54, RENDERBUFFER_STENCIL_SIZE: 0x8d55,
    STENCIL_INDEX1: 0x8d46, STENCIL_INDEX4: 0x8d47, STENCIL_BITS: 0xd57, DEPTH_BITS: 0xd56,
    MAX_CUBE_MAP_TEXTURE_SIZE: 0x851c, MAX_VERTEX_TEXTURE_IMAGE_UNITS: 0x8b4c,
    MAX_VERTEX_UNIFORM_VECTORS: 0x8dfb, MAX_FRAGMENT_UNIFORM_VECTORS: 0x8dfd, MAX_VARYING_VECTORS: 0x8dfc,
    IMPLEMENTATION_COLOR_READ_TYPE: 0x8b9a, IMPLEMENTATION_COLOR_READ_FORMAT: 0x8b9b,
    TEXTURE_BINDING_2D: 0x8069, TEXTURE_BINDING_CUBE_MAP: 0x8514, ARRAY_BUFFER_BINDING: 0x8894,
    ELEMENT_ARRAY_BUFFER_BINDING: 0x8895, FRAMEBUFFER_BINDING: 0x8ca6, RENDERBUFFER_BINDING: 0x8ca7,
    CURRENT_PROGRAM: 0x8b8d, STENCIL_CLEAR_VALUE: 0xb91, STENCIL_FUNC: 0xb92, STENCIL_REF: 0xb93,
    STENCIL_VALUE_MASK: 0xb94, STENCIL_FAIL: 0xb95, STENCIL_PASS_DEPTH_FAIL: 0xb96, STENCIL_PASS_DEPTH_PASS: 0xb97,
    STENCIL_WRITEMASK: 0xb98, BLEND_DST_RGB: 0x80c8, BLEND_SRC_RGB: 0x80c9, BLEND_DST_ALPHA: 0x80ca,
    BLEND_SRC_ALPHA: 0x80cb, BLEND_EQUATION_RGB: 0x8009, BLEND_EQUATION_ALPHA: 0x883d,
    DEPTH_WRITEMASK: 0xb72, DEPTH_FUNC: 0xb74, DEPTH_CLEAR_VALUE: 0xb73,
    UNPACK_COLORSPACE_CONVERSION_WEBGL: 0x9243, NONE: 0,
    TEXTURE_CUBE_MAP_POSITIVE_X: 0x8515, TEXTURE_CUBE_MAP_NEGATIVE_X: 0x8516,
    TEXTURE_CUBE_MAP_POSITIVE_Y: 0x8517, TEXTURE_CUBE_MAP_NEGATIVE_Y: 0x8518,
    TEXTURE_CUBE_MAP_POSITIVE_Z: 0x8519, TEXTURE_CUBE_MAP_NEGATIVE_Z: 0x851a
  };
  var STR = {};
  STR[C.VENDOR] = 'WebKit';
  STR[C.RENDERER] = 'WebKit WebGL';
  STR[C.SHADING_LANGUAGE_VERSION] = 'WebGL GLSL ES 1.0';

  function Obj(id) {
    this.__id = id;
  }
  function idOf(o) {
    return o ? o.__id : 0;
  }

  var objectClasses = Object.create(null);
  G.__makeWebGL = function (canvas, gl2, distinguishObjects, drawingBuffer) {
    var n = G.__n.gl;
    function makeObject(id, type) {
      if (!distinguishObjects) return new Obj(id);
      var Type = objectClasses[type];
      if (!Type) Type = objectClasses[type] = function WebGLObject(id) { this.__id = id; };
      return new Type(id);
    }
    var premul = false,
      flipY = false,
      lost = false;
    var ctx = Object.create(C);
    ctx.canvas = canvas;
    Object.defineProperty(ctx, 'drawingBufferWidth', { get: function () { return canvas.width; } });
    Object.defineProperty(ctx, 'drawingBufferHeight', { get: function () { return canvas.height; } });
    ctx.isContextLost = function () { return lost; };
    ctx.getContextAttributes = function () {
      return { alpha: !drawingBuffer || drawingBuffer.alpha, depth: false, stencil: false, antialias: false, premultipliedAlpha: true, preserveDrawingBuffer: !!(drawingBuffer && drawingBuffer.preserve) };
    };
    ctx.getExtension = function (name) {
      if (name === 'WEBGL_debug_renderer_info') return { UNMASKED_VENDOR_WEBGL: 0x9245, UNMASKED_RENDERER_WEBGL: 0x9246 };
      return null;
    };
    ctx.getSupportedExtensions = function () { return ['WEBGL_debug_renderer_info']; };
    ctx.getParameter = function (p) {
      if (p === C.VERSION) return gl2 ? 'WebGL 2.0' : 'WebGL 1.0';
      if (p in STR) return STR[p];
      if (p === 0x9245) return n.getString(C.VENDOR);
      if (p === 0x9246) return n.getString(C.RENDERER);
      if (p === C.ALIASED_POINT_SIZE_RANGE || p === C.ALIASED_LINE_WIDTH_RANGE) return new Float32Array([1, 2048]);
      if (p === C.MAX_VIEWPORT_DIMS) return new Int32Array([16384, 16384]);
      if (p === C.UNPACK_PREMULTIPLY_ALPHA_WEBGL) return premul;
      if (p === C.UNPACK_FLIP_Y_WEBGL) return flipY;
      return n.getInteger(p);
    };
    ctx.getShaderPrecisionFormat = function () { return { rangeMin: 127, rangeMax: 127, precision: 23 }; };
    ctx.getError = function () { return n.getError(); };
    ctx.pixelStorei = function (p, v) {
      if (p === C.UNPACK_PREMULTIPLY_ALPHA_WEBGL) premul = !!v;
      else if (p === C.UNPACK_FLIP_Y_WEBGL) flipY = !!v;
      else n.pixelStorei(p, v);
    };
    ['createBuffer', 'createTexture', 'createFramebuffer', 'createRenderbuffer', 'createProgram'].forEach(function (k) {
      ctx[k] = function () { return makeObject(n[k](), k.slice(6)); };
    });
    ctx.createShader = function (t) { return makeObject(n.createShader(t), 'Shader'); };
    ['deleteBuffer', 'deleteTexture', 'deleteFramebuffer', 'deleteRenderbuffer', 'deleteProgram', 'deleteShader'].forEach(function (k) {
      ctx[k] = function (o) { if (o && o.__id) { n[k](o.__id); o.__id = 0; } };
    });
    ctx.bindBuffer = function (t, o) { n.bindBuffer(t, idOf(o)); };
    ctx.bindTexture = function (t, o) { n.bindTexture(t, idOf(o)); };
    ctx.bindFramebuffer = function (t, o) { n.bindFramebuffer(t, idOf(o)); };
    ctx.bindRenderbuffer = function (t, o) { n.bindRenderbuffer(t, idOf(o)); };
    ctx.bufferData = function (t, d, usage) {
      if (typeof d === 'number') n.bufferDataSize(t, d, usage);
      else n.bufferData(t, d, usage);
    };
    ctx.bufferSubData = function (t, off, d) { n.bufferSubData(t, off, d); };
    ctx.activeTexture = function (u) { n.activeTexture(u); };
    ctx.texParameteri = function (t, p, v) { n.texParameteri(t, p, v); };
    ctx.texParameterf = function (t, p, v) { n.texParameteri(t, p, v); };
    ctx.generateMipmap = function (t) { n.generateMipmap(t); };
    ctx.texImage2D = function (target, level, ifmt) {
      var a = arguments;
      if (a.length >= 9) {
        var px = a[8];
        n.texImage2D(target, level, ifmt, a[3], a[4], a[6], a[7], px ? new Uint8Array(px.buffer, px.byteOffset, px.byteLength) : null, false, flipY);
        return;
      }
      var fmt = a[3], type = a[4], src = a[5];
      if (src.__file && !src.__pxc) {
        n.texImage2DFile(target, level, C.RGBA, src.__file, premul, flipY);
        return;
      }
      var w = src.width, h = src.height, data = src.__px || src.data || null;
      if (src.__videoFrame) { w = src.videoWidth; h = src.videoHeight; }
      if (src.__gl) data = null;
      n.texImage2D(target, level, C.RGBA, w, h, C.RGBA, C.UNSIGNED_BYTE, data ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength) : null, premul, flipY);
    };
    ctx.texSubImage2D = function (target, level, x, y) {
      var a = arguments;
      if (a.length >= 9) {
        var px = a[8];
        n.texSubImage2D(target, level, x, y, a[4], a[5], a[6], a[7], new Uint8Array(px.buffer, px.byteOffset, px.byteLength), false, flipY);
        return;
      }
      var src = a[6], data = src.__px || src.data;
      if (data) n.texSubImage2D(target, level, x, y, src.__videoFrame ? src.videoWidth : src.width,
        src.__videoFrame ? src.videoHeight : src.height, C.RGBA, C.UNSIGNED_BYTE,
        new Uint8Array(data.buffer, data.byteOffset, data.byteLength), premul, flipY);
    };
    ctx.copyTexImage2D = function (t, l, f, x, y, w, h, b) { n.copyTexImage2D(t, l, f, x, y, w, h, b); };
    ctx.copyTexSubImage2D = function (t, l, xo, yo, x, y, w, h) { n.copyTexSubImage2D(t, l, xo, yo, x, y, w, h); };
    ctx.framebufferTexture2D = function (t, att, tt, tex, l) { n.framebufferTexture2D(t, att, tt, idOf(tex), l); };
    ctx.framebufferRenderbuffer = function (t, att, rt, rb) { n.framebufferRenderbuffer(t, att, rt, idOf(rb)); };
    ctx.renderbufferStorage = function (t, f, w, h) { n.renderbufferStorage(t, f, w, h); };
    ctx.checkFramebufferStatus = function (t) { return n.checkFramebufferStatus(t); };
    ctx.shaderSource = function (s, src) { n.shaderSource(s.__id, String(src)); };
    ctx.compileShader = function (s) { n.compileShader(s.__id); };
    ctx.getShaderParameter = function (s, p) {
      var v = n.getShaderParameter(s.__id, p);
      return p === C.SHADER_TYPE ? v : !!v;
    };
    ctx.getShaderInfoLog = function (s) { return n.getShaderInfoLog(s.__id); };
    ctx.attachShader = function (p, s) { n.attachShader(p.__id, s.__id); };
    ctx.detachShader = function (p, s) { n.detachShader(p.__id, s.__id); };
    ctx.linkProgram = function (p) { n.linkProgram(p.__id); };
    ctx.validateProgram = function () {};
    ctx.getProgramParameter = function (p, q) {
      var v = n.getProgramParameter(p.__id, q);
      return q === C.LINK_STATUS || q === C.DELETE_STATUS || q === C.VALIDATE_STATUS ? !!v : v;
    };
    ctx.getProgramInfoLog = function (p) { return n.getProgramInfoLog(p.__id); };
    ctx.useProgram = function (p) { n.useProgram(idOf(p)); };
    ctx.getAttribLocation = function (p, name) { return n.getAttribLocation(p.__id, String(name)); };
    ctx.bindAttribLocation = function (p, i, name) { n.bindAttribLocation(p.__id, i, String(name)); };
    ctx.getUniformLocation = function (p, name) {
      var l = n.getUniformLocation(p.__id, String(name));
      return l < 0 ? null : new Obj(l);
    };
    ctx.uniform1f = function (l, x) { if (l) n.uniform1f(l.__id, x); };
    ctx.uniform2f = function (l, x, y) { if (l) n.uniform2f(l.__id, x, y); };
    ctx.uniform3f = function (l, x, y, z) { if (l) n.uniform3f(l.__id, x, y, z); };
    ctx.uniform4f = function (l, x, y, z, w) { if (l) n.uniform4f(l.__id, x, y, z, w); };
    ctx.uniform1i = function (l, x) { if (l) n.uniform1i(l.__id, x); };
    ctx.uniform1fv = function (l, v) { if (l) n.uniform1fv(l.__id, new Float32Array(v)); };
    ctx.uniform2fv = function (l, v) { if (l) n.uniform2f(l.__id, v[0], v[1]); };
    ctx.uniform3fv = function (l, v) { if (l) n.uniform3f(l.__id, v[0], v[1], v[2]); };
    ctx.uniform4fv = function (l, v) { if (l) n.uniform4f(l.__id, v[0], v[1], v[2], v[3]); };
    ctx.uniformMatrix4fv = function (l, tr, v) { if (l) n.uniformMatrix4fv(l.__id, !!tr, v instanceof Float32Array ? v : new Float32Array(v)); };
    ctx.vertexAttribPointer = function (i, sz, t, norm, stride, off) { n.vertexAttribPointer(i, sz, t, !!norm, stride, off); };
    ctx.enableVertexAttribArray = function (i) { n.enableVertexAttribArray(i); };
    ctx.disableVertexAttribArray = function (i) { n.disableVertexAttribArray(i); };
    ctx.drawElements = function (m, c, t, o) { n.drawElements(m, c, t, o); };
    ctx.drawArrays = function (m, f, c) { n.drawArrays(m, f, c); };
    ctx.viewport = function (x, y, w, h) { n.viewport(x, y, w, h); };
    ctx.scissor = function (x, y, w, h) { n.scissor(x, y, w, h); };
    ctx.enable = function (c) { n.enable(c); };
    ctx.disable = function (c) { n.disable(c); };
    ctx.isEnabled = function (c) { return !!n.isEnabled(c); };
    ctx.blendFunc = function (s, d) { n.blendFunc(s, d); };
    ctx.blendFuncSeparate = function (a, b, c, d) { n.blendFuncSeparate(a, b, c, d); };
    ctx.blendEquation = function (m) { n.blendEquation(m); };
    ctx.blendColor = function (r, g, b, a) { n.blendColor(r, g, b, a); };
    ctx.clearColor = function (r, g, b, a) { n.clearColor(r, g, b, a); };
    ctx.clear = function (m) { n.clear(m); };
    ctx.colorMask = function (r, g, b, a) { n.colorMask(!!r, !!g, !!b, !!a); };
    ctx.depthMask = function (f) { n.depthMask(!!f); };
    ctx.depthFunc = function (f) { n.depthFunc(f); };
    ctx.depthRange = function (n, f) { n.depthRange(n, f); };
    ctx.clearDepth = function (d) { n.clearDepth(d); };
    ctx.cullFace = function (m) { n.cullFace(m); };
    ctx.frontFace = function (m) { n.frontFace(m); };
    ctx.lineWidth = function (w) { n.lineWidth(w); };
    ctx.hint = function (t, m) { n.hint(t, m); };
    ctx.sampleCoverage = function (v, inv) { n.sampleCoverage(v, !!inv); };
    ctx.polygonOffset = function (f, u) { n.polygonOffset(f, u); };
    // Real stencil ops (scratch-render silhouette / color-mask picking). C2 never
    // enables STENCIL_TEST, so wiring these through leaves its output unchanged.
    ctx.stencilFunc = function (f, ref, mask) { n.stencilFunc(f, ref, mask >>> 0); };
    ctx.stencilOp = function (fail, zfail, zpass) { n.stencilOp(fail, zfail, zpass); };
    ctx.stencilMask = function (mask) { n.stencilMask(mask >>> 0); };
    ctx.clearStencil = function (s) { n.clearStencil(s); };
    ctx.stencilFuncSeparate = function (face, f, ref, mask) { n.stencilFuncSeparate(face, f, ref, mask >>> 0); };
    ctx.stencilOpSeparate = function (face, fail, zfail, zpass) { n.stencilOpSeparate(face, fail, zfail, zpass); };
    ctx.stencilMaskSeparate = function (face, mask) { n.stencilMaskSeparate(face, mask >>> 0); };
    ctx.blendEquationSeparate = function (rgb, a) { n.blendEquationSeparate(rgb, a); };
    ctx.flush = function () { n.flush(); };
    ctx.finish = function () { n.finish(); };
    ctx.readPixels = function (x, y, w, h, fmt, type, out) { n.readPixels(x, y, w, h, new Uint8Array(out.buffer, out.byteOffset, out.byteLength)); };
    // --- additive query / state methods (twgl + scratch-render) ---
    ctx.getBufferParameter = function (t, p) { return n.getBufferParameter(t, p); };
    ctx.getTexParameter = function (t, p) { return n.getTexParameter(t, p); };
    ctx.getFramebufferAttachmentParameter = function (t, a, p) { return n.getFramebufferAttachmentParameter(t, a, p); };
    ctx.getRenderbufferParameter = function (t, p) { return n.getRenderbufferParameter(t, p); };
    ctx.getVertexAttrib = function (i, p) { return n.getVertexAttrib(i, p); };
    ctx.getVertexAttribOffset = function (i, p) { return n.getVertexAttribOffset(i, p); };
    ctx.getActiveAttrib = function (p, i) { return n.getActiveAttrib(p.__id, i); };
    ctx.getActiveUniform = function (p, i) { return n.getActiveUniform(p.__id, i); };
    ctx.getUniform = function (p, l) { return n.getUniform(p.__id, l ? l.__id : 0); };
    ctx.getShaderSource = function (s) { return n.getShaderSource(s.__id); };
    ctx.getAttachedShaders = function (p) { var ids = n.getAttachedShaders(p.__id) || []; return ids.map(function (id) { return makeObject(id, 'Shader'); }); };
    ['isBuffer', 'isTexture', 'isFramebuffer', 'isRenderbuffer', 'isProgram', 'isShader'].forEach(function (k) {
      var type = k.slice(2);
      ctx[k] = function (o) {
        var Type = objectClasses[type];
        return o && o.__id && (!distinguishObjects || (Type && o instanceof Type)) ? !!n[k](o.__id) : false;
      };
    });
    ctx.uniform1iv = function (l, v) { if (l) n.uniform1iv(l.__id, new Int32Array(v)); };
    ctx.uniform2iv = function (l, v) { if (l) n.uniform2iv(l.__id, new Int32Array(v)); };
    ctx.uniform3iv = function (l, v) { if (l) n.uniform3iv(l.__id, new Int32Array(v)); };
    ctx.uniform4iv = function (l, v) { if (l) n.uniform4iv(l.__id, new Int32Array(v)); };
    ctx.uniformMatrix2fv = function (l, tr, v) { if (l) n.uniformMatrix2fv(l.__id, !!tr, v instanceof Float32Array ? v : new Float32Array(v)); };
    ctx.uniformMatrix3fv = function (l, tr, v) { if (l) n.uniformMatrix3fv(l.__id, !!tr, v instanceof Float32Array ? v : new Float32Array(v)); };
    ctx.vertexAttrib1f = function (i, x) { n.vertexAttrib1f(i, x); };
    ctx.vertexAttrib2f = function (i, x, y) { n.vertexAttrib2f(i, x, y); };
    ctx.vertexAttrib3f = function (i, x, y, z) { n.vertexAttrib3f(i, x, y, z); };
    ctx.vertexAttrib4f = function (i, x, y, z, w) { n.vertexAttrib4f(i, x, y, z, w); };
    ctx.vertexAttrib1fv = function (i, v) { n.vertexAttrib1fv(i, new Float32Array(v)); };
    ctx.vertexAttrib2fv = function (i, v) { n.vertexAttrib2fv(i, new Float32Array(v)); };
    ctx.vertexAttrib3fv = function (i, v) { n.vertexAttrib3fv(i, new Float32Array(v)); };
    ctx.vertexAttrib4fv = function (i, v) { n.vertexAttrib4fv(i, new Float32Array(v)); };
    ctx.__frameEnd = function () { n.frameEnd(); };
    return ctx;
  };
})(this);
