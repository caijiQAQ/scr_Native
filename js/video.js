(function (G) {
  'use strict';
  G.__makeVideo = function (Element, Event, preload, openSource) {
    var N = G.__n;
    var videos = new Map();
    var videoCommands = { volume: 3, muted: 4, loop: 5, playbackRate: 6 };
    var videoReadyStates = ['HAVE_NOTHING', 'HAVE_METADATA', 'HAVE_CURRENT_DATA', 'HAVE_FUTURE_DATA', 'HAVE_ENOUGH_DATA'];
    function Video() {
      Element.call(this, 'video');
      this.__src = '';
      this.currentSrc = '';
      this.__videoId = 0;
      this.__videoFrame = true;
      this.__time = 0;
      this.__options = { volume: 1, muted: false, loop: false, playbackRate: 1 };
      this.readyState = 0;
      this.paused = true;
      this.ended = false;
      this.seeking = false;
      this.autoplay = false;
      this.preload = preload;
      this.duration = NaN;
      this.error = null;
      this.videoWidth = this.videoHeight = 0;
      this.crossOrigin = null;
    }
    Video.prototype = Object.create(Element.prototype);
    videoReadyStates.forEach(function (name, value) {
      Video[name] = Video.prototype[name] = value;
    });
    Video.prototype.canPlayType = function (type) {
      if (N.videoOpen && /^video\/mp4(?:\s*;|$)/i.test(String(type).trim())) return 'maybe';
      return '';
    };
    function closeVideo(video) {
      if (video.__videoId) {
        videos.delete(video.__videoId);
        N.videoClose(video.__videoId);
        video.__videoId = 0;
      }
    }
    function finishPlay(video, error) {
      var pending = video.__play;
      video.__play = null;
      if (pending) {
        if (error) pending.reject(Error(error));
        else pending.resolve();
      }
    }
    function mediaError(video, code) {
      closeVideo(video);
      video.error = { code: code, message: code === 4 ? 'Video source unavailable or unsupported' : 'Video playback failed' };
      video.paused = true;
      finishPlay(video, video.error.message);
      video.dispatchEvent(new Event('error'));
    }
    function openVideo(video) {
      if (video.__videoId) return true;
      if (!video.__src || video.error) return false;
      video.currentSrc = video.__src;
      var id = openSource(video.__src, video.preload === 'auto' ? 4 : 3);
      if (!id) return false;
      video.__videoId = id;
      videos.set(id, new WeakRef(video));
      Object.keys(videoCommands).forEach(function (key) { N.videoSet(id, videoCommands[key], +video[key]); });
      return true;
    }
    function resetVideo(video) {
      closeVideo(video);
      finishPlay(video, 'Video source changed');
      video.currentSrc = '';
      video.__px = null;
      video.__time = 0;
      video.__seek = undefined;
      video.duration = NaN;
      video.videoWidth = video.videoHeight = video.readyState = 0;
      video.paused = true;
      video.seeking = video.ended = false;
      video.error = null;
    }
    function queueVideoLoad(video, force) {
      var generation = video.__generation = (video.__generation || 0) + 1;
      if (video.__src) setTimeout(function () {
        if (video.__generation !== generation || video.error) return;
        if (video.autoplay && video.paused) video.play().catch(function () {});
        else if ((force || video.preload !== 'none') && !openVideo(video)) mediaError(video, 4);
      }, 0);
    }
    Object.defineProperty(Video.prototype, 'src', {
      get: function () { return this.__src; },
      set: function (value) {
        resetVideo(this);
        this.__src = String(value);
        queueVideoLoad(this, false);
      }
    });
    Object.defineProperty(Video.prototype, 'currentTime', {
      get: function () { return this.__seek === undefined ? this.__time : this.__seek; },
      set: function (value) {
        var time = +value;
        if (!Number.isFinite(time)) return;
        time = Math.max(0, time);
        if (this.__videoId && this.readyState) N.videoSet(this.__videoId, 2, Math.min(this.duration || time, time));
        else this.__seek = time;
        this.ended = false;
      }
    });
    Object.keys(videoCommands).forEach(function (key) {
      Object.defineProperty(Video.prototype, key, {
        get: function () { return this.__options[key]; },
        set: function (value) {
          value = key === 'loop' || key === 'muted' ? !!value : +value;
          if (typeof value === 'number' && (!Number.isFinite(value) ||
              (key === 'volume' ? value < 0 || value > 1 : value <= 0))) return;
          this.__options[key] = value;
          if (this.__videoId) N.videoSet(this.__videoId, videoCommands[key], +value);
        }
      });
    });
    Video.prototype.setAttribute = function (key, value) {
      Element.prototype.setAttribute.call(this, key, value);
      if (key === 'src') this.src = value;
      else if (key === 'preload') this.preload = String(value);
      else if (key === 'muted' || key === 'loop' || key === 'autoplay') this[key] = true;
    };
    Video.prototype.removeAttribute = function (key) {
      Element.prototype.removeAttribute.call(this, key);
      if (key === 'src') this.src = '';
      else if (key === 'muted' || key === 'loop' || key === 'autoplay') this[key] = false;
    };
    Video.prototype.load = function () {
      resetVideo(this);
      queueVideoLoad(this, true);
    };
    Video.prototype.play = function () {
      if (this.__play) return this.__play.promise;
      if (!this.paused && !this.ended) return Promise.resolve();
      var video = this;
      if (!openVideo(video)) {
        var generation = video.__generation;
        if (!video.error) setTimeout(function () {
          if (generation === video.__generation && !video.__videoId && !video.error) mediaError(video, 4);
        }, 0);
        return Promise.reject(Error('Video source unavailable or unsupported'));
      }
      if (video.ended) N.videoSet(video.__videoId, 2, 0);
      video.ended = false;
      video.paused = false;
      N.videoSet(video.__videoId, 0, 0);
      var pending = video.__play = {};
      pending.promise = new Promise(function (resolve, reject) { pending.resolve = resolve; pending.reject = reject; });
      return pending.promise;
    };
    Video.prototype.pause = function () {
      if (this.paused) return;
      this.paused = true;
      if (this.__videoId) N.videoSet(this.__videoId, 1, 0);
      finishPlay(this, 'Video playback paused');
      this.dispatchEvent(new Event('pause'));
    };
    function tickVideos() {
      videos.forEach(function (reference, id) {
        var video = reference.deref();
        if (!video) { videos.delete(id); N.videoClose(id); return; }
        var state = N.videoPoll(id);
        if (!state) return;
        if (state.error) { mediaError(video, state.error); return; }
        var oldReady = video.readyState, wasSeeking = video.seeking;
        video.duration = state.duration;
        video.__time = state.time;
        video.seeking = state.seeking;
        if (state.data) {
          video.videoWidth = state.width;
          video.videoHeight = state.height;
          video.__px = new Uint8ClampedArray(state.data);
        } else if (!video.__px) {
          video.videoWidth = state.width;
          video.videoHeight = state.height;
        }
        var ready = state.ready >= 2 && video.videoWidth && !video.__px ? 1 : state.ready;
        video.readyState = ready;
        if (ready && video.__seek !== undefined) {
          var seek = video.__seek;
          video.__seek = undefined;
          if (seek !== state.time) video.currentTime = seek;
        }
        function event(name) {
          if (id === video.__videoId) video.dispatchEvent(new Event(name));
        }
        if (oldReady < 1 && ready >= 1) { event('durationchange'); event('loadedmetadata'); }
        if (oldReady < 2 && ready >= 2) event('loadeddata');
        if (oldReady < 3 && ready >= 3) event('canplay');
        if (oldReady < 4 && ready >= 4) event('canplaythrough');
        if (id !== video.__videoId) return;
        if (!wasSeeking && state.seeking) event('seeking');
        if (wasSeeking && !state.seeking) event('seeked');
        if (id !== video.__videoId) return;
        if (ready >= 2 && !state.paused && video.__play) {
          finishPlay(video);
          event('play');
          event('playing');
        }
        if (id === video.__videoId && state.ended && !video.ended) {
          video.ended = video.paused = true;
          finishPlay(video);
          event('ended');
        }
      });
    }
    return { Video: Video, tick: tickVideos };
  };
})(globalThis);
