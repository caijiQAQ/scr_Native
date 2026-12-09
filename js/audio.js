(function (G) {
  'use strict';
  G.__makeAudio = function (G, N, EventTarget, Event, resolve, turboWarp) {
    var A = N.audio;
    var sources = new Set();
    var medias = new Set();
    var bufferReg = A && G.FinalizationRegistry ? new G.FinalizationRegistry(function (id) { A.free(id); }) : null;
    var mediaReg = A && G.FinalizationRegistry ? new G.FinalizationRegistry(function (h) { if (h.sid) A.streamFree(h.sid); }) : null;

    function Param(node, v) {
      this.node = node;
      this.value = v;
      this.defaultValue = v;
    }
    Param.prototype.setValueAtTime = function (v) { this.value = v; return this; };
    Param.prototype.linearRampToValueAtTime = Param.prototype.setValueAtTime;
    Param.prototype.exponentialRampToValueAtTime = Param.prototype.setValueAtTime;
    Param.prototype.setTargetAtTime = Param.prototype.setValueAtTime;
    Param.prototype.cancelScheduledValues = function () { return this; };
    Param.prototype.cancelAndHoldAtTime = function () { return this; };

    function Node(ctx) {
      this.context = ctx;
      this.outs = [];
      this.numberOfInputs = 1;
      this.numberOfOutputs = 1;
      this.channelCount = 2;
    }
    Node.prototype = Object.create(EventTarget.prototype);
    Node.prototype.connect = function (d) {
      if (d && this.outs.indexOf(d) < 0) this.outs.push(d);
      return d;
    };
    Node.prototype.disconnect = function (d) {
      if (d === undefined || typeof d === 'number') this.outs.length = 0;
      else {
        var i = this.outs.indexOf(d);
        if (i >= 0) this.outs.splice(i, 1);
      }
    };
    Node.prototype.__gain = function (depth) {
      if (this.__dest) return 1;
      if (depth > 32) return 0;
      var g = this.gain ? this.gain.value : 1;
      for (var i = 0; i < this.outs.length; i++) {
        var o = this.outs[i];
        if (o instanceof Param) continue;
        var r = o.__gain(depth + 1);
        if (r > 0 || o.__dest) return g * r;
      }
      return 0;
    };

    function Buffer(info) {
      this.__id = info.id;
      if (info.id && bufferReg) bufferReg.register(this, info.id);
      this.sampleRate = info.sampleRate;
      this.length = info.length;
      this.duration = info.duration;
      this.numberOfChannels = info.channels;
    }
    Buffer.prototype.getChannelData = function () {
      return new Float32Array(0);
    };

    function Source(ctx) {
      Node.call(this, ctx);
      this.buffer = null;
      this.loop = false;
      this.loopStart = 0;
      this.loopEnd = 0;
      this.playbackRate = new Param(this, 1);
      this.detune = new Param(this, 0);
      this.onended = null;
      this.__vid = 0;
      this.__g = -1;
      this.__r = -1;
      this.__l = null;
    }
    Source.prototype = Object.create(Node.prototype);
    Source.prototype.start = function (when, offset) {
      if (!this.buffer || this.__vid) return;
      var g = this.__gain(0);
      this.__vid = A.play(this.buffer.__id, Math.max(0, +offset || 0), !!this.loop, this.playbackRate.value, g);
      this.__g = g;
      this.__r = this.playbackRate.value;
      this.__l = !!this.loop;
      sources.add(this);
    };
    Source.prototype.noteOn = Source.prototype.start;
    Source.prototype.noteGrainOn = function (w, o) { this.start(w, o); };
    Source.prototype.stop = function () {
      if (this.__vid) {
        A.stop(this.__vid);
        this.__vid = 0;
        sources.delete(this);
        var self = this;
        setTimeout(function () { self.dispatchEvent(new Event('ended')); }, 0);
      }
    };
    Source.prototype.noteOff = Source.prototype.stop;

    function Gain(ctx) {
      Node.call(this, ctx);
      this.gain = new Param(this, 1);
    }
    Gain.prototype = Object.create(Node.prototype);

    function PassThrough(ctx, extra) {
      Node.call(this, ctx);
      if (extra) for (var k in extra) this[k] = extra[k];
    }
    PassThrough.prototype = Object.create(Node.prototype);

    function gainTo(node, target, active) {
      if (node === target) return 1;
      if (active.has(node) || active.size >= 32) return 0;
      active.add(node);
      var gain = 0;
      for (var i = 0; i < node.outs.length; i++) {
        var output = node.outs[i];
        if (output instanceof Node) gain += gainTo(output, target, active);
      }
      active.delete(node);
      return gain * (node.gain ? node.gain.value : 1);
    }

    function Analyser(ctx) {
      Node.call(this, ctx);
      this.fftSize = 2048;
      this.smoothingTimeConstant = 0.8;
      this.minDecibels = -100;
      this.maxDecibels = -30;
    }
    Analyser.prototype = Object.create(Node.prototype);
    Object.defineProperties(Analyser.prototype, {
      fftSize: {
        get: function () { return this.__size; },
        set: function (size) {
          size = Number(size);
          if (!(size >= 32 && size <= 32768 && size === Math.floor(size) && !(size & (size - 1))))
            throw new RangeError('Invalid analyser FFT size');
          if (size === this.__size) return;
          this.__size = size;
          this.__time = this.__fftTime = -1;
          this.__samples = new Float32Array(size);
          this.__scratch = new Float32Array(size);
          this.__real = new Float32Array(size);
          this.__imag = new Float32Array(size);
          this.__window = new Float32Array(size);
          this.__magnitudes = new Float32Array(size / 2);
          for (var i = 0; i < size; i++) {
            var phase = 2 * Math.PI * i / size;
            this.__window[i] = 0.42 - 0.5 * Math.cos(phase) + 0.08 * Math.cos(2 * phase);
          }
        }
      },
      frequencyBinCount: { get: function () { return this.__size / 2; } }
    });
    Analyser.prototype.__sample = function () {
      var time = A.time();
      if (time === this.__time) return;
      this.__time = time;
      var node = this, signal = this.__samples, scratch = this.__scratch;
      signal.fill(0);
      if (!A.analyse || this.context.state !== 'running') return;
      var visited = new Set();
      function add(voice, source, gain) {
        if (!voice || !source || source.context !== node.context) return;
        gain *= gainTo(source, node, visited);
        if (!gain || !A.analyse(voice, scratch)) return;
        for (var i = 0; i < signal.length; i++) signal[i] += scratch[i] * gain;
      }
      sources.forEach(function (source) { add(source.__vid, source, 1); });
      medias.forEach(function (media) { add(media.__vid, media.__node, media.__muted ? 0 : media.__vol); });
    };
    Analyser.prototype.__fft = function () {
      this.__sample();
      if (this.__fftTime === this.__time) return;
      this.__fftTime = this.__time;
      var size = this.__size, real = this.__real, imag = this.__imag;
      for (var i = 0, reversed = 0; i < size; i++) {
        real[reversed] = this.__samples[i] * this.__window[i];
        imag[reversed] = 0;
        for (var bit = size >> 1; bit; bit >>= 1) {
          reversed ^= bit;
          if (reversed & bit) break;
        }
      }
      for (var span = 2; span <= size; span *= 2) {
        var half = span / 2, angle = -2 * Math.PI / span;
        var cos = Math.cos(angle), sin = Math.sin(angle);
        for (var start = 0; start < size; start += span) {
          var wr = 1, wi = 0;
          for (var j = start; j < start + half; j++) {
            var pair = j + half, re = wr * real[pair] - wi * imag[pair], im = wr * imag[pair] + wi * real[pair];
            real[pair] = real[j] - re; imag[pair] = imag[j] - im;
            real[j] += re; imag[j] += im;
            var next = wr * cos - wi * sin;
            wi = wr * sin + wi * cos; wr = next;
          }
        }
      }
      var smoothing = Math.max(0, Math.min(1, this.smoothingTimeConstant));
      for (var bin = 0; bin < this.frequencyBinCount; bin++) {
        var magnitude = Math.sqrt(real[bin] * real[bin] + imag[bin] * imag[bin]) / size;
        this.__magnitudes[bin] = smoothing * this.__magnitudes[bin] + (1 - smoothing) * magnitude;
      }
    };
    Analyser.prototype.getFloatTimeDomainData = function (output) {
      this.__sample();
      output.set(this.__samples.subarray(0, output.length));
    };
    Analyser.prototype.getByteTimeDomainData = function (output) {
      this.__sample();
      for (var i = 0, len = Math.min(output.length, this.__size); i < len; i++)
        output[i] = Math.max(0, Math.min(255, Math.floor(128 * (1 + this.__samples[i]))));
    };
    Analyser.prototype.getFloatFrequencyData = function (output) {
      this.__fft();
      for (var i = 0, len = Math.min(output.length, this.frequencyBinCount); i < len; i++)
        output[i] = 20 * Math.log10(this.__magnitudes[i]);
    };
    Analyser.prototype.getByteFrequencyData = function (output) {
      this.__fft();
      var scale = 255 / (this.maxDecibels - this.minDecibels);
      for (var i = 0, len = Math.min(output.length, this.frequencyBinCount); i < len; i++) {
        var db = 20 * Math.log10(this.__magnitudes[i]);
        output[i] = Math.max(0, Math.min(255, Math.floor((db - this.minDecibels) * scale)));
      }
    };

    function Ctx() {
      this.sampleRate = A.sampleRate();
      this.state = 'running';
      this.destination = new Node(this);
      this.destination.__dest = true;
      this.destination.maxChannelCount = 2;
      this.listener = { setPosition: function () {}, setOrientation: function () {}, positionX: new Param(null, 0), positionY: new Param(null, 0), positionZ: new Param(null, 0) };
    }
    Ctx.prototype = Object.create(EventTarget.prototype);
    Object.defineProperty(Ctx.prototype, 'currentTime', { get: function () { return A.time(); } });
    Ctx.prototype.createGain = Ctx.prototype.createGainNode = function () { return new Gain(this); };
    Ctx.prototype.createBufferSource = function () { return new Source(this); };
    Ctx.prototype.decodeAudioData = function (data, ok, fail) {
      var info = A.decode(data);
      return new Promise(function (resolve, reject) {
        setTimeout(function () {
          if (info) {
            var b = new Buffer(info);
            if (ok) ok(b);
            resolve(b);
          } else {
            if (fail) fail(new Error('decode failed'));
            reject(new Error('decode failed'));
          }
        }, 0);
      });
    };
    Ctx.prototype.createBuffer = function (ch, len, rate) {
      return new Buffer({ id: 0, sampleRate: rate || 44100, length: len || 0, duration: (len || 0) / (rate || 44100), channels: ch || 1 });
    };
    function p(ctx, names) {
      var o = {};
      names.forEach(function (n) { o[n] = new Param(null, 0); });
      return new PassThrough(ctx, o);
    }
    Ctx.prototype.createBiquadFilter = function () { var n = p(this, ['frequency', 'detune', 'Q', 'gain']); n.type = 'lowpass'; return n; };
    Ctx.prototype.createDelay = Ctx.prototype.createDelayNode = function () { return p(this, ['delayTime']); };
    Ctx.prototype.createConvolver = function () { var n = p(this, []); n.buffer = null; n.normalize = true; return n; };
    Ctx.prototype.createDynamicsCompressor = function () { return p(this, ['threshold', 'knee', 'ratio', 'attack', 'release', 'reduction']); };
    Ctx.prototype.createWaveShaper = function () { var n = p(this, []); n.curve = null; n.oversample = 'none'; return n; };
    Ctx.prototype.createAnalyser = function () { return new Analyser(this); };
    Ctx.prototype.createPanner = function () {
      var n = p(this, ['positionX', 'positionY', 'positionZ', 'orientationX', 'orientationY', 'orientationZ']);
      n.setPosition = n.setOrientation = n.setVelocity = function () {};
      n.panningModel = 'HRTF';
      n.distanceModel = 'inverse';
      return n;
    };
    Ctx.prototype.createStereoPanner = function () { return p(this, ['pan']); };
    if (turboWarp) {
      Ctx.prototype.createChannelMerger = function (inputs) {
        var merger = new PassThrough(this);
        merger.numberOfInputs = inputs === undefined ? 6 : inputs;
        merger.channelCount = 1;
        merger.channelCountMode = 'explicit';
        return merger;
      };
      Object.defineProperty(Source.prototype, Symbol.toStringTag, { value: 'AudioBufferSourceNode' });
    }
    Ctx.prototype.createOscillator = function () {
      var n = p(this, ['frequency', 'detune']);
      n.type = 'sine';
      n.start = n.stop = function () {};
      return n;
    };
    Ctx.prototype.createMediaElementSource = function (el) {
      var n = new Node(this);
      if (el) el.__node = n;
      return n;
    };
    Ctx.prototype.createMediaStreamSource = function () { return new PassThrough(this); };
    Ctx.prototype.createMediaStreamDestination = function () {
      var n = new Node(this);
      var none = function () { return []; };
      n.stream = { id: 'stream', active: true, getTracks: none, getAudioTracks: none, getVideoTracks: none, addTrack: function () {}, removeTrack: function () {} };
      return n;
    };
    Ctx.prototype.resume = function () { this.state = 'running'; return Promise.resolve(); };
    Ctx.prototype.suspend = function () { this.state = 'suspended'; A.pauseAll(true); return Promise.resolve(); };
    Ctx.prototype.close = function () { return Promise.resolve(); };
    var origResume = Ctx.prototype.resume;
    Ctx.prototype.resume = function () { A.pauseAll(false); return origResume.call(this); };

    function fire(el, type) {
      setTimeout(function () { el.dispatchEvent(new Event(type)); }, 0);
    }
    function mediaGain(m) {
      var g = m.__muted ? 0 : m.__vol;
      return m.__node ? g * m.__node.__gain(0) : g;
    }
    function mediaPos(m) {
      if (!m.__vid) return m.__t;
      var t = A.pos(m.__vid);
      if (t < 0) return m.__t;
      if (m.__loop && m.__dur > 0) t %= m.__dur;
      return t;
    }
    function mediaSync(m) {
      if (!m.__vid) return;
      var g = mediaGain(m);
      if (g !== m.__g || m.__rate !== m.__r || m.__loop !== m.__l) {
        m.__g = g;
        m.__r = m.__rate;
        m.__l = m.__loop;
        A.set(m.__vid, g, m.__rate, m.__loop);
      }
    }
    function mediaStart(m) {
      if (m.__vid || !m.__sid) return;
      m.__g = mediaGain(m);
      m.__r = m.__rate;
      m.__l = m.__loop;
      m.__vid = A.streamPlay(m.__sid, m.__t, m.__loop, m.__rate, m.__g);
      if (m.__vid) medias.add(m);
    }
    function mediaStop(m) {
      if (!m.__vid) return;
      m.__t = mediaPos(m);
      A.stop(m.__vid);
      m.__vid = 0;
      medias.delete(m);
    }
    function mediaLoad(m) {
      mediaStop(m);
      if (m.__sid) A.streamFree(m.__sid);
      m.__h.sid = 0;
      m.__sid = 0;
      m.__dur = NaN;
      m.__t = 0;
      m.__ended = false;
      m.readyState = 0;
      var src = m.__src;
      if (!src) return;
      setTimeout(function () {
        if (m.__src !== src) return;
        var info = A.streamOpen(resolve(src));
        if (!info) {
          m.error = { code: 4 };
          m.dispatchEvent(new Event('error'));
          return;
        }
        m.__sid = info.id;
        m.__h.sid = info.id;
        m.__dur = info.duration;
        m.readyState = 4;
        ['loadedmetadata', 'loadeddata', 'canplay', 'canplaythrough'].forEach(function (t) { m.dispatchEvent(new Event(t)); });
        if (!m.__paused || m.autoplay) {
          m.__paused = false;
          mediaStart(m);
        }
      }, 0);
    }

    function defProp(name, get, set) {
      Object.defineProperty(MP, name, { get: get, set: set, configurable: true });
    }
    var MP = A && G.HTMLAudioElement ? G.HTMLAudioElement.prototype : null;
    if (MP) {
      G.__initMedia = function (m) {
        m.__h = { sid: 0 };
        if (mediaReg) mediaReg.register(m, m.__h);
        m.__src = '';
        m.__sid = 0;
        m.__vid = 0;
        m.__dur = NaN;
        m.__t = 0;
        m.__vol = 1;
        m.__muted = false;
        m.__loop = false;
        m.__rate = 1;
        m.__paused = true;
        m.__ended = false;
        m.__node = null;
        m.readyState = 0;
        m.error = null;
        m.autoplay = false;
        m.preload = 'auto';
        m.crossOrigin = null;
        m.defaultPlaybackRate = 1;
      };
      defProp('src', function () { return this.__src; }, function (v) { this.__src = String(v || ''); mediaLoad(this); });
      defProp('currentSrc', function () { return this.__src; });
      defProp('duration', function () { return this.__dur; });
      defProp('paused', function () { return this.__paused; });
      defProp('ended', function () { return this.__ended; });
      defProp('currentTime', function () { return mediaPos(this); }, function (v) {
        var playing = !!this.__vid;
        mediaStop(this);
        this.__t = Math.max(0, +v || 0);
        this.__ended = false;
        if (playing) mediaStart(this);
      });
      defProp('volume', function () { return this.__vol; }, function (v) { this.__vol = Math.min(1, Math.max(0, +v || 0)); mediaSync(this); });
      defProp('muted', function () { return this.__muted; }, function (v) { this.__muted = !!v; mediaSync(this); });
      defProp('loop', function () { return this.__loop; }, function (v) { this.__loop = !!v; mediaSync(this); });
      defProp('playbackRate', function () { return this.__rate; }, function (v) { this.__rate = +v || 1; mediaSync(this); });
      MP.load = function () { mediaLoad(this); };
      MP.play = function () {
        if (this.__ended && !this.__loop) {
          this.__t = 0;
          this.__ended = false;
        }
        if (this.__paused) {
          this.__paused = false;
          fire(this, 'play');
          fire(this, 'playing');
        }
        mediaStart(this);
        return Promise.resolve();
      };
      MP.pause = function () {
        mediaStop(this);
        if (!this.__paused) {
          this.__paused = true;
          fire(this, 'pause');
        }
      };
    }

    if (A) {
      G.AudioContext = G.webkitAudioContext = Ctx;
      G.AudioBuffer = Buffer;
      G.AudioBufferSourceNode = Source;
      G.GainNode = Gain;
      G.AudioNode = Node;
      G.AudioParam = Param;
    }

    G.__audioTick = function () {
      if (!A) return;
      var ended = A.ended();
      if (ended && ended.length) {
        var set = new Set(ended);
        medias.forEach(function (m) {
          if (set.has(m.__vid)) {
            m.__vid = 0;
            medias.delete(m);
            m.__t = m.__dur > 0 ? m.__dur : 0;
            m.__paused = true;
            m.__ended = true;
            m.dispatchEvent(new Event('ended'));
          }
        });
        sources.forEach(function (s) {
          if (set.has(s.__vid)) {
            s.__vid = 0;
            sources.delete(s);
            s.dispatchEvent(new Event('ended'));
          }
        });
      }
      medias.forEach(mediaSync);
      sources.forEach(function (s) {
        var g = s.__gain(0),
          r = s.playbackRate.value,
          l = !!s.loop;
        if (g !== s.__g || r !== s.__r || l !== s.__l) {
          s.__g = g;
          s.__r = r;
          s.__l = l;
          A.set(s.__vid, g, r, l);
        }
      });
    };
  };
})(this);
