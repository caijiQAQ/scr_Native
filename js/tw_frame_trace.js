(function (global) {
  'use strict';
  var native = global.__n, shim = global.__tw;
  var recording = false, metrics = [];

  function trace(owner, name, label) {
    if (!owner || typeof owner[name] !== 'function') return;
    var original = owner[name];
    var counter = { label: label || name, duration: 0, count: 0, max: 0 };
    metrics.push(counter);
    owner[name] = function () {
      if (!recording) return original.apply(this, arguments);
      var started = native.now();
      try { return original.apply(this, arguments); }
      finally {
        var duration = native.now() - started;
        counter.duration += duration;
        counter.count++;
        if (duration > counter.max) counter.max = duration;
      }
    };
  }

  var runtime, renderer;
  function attachVM() {
    if (!runtime && global.vm && global.vm.runtime) {
      runtime = global.vm.runtime;
      trace(runtime, '_step', 'vm');
      trace(runtime.sequencer, 'stepThreads', 'threads');
    }
    if (!renderer && global.vm && global.vm.renderer) {
      renderer = global.vm.renderer;
      trace(renderer, 'draw', 'draw');
      trace(renderer, 'isTouchingDrawables', 'touching');
      trace(renderer, 'isTouchingColor', 'touching_color');
    }
  }

  trace(global, '__audioTick', 'audio_tick');
  ['readFile', 'decodeImage', 'canvasResize', 'storageSave', 'twText', 'videoPoll'].forEach(function (name) { trace(native, name); });
  ['readPixels', 'texImage2D', 'texImage2DFile', 'texSubImage2D', 'compileShader', 'linkProgram', 'frameEnd', 'finish'].forEach(function (name) { trace(native.gl, name); });
  ['ended', 'streamOpen', 'streamPlay', 'decode', 'play', 'position', 'set', 'stop', 'analysis'].forEach(function (name) { trace(native.audio, name, 'audio_' + name); });

  function traceEntry(name) {
    var original = shim[name];
    shim[name] = function () {
      attachVM();
      for (var index = 0; index < metrics.length; index++) {
        var counter = metrics[index];
        counter.duration = counter.count = counter.max = 0;
      }
      var started = native.now();
      recording = true;
      try { return original.apply(this, arguments); }
      finally {
        recording = false;
        var ended = native.now();
        if (ended - started >= 12) {
          var text = '[scr-js] t=' + ended.toFixed(3) + ' entry=' + name + ' total=' + (ended - started).toFixed(3);
          for (var index = 0; index < metrics.length; index++) {
            var counter = metrics[index];
            if (counter.duration >= 0.5) text += ' ' + counter.label + '=' + counter.duration.toFixed(3) + '/' + counter.count + '/' + counter.max.toFixed(3);
          }
          native.log(text);
        }
      }
    };
  }

  traceEntry('frame');
  traceEntry('timers');
})(globalThis);
