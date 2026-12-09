// TurboWarp browser environment shim for C2Native.
// Reuses the engine-agnostic WebGL, audio, and video bridges.
(function (G) {
  'use strict';
  var N = G.__n;

  // ---------------------------------------------------------------------------
  // Timers
  // ---------------------------------------------------------------------------
  var timerSeq = 1, timers = new Map(), timerDeadline = Infinity;
  function publishTimerDeadline(deadline) {
    if (deadline === timerDeadline) return;
    timerDeadline = deadline;
    if (N.twTimerDeadline) N.twTimerDeadline(deadline === Infinity ? null : deadline);
  }
  function refreshTimerDeadline() {
    var earliest = Infinity;
    timers.forEach(function (timer) { if (timer.at < earliest) earliest = timer.at; });
    publishTimerDeadline(earliest);
  }
  function addTimer(fn, ms, args, repeat) {
    var id = timerSeq++;
    var delay = Math.max(0, ms | 0), at = N.now() + delay;
    timers.set(id, { fn: fn, at: at, ms: delay, args: args, repeat: repeat });
    if (at < timerDeadline) publishTimerDeadline(at);
    return id;
  }
  G.setTimeout = function (fn, ms) { return addTimer(fn, ms, Array.prototype.slice.call(arguments, 2), false); };
  G.setInterval = function (fn, ms) { return addTimer(fn, ms, Array.prototype.slice.call(arguments, 2), true); };
  G.clearTimeout = G.clearInterval = function (id) {
    var timer = timers.get(id);
    if (!timer) return;
    timers.delete(id);
    if (timer.at === timerDeadline) refreshTimerDeadline();
  };
  G.setImmediate = function (fn) { return addTimer(fn, 0, Array.prototype.slice.call(arguments, 1), false); };
  function reportError(e) { N.error(e && e.stack ? e.stack : String(e)); }
  function runTimers() {
    var now = N.now();
    if (now < timerDeadline) return;
    var due = [];
    timers.forEach(function (t, id) { if (t.at <= now) due.push([id, t]); });
    due.sort(function (a, b) { return a[1].at - b[1].at || a[0] - b[0]; });
    for (var i = 0; i < due.length; i++) {
      var id = due[i][0], t = due[i][1];
      if (!timers.has(id)) continue;
      if (t.repeat) {
        var period = Math.max(1, t.ms);
        t.at += (Math.floor((now - t.at) / period) + 1) * period;
        if (t.at <= now) t.at = now + period;
      } else timers.delete(id);
      try { if (typeof t.fn === 'function') t.fn.apply(G, t.args); } catch (e) { reportError(e); }
    }
    refreshTimerDeadline();
  }

  // ---------------------------------------------------------------------------
  // Events (with bubbling)
  // ---------------------------------------------------------------------------
  function EventTarget() {}
  EventTarget.prototype.addEventListener = function (type, fn, opts) {
    if (!fn) return;
    var l = this.__ls || (this.__ls = {});
    var arr = l[type] || (l[type] = []);
    for (var i = 0; i < arr.length; i++) if (arr[i].fn === fn) return;
    arr.push({ fn: fn, capture: !!(opts === true || (opts && opts.capture)), once: !!(opts && opts.once) });
  };
  EventTarget.prototype.removeEventListener = function (type, fn) {
    var l = this.__ls && this.__ls[type];
    if (!l) return;
    for (var i = 0; i < l.length; i++) if (l[i].fn === fn) { l.splice(i, 1); return; }
  };
  function invoke(node, ev, h) {
    ev.currentTarget = node;
    try {
      if (typeof h.fn === 'function') h.fn.call(node, ev);
      else if (h.fn && h.fn.handleEvent) h.fn.handleEvent(ev);
    } catch (e) { reportError(e); }
    if (h.once) node.removeEventListener(ev.type, h.fn);
  }
  EventTarget.prototype.dispatchEvent = function (ev) {
    if (!ev.target) ev.target = this;
    ev.stopPropagation = function () { ev.__stop = true; };
    ev.stopImmediatePropagation = function () { ev.__stop = true; ev.__stopImm = true; };
    var path = [], n = this;
    while (n) {
      path.push(n);
      n = n.parentNode || (G.document && n === G.document.documentElement ? G.document : null);
    }
    // capture
    for (var i = path.length - 1; i >= 0; i--) {
      var node = path[i], l = node.__ls && node.__ls[ev.type];
      if (l) l.slice().forEach(function (h) { if (h.capture && !ev.__stopImm) invoke(node, ev, h); });
      if (ev.__stop) return !ev.defaultPrevented;
    }
    // bubble
    for (var j = 0; j < path.length; j++) {
      var node2 = path[j], l2 = node2.__ls && node2.__ls[ev.type];
      if (l2) l2.slice().forEach(function (h) { if (!h.capture && !ev.__stopImm) invoke(node2, ev, h); });
      var on = node2['on' + ev.type];
      if (typeof on === 'function' && !ev.__stopImm) { try { on.call(node2, ev); } catch (e) { reportError(e); } }
      if (ev.__stop) break;
    }
    return !ev.defaultPrevented;
  };
  function Event(type, init) {
    this.type = type; this.defaultPrevented = false; this.target = null; this.currentTarget = null;
    this.timeStamp = N.now(); this.bubbles = false; this.cancelable = false; this.__stop = false; this.__stopImm = false;
    if (init) for (var k in init) this[k] = init[k];
  }
  Event.prototype.preventDefault = function () { if (this.cancelable !== false) this.defaultPrevented = true; };
  Event.prototype.stopPropagation = function () { this.__stop = true; };
  Event.prototype.stopImmediatePropagation = function () { this.__stop = true; this.__stopImm = true; };
  Event.prototype.composedPath = function () { return []; };
  G.Event = Event;
  G.CustomEvent = function (type, init) { Event.call(this, type, init); this.detail = init && init.detail; };
  G.CustomEvent.prototype = Object.create(Event.prototype);
  G.EventTarget = EventTarget;
  G.MouseEvent = function (type, init) { Event.call(this, type, init); };
  G.MouseEvent.prototype = Object.create(Event.prototype);
  G.KeyboardEvent = function (type, init) { Event.call(this, type, init); };
  G.KeyboardEvent.prototype = Object.create(Event.prototype);
  G.WheelEvent = function (type, init) { Event.call(this, type, init); };
  G.WheelEvent.prototype = Object.create(Event.prototype);
  G.TouchEvent = function (type, init) { Event.call(this, type, init); };
  G.TouchEvent.prototype = Object.create(Event.prototype);
  G.FocusEvent = function (type, init) { Event.call(this, type, init); };
  G.FocusEvent.prototype = Object.create(Event.prototype);

  // ---------------------------------------------------------------------------
  // DOM
  // ---------------------------------------------------------------------------
  function Style() {}
  Style.prototype.setProperty = function (k, v) { this[k] = v == null ? '' : String(v); };
  Style.prototype.removeProperty = function (k) { delete this[k]; };
  Style.prototype.getPropertyValue = function (k) { return this[k] != null ? this[k] : ''; };
  Object.defineProperty(Style.prototype, 'cssText', {
    get: function () { var s = ''; for (var k in this) if (typeof this[k] === 'string') s += k + ':' + this[k] + ';'; return s; },
    set: function (t) { var self = this; String(t).split(';').forEach(function (d) { var i = d.indexOf(':'); if (i > 0) self[d.slice(0, i).trim()] = d.slice(i + 1).trim(); }); }
  });

  function ClassList(el) { this.__el = el; }
  ClassList.prototype.__tokens = function () { return (this.__el.className || '').split(/\s+/).filter(Boolean); };
  ClassList.prototype.__save = function (a) { this.__el.className = a.join(' '); };
  ClassList.prototype.add = function () { var a = this.__tokens(); for (var i = 0; i < arguments.length; i++) if (a.indexOf(arguments[i]) < 0) a.push(arguments[i]); this.__save(a); };
  ClassList.prototype.remove = function () { var a = this.__tokens(); for (var i = 0; i < arguments.length; i++) { var j = a.indexOf(arguments[i]); if (j >= 0) a.splice(j, 1); } this.__save(a); };
  ClassList.prototype.toggle = function (t, force) { var a = this.__tokens(), i = a.indexOf(t); var want = force === undefined ? i < 0 : !!force; if (want && i < 0) a.push(t); if (!want && i >= 0) a.splice(i, 1); this.__save(a); return want; };
  ClassList.prototype.contains = function (t) { return this.__tokens().indexOf(t) >= 0; };
  ClassList.prototype.replace = function (a, b) { var t = this.__tokens(), i = t.indexOf(a); if (i >= 0) { t[i] = b; this.__save(t); return true; } return false; };
  Object.defineProperty(ClassList.prototype, 'length', { get: function () { return this.__tokens().length; } });
  ClassList.prototype.item = function (i) { return this.__tokens()[i] || null; };
  ClassList.prototype.forEach = function (fn) { this.__tokens().forEach(fn); };
  ClassList.prototype.toString = function () { return this.__el.className || ''; };

  var VOID = { area: 1, base: 1, br: 1, col: 1, embed: 1, hr: 1, img: 1, input: 1, link: 1, meta: 1, param: 1, source: 1, track: 1, wbr: 1 };

  // Attr nodes + NamedNodeMap: scratch-svg-renderer reads attributes[name].value
  // and getNamedItem(), so each entry must be an Attr object, not a bare string.
  function Attr(name, value) { this.name = this.localName = this.nodeName = String(name); this.value = String(value); this.nodeType = 2; this.specified = true; this.namespaceURI = null; }
  function makeAttrMap() {
    var m = {};
    Object.defineProperties(m, {
      length: { get: function () { return Object.keys(m).length; }, enumerable: false },
      item: { value: function (i) { var k = Object.keys(m)[i]; return k === undefined ? null : m[k]; }, enumerable: false },
      getNamedItem: { value: function (n) { return Object.prototype.hasOwnProperty.call(m, n) ? m[n] : null; }, enumerable: false },
      getNamedItemNS: { value: function (ns, n) { return this.getNamedItem(n); }, enumerable: false },
      setNamedItem: { value: function (a) { m[a.name] = a; }, enumerable: false },
      removeNamedItem: { value: function (n) { var a = m[n]; delete m[n]; return a || null; }, enumerable: false }
    });
    return m;
  }

  function Node() {}
  Node.prototype = Object.create(EventTarget.prototype);
  Node.prototype.ELEMENT_NODE = 1; Node.prototype.TEXT_NODE = 3; Node.prototype.COMMENT_NODE = 8; Node.prototype.DOCUMENT_NODE = 9;

  function Text(t) { this.nodeType = 3; this.nodeName = '#text'; this.data = this.nodeValue = this.textContent = String(t); this.parentNode = null; this.childNodes = []; }
  Text.prototype = Object.create(Node.prototype);
  Text.prototype.cloneNode = function () { return new Text(this.data); };
  function Comment(t) { this.nodeType = 8; this.nodeName = '#comment'; this.data = this.nodeValue = String(t); this.parentNode = null; this.childNodes = []; }
  Comment.prototype = Object.create(Node.prototype);

  function Element(tag, ns) {
    this.nodeType = 1;
    this.tagName = this.nodeName = String(tag).toUpperCase();
    this.localName = String(tag).toLowerCase();
    this.namespaceURI = ns || 'http://www.w3.org/1999/xhtml';
    this.style = new Style();
    this.childNodes = [];
    this.parentNode = null;
    this.attributes = makeAttrMap();
    this.id = '';
    this.className = '';
    this.classList = new ClassList(this);
    this.dataset = {};
    this.ownerDocument = G.document;
    this.__hidden = false;
  }
  Element.prototype = Object.create(Node.prototype);
  Object.defineProperty(Element.prototype, 'children', { get: function () { return this.childNodes.filter(function (c) { return c.nodeType === 1; }); } });
  Object.defineProperty(Element.prototype, 'firstChild', { get: function () { return this.childNodes[0] || null; } });
  Object.defineProperty(Element.prototype, 'lastChild', { get: function () { return this.childNodes[this.childNodes.length - 1] || null; } });
  Object.defineProperty(Element.prototype, 'firstElementChild', { get: function () { return this.children[0] || null; } });
  Object.defineProperty(Element.prototype, 'nextSibling', { get: function () { if (!this.parentNode) return null; var a = this.parentNode.childNodes, i = a.indexOf(this); return a[i + 1] || null; } });
  Object.defineProperty(Element.prototype, 'previousSibling', { get: function () { if (!this.parentNode) return null; var a = this.parentNode.childNodes, i = a.indexOf(this); return a[i - 1] || null; } });
  Object.defineProperty(Element.prototype, 'nextElementSibling', { get: function () { var n = this.nextSibling; while (n && n.nodeType !== 1) n = n.nextSibling; return n; } });
  Object.defineProperty(Element.prototype, 'hidden', { get: function () { return this.__hidden; }, set: function (v) { this.__hidden = !!v; if (v) this.attributes.hidden = new Attr('hidden', ''); else delete this.attributes.hidden; } });
  Object.defineProperty(Element.prototype, 'textContent', {
    get: function () { var s = ''; this.childNodes.forEach(function (c) { s += c.nodeType === 1 ? c.textContent : (c.data || ''); }); return s; },
    set: function (t) { this.childNodes.forEach(function (c) { c.parentNode = null; }); this.childNodes = []; if (t != null && t !== '') this.appendChild(new Text(t)); }
  });
  Object.defineProperty(Element.prototype, 'innerHTML', {
    get: function () { return this.childNodes.map(serializeNode).join(''); },
    set: function (html) { this.childNodes.forEach(function (c) { c.parentNode = null; }); this.childNodes = []; var frag = parseFragment(String(html), this.namespaceURI, /<svg[\s>]/i.test(String(html))); var self = this; frag.forEach(function (c) { self.appendChild(c); }); }
  });
  Object.defineProperty(Element.prototype, 'outerHTML', { get: function () { return serializeNode(this); } });
  Element.prototype.appendChild = function (c) {
    if (!c) return c;
    if (c.parentNode) c.parentNode.removeChild(c);
    this.childNodes.push(c); c.parentNode = this;
    prepareInsertedScript(c);
    return c;
  };
  Element.prototype.insertBefore = function (c, ref) {
    if (!c) return c;
    if (ref == null) return this.appendChild(c);
    if (c.parentNode) c.parentNode.removeChild(c);
    var i = this.childNodes.indexOf(ref);
    if (i < 0) i = this.childNodes.length;
    this.childNodes.splice(i, 0, c); c.parentNode = this;
    prepareInsertedScript(c);
    return c;
  };
  Element.prototype.removeChild = function (c) { var i = this.childNodes.indexOf(c); if (i >= 0) this.childNodes.splice(i, 1); c.parentNode = null; return c; };
  Element.prototype.replaceChild = function (nu, old) { var i = this.childNodes.indexOf(old); if (i >= 0) { if (nu.parentNode) nu.parentNode.removeChild(nu); this.childNodes[i] = nu; nu.parentNode = this; old.parentNode = null; } return old; };
  Element.prototype.replaceWith = function () { var p = this.parentNode; if (!p) return; var i = p.childNodes.indexOf(this); var args = Array.prototype.slice.call(arguments); p.childNodes.splice.apply(p.childNodes, [i, 1].concat(args)); this.parentNode = null; var self = this; args.forEach(function (a) { a.parentNode = p; }); };
  Element.prototype.remove = function () { if (this.parentNode) this.parentNode.removeChild(this); };
  Element.prototype.append = function () { var self = this; Array.prototype.forEach.call(arguments, function (c) { self.appendChild(typeof c === 'string' ? new Text(c) : c); }); };
  Element.prototype.prepend = function () { var self = this; Array.prototype.forEach.call(arguments, function (c) { self.insertBefore(typeof c === 'string' ? new Text(c) : c, self.firstChild); }); };
  Element.prototype.setAttribute = function (k, v) {
    k = String(k); this.attributes[k] = new Attr(k, v);
    if (k === 'id') this.id = String(v);
    else if (k === 'class') this.className = String(v);
    else if (k === 'hidden') this.__hidden = true;
    else if (k.indexOf('data-') === 0) this.dataset[k.slice(5).replace(/-([a-z])/g, function (m, c) { return c.toUpperCase(); })] = String(v);
    else if (k === 'style') this.style.cssText = String(v);
  };
  Element.prototype.getAttribute = function (k) { k = String(k); if (k === 'class') return this.className || null; if (k === 'id') return this.id || null; return Object.prototype.hasOwnProperty.call(this.attributes, k) ? this.attributes[k].value : null; };
  Element.prototype.hasAttribute = function (k) { return Object.prototype.hasOwnProperty.call(this.attributes, String(k)) || (k === 'class' && !!this.className) || (k === 'id' && !!this.id); };
  Element.prototype.removeAttribute = function (k) { delete this.attributes[k]; if (k === 'hidden') this.__hidden = false; if (k === 'class') this.className = ''; if (k === 'id') this.id = ''; };
  Element.prototype.setAttributeNS = function (ns, k, v) { this.setAttribute(k, v); };
  Element.prototype.getAttributeNS = function (ns, k) { return this.getAttribute(k); };
  Element.prototype.cloneNode = function (deep) {
    var e = new Element(this.localName, this.namespaceURI);
    e.className = this.className; e.id = this.id; e.style.cssText = this.style.cssText; e.__hidden = this.__hidden;
    for (var k in this.attributes) e.attributes[k] = new Attr(k, this.attributes[k].value);
    for (var d in this.dataset) e.dataset[d] = this.dataset[d];
    if (deep) { var self = this; this.childNodes.forEach(function (c) { e.appendChild(c.cloneNode ? c.cloneNode(true) : new Text(c.data || '')); }); }
    return e;
  };
  Element.prototype.contains = function (o) { while (o) { if (o === this) return true; o = o.parentNode; } return false; };
  Element.prototype.focus = function () { if (G.document) G.document.activeElement = this; this.dispatchEvent(new FocusEvent('focus')); };
  Element.prototype.blur = function () { if (G.document && G.document.activeElement === this) G.document.activeElement = G.document.body; this.dispatchEvent(new FocusEvent('blur')); };
  Element.prototype.click = function () { this.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true })); };
  Element.prototype.getElementsByTagName = function (t) { t = String(t).toLowerCase(); var out = []; (function walk(e) { e.childNodes.forEach(function (c) { if (c.nodeType === 1) { if (t === '*' || c.localName === t) out.push(c); walk(c); } }); })(this); return out; };
  Element.prototype.getElementsByTagNameNS = function (ns, t) { return this.getElementsByTagName(t); };
  Element.prototype.getElementsByClassName = function (c) { var out = []; var names = String(c).split(/\s+/).filter(Boolean); (function walk(e) { e.childNodes.forEach(function (n) { if (n.nodeType === 1) { if (names.every(function (nm) { return n.classList.contains(nm); })) out.push(n); walk(n); } }); })(this); return out; };
  Element.prototype.querySelector = function (s) { return querySelectorAll(this, s)[0] || null; };
  Element.prototype.querySelectorAll = function (s) { return querySelectorAll(this, s); };
  Element.prototype.matches = function (s) { return matchesSelector(this, s); };
  Element.prototype.closest = function (s) { var e = this; while (e && e.nodeType === 1) { if (matchesSelector(e, s)) return e; e = e.parentNode; } return null; };
  Element.prototype.getBoundingClientRect = function () { return layoutRect(this); };
  Element.prototype.getClientRects = function () { return [this.getBoundingClientRect()]; };
  Object.defineProperty(Element.prototype, 'clientWidth', { get: function () { return Math.round(layoutRect(this).width); } });
  Object.defineProperty(Element.prototype, 'clientHeight', { get: function () { return Math.round(layoutRect(this).height); } });
  Object.defineProperty(Element.prototype, 'offsetWidth', { get: function () { return Math.round(layoutRect(this).width); } });
  Object.defineProperty(Element.prototype, 'offsetHeight', { get: function () { return Math.round(layoutRect(this).height); } });
  Object.defineProperty(Element.prototype, 'offsetLeft', { get: function () { return Math.round(layoutRect(this).left); } });
  Object.defineProperty(Element.prototype, 'offsetTop', { get: function () { return Math.round(layoutRect(this).top); } });
  Object.defineProperty(Element.prototype, 'offsetParent', { get: function () { return this.parentNode; } });
  Object.defineProperty(Element.prototype, 'scrollWidth', { get: function () { return Math.round(layoutRect(this).width); } });
  Object.defineProperty(Element.prototype, 'scrollHeight', { get: function () { return Math.round(layoutRect(this).height); } });
  Element.prototype.scrollIntoView = function () {};
  // SVG geometry (approximate; native resvg performs the real rasterization).
  function svgRect(el) {
    var vb = el.getAttribute && (el.getAttribute('viewBox') || el.getAttribute('viewbox'));
    if (vb) { var p = vb.trim().split(/[\s,]+/).map(Number); if (p.length === 4 && p[2] > 0 && p[3] > 0) return { x: p[0] || 0, y: p[1] || 0, width: p[2], height: p[3] }; }
    var w = parseFloat(el.getAttribute && (el.getAttribute('width'))), h = parseFloat(el.getAttribute && (el.getAttribute('height')));
    return { x: 0, y: 0, width: w > 0 ? w : 0, height: h > 0 ? h : 0 };
  }
  Element.prototype.getBBox = function () { return svgRect(this); };
  Element.prototype.getCTM = function () { return { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0, inverse: function () { return this; }, multiply: function () { return this; } }; };
  Element.prototype.getScreenCTM = Element.prototype.getCTM;
  Object.defineProperty(Element.prototype, 'viewBox', { get: function () { var r = svgRect(this); return { baseVal: r, animVal: r }; } });
  Element.prototype.scrollTo = Element.prototype.scrollBy = function () {};
  Element.prototype.setPointerCapture = Element.prototype.releasePointerCapture = function () {};
  Element.prototype.animate = function () { return { finished: Promise.resolve(), cancel: function () {}, finish: function () {} }; };
  Element.prototype.attachShadow = function () { var f = new Element('div'); this.__shadow = f; return f; };

  // ---------------------------------------------------------------------------
  // Selector engine (subset: tag, #id, .class, [attr], descendant / child, comma)
  // ---------------------------------------------------------------------------
  function parseSimple(sel) {
    var m = { tag: null, id: null, classes: [], attrs: [] };
    var re = /([#.]?)([A-Za-z0-9_-]+)|\[([^\]]+)\]/g, t;
    while ((t = re.exec(sel))) {
      if (t[3] !== undefined) { var a = t[3]; var eq = a.indexOf('='); if (eq >= 0) m.attrs.push([a.slice(0, eq).trim(), a.slice(eq + 1).trim().replace(/^["']|["']$/g, '')]); else m.attrs.push([a.trim(), null]); }
      else if (t[1] === '#') m.id = t[2];
      else if (t[1] === '.') m.classes.push(t[2]);
      else m.tag = t[2].toLowerCase();
    }
    return m;
  }
  function matchesSimple(el, m) {
    if (el.nodeType !== 1) return false;
    if (m.tag && m.tag !== '*' && el.localName !== m.tag) return false;
    if (m.id && el.id !== m.id) return false;
    for (var i = 0; i < m.classes.length; i++) if (!el.classList.contains(m.classes[i])) return false;
    for (var j = 0; j < m.attrs.length; j++) { var a = m.attrs[j]; var v = el.getAttribute(a[0]); if (v == null) return false; if (a[1] != null && v !== a[1]) return false; }
    return true;
  }
  function matchesSelector(el, sel) {
    return String(sel).split(',').some(function (part) {
      var toks = part.trim().split(/\s+/);
      return matchesSimple(el, parseSimple(toks[toks.length - 1]));
    });
  }
  function querySelectorAll(root, sel) {
    var out = [];
    String(sel).split(',').forEach(function (part) {
      part = part.trim(); if (!part) return;
      var child = part.indexOf('>') >= 0;
      var toks = part.split(/\s*>\s*|\s+/).filter(Boolean);
      var simples = toks.map(parseSimple);
      (function walk(e) {
        e.childNodes.forEach(function (c) {
          if (c.nodeType !== 1) return;
          if (matchChain(c, simples, child)) { if (out.indexOf(c) < 0) out.push(c); }
          walk(c);
        });
      })(root);
    });
    return out;
  }
  function matchChain(el, simples, childOnly) {
    var i = simples.length - 1;
    if (!matchesSimple(el, simples[i])) return false;
    var p = el.parentNode; i--;
    while (i >= 0) {
      var found = false;
      while (p && p.nodeType === 1) {
        if (matchesSimple(p, simples[i])) { found = true; p = p.parentNode; break; }
        if (childOnly) break;
        p = p.parentNode;
      }
      if (!found) return false;
      i--;
    }
    return true;
  }

  // ---------------------------------------------------------------------------
  // Layout engine (targets the Scaffolding box model + inline styles)
  // ---------------------------------------------------------------------------
  var CLASS_LAYOUT = {
    'sc-root': { width: '100%', height: '100%', display: 'flex', alignItems: 'center', justifyContent: 'center', position: 'relative' },
    'sc-layers': { position: 'relative' },
    'sc-canvas': { width: '100%', height: '100%' },
    'sc-scaled-overlays-outer': { width: '100%', height: '100%', overflow: 'hidden' },
    'sc-scaled-overlays-inner': { transformOrigin: 'top left' },
    'sc-controls-bar': { width: '100%', display: 'flex' },
    'sc-question-root': { width: '100%', bottom: '0' }
  };
  function classRule(el, prop) {
    if (el.nodeType !== 1) return undefined;
    var tokens = (el.className || '').split(/\s+/);
    for (var i = 0; i < tokens.length; i++) { var r = CLASS_LAYOUT[tokens[i]]; if (r && r[prop] !== undefined) return r[prop]; }
    // .sc-layers > *  => absolute
    if (prop === 'position' && el.parentNode && el.parentNode.classList && el.parentNode.classList.contains('sc-layers')) return 'absolute';
    return undefined;
  }
  function styleProp(el, prop) {
    var v = el.style && el.style[prop];
    if (v !== undefined && v !== '') return v;
    return classRule(el, prop);
  }
  function parseLen(v, base, auto) {
    if (v == null || v === '') return auto;
    v = String(v).trim();
    if (v === 'auto') return auto;
    if (v.slice(-1) === '%') return (parseFloat(v) / 100) * base;
    var n = parseFloat(v);
    return isNaN(n) ? auto : n;
  }
  function parseTranslate(t) {
    if (!t) return [0, 0];
    var x = 0, y = 0, m;
    var re = /(translate|translateX|translateY|translate3d)\(([^)]*)\)/g;
    while ((m = re.exec(t))) {
      var args = m[2].split(',').map(function (s) { return s.trim(); });
      if (m[1] === 'translate') { x += parseFloat(args[0]) || 0; y += parseFloat(args[1]) || 0; }
      else if (m[1] === 'translateX') x += parseFloat(args[0]) || 0;
      else if (m[1] === 'translateY') y += parseFloat(args[0]) || 0;
      else if (m[1] === 'translate3d') { x += parseFloat(args[0]) || 0; y += parseFloat(args[1]) || 0; }
    }
    return [x, y];
  }
  function windowRect() { return { left: 0, top: 0, width: G.innerWidth, height: G.innerHeight, right: G.innerWidth, bottom: G.innerHeight, x: 0, y: 0 }; }
  function layoutRect(el) {
    if (!el || el.nodeType === 9) return windowRect();
    if (el === G.document.documentElement || el === G.document.body) return windowRect();
    if (el.__hidden || styleProp(el, 'display') === 'none') return { left: 0, top: 0, width: 0, height: 0, right: 0, bottom: 0, x: 0, y: 0 };
    var parent = el.parentNode;
    var pr = parent ? layoutRect(parent) : windowRect();
    // #app / #loading / #error / #launch fill the window (index.html CSS)
    if (parent === G.document.body && (el.id === 'app' || el.id === 'loading' || el.id === 'error' || el.id === 'launch')) return windowRect();
    var w = parseLen(styleProp(el, 'width'), pr.width, el.localName === 'canvas' ? pr.width : (styleProp(el, 'position') === 'absolute' ? 0 : pr.width));
    var h = parseLen(styleProp(el, 'height'), pr.height, el.localName === 'canvas' ? pr.height : (styleProp(el, 'position') === 'absolute' ? 0 : 0));
    var pos = styleProp(el, 'position') || 'static';
    var x, y;
    if (pos === 'absolute' || pos === 'fixed') {
      var left = styleProp(el, 'left'), top = styleProp(el, 'top'), right = styleProp(el, 'right'), bottom = styleProp(el, 'bottom');
      x = pr.left + parseLen(left, pr.width, 0);
      y = pr.top + parseLen(top, pr.height, 0);
      if (left == null && right != null) x = pr.left + pr.width - parseLen(right, pr.width, 0) - w;
      if (top == null && bottom != null) y = pr.top + pr.height - parseLen(bottom, pr.height, 0) - h;
    } else {
      var flex = parent && styleProp(parent, 'display') === 'flex';
      if (flex && styleProp(parent, 'justifyContent') === 'center') x = pr.left + (pr.width - w) / 2; else x = pr.left;
      if (flex && styleProp(parent, 'alignItems') === 'center') y = pr.top + (pr.height - h) / 2; else y = pr.top;
    }
    var tr = parseTranslate(styleProp(el, 'transform'));
    x += tr[0]; y += tr[1];
    return { left: x, top: y, width: w, height: h, right: x + w, bottom: y + h, x: x, y: y };
  }

  // ---------------------------------------------------------------------------
  // HTML / XML parsing
  // ---------------------------------------------------------------------------
  function decodeEntities(s) {
    return String(s).replace(/&(#x?[0-9a-fA-F]+|[a-zA-Z]+);/g, function (m, e) {
      if (e[0] === '#') { var code = e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10); return isNaN(code) ? m : String.fromCodePoint(code); }
      var map = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0' };
      return map[e] != null ? map[e] : m;
    });
  }
  function parseAttrs(s) {
    var attrs = {}, re = /([A-Za-z_:][-A-Za-z0-9_:.]*)(?:\s*=\s*("([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g, m;
    while ((m = re.exec(s))) { var v = m[3] !== undefined ? m[3] : m[4] !== undefined ? m[4] : m[5] !== undefined ? m[5] : ''; attrs[m[1]] = decodeEntities(v); }
    return attrs;
  }
  // Generic markup parser. xml=true keeps case + self-closing; builds nodes via factory.
  // Find the '>' closing a tag, skipping quoted attribute values (base85 project
  // payloads embedded in <script data="..."> may contain '>' characters).
  function tagEnd(src, lt) {
    var q = 0;
    for (var k = lt + 1; k < src.length; k++) {
      var c = src.charCodeAt(k);
      if (q) { if (c === q) q = 0; }
      else if (c === 34 || c === 39) q = c;
      else if (c === 62) return k;
    }
    return -1;
  }
  function parseMarkup(src, xml, makeEl, makeText) {
    var root = {
      childNodes: [],
      appendChild: function (c) { this.childNodes.push(c); c.parentNode = this; return c; },
      removeChild: function (c) { var i = this.childNodes.indexOf(c); if (i >= 0) this.childNodes.splice(i, 1); c.parentNode = null; return c; },
      insertBefore: function (c, ref) { var i = ref == null ? this.childNodes.length : this.childNodes.indexOf(ref); if (i < 0) i = this.childNodes.length; this.childNodes.splice(i, 0, c); c.parentNode = this; return c; }
    };
    var stack = [root], i = 0, n = src.length;
    var scriptEnd = /<\/script(?=[\s/>])/gi, styleEnd = /<\/style(?=[\s/>])/gi;
    function top() { return stack[stack.length - 1]; }
    function addText(t) { if (t) top().childNodes.push(makeText(decodeEntities(t))); }
    while (i < n) {
      var lt = src.indexOf('<', i);
      if (lt < 0) { addText(src.slice(i)); break; }
      if (lt > i) addText(src.slice(i, lt));
      if (src.substr(lt, 4) === '<!--') { var end = src.indexOf('-->', lt); i = end < 0 ? n : end + 3; continue; }
      if (src.substr(lt, 2) === '<!') { var e2 = src.indexOf('>', lt); i = e2 < 0 ? n : e2 + 1; continue; }
      if (src.substr(lt, 2) === '<?') { var e3 = src.indexOf('?>', lt); i = e3 < 0 ? n : e3 + 2; continue; }
      if (src[lt + 1] === '/') {
        var gt = src.indexOf('>', lt); var name = src.slice(lt + 2, gt).trim().toLowerCase();
        for (var s = stack.length - 1; s > 0; s--) { if (stack[s].localName === name || (stack[s].tagName || '').toLowerCase() === name) { stack.length = s; break; } }
        i = gt < 0 ? n : gt + 1; continue;
      }
      var gt2 = tagEnd(src, lt);
      if (gt2 < 0) { addText(src.slice(lt)); break; }
      var tagContent = src.slice(lt + 1, gt2);
      var selfClose = tagContent.slice(-1) === '/';
      if (selfClose) tagContent = tagContent.slice(0, -1);
      var sp = tagContent.search(/[\s]/);
      var tagName = (sp < 0 ? tagContent : tagContent.slice(0, sp)).trim();
      var attrStr = sp < 0 ? '' : tagContent.slice(sp);
      if (!tagName) { i = gt2 + 1; continue; }
      var el = makeEl(tagName, parseAttrs(attrStr));
      top().childNodes.push(el); el.parentNode = top();
      i = gt2 + 1;
      var lower = tagName.toLowerCase();
      if (!xml && (lower === 'script' || lower === 'style')) {
        var closeTag = lower === 'script' ? scriptEnd : styleEnd;
        closeTag.lastIndex = i;
        var closeMatch = closeTag.exec(src);
        var raw = closeMatch ? src.slice(i, closeMatch.index) : src.slice(i);
        el.__rawText = raw;
        if (raw) el.childNodes.push(makeText(raw));
        var closeAt = closeMatch ? src.indexOf('>', closeTag.lastIndex) : -1;
        i = closeAt < 0 ? n : closeAt + 1;
        continue;
      }
      if (!selfClose && (xml || !VOID[lower])) stack.push(el);
    }
    return root.childNodes;
  }
  function applyAttrs(el, attrs) {
    for (var k in attrs) {
      if (k === 'id') el.id = attrs[k];
      else if (k === 'class') el.className = attrs[k];
      else if (k === 'style') el.style.cssText = attrs[k];
      else if (k === 'hidden') el.__hidden = true;
      else if (k.indexOf('data-') === 0) el.dataset[k.slice(5).replace(/-([a-z])/g, function (m, c) { return c.toUpperCase(); })] = attrs[k];
      el.attributes[k] = new Attr(k, attrs[k]);
    }
  }
  function makeHtmlEl(tag, attrs) {
    var el = G.document.createElement(tag);
    applyAttrs(el, attrs);
    return el;
  }
  function parseFragment(html, ns, xml) {
    return parseMarkup(html, !!xml, function (t, a) { var e = new Element(t, xml ? 'http://www.w3.org/2000/svg' : ns); if (xml) { e.localName = t; e.tagName = t; } applyAttrs(e, a); return e; }, function (t) { return new Text(t); });
  }
  function serializeNode(node) {
    if (node.nodeType === 3) return node.data;
    if (node.nodeType === 8) return '<!--' + node.data + '-->';
    if (node.nodeType !== 1) return '';
    var tag = node.namespaceURI === 'http://www.w3.org/2000/svg' ? node.localName : node.localName;
    var s = '<' + tag;
    if (node.id) s += ' id="' + node.id + '"';
    if (node.className) s += ' class="' + node.className + '"';
    for (var k in node.attributes) { if (k === 'id' || k === 'class' || k === 'style' || k === 'hidden') continue; s += ' ' + k + '="' + String(node.attributes[k].value).replace(/"/g, '&quot;') + '"'; }
    var st = node.style.cssText; if (st) s += ' style="' + st + '"';
    if (node.__hidden) s += ' hidden';
    s += '>';
    if (VOID[node.localName]) return s;
    node.childNodes.forEach(function (c) { s += serializeNode(c); });
    return s + '</' + tag + '>';
  }

  // ---------------------------------------------------------------------------
  // Canvas 2D (software rasterizer, shared design with the C2 shim)
  // ---------------------------------------------------------------------------
  function Canvas2D(canvas) {
    this.canvas = canvas; this.fillStyle = '#000'; this.strokeStyle = '#000'; this.globalAlpha = 1;
    this.globalCompositeOperation = 'source-over'; this.font = '10px sans-serif'; this.textAlign = 'start';
    this.textBaseline = 'alphabetic'; this.lineWidth = 1; this.imageSmoothingEnabled = true;
    this.lineCap = 'butt'; this.lineJoin = 'miter'; this.miterLimit = 10; this.shadowBlur = 0; this.shadowColor = 'rgba(0,0,0,0)';
    this.__stack = []; this.__transform = [1, 0, 0, 1, 0, 0];
  }
  function ensurePixels(c) { var n = c.width * c.height * 4; if (!c.__px || c.__px.length !== n) c.__px = new Uint8ClampedArray(n); return c.__px; }
  function sourcePixels(src) {
    if (!src) return null;
    if (src.__videoFrame) return src.__px ? { w: src.videoWidth, h: src.videoHeight, px: src.__px } : null;
    if (src.__px) return { w: src.width, h: src.height, px: src.__px };
    var data = src.data;
    if (data && src.width) return { w: src.width, h: src.height, px: data };
    if (src.__pxc) return { w: src.naturalWidth || src.width, h: src.naturalHeight || src.height, px: src.__pxc };
    return null;
  }
  Canvas2D.prototype.drawImage = function (img) {
    var a = arguments, s = sourcePixels(img);
    if (!s) return;
    var sx = 0, sy = 0, sw = s.w, sh = s.h, dx, dy, dw, dh;
    if (a.length === 3) { dx = a[1]; dy = a[2]; dw = sw; dh = sh; }
    else if (a.length === 5) { dx = a[1]; dy = a[2]; dw = a[3]; dh = a[4]; }
    else { sx = a[1]; sy = a[2]; sw = a[3]; sh = a[4]; dx = a[5]; dy = a[6]; dw = a[7]; dh = a[8]; }
    if (![sx, sy, sw, sh, dx, dy, dw, dh].every(Number.isFinite) || !sw || !sh || !dw || !dh) return;
    if (sw < 0) { sx += sw; sw = -sw; }
    if (sh < 0) { sy += sh; sh = -sh; }
    if (dw < 0) { dx += dw; dw = -dw; }
    if (dh < 0) { dy += dh; dh = -dh; }
    var transform = this.__transform;
    dx = dx * transform[0] + transform[4]; dy = dy * transform[3] + transform[5];
    dw *= transform[0]; dh *= transform[3];
    if (![dx, dy, dw, dh].every(Number.isFinite) || !dw || !dh) return;
    var c = this.canvas, d = ensurePixels(c);
    var left = Math.max(0, Math.ceil(Math.min(dx, dx + dw) - 0.5));
    var top = Math.max(0, Math.ceil(Math.min(dy, dy + dh) - 0.5));
    var right = Math.min(c.width, Math.ceil(Math.max(dx, dx + dw) - 0.5));
    var bottom = Math.min(c.height, Math.ceil(Math.max(dy, dy + dh) - 0.5));
    if (right <= left || bottom <= top) return;
    if ((a.length === 3 || a.length === 5) && transform[1] === 0 && transform[2] === 0 &&
        Number.isInteger(dx) && Number.isInteger(dy) && dw >= sw && dh >= sh &&
        (dw > sw || dh > sh) && dw <= 4096 && dh <= 4096 && img instanceof HTMLImage &&
        /^data:image\/svg\+xml[;,]/i.test(img.src)) {
      var scaled = N.decodeImage(dataUrlBytes(img.src), dw / sw, dh / sh);
      if (scaled) {
        s = { w: scaled.width, h: scaled.height, px: new Uint8ClampedArray(scaled.data) };
        sw = dw; sh = dh;
      }
    }
    for (var ty = top; ty < bottom; ty++) {
      var syy = Math.floor(sy + (ty + 0.5 - dy) * sh / dh); if (syy < 0 || syy >= s.h) continue;
      for (var tx = left; tx < right; tx++) {
        var sxx = Math.floor(sx + (tx + 0.5 - dx) * sw / dw); if (sxx < 0 || sxx >= s.w) continue;
        var si = (syy * s.w + sxx) * 4, di = (ty * c.width + tx) * 4, sa = (s.px[si + 3] / 255) * this.globalAlpha;
        if (sa >= 1) { d[di] = s.px[si]; d[di + 1] = s.px[si + 1]; d[di + 2] = s.px[si + 2]; d[di + 3] = 255; }
        else if (sa > 0) { var da = d[di + 3] / 255, oa = sa + da * (1 - sa); for (var k = 0; k < 3; k++) d[di + k] = (s.px[si + k] * sa + d[di + k] * da * (1 - sa)) / oa; d[di + 3] = oa * 255; }
      }
    }
    c.__dirty = true;
  };
  Canvas2D.prototype.getImageData = function (x, y, w, h) {
    var c = this.canvas, d = ensurePixels(c), out = new Uint8ClampedArray(w * h * 4);
    for (var yy = 0; yy < h; yy++) for (var xx = 0; xx < w; xx++) { var sx = x + xx, sy = y + yy; if (sx < 0 || sy < 0 || sx >= c.width || sy >= c.height) continue; var si = (sy * c.width + sx) * 4, di = (yy * w + xx) * 4; out[di] = d[si]; out[di + 1] = d[si + 1]; out[di + 2] = d[si + 2]; out[di + 3] = d[si + 3]; }
    return new ImageData(out, w, h);
  };
  Canvas2D.prototype.createImageData = function (w, h) { if (typeof w === 'object') { h = w.height; w = w.width; } return new ImageData(w, h); };
  Canvas2D.prototype.putImageData = function (img, x, y) {
    var c = this.canvas, d = ensurePixels(c);
    for (var yy = 0; yy < img.height; yy++) for (var xx = 0; xx < img.width; xx++) { var tx = x + xx, ty = y + yy; if (tx < 0 || ty < 0 || tx >= c.width || ty >= c.height) continue; var si = (yy * img.width + xx) * 4, di = (ty * c.width + tx) * 4; d[di] = img.data[si]; d[di + 1] = img.data[si + 1]; d[di + 2] = img.data[si + 2]; d[di + 3] = img.data[si + 3]; }
    c.__dirty = true;
  };
  Canvas2D.prototype.clearRect = function (x, y, w, h) { var c = this.canvas, d = ensurePixels(c); for (var yy = Math.max(0, y | 0); yy < Math.min(c.height, (y + h) | 0); yy++) d.fill(0, (yy * c.width + Math.max(0, x | 0)) * 4, (yy * c.width + Math.min(c.width, (x + w) | 0)) * 4); c.__dirty = true; };
  var NAMED = { black: '#000', white: '#fff', red: '#f00', lime: '#0f0', blue: '#00f', gray: '#808080', grey: '#808080', transparent: 'rgba(0,0,0,0)' };
  function parseColor(v) {
    var t = String(v).trim().toLowerCase(), m; if (NAMED[t]) t = NAMED[t];
    if (t[0] === '#') { var h = t.slice(1); if (h.length === 3 || h.length === 4) h = h.replace(/./g, '$&$&'); var nn = parseInt(h.slice(0, 6), 16); if (isNaN(nn)) return [0, 0, 0, 1]; return [(nn >> 16) & 255, (nn >> 8) & 255, nn & 255, h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1]; }
    if ((m = t.match(/^rgba?\(([^)]*)\)$/))) { var p = m[1].split(',').map(parseFloat); return [p[0] | 0, p[1] | 0, p[2] | 0, p.length > 3 ? p[3] : 1]; }
    return [0, 0, 0, 1];
  }
  function fillPixels(ctx, x0, y0, x1, y1) {
    var c = ctx.canvas, d = ensurePixels(c), col = parseColor(ctx.fillStyle), sa = col[3] * ctx.globalAlpha; if (sa <= 0) return;
    x0 = Math.max(0, Math.round(x0)); y0 = Math.max(0, Math.round(y0)); x1 = Math.min(c.width, Math.round(x1)); y1 = Math.min(c.height, Math.round(y1));
    for (var y = y0; y < y1; y++) for (var x = x0; x < x1; x++) { var di = (y * c.width + x) * 4; if (sa >= 1) { d[di] = col[0]; d[di + 1] = col[1]; d[di + 2] = col[2]; d[di + 3] = 255; } else { var da = d[di + 3] / 255, oa = sa + da * (1 - sa); for (var k = 0; k < 3; k++) d[di + k] = (col[k] * sa + d[di + k] * da * (1 - sa)) / oa; d[di + 3] = oa * 255; } }
    c.__dirty = true;
  }
  Canvas2D.prototype.fillRect = function (x, y, w, h) { if (w < 0) { x += w; w = -w; } if (h < 0) { y += h; h = -h; } fillPixels(this, x, y, x + w, y + h); };
  Canvas2D.prototype.strokeRect = function (x, y, w, h) { var fs = this.fillStyle, l = this.lineWidth / 2; this.fillStyle = this.strokeStyle; fillPixels(this, x - l, y - l, x + w + l, y + l); fillPixels(this, x - l, y + h - l, x + w + l, y + h + l); fillPixels(this, x - l, y + l, x + l, y + h - l); fillPixels(this, x + w - l, y + l, x + w + l, y + h - l); this.fillStyle = fs; };
  ['beginPath', 'closePath', 'moveTo', 'lineTo', 'arc', 'arcTo', 'ellipse', 'rect', 'roundRect', 'fill', 'stroke', 'clip', 'quadraticCurveTo', 'bezierCurveTo', 'setLineDash', 'drawFocusIfNeeded'].forEach(function (k) { Canvas2D.prototype[k] = function () {}; });
  var textState = ['fillStyle', 'strokeStyle', 'globalAlpha', 'font', 'textAlign', 'textBaseline', 'lineWidth', 'lineJoin', 'miterLimit'];
  Canvas2D.prototype.save = function () {
    this.__stack.push({ values: textState.map(key => this[key]), transform: this.__transform.slice() });
  };
  Canvas2D.prototype.restore = function () {
    var state = this.__stack.pop(); if (!state) return;
    textState.forEach((key, index) => { this[key] = state.values[index]; }); this.__transform = state.transform;
  };
  Canvas2D.prototype.translate = function (x, y) { this.__transform[4] += x * this.__transform[0]; this.__transform[5] += y * this.__transform[3]; };
  Canvas2D.prototype.scale = function (x, y) { if (isFinite(x) && isFinite(y)) { this.__transform[0] *= x; this.__transform[3] *= y; } };
  Canvas2D.prototype.rotate = function () {};
  Canvas2D.prototype.setTransform = function (a, b, c, d, e, f) {
    if (!arguments.length) { this.resetTransform(); return; }
    if (typeof a === 'object' && a) { var matrix = a; a = matrix.a ?? 1; b = matrix.b ?? 0; c = matrix.c ?? 0; d = matrix.d ?? 1; e = matrix.e ?? 0; f = matrix.f ?? 0; }
    if (!+b && !+c && [a, d, e, f].every(isFinite)) this.__transform = [+a, 0, 0, +d, +e, +f];
  };
  Canvas2D.prototype.transform = function () {}; Canvas2D.prototype.resetTransform = function () { this.__transform = [1, 0, 0, 1, 0, 0]; };
  Canvas2D.prototype.getLineDash = function () { return []; };
  function textCall(ctx, value, x, y, maxWidth, stroke, draw) {
    var font = canvasFont(ctx.font), canvas = ctx.canvas, transform = ctx.__transform;
    var align = ctx.textAlign === 'center' ? 1 : /^(right|end)$/.test(ctx.textAlign) ? 2 : 0;
    var baseline = { top: 1, middle: 2, bottom: 3, hanging: 4, ideographic: 3 }[ctx.textBaseline] || 0;
    return N.twText(font.family, String(value).replace(/[\t\n\f\r\v]/g, ' '), font.size, font.weight, font.italic,
      x, y, align, baseline, maxWidth, draw ? canvas.width : 0, draw ? canvas.height : 0, font.id,
      stroke ? +ctx.lineWidth || 1 : 0, { bevel: 1, round: 2 }[ctx.lineJoin] || 0, +ctx.miterLimit || 10,
      draw ? transform[0] : 1, draw ? transform[3] : 1, draw ? transform[4] / transform[0] : 0, draw ? transform[5] / transform[3] : 0);
  }
  Canvas2D.prototype.measureText = function (value) {
    return N.twText ? textCall(this, value, 0, 0, 0, false, false) : { width: String(value).length * 8, actualBoundingBoxAscent: 8, actualBoundingBoxDescent: 2 };
  };
  function paintText(ctx, value, x, y, maxWidth, stroke) {
    if (!N.twText || !(ctx.__transform[0] > 0 && ctx.__transform[3] > 0) || !isFinite(x) || !isFinite(y) ||
        (maxWidth !== undefined && (!isFinite(maxWidth) || maxWidth <= 0))) return;
    var result = textCall(ctx, value, +x, +y, +maxWidth || 0, stroke, true);
    if (!result || !result.mask) return;
    var canvas = ctx.canvas, pixels = ensurePixels(canvas), coverage = new Uint8Array(result.mask);
    var paint = stroke ? ctx.strokeStyle : ctx.fillStyle, gradient = paint instanceof LinearGradient;
    var flatColor = gradient ? null : parseColor(paint);
    for (var row = 0; row < result.height; row++) for (var col = 0; col < result.width; col++) {
      var alpha = coverage[row * result.width + col]; if (!alpha) continue;
      var px = result.x + col, py = result.y + row;
      var color = gradient ? paint.sample(px + 0.5, py + 0.5) : flatColor;
      var srcAlpha = Math.min(1, alpha / 255 * color[3] * ctx.globalAlpha);
      if (!(srcAlpha > 0)) continue;
      var offset = (py * canvas.width + px) * 4;
      var backAlpha = pixels[offset + 3] / 255 * (1 - srcAlpha), outAlpha = srcAlpha + backAlpha;
      for (var channel = 0; channel < 3; channel++) pixels[offset + channel] = (color[channel] * srcAlpha + pixels[offset + channel] * backAlpha) / outAlpha;
      pixels[offset + 3] = outAlpha * 255;
    }
    canvas.__dirty = true;
  }
  Canvas2D.prototype.fillText = function (value, x, y, maxWidth) { paintText(this, value, x, y, maxWidth, false); };
  Canvas2D.prototype.strokeText = function (value, x, y, maxWidth) { paintText(this, value, x, y, maxWidth, true); };
  function LinearGradient(x0, y0, x1, y1) {
    this.x = x0; this.y = y0; this.dx = x1 - x0; this.dy = y1 - y0; this.stops = [];
  }
  LinearGradient.prototype.addColorStop = function (offset, color) {
    offset = +offset; if (!(offset >= 0 && offset <= 1)) throw new RangeError('Gradient offset');
    this.stops.push([offset, parseColor(color)]); this.stops.sort((a, b) => a[0] - b[0]);
  };
  LinearGradient.prototype.sample = function (x, y) {
    var extent = this.dx * this.dx + this.dy * this.dy, stops = this.stops;
    if (!extent || !stops.length) return [0, 0, 0, 0];
    var at = ((x - this.x) * this.dx + (y - this.y) * this.dy) / extent;
    var before = stops[0]; if (at <= before[0]) return before[1];
    for (var index = 1; index < stops.length; index++) {
      var after = stops[index];
      if (at < after[0]) {
        var t = (at - before[0]) / (after[0] - before[0]);
        return before[1].map((value, channel) => value + (after[1][channel] - value) * t);
      }
      before = after;
    }
    return before[1];
  };
  Canvas2D.prototype.createLinearGradient = function (x0, y0, x1, y1) {
    var t = this.__transform;
    return new LinearGradient(x0 * t[0] + t[4], y0 * t[3] + t[5], x1 * t[0] + t[4], y1 * t[3] + t[5]);
  };
  Canvas2D.prototype.createPattern = Canvas2D.prototype.createRadialGradient = Canvas2D.prototype.createConicGradient = function () { return { addColorStop: function () {} }; };
  Canvas2D.prototype.isPointInPath = function () { return false; };

  function ImageData(a, b, c) {
    if (typeof a === 'object' && a && a.length !== undefined && !(a instanceof Uint8ClampedArray)) { a = new Uint8ClampedArray(a); }
    if (a instanceof Uint8ClampedArray) { this.data = a; this.width = b; this.height = c || (a.length / 4 / b); }
    else { this.width = a; this.height = b; this.data = new Uint8ClampedArray(a * b * 4); }
  }
  G.ImageData = ImageData;

  // ---------------------------------------------------------------------------
  // Canvas element + WebGL routing
  // ---------------------------------------------------------------------------
  var glCanvas = null;       // the canvas scratch-render renders into
  var lastRect = null;
  function WebGLRenderingContext() {}
  G.WebGLRenderingContext = WebGLRenderingContext;
  function Canvas() { Element.call(this, 'canvas'); this.__w = 300; this.__h = 150; this.__ctx = null; this.__gl = null; }
  Canvas.prototype = Object.create(Element.prototype);
  function resizeCanvas(canvas, axis, value) {
    canvas[axis] = Math.max(0, value | 0); canvas.__px = null;
    if (canvas.__ctx) Canvas2D.call(canvas.__ctx, canvas);
    if (canvas.__gl) syncCanvas();
  }
  Object.defineProperty(Canvas.prototype, 'width', { get: function () { return this.__w; }, set: function (value) { resizeCanvas(this, '__w', value); } });
  Object.defineProperty(Canvas.prototype, 'height', { get: function () { return this.__h; }, set: function (value) { resizeCanvas(this, '__h', value); } });
  Canvas.prototype.getContext = function (type, attribs) {
    if (type === '2d') return this.__ctx || (this.__ctx = new Canvas2D(this));
    if (type === 'webgl2') return null; // force scratch-render onto the WebGL1 bridge
    if (type === 'webgl' || type === 'experimental-webgl') {
      if (!this.__gl) {
        this.__gl = G.__makeWebGL(this, false, true);
        var prototype = WebGLRenderingContext.prototype;
        if (!prototype.bindFramebuffer) {
          Object.setPrototypeOf(prototype, Object.getPrototypeOf(this.__gl));
          prototype.bindFramebuffer = this.__gl.bindFramebuffer;
        }
        delete this.__gl.bindFramebuffer;
        Object.setPrototypeOf(this.__gl, prototype);
        glCanvas = this;
        syncCanvas();
      }
      return this.__gl;
    }
    return null;
  };
  Canvas.prototype.toDataURL = function () { return 'data:image/png;base64,'; };
  Canvas.prototype.toBlob = function (cb) { if (cb) setTimeout(function () { cb(new Blob([], { type: 'image/png' })); }, 0); };
  Canvas.prototype.transferControlToOffscreen = function () { return this; };
  function canvasScreenRect(c) {
    var r = layoutRect(c);
    return [c.width, c.height, Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)];
  }
  function syncCanvas() {
    if (!glCanvas) return;
    var r = canvasScreenRect(glCanvas);
    if (!lastRect || r.some(function (value, i) { return value !== lastRect[i]; })) {
      lastRect = r; N.canvasResize.apply(N, r);
    }
  }

  // ---------------------------------------------------------------------------
  // Image (raster + SVG via native decode)
  // ---------------------------------------------------------------------------
  function utf8Bytes(str) {
    var out = []; for (var i = 0; i < str.length; i++) { var c = str.codePointAt(i); if (c > 0xffff) i++; if (c < 0x80) out.push(c); else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63)); else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63)); else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63)); }
    return new Uint8Array(out).buffer;
  }
  var B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  G.atob = function (s) { s = String(s).replace(/[^A-Za-z0-9+/]/g, ''); var out = '', bits = 0, n = 0; for (var i = 0; i < s.length; i++) { bits = (bits << 6) | B64.indexOf(s[i]); n += 6; if (n >= 8) { n -= 8; out += String.fromCharCode((bits >> n) & 255); } } return out; };
  G.btoa = function (s) { s = String(s); var out = ''; for (var i = 0; i < s.length; i += 3) { var a = s.charCodeAt(i), b = s.charCodeAt(i + 1), c = s.charCodeAt(i + 2); var t = (a << 16) | ((b || 0) << 8) | (c || 0); out += B64[(t >> 18) & 63] + B64[(t >> 12) & 63] + (i + 1 < s.length ? B64[(t >> 6) & 63] : '=') + (i + 2 < s.length ? B64[t & 63] : '='); } return out; };
  function base64ToBuffer(s) { var bin = G.atob(s), n = bin.length, out = new Uint8Array(n); for (var i = 0; i < n; i++) out[i] = bin.charCodeAt(i); return out.buffer; }
  function dataUrlBytes(url) {
    var comma = url.indexOf(','); if (comma < 0) return null;
    var meta = url.slice(5, comma), payload = url.slice(comma + 1);
    if (/;base64/i.test(meta)) return base64ToBuffer(payload);
    return utf8Bytes(decodeURIComponent(payload));
  }
  function HTMLImage() { Element.call(this, 'img'); this.__src = ''; this.width = this.height = this.naturalWidth = this.naturalHeight = 0; this.complete = false; this.crossOrigin = null; this.decoding = 'auto'; this.loading = 'eager'; }
  HTMLImage.prototype = Object.create(Element.prototype);
  Object.defineProperty(HTMLImage.prototype, 'src', {
    get: function () { return this.__src; },
    set: function (v) {
      var self = this; this.__src = String(v); this.complete = false; this.__pxc = null; this.__file = null;
      setTimeout(function () {
        var url = self.__src, px = null, w = 0, h = 0;
        if (url.indexOf('data:') === 0) { var buf = dataUrlBytes(url); if (buf) px = N.decodeImage(buf); if (px) { w = px.width; h = px.height; self.__pxc = new Uint8ClampedArray(px.data); } }
        else if (url.indexOf('blob:') === 0) { var b = blobRegistry[url]; if (b) { b.__buf().then(function (buf2) { var p2 = N.decodeImage(buf2); if (p2) finishImage(self, p2.width, p2.height, new Uint8ClampedArray(p2.data)); else self.dispatchEvent(new Event('error')); }); return; } }
        else { var info = N.imageInfo(resolve(url)); if (info) { w = info[0]; h = info[1]; self.__file = resolve(url); } }
        if (!w || !h) { self.dispatchEvent(new Event('error')); return; }
        finishImage(self, w, h, self.__pxc);
      }, 0);
    }
  });
  function finishImage(self, w, h, pxc) { self.width = self.naturalWidth = w; self.height = self.naturalHeight = h; self.__pxc = pxc; self.complete = true; self.dispatchEvent(new Event('load')); }
  Object.defineProperty(HTMLImage.prototype, '__px', { get: function () { if (!this.__pxc && this.__file) { var buf = N.readFile(this.__file), px = buf && N.decodeImage(buf); if (px) this.__pxc = new Uint8ClampedArray(px.data); } return this.__pxc || null; }, set: function (v) { this.__pxc = v; } });
  HTMLImage.prototype.decode = function () { return this.complete ? Promise.resolve() : new Promise(function (res, rej) { this.addEventListener('load', function () { res(); }, { once: true }); this.addEventListener('error', function () { rej(new Error('decode')); }, { once: true }); }.bind(this)); };

  // ---------------------------------------------------------------------------
  // Media / Audio
  // ---------------------------------------------------------------------------
  function Media(tag) { Element.call(this, tag || 'audio'); if (G.__initMedia) { G.__initMedia(this); return; } this.src = ''; this.readyState = 0; this.paused = true; this.volume = 1; this.muted = false; this.loop = false; this.currentTime = 0; this.duration = NaN; this.playbackRate = 1; this.error = null; }
  Media.prototype = Object.create(Element.prototype);
  Media.prototype.canPlayType = function (t) { return N.audio && /ogg|vorbis|wav|mpeg|mp3/.test(String(t)) ? 'probably' : ''; };
  Media.prototype.play = function () { return Promise.resolve(); };
  Media.prototype.pause = Media.prototype.load = function () {};
  var videoMedia = G.__makeVideo(Element, Event, 'auto', function (src, preload) {
    if (!N.videoOpen) return 0;
    var data = /^data:video\/mp4(?:;[^;,]+)*;base64,/i.exec(src);
    if (data) return N.videoOpenMemory(src.slice(data[0].length), preload);
    if (/^blob:/i.test(src)) {
      var blob = blobRegistry[src];
      return blob && (!blob.type || /^video\/mp4$/i.test(blob.type)) ? N.videoOpenMemory(blob.__raw, preload) : 0;
    }
    if (/^(?:[a-z][a-z\d+.-]*:|\/\/)/i.test(src)) return 0;
    return N.videoOpen(resolve(src), preload);
  });
  var Video = videoMedia.Video;

  // ---------------------------------------------------------------------------
  // Document construction from index.html
  // ---------------------------------------------------------------------------
  var document = Object.create(EventTarget.prototype);
  document.nodeType = 9; document.nodeName = '#document';
  document.hidden = false; document.visibilityState = 'visible'; document.readyState = 'complete';
  document.activeElement = null; document.cookie = ''; document.currentScript = null;
  document.createElement = function (tag) {
    tag = String(tag).toLowerCase();
    if (tag === 'canvas') return new Canvas();
    if (tag === 'img') return new HTMLImage();
    if (tag === 'video') return new Video();
    if (tag === 'audio') return new Media(tag);
    return new Element(tag);
  };
  document.createElementNS = function (ns, tag) { var e = document.createElement(tag); e.namespaceURI = ns; e.localName = String(tag); e.tagName = String(tag); return e; };
  document.createTextNode = function (t) { return new Text(t); };
  document.createComment = function (t) { return new Comment(t); };
  document.createDocumentFragment = function () { var f = new Element('div'); f.nodeType = 11; f.nodeName = '#document-fragment'; return f; };
  document.createEvent = function () { return new Event(''); };
  document.getElementById = function (id) { function find(e) { if (e.id === id) return e; for (var i = 0; i < e.childNodes.length; i++) { if (e.childNodes[i].nodeType === 1) { var r = find(e.childNodes[i]); if (r) return r; } } return null; } return find(document.documentElement); };
  document.getElementsByTagName = function (t) { return document.documentElement.getElementsByTagName(t); };
  document.getElementsByTagNameNS = function (ns, t) { return document.documentElement.getElementsByTagNameNS(ns, t); };
  document.getElementsByClassName = function (c) { return document.documentElement.getElementsByClassName(c); };
  document.querySelector = function (s) { return querySelectorAll(document.documentElement, s)[0] || null; };
  document.querySelectorAll = function (s) { return querySelectorAll(document.documentElement, s); };
  document.elementFromPoint = function () { return glCanvas || document.body; };
  document.write = function () {}; document.writeln = function () {};
  document.open = function () {}; document.close = function () {};
  document.defaultView = G;
  G.document = document;

  var html = new Element('html'), head = new Element('head'), body = new Element('body');
  document.documentElement = html; document.head = head; document.body = body;
  html.appendChild(head); html.appendChild(body); document.activeElement = body;

  var cssFonts = new Map(), addedFonts = new Set();
  var genericFonts = { 'sans-serif': 'Arial', 'sans serif': 'Arial', 'serif': 'Times New Roman',
    'monospace': 'Consolas', 'system-ui': 'Segoe UI', 'cursive': 'Comic Sans MS', 'fantasy': 'Impact' };
  function unquoteFont(value) { return value.trim().replace(/^(['"])(.*)\1$/, '$2'); }
  function fontBytes(source) {
    if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) return source;
    var urls = String(source).matchAll(/url\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*?))\s*\)/gi);
    for (var match of urls) {
      var url = (match[1] ?? match[2] ?? match[3]).trim();
      var bytes = /^data:/i.test(url) ? dataUrlBytes(url)
        : /^blob:/i.test(url) ? blobRegistry[url]?.__raw : N.readFile(resolve(url));
      if (bytes) return bytes;
    }
    return null;
  }
  function FontFace(family, source, descriptors) {
    this.family = unquoteFont(String(family)); this.status = 'unloaded'; this.__source = source;
    this.weight = descriptors?.weight || 'normal'; this.style = descriptors?.style || 'normal';
  }
  function registerFont(face) {
    var bytes = fontBytes(face.__source);
    face.__id = bytes && N.twFontAdd?.(face.family, bytes);
    if (!face.__id) throw new Error('Could not load font: ' + face.family);
  }
  FontFace.prototype.load = function () {
    if (!this.__promise) {
      this.status = 'loading';
      this.__promise = Promise.resolve().then(() => {
        try { registerFont(this); this.status = 'loaded'; return this; }
        catch (error) { this.status = 'error'; throw error; }
      });
    }
    return this.__promise;
  };
  Object.defineProperty(FontFace.prototype, 'loaded', { get: function () { return this.load(); } });
  G.FontFace = FontFace;
  function releaseFont(face) {
    if (face.__id) N.twFontRemove(face.__id);
    face.__id = null;
  }
  function syncCssFonts() {
    if (!N.twFontAdd) return;
    var current = new Set(head.getElementsByTagName('style'));
    for (var [node, entry] of cssFonts) if (!current.has(node)) {
      entry.faces.forEach(releaseFont); cssFonts.delete(node);
    }
    for (var style of current) {
      var css = style.textContent, cached = cssFonts.get(style);
      if (cached && cached.node === style.firstChild && cached.css === css) continue;
      if (cached) cached.faces.forEach(releaseFont);
      var faces = [];
      for (var rule of css.matchAll(/@font-face\s*\{([^}]*)\}/gi)) {
        var family = /(?:^|;)\s*font-family\s*:\s*([^;]+)/i.exec(rule[1]);
        var source = /(?:^|;)\s*src\s*:\s*(.*)/is.exec(rule[1]);
        if (!family || !source) continue;
        var face = new FontFace(family[1], source[1]);
        try { registerFont(face); face.status = 'loaded'; face.__promise = Promise.resolve(face); faces.push(face); }
        catch (error) { reportError(error); }
      }
      cssFonts.set(style, { node: style.firstChild, css: css, faces: faces });
    }
  }
  function canvasFont(value) {
    syncCssFonts();
    var match = /^(?:(.*?)\s+)?(\d+(?:\.\d+)?|\.\d+)(px|pt)(?:\s*\/\s*[^\s]+)?\s+(.+)$/i.exec(String(value).trim());
    var size = match ? +match[2] * (match[3].toLowerCase() === 'pt' ? 4 / 3 : 1) : 10;
    var style = (match?.[1] || '').toLowerCase(), weight = /\b([1-9]00|bold|bolder|lighter)\b/.exec(style)?.[1];
    var families = ((match?.[4] || 'sans-serif').match(/"[^"]*"|'[^']*'|[^,]+/g) || []).map(unquoteFont).filter(Boolean);
    var face = null;
    for (var family of families) {
      var key = family.toLowerCase();
      for (var added of addedFonts) if (added.__id && added.family.toLowerCase() === key) face = added;
      if (!face) for (var entry of cssFonts.values()) for (var item of entry.faces) if (item.family.toLowerCase() === key) face = item;
      if (face || genericFonts[key]) break;
    }
    var first = families[0] || 'sans-serif';
    return { family: genericFonts[first.toLowerCase()] || first, id: face?.__id || 0, face: face, size: size,
      weight: +weight || ({ bold: 700, bolder: 700, lighter: 300 }[weight] || 400), italic: /\b(?:italic|oblique)\b/.test(style) ? 1 : 0 };
  }
  document.fonts = {
    add: function (face) {
      if (!(face instanceof FontFace)) throw new TypeError('Expected FontFace');
      if (face.status === 'loaded' && !face.__id) registerFont(face);
      addedFonts.add(face);
      return this;
    },
    delete: function (face) { if (!addedFonts.delete(face)) return false; releaseFont(face); return true; },
    has: function (face) { return addedFonts.has(face); },
    clear: function () { addedFonts.forEach(releaseFont); addedFonts.clear(); },
    load: function (value) {
      var font = canvasFont(value);
      if (font.face) return Promise.resolve([font.face]);
      return Promise.all(Array.from(addedFonts).filter(face => face.family.toLowerCase() === font.family.toLowerCase()).map(face => face.load()));
    },
    check: function (value) {
      var font = canvasFont(value);
      return !Array.from(addedFonts).some(face => face.family.toLowerCase() === font.family.toLowerCase() && face.status !== 'loaded');
    },
    get ready() { syncCssFonts(); return Promise.all(Array.from(addedFonts, face => face.__promise).filter(Boolean)).then(() => this); }
  };

  var orderedScripts = [];
  function buildDomFromHtml(src) {
    var nodes = parseMarkup(src, false, makeHtmlEl, function (t) { return new Text(t); });
    // find html/head/body
    function findByTag(list, tag) { for (var i = 0; i < list.length; i++) if (list[i].localName === tag) return list[i]; return null; }
    var htmlEl = findByTag(nodes, 'html');
    var container = htmlEl ? htmlEl.childNodes : nodes;
    var headEl = findByTag(container, 'head'), bodyEl = findByTag(container, 'body');
    if (headEl) headEl.childNodes.slice().forEach(function (c) { head.appendChild(c); });
    if (bodyEl) bodyEl.childNodes.slice().forEach(function (c) { body.appendChild(c); });
    else container.slice().forEach(function (c) { if (c !== headEl && c !== bodyEl) body.appendChild(c); });
    // collect scripts in document order
    (function walk(e) { e.childNodes.forEach(function (c) { if (c.nodeType === 1) { if (c.localName === 'script') { if (c.src || c.getAttribute('src')) orderedScripts.push({ src: c.getAttribute('src') || c.src, el: c }); else orderedScripts.push({ code: c.__rawText || c.textContent, el: c }); } walk(c); } }); })(html);
    var t = head.getElementsByTagName('title')[0]; if (t) document.title = t.textContent;
  }

  var dataScriptSeq = 1;
  function evaluateInsertedScript(el, text, name) {
    var previousScript = document.currentScript;
    document.currentScript = el;
    try { N.evalScript(text, name); }
    finally { document.currentScript = previousScript; }
  }

  function prepareInsertedScript(el) {
    if (el.tagName !== 'SCRIPT' || el.__loaded || el.__rawText !== undefined) return;
    var root = el;
    while (root.parentNode) root = root.parentNode;
    if (root !== document.documentElement) return;
    var src = el.src || el.getAttribute('src');
    if (src != null) {
      el.__loaded = true;
      loadScript(el, String(src));
    } else if (el.textContent) {
      el.__loaded = true;
      try { evaluateInsertedScript(el, el.textContent, 'dynamic-inline-script#' + dataScriptSeq++); }
      catch (e) { reportError(e); }
    }
  }

  function finishScript(el, text, name) {
    var loaded = false;
    try {
      if (text != null) {
        evaluateInsertedScript(el, text, name);
        loaded = true;
      }
    } catch (error) {
      reportError(error);
    }
    el.dispatchEvent(new Event(loaded ? 'load' : 'error'));
  }

  function loadScript(el, src) {
    setTimeout(function () {
      if (src.startsWith('https://extensions.turbowarp.org/') && N.startExtensionDownload) {
        var requestId = N.startExtensionDownload(src);
        if (requestId == null) { finishScript(el, null, src); return; }
        function pollDownload() {
          var source = N.pollExtensionDownload(requestId);
          if (source === undefined) setTimeout(pollDownload, 16);
          else finishScript(el, source, src);
        }
        setTimeout(pollDownload, 16);
        return;
      }
      var embedded = /^data:/i.test(src);
      var name = embedded ? 'data-script#' + dataScriptSeq++ : src;
      var text = null;
      try {
        var bytes = embedded ? dataUrlBytes(src) : null;
        text = embedded ? (bytes && N.utf8(bytes)) : N.readText(resolve(src));
      } catch (error) {
        reportError(error);
      }
      finishScript(el, text, name);
    }, 0);
  }

  // ---------------------------------------------------------------------------
  // Globals
  // ---------------------------------------------------------------------------
  G.window = G; G.self = G; G.top = G; G.parent = G; G.globalThis = G;
  G.HTMLCanvasElement = Canvas; G.HTMLImageElement = HTMLImage; G.HTMLAudioElement = Media; G.HTMLVideoElement = Video;
  G.HTMLElement = Element; G.HTMLDivElement = Element; G.HTMLInputElement = Element; G.HTMLStyleElement = Element; G.HTMLScriptElement = Element;
  G.SVGElement = Element; G.Node = Node; G.Element = Element; G.DocumentFragment = Element;
  G.Image = function (w, h) { var i = new HTMLImage(); if (w) i.width = w; if (h) i.height = h; return i; };
  G.Image.prototype = HTMLImage.prototype;
  G.Audio = function (src) { var a = new Media('audio'); if (src) a.src = src; return a; };
  G.Audio.prototype = Media.prototype;
  G.addEventListener = EventTarget.prototype.addEventListener;
  G.removeEventListener = EventTarget.prototype.removeEventListener;
  G.dispatchEvent = EventTarget.prototype.dispatchEvent;

  var size = N.windowSize();
  G.innerWidth = size[0]; G.innerHeight = size[1]; G.outerWidth = size[0]; G.outerHeight = size[1];
  G.devicePixelRatio = 1; G.screen = { width: size[2] || 1920, height: size[3] || 1080, availWidth: size[2] || 1920, availHeight: size[3] || 1040, orientation: { type: 'landscape-primary', angle: 0 } };
  G.screenX = G.screenLeft = G.screenY = G.screenTop = 0;
  G.pageXOffset = G.pageYOffset = G.scrollX = G.scrollY = 0;
  G.location = { protocol: 'https:', host: 'c2game.local', hostname: 'c2game.local', href: 'https://c2game.local/index.html', pathname: '/index.html', search: '', hash: '', origin: 'https://c2game.local', port: '', reload: function () {}, assign: function () {}, replace: function () {}, toString: function () { return this.href; } };
  G.navigator = { userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36', platform: 'Win32', language: 'en-US', languages: ['en-US', 'en'], onLine: true, maxTouchPoints: 0, vendor: 'Google Inc.', appVersion: '5.0', hardwareConcurrency: 4, deviceMemory: 8, cookieEnabled: true, getGamepads: function () { return N.gamepads ? N.gamepads() : []; }, mediaDevices: { getUserMedia: function () { return Promise.reject(new Error('unsupported')); } }, clipboard: { writeText: function () { return Promise.resolve(); }, readText: function () { return Promise.resolve(''); } } };
  G.performance = { now: function () { return N.now(); }, timeOrigin: 0, mark: function () {}, measure: function () {}, getEntries: function () { return []; }, getEntriesByName: function () { return []; }, getEntriesByType: function () { return []; }, clearMarks: function () {}, clearMeasures: function () {} };
  G.chrome = { webview: { postMessage: function (m) { N.hostMessage(typeof m === 'string' ? m : JSON.stringify(m)); }, addEventListener: function () {}, removeEventListener: function () {} } };
  G.alert = function (m) { N.log('[alert] ' + m); }; G.confirm = function () { return false; }; G.prompt = function () { return null; };
  G.open = function () { return null; }; G.blur = G.scrollTo = G.scrollBy = G.print = function () {};
  function post(message) { N.hostMessage(JSON.stringify(message)); }
  G.moveTo = function (x, y) { post({ type: 'reposition', x: Number(x), y: Number(y) }); };
  G.moveBy = function (dx, dy) { post({ type: 'moveBy', dx: Number(dx), dy: Number(dy) }); };
  G.resizeTo = function (width, height) { post({ type: 'resize-outer', width: Number(width), height: Number(height) }); };
  G.resizeBy = function (dw, dh) { post({ type: 'resizeBy', dw: Number(dw), dh: Number(dh) }); };
  G.close = function () { post({ type: 'close' }); };
  G.focus = function () { post({ type: 'focus' }); };
  var title = '', nativeTitle, focused = true;
  Object.defineProperty(document, 'title', {
    get: function () { return title; },
    set: function (value) { title = String(value); post({ type: 'setWindowTitle', title: title }); }
  });
  document.hasFocus = function () { return focused; };
  var fullscreenElement = null, fullscreenRequests = {}, fullscreenRequestId = 0;
  function requestFullscreen(element) {
    return new Promise(function (resolve, reject) {
      var id = ++fullscreenRequestId;
      fullscreenRequests[id] = { element: element, resolve: resolve, reject: reject };
      post({ type: 'set-fullscreen', fullscreen: !!element, requestId: id });
    });
  }
  function setFullscreenElement(element) {
    if (element === fullscreenElement) return;
    var target = element || fullscreenElement;
    fullscreenElement = element;
    if (!document.documentElement.contains(target)) target = document;
    ['fullscreenchange', 'webkitfullscreenchange', 'mozfullscreenchange', 'MSFullscreenChange'].forEach(function (name) {
      target.dispatchEvent(new Event(name, { bubbles: true }));
    });
  }
  ['requestFullscreen', 'webkitRequestFullscreen', 'webkitRequestFullScreen', 'mozRequestFullScreen', 'msRequestFullscreen'].forEach(function (name) {
    Element.prototype[name] = function () { return requestFullscreen(this); };
  });
  ['exitFullscreen', 'webkitExitFullscreen', 'webkitCancelFullScreen', 'mozCancelFullScreen', 'msExitFullscreen'].forEach(function (name) {
    document[name] = function () { return requestFullscreen(null); };
  });
  ['fullscreenElement', 'fullScreenElement', 'webkitFullscreenElement', 'webkitCurrentFullScreenElement', 'mozFullScreenElement', 'msFullscreenElement'].forEach(function (name) {
    Object.defineProperty(document, name, { get: function () { return fullscreenElement; } });
  });
  ['fullscreenEnabled', 'webkitFullscreenEnabled', 'mozFullScreenEnabled', 'msFullscreenEnabled'].forEach(function (name) {
    Object.defineProperty(document, name, { get: function () { return true; } });
  });
  ['fullScreen', 'webkitIsFullScreen', 'webkitFullScreen', 'mozFullScreen'].forEach(function (name) {
    Object.defineProperty(document, name, { get: function () { return !!fullscreenElement; } });
  });
  function setViewportSize(width, height) {
    G.innerWidth = width; G.innerHeight = height;
    if (G.visualViewport) { G.visualViewport.width = width; G.visualViewport.height = height; }
  }
  function applyWindowState(state) {
    G.screenX = G.screenLeft = state.x;
    G.screenY = G.screenTop = state.y;
    G.outerWidth = state.frameWidth; G.outerHeight = state.frameHeight;
    if (!state.minimized && state.width && state.height) setViewportSize(state.width, state.height);
    G.screen.width = state.screenWidth; G.screen.height = state.screenHeight;
    G.screen.availWidth = state.workWidth; G.screen.availHeight = state.workHeight;
    if (nativeTitle !== state.title) nativeTitle = title = state.title;
    focused = state.focused;
    var hidden = !state.visible || state.minimized;
    if (document.hidden !== hidden) {
      document.hidden = hidden;
      document.visibilityState = hidden ? 'hidden' : 'visible';
      document.dispatchEvent(new Event('visibilitychange'));
    }
    setFullscreenElement(state.fullscreen ? fullscreenElement || document.documentElement : null);
  }
  // window.postMessage: async loop-back 'message' event (used by Scratch Link and
  // the bundled nextTick/setImmediate polyfill, which probes postMessage async).
  G.MessageEvent = function (type, init) { Event.call(this, type, init); this.data = init && init.data; this.origin = (init && init.origin) || ''; this.source = (init && init.source) || null; this.ports = (init && init.ports) || []; this.lastEventId = ''; };
  G.MessageEvent.prototype = Object.create(Event.prototype);
  G.postMessage = function (msg) { setTimeout(function () { G.dispatchEvent(new G.MessageEvent('message', { data: msg, origin: G.origin, source: G })); }, 0); };
  G.MessageChannel = function () {
    var p1 = new EventTarget(), p2 = new EventTarget();
    p1.postMessage = function (d) { setTimeout(function () { p2.dispatchEvent(new G.MessageEvent('message', { data: d })); }, 0); };
    p2.postMessage = function (d) { setTimeout(function () { p1.dispatchEvent(new G.MessageEvent('message', { data: d })); }, 0); };
    p1.close = p2.close = function () {};
    this.port1 = p1; this.port2 = p2;
  };
  G.matchMedia = function () { return { matches: false, media: '', addListener: function () {}, removeListener: function () {}, addEventListener: function () {}, removeEventListener: function () {} }; };
  G.getComputedStyle = function (el) { return el && el.style ? el.style : new Style(); };
  G.getSelection = function () { return { removeAllRanges: function () {}, addRange: function () {}, toString: function () { return ''; } }; };
  G.requestIdleCallback = function (fn) { return setTimeout(function () { fn({ didTimeout: false, timeRemaining: function () { return 0; } }); }, 0); };
  G.cancelIdleCallback = function (id) { clearTimeout(id); };
  G.queueMicrotask = function (fn) { Promise.resolve().then(fn); };
  function fmtArg(a) { if (a == null) return String(a); if (typeof a === 'object') { if (a.stack) return a.stack; if (a.message) return (a.name || 'Error') + ': ' + a.message; if (Array.isArray(a)) return '[' + a.map(fmtArg).join(', ') + ']'; try { return JSON.stringify(a); } catch (e) { return String(a); } } return String(a); }
  function fmtArgs(args) { return Array.prototype.map.call(args, fmtArg).join(' '); }
  G.console = { log: function () { N.log(fmtArgs(arguments)); }, warn: function () { N.log('[warn] ' + fmtArgs(arguments)); }, error: function () { N.error(fmtArgs(arguments)); }, info: function () { N.log(fmtArgs(arguments)); }, debug: function () {}, trace: function () {}, group: function () {}, groupEnd: function () {}, time: function () {}, timeEnd: function () {}, assert: function () {}, table: function () {}, dir: function () {} };

  // Storage
  function Storage(name) { this.__name = name; var raw = N.storageLoad(name); var data = {}; try { if (raw) data = JSON.parse(raw); } catch (e) {} Object.defineProperty(this, '__d', { value: data, enumerable: false }); }
  Storage.prototype.getItem = function (k) { k = String(k); return Object.prototype.hasOwnProperty.call(this.__d, k) ? this.__d[k] : null; };
  Storage.prototype.setItem = function (k, v) { this.__d[String(k)] = String(v); N.storageSave(this.__name, JSON.stringify(this.__d)); };
  Storage.prototype.removeItem = function (k) { delete this.__d[String(k)]; N.storageSave(this.__name, JSON.stringify(this.__d)); };
  Storage.prototype.clear = function () { for (var k in this.__d) delete this.__d[k]; N.storageSave(this.__name, '{}'); };
  Storage.prototype.key = function (i) { return Object.keys(this.__d)[i] || null; };
  Object.defineProperty(Storage.prototype, 'length', { get: function () { return Object.keys(this.__d).length; } });
  G.localStorage = new Storage('localStorage'); G.sessionStorage = new Storage('');

  // URL resolution + Blob registry
  var blobRegistry = {};
  function resolve(url) {
    url = String(url); var q = url.search(/[?#]/); if (q >= 0) url = url.slice(0, q);
    url = url.replace(/^https?:\/\/[^/]*\//, '').replace(/^\.?\//, '');
    try { url = decodeURIComponent(url); } catch (e) {}
    return url;
  }
  G.__resolve = resolve;
  function Blob(parts, opts) {
    opts = opts || {}; this.type = opts.type || ''; var bufs = [];
    (parts || []).forEach(function (p) { if (typeof p === 'string') bufs.push(new Uint8Array(utf8Bytes(p))); else if (p instanceof Blob) bufs.push(new Uint8Array(p.__raw)); else if (p && p.buffer) bufs.push(new Uint8Array(p.buffer, p.byteOffset || 0, p.byteLength)); else if (p) bufs.push(new Uint8Array(p)); });
    var total = bufs.reduce(function (a, b) { return a + b.length; }, 0); var raw = new Uint8Array(total), off = 0;
    bufs.forEach(function (b) { raw.set(b, off); off += b.length; });
    Object.defineProperty(this, '__raw', { value: raw, enumerable: false }); this.size = total;
  }
  Blob.prototype.__buf = function () { var r = this.__raw; return Promise.resolve(r.buffer.slice(r.byteOffset, r.byteOffset + r.byteLength)); };
  Blob.prototype.arrayBuffer = function () { return this.__buf(); };
  Blob.prototype.text = function () { return this.__buf().then(function (b) { return N.utf8(b); }); };
  Blob.prototype.slice = function (s, e, t) { var r = this.__raw.slice(s || 0, e || this.size); var b = new Blob([], { type: t || this.type }); Object.defineProperty(b, '__raw', { value: r, enumerable: false }); b.size = r.length; return b; };
  Blob.prototype.stream = function () { var self = this; return { getReader: function () { var done = false; return { read: function () { if (done) return Promise.resolve({ done: true }); done = true; return Promise.resolve({ done: false, value: self.__raw }); } }; } }; };
  G.Blob = Blob;
  G.File = function (parts, name, opts) { Blob.call(this, parts, opts); this.name = name; this.lastModified = Date.now(); };
  G.File.prototype = Object.create(Blob.prototype);
  // FileReader: required by whatwg-fetch/cross-fetch blob support detection
  // ('FileReader' in self). Without it the ponyfill Response has no arrayBuffer().
  function FileReader() { this.readyState = 0; this.result = null; this.error = null; }
  FileReader.prototype = Object.create(EventTarget.prototype);
  FileReader.prototype.constructor = FileReader;
  FileReader.prototype.__read = function (blob, kind) {
    var self = this;
    self.readyState = 1;
    setTimeout(function () {
      try {
        var raw = blob && blob.__raw ? blob.__raw : new Uint8Array(0);
        var buf = raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength);
        if (kind === 'arrayBuffer') self.result = buf;
        else if (kind === 'text') self.result = N.utf8(buf);
        else if (kind === 'binaryString') { var s = ''; for (var i = 0; i < raw.length; i++) s += String.fromCharCode(raw[i]); self.result = s; }
        else if (kind === 'dataURL') { var bin = ''; for (var j = 0; j < raw.length; j++) bin += String.fromCharCode(raw[j]); self.result = 'data:' + ((blob && blob.type) || 'application/octet-stream') + ';base64,' + G.btoa(bin); }
        self.readyState = 2;
        self.dispatchEvent(new Event('load'));
        self.dispatchEvent(new Event('loadend'));
      } catch (e) { self.error = e; self.readyState = 2; self.dispatchEvent(new Event('error')); self.dispatchEvent(new Event('loadend')); }
    }, 0);
  };
  FileReader.prototype.readAsArrayBuffer = function (b) { this.__read(b, 'arrayBuffer'); };
  FileReader.prototype.readAsText = function (b) { this.__read(b, 'text'); };
  FileReader.prototype.readAsBinaryString = function (b) { this.__read(b, 'binaryString'); };
  FileReader.prototype.readAsDataURL = function (b) { this.__read(b, 'dataURL'); };
  FileReader.prototype.abort = function () { this.readyState = 2; this.result = null; this.dispatchEvent(new Event('abort')); this.dispatchEvent(new Event('loadend')); };
  FileReader.EMPTY = 0; FileReader.LOADING = 1; FileReader.DONE = 2;
  G.FileReader = FileReader;
  var URL = function (url, base) {
    var href;
    if (base) { var b = typeof base === 'string' ? base : base.href; if (/^[a-z]+:\/\//i.test(url)) href = url; else if (url[0] === '/') href = b.replace(/^(https?:\/\/[^/]*).*$/, '$1') + url; else href = b.replace(/[^/]*$/, '') + url; }
    else href = url;
    this.href = href;
    var m = /^(https?:)\/\/([^/]*)(\/[^?#]*)?(\?[^#]*)?(#.*)?$/.exec(href);
    if (m) { this.protocol = m[1]; this.host = m[2]; this.hostname = m[2].split(':')[0]; this.pathname = m[3] || '/'; this.search = m[4] || ''; this.hash = m[5] || ''; this.origin = m[1] + '//' + m[2]; this.port = ''; }
    else { this.protocol = 'https:'; this.pathname = href; this.search = ''; this.hash = ''; this.origin = 'https://c2game.local'; this.host = 'c2game.local'; this.hostname = 'c2game.local'; }
    this.searchParams = new URLSearchParams(this.search);
  };
  URL.prototype.toString = function () { return this.href; };
  URL.prototype.toJSON = function () { return this.href; };
  URL.createObjectURL = function (blob) { var u = 'blob:https://c2game.local/' + (Math.random().toString(36).slice(2)); blobRegistry[u] = blob; return u; };
  URL.revokeObjectURL = function (u) { delete blobRegistry[u]; };
  G.URL = URL;
  function URLSearchParams(init) { this.__p = []; var self = this; if (init) { String(init).replace(/^\?/, '').split('&').forEach(function (kv) { if (!kv) return; var i = kv.indexOf('='); var k = i < 0 ? kv : kv.slice(0, i); var v = i < 0 ? '' : kv.slice(i + 1); self.__p.push([decodeURIComponent(k), decodeURIComponent(v.replace(/\+/g, ' '))]); }); } }
  URLSearchParams.prototype.get = function (k) { for (var i = 0; i < this.__p.length; i++) if (this.__p[i][0] === k) return this.__p[i][1]; return null; };
  URLSearchParams.prototype.append = function (k, v) { this.__p.push([k, v]); };
  URLSearchParams.prototype.set = function (k, v) { this.__p = this.__p.filter(function (p) { return p[0] !== k; }); this.__p.push([k, v]); };
  URLSearchParams.prototype.toString = function () { return this.__p.map(function (p) { return encodeURIComponent(p[0]) + '=' + encodeURIComponent(p[1]); }).join('&'); };
  G.URLSearchParams = URLSearchParams;

  // Text encoding
  function TextEncoder() { this.encoding = 'utf-8'; }
  TextEncoder.prototype.encode = function (s) { return new Uint8Array(utf8Bytes(String(s))); };
  TextEncoder.prototype.encodeInto = function (s, dest) { var b = this.encode(s); var n = Math.min(b.length, dest.length); dest.set(b.subarray(0, n)); return { read: s.length, written: n }; };
  G.TextEncoder = TextEncoder;
  function TextDecoder(enc) { this.encoding = enc || 'utf-8'; }
  TextDecoder.prototype.decode = function (buf) { if (!buf) return ''; var u8 = buf.buffer ? new Uint8Array(buf.buffer, buf.byteOffset || 0, buf.byteLength) : new Uint8Array(buf); return N.utf8(u8.buffer.slice(u8.byteOffset, u8.byteOffset + u8.byteLength)); };
  G.TextDecoder = TextDecoder;

  // XMLHttpRequest
  function XHR() { this.readyState = 0; this.status = 0; this.statusText = ''; this.responseType = ''; this.response = null; this.responseText = ''; this.timeout = 0; this.withCredentials = false; this.upload = new EventTarget(); }
  XHR.prototype = Object.create(EventTarget.prototype);
  XHR.prototype.open = function (m, url) { this.__url = url; this.readyState = 1; };
  XHR.prototype.setRequestHeader = XHR.prototype.overrideMimeType = XHR.prototype.abort = function () {};
  XHR.prototype.getAllResponseHeaders = function () { return ''; };
  XHR.prototype.getResponseHeader = function () { return null; };
  function isPackagedAssetURL(url) {
    return /^(?:https:\/\/c2game\.local\/|\/)?(?:\.\/)*assets\/[a-f0-9]{32}\.[a-z0-9]+(?:[?#].*)?$/i.test(url);
  }
  function readXHRAsset(url) {
    var path = resolve(url);
    var bytes = N.readFile(path);
    if (!bytes && isPackagedAssetURL(url) && /\.(mp3|wav|ogg|webm)$/i.test(path)) {
      bytes = N.readFile(path.replace(/\.[^.]+$/, '-soConvert$&'));
    }
    return bytes;
  }
  XHR.prototype.send = function () {
    var self = this;
    setTimeout(function () {
      var buf;
      if (String(self.__url).indexOf('blob:') === 0) { var b = blobRegistry[self.__url]; buf = b ? b.__raw.buffer.slice(b.__raw.byteOffset, b.__raw.byteOffset + b.__raw.byteLength) : null; }
      else buf = readXHRAsset(self.__url);
      self.readyState = 4;
      if (!buf) {
        var assetMissing = isPackagedAssetURL(self.__url);
        self.status = 404;
        if (assetMissing) self.statusText = 'Not Found';
        self.dispatchEvent(new Event('readystatechange'));
        self.dispatchEvent(new Event(assetMissing ? 'load' : 'error'));
        self.dispatchEvent(new Event('loadend'));
        return;
      }
      self.status = 200; self.statusText = 'OK';
      var rt = self.responseType;
      if (rt === 'arraybuffer') self.response = buf;
      else if (rt === 'blob') self.response = new Blob([buf]);
      else { var text = N.utf8(buf); if (text.charCodeAt(0) === 0xfeff) text = text.slice(1); if (rt === 'json') { try { self.response = JSON.parse(text); } catch (e) { self.response = null; } } else { self.responseText = text; self.response = text; } }
      var nn = buf.byteLength;
      self.dispatchEvent(new Event('readystatechange'));
      self.dispatchEvent(new Event('progress', { lengthComputable: true, loaded: nn, total: nn }));
      self.dispatchEvent(new Event('load', { lengthComputable: true, loaded: nn, total: nn }));
      self.dispatchEvent(new Event('loadend'));
    }, 0);
  };
  G.XMLHttpRequest = XHR;

  // fetch (maps to local assets / blobs)
  function Response(body, init) { init = init || {}; this.status = init.status || 200; this.ok = this.status >= 200 && this.status < 300; this.statusText = init.statusText || 'OK'; this.headers = { get: function () { return null; } }; this.__body = body; this.bodyUsed = false; }
  Response.prototype.arrayBuffer = function () { this.bodyUsed = true; return Promise.resolve(this.__body); };
  Response.prototype.text = function () { this.bodyUsed = true; return Promise.resolve(N.utf8(this.__body)); };
  Response.prototype.json = function () { return this.text().then(function (t) { return JSON.parse(t); }); };
  Response.prototype.blob = function () { var self = this; return this.arrayBuffer().then(function (b) { return new Blob([b]); }); };
  G.Response = Response;
  G.fetch = function (url) {
    return new Promise(function (res, rej) {
      var buf;
      if (String(url).indexOf('blob:') === 0) { var b = blobRegistry[url]; buf = b ? b.__raw.buffer.slice(0) : null; }
      else buf = N.readFile(resolve(typeof url === 'string' ? url : url.url));
      if (!buf) { rej(new Error('fetch failed: ' + url)); return; }
      res(new Response(buf));
    });
  };
  G.Headers = function () { this.__h = {}; }; G.Headers.prototype.append = function (k, v) { this.__h[k] = v; }; G.Headers.prototype.get = function (k) { return this.__h[k] || null; };
  G.Request = function (url, init) { this.url = url; this.method = (init && init.method) || 'GET'; };

  // createImageBitmap
  G.createImageBitmap = function (src, a, b, c, d) {
    return new Promise(function (res, rej) {
      function fromPixels(w, h, px) {
        var sx = 0, sy = 0, sw = w, sh = h;
        if (typeof a === 'number') { sx = a; sy = b; sw = c; sh = d; }
        var out = new Uint8ClampedArray(sw * sh * 4);
        for (var y = 0; y < sh; y++) for (var x = 0; x < sw; x++) { var si = ((sy + y) * w + (sx + x)) * 4, di = (y * sw + x) * 4; out[di] = px[si]; out[di + 1] = px[si + 1]; out[di + 2] = px[si + 2]; out[di + 3] = px[si + 3]; }
        res({ width: sw, height: sh, data: out, close: function () {} });
      }
      var s = sourcePixels(src);
      if (s) { fromPixels(s.w, s.h, s.px); return; }
      if (src instanceof Blob) {
        var bytes = src.__raw;
        var decoded = N.decodeImage(bytes);
        if (!decoded) { rej(new Error('bitmap')); return; }
        if (typeof a === 'number') { fromPixels(decoded.width, decoded.height, new Uint8ClampedArray(decoded.data)); return; }
        res({ width: decoded.width, height: decoded.height, get data() {
          var pixels = decoded || N.decodeImage(bytes);
          decoded = null;
          return pixels && new Uint8ClampedArray(pixels.data);
        }, close: function () { decoded = null; } });
        return;
      }
      rej(new Error('createImageBitmap: unsupported source'));
    });
  };

  // DOMParser / XMLSerializer (XML/SVG DOM)
  function XMLDocument() { this.nodeType = 9; this.childNodes = []; this.documentElement = null; this.parentNode = null; }
  XMLDocument.prototype = Object.create(Node.prototype);
  XMLDocument.prototype.appendChild = function (c) { if (c.parentNode && c.parentNode.removeChild) c.parentNode.removeChild(c); this.childNodes.push(c); c.parentNode = this; if (c.nodeType === 1 && !this.documentElement) this.documentElement = c; return c; };
  XMLDocument.prototype.removeChild = function (c) { var i = this.childNodes.indexOf(c); if (i >= 0) this.childNodes.splice(i, 1); c.parentNode = null; if (this.documentElement === c) this.documentElement = null; return c; };
  XMLDocument.prototype.insertBefore = function (c, ref) { if (c.parentNode && c.parentNode.removeChild) c.parentNode.removeChild(c); var i = ref == null ? this.childNodes.length : this.childNodes.indexOf(ref); if (i < 0) i = this.childNodes.length; this.childNodes.splice(i, 0, c); c.parentNode = this; return c; };
  XMLDocument.prototype.getElementsByTagName = function (t) { var out = []; (function walk(e) { e.childNodes.forEach(function (c) { if (c.nodeType === 1) { if (t === '*' || c.localName === t || c.tagName === t) out.push(c); walk(c); } }); })(this); return out; };
  XMLDocument.prototype.getElementsByTagNameNS = function (ns, t) { return this.getElementsByTagName(t); };
  XMLDocument.prototype.querySelector = function (s) { return querySelectorAll(this, s)[0] || null; };
  XMLDocument.prototype.querySelectorAll = function (s) { return querySelectorAll(this, s); };
  XMLDocument.prototype.createElement = function (t) { return new Element(t); };
  XMLDocument.prototype.createElementNS = function (ns, t) { var e = new Element(t, ns); e.localName = t; e.tagName = t; return e; };
  XMLDocument.prototype.createTextNode = function (t) { return new Text(t); };
  function DOMParser() {}
  DOMParser.prototype.parseFromString = function (str, type) {
    var doc = new XMLDocument();
    var isXml = /xml|svg/.test(String(type));
    var nodes = parseMarkup(String(str), isXml, function (t, a) { var e = new Element(t, isXml ? 'http://www.w3.org/2000/svg' : undefined); e.localName = t; e.tagName = isXml ? t : t.toUpperCase(); applyAttrs(e, a); e.ownerDocument = doc; return e; }, function (t) { return new Text(t); });
    nodes.forEach(function (c) { doc.childNodes.push(c); c.parentNode = doc; });
    doc.documentElement = doc.childNodes.filter(function (c) { return c.nodeType === 1; })[0] || null;
    return doc;
  };
  G.DOMParser = DOMParser;
  function XMLSerializer() {}
  XMLSerializer.prototype.serializeToString = function (node) { return serializeNode(node); };
  G.XMLSerializer = XMLSerializer;

  // Observers / misc
  function ResizeObserver(cb) { this.__cb = cb; }
  ResizeObserver.prototype.observe = function () {}; ResizeObserver.prototype.unobserve = function () {}; ResizeObserver.prototype.disconnect = function () {};
  G.ResizeObserver = ResizeObserver;
  function MutationObserver(cb) { this.__cb = cb; }
  MutationObserver.prototype.observe = function () {}; MutationObserver.prototype.disconnect = function () {}; MutationObserver.prototype.takeRecords = function () { return []; };
  G.MutationObserver = MutationObserver;
  G.IntersectionObserver = function () { this.observe = this.unobserve = this.disconnect = function () {}; };
  function WebSocketStub(url) { this.url = url; this.readyState = 3; this.CONNECTING = 0; this.OPEN = 1; this.CLOSING = 2; this.CLOSED = 3; this.bufferedAmount = 0; }
  WebSocketStub.prototype = Object.create(EventTarget.prototype);
  WebSocketStub.prototype.send = function () {}; WebSocketStub.prototype.close = function () { this.readyState = 3; };
  G.WebSocket = WebSocketStub;
  // No Worker global: scratch-storage's FetchWorkerTool must report unsupported so
  // ProxyTool falls back to FetchTool (XHR). A stub Worker would hang asset loads.
  G.navigator.serviceWorker = undefined;
  G.crypto = { getRandomValues: function (a) { for (var i = 0; i < a.length; i++) a[i] = (Math.random() * 256) | 0; return a; }, randomUUID: function () { return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, function (c) { var r = Math.random() * 16 | 0; return (c === 'x' ? r : (r & 3 | 8)).toString(16); }); }, subtle: {} };
  G.structuredClone = function (o) { return JSON.parse(JSON.stringify(o)); };
  G.isSecureContext = true;
  G.origin = 'https://c2game.local';
  G.visualViewport = { width: G.innerWidth, height: G.innerHeight, scale: 1, addEventListener: function () {}, removeEventListener: function () {} };
  G.history = { pushState: function () {}, replaceState: function () {}, back: function () {}, go: function () {} };
  G.caches = { open: function () { return Promise.resolve({ match: function () { return Promise.resolve(undefined); }, put: function () { return Promise.resolve(); } }); } };

  // Web Audio bridge
  G.__makeAudio && G.__makeAudio(G, N, EventTarget, Event, resolve, true);

  // Frame loop
  var rafQ = [], rafSeq = 1;
  G.requestAnimationFrame = G.webkitRequestAnimationFrame = function (fn) { var id = rafSeq++; rafQ.push([id, fn]); return id; };
  G.cancelAnimationFrame = G.webkitCancelAnimationFrame = function (id) { rafQ = rafQ.filter(function (r) { return r[0] !== id; }); };

  // ---------------------------------------------------------------------------
  // Build DOM + expose engine interface
  // ---------------------------------------------------------------------------
  if (G.__twWindowState) applyWindowState(G.__twWindowState);
  delete G.__twWindowState;
  var entryHtml = G.__twEntryHtml;
  delete G.__twEntryHtml;
  if (typeof entryHtml !== 'string') entryHtml = N.readText('index.html');
  if (entryHtml) buildDomFromHtml(entryHtml);
  entryHtml = null;

  var started = false;
  function autoStart() {
    if (started) return;
    var sc = G.scaffolding;
    if (!sc || !sc.vm) return;
    var launch = document.getElementById('launch');
    if (launch) {
      // Launch-screen export: run() reveals it (and registers the click handler)
      // only after loadProject resolves. Click it then; starting earlier would be
      // undone by loadProject resetting the runtime.
      if (!launch.hidden) { started = true; launch.dispatchEvent(new MouseEvent('click', { bubbles: true })); }
      return;
    }
    // Autostart export: run() calls scaffolding.start() itself once loaded.
    started = true;
  }

  var resourceBar = document.getElementById('loading-inner');
  if (resourceBar) {
    var resourceWidth = resourceBar.style.width;
    Object.defineProperty(resourceBar.style, 'width', {
      configurable: true,
      enumerable: true,
      get: function () { return resourceWidth; },
      set: function (value) {
        resourceWidth = value;
        if (/%$/.test(value)) N.loadingProgress(parseFloat(value) / 100, true);
      }
    });
  }

  var loadingDone = false;
  function reportLoading() {
    if (loadingDone) return;
    var screen = document.getElementById('loading');
    if (!screen || screen.hidden) {
      loadingDone = true;
      if (resourceBar) Object.defineProperty(resourceBar.style, 'width', {
        configurable: true, enumerable: true, writable: true, value: resourceWidth
      });
      N.loadingProgress(null);
      return;
    }
    var errorScreen = document.getElementById('error');
    var errorMessage = document.getElementById('error-message');
    if (errorScreen && !errorScreen.hidden && errorMessage && errorMessage.textContent) {
      N.startupError(errorMessage.textContent);
      return;
    }
    if (!resourceBar || !/%$/.test(resourceWidth)) {
      var storage = G.scaffolding && G.scaffolding.storage;
      if (storage && storage._totalAssets > 0) N.loadingProgress(storage._loadedAssets / storage._totalAssets);
    }
  }

  G.__tw = {
    post: post,
    windowState: applyWindowState,
    fullscreenResult: function (id, enabled) {
      var request = fullscreenRequests[id];
      if (!request) return;
      delete fullscreenRequests[id];
      if (!!request.element !== enabled) {
        request.reject(new Error('The native window cannot change fullscreen state.'));
        return;
      }
      setFullscreenElement(request.element);
      request.resolve();
    },
    scripts: orderedScripts,
    start: function () {
      document.dispatchEvent(new Event('DOMContentLoaded', { bubbles: true }));
      G.dispatchEvent(new Event('load'));
    },
    frame: function (t) {
      runTimers();
      if (G.__audioTick) G.__audioTick();
      videoMedia.tick();
      var q = rafQ; rafQ = [];
      for (var i = 0; i < q.length; i++) { try { q[i][1](t); } catch (e) { reportError(e); } }
      autoStart();
      syncCanvas();
      reportLoading();
      if (glCanvas && glCanvas.__gl && glCanvas.__gl.__frameEnd) glCanvas.__gl.__frameEnd();
    },
    timers: function () {
      runTimers();
      syncCanvas();
      if (glCanvas && glCanvas.__gl && glCanvas.__gl.__frameEnd) glCanvas.__gl.__frameEnd();
    },
    key: function (down, code, key, repeat) {
      var ev = new KeyboardEvent(down ? 'keydown' : 'keyup', { keyCode: code, which: code, key: key, code: key, repeat: !!repeat, bubbles: true, cancelable: true, altKey: false, ctrlKey: false, shiftKey: false, metaKey: false });
      ev.target = document; document.dispatchEvent(ev);
    },
    mouse: function (type, x, y, button) {
      var target = document.body;
      if (glCanvas) {
        var rect = lastRect || canvasScreenRect(glCanvas);
        if (x >= rect[2] && x < rect[2] + rect[4] && y >= rect[3] && y < rect[3] + rect[5]) target = glCanvas;
      }
      var ev = new MouseEvent(type, { clientX: x, clientY: y, pageX: x, pageY: y, screenX: x, screenY: y, button: button | 0, buttons: type === 'mousedown' ? 1 : 0, which: (button | 0) + 1, bubbles: true, cancelable: true });
      ev.target = target; target.dispatchEvent(ev);
    },
    wheel: function (dy) {
      var target = glCanvas || document.body;
      var ev = new WheelEvent('wheel', { deltaX: 0, deltaY: dy, deltaZ: 0, deltaMode: 0, bubbles: true, cancelable: true });
      ev.target = target; target.dispatchEvent(ev);
    },
    resize: function (w, h) {
      setViewportSize(w, h);
      G.dispatchEvent(new Event('resize'));
      lastRect = null; syncCanvas();
    },
    focus: function (on) { focused = on; G.dispatchEvent(new Event(on ? 'focus' : 'blur')); },
    canvas: function () { return glCanvas; }
  };
})(this);
