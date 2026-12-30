// In the world of the page: everything it plays is made quieter by one number. The page itself keeps seeing what it chose.
(() => {
  const once = Symbol.for('smooth-opaline.sound');
  if (window[once]) return;
  window[once] = true;
  let level = 1;

  const proto = HTMLMediaElement.prototype;
  const volume = Object.getOwnPropertyDescriptor(proto, 'volume');
  // What the page chose, for those that are known; those that go through Web Audio are made quieter there.
  const chosen = new WeakMap(), piped = new WeakSet(), known = new Set();
  const real = el => piped.has(el) ? chosen.get(el) : chosen.get(el) * level;
  function know(el) {
    if (chosen.has(el)) return;
    chosen.set(el, volume.get.call(el));
    known.add(new WeakRef(el));
  }
  function apply(el) {
    know(el);
    if (volume.get.call(el) !== real(el)) volume.set.call(el, real(el));
  }
  Object.defineProperty(proto, 'volume', {
    configurable: true,
    enumerable: volume.enumerable,
    get() {
      return chosen.has(this) ? chosen.get(this) : volume.get.call(this);
    },
    set(value) {
      const v = Number(value);
      // The browser has its own words for what is wrong.
      if (!(this instanceof HTMLMediaElement) || !(v >= 0 && v <= 1)) return volume.set.call(this, value);
      know(this);
      chosen.set(this, v);
      volume.set.call(this, real(this));
    }
  });
  // The controls of the browser do not go through the page.
  window.addEventListener('volumechange', e => {
    const el = e.target;
    if (!(el instanceof HTMLMediaElement) || !chosen.has(el)) return;
    const now = volume.get.call(el);
    if (Math.abs(now - real(el)) < 1e-6) return;
    chosen.set(el, piped.has(el) ? now : level > 0 ? Math.min(1, now / level) : now);
    apply(el);
  }, true);
  window.addEventListener('play', e => e.target instanceof HTMLMediaElement && apply(e.target), true);
  const play = proto.play;
  // One that is not in the document tells nobody that it plays.
  proto.play = function (...args) {
    if (this instanceof HTMLMediaElement) apply(this);
    return play.apply(this, args);
  };

  const buses = new WeakMap(), gains = new Set();
  const { connect, disconnect } = AudioNode.prototype;
  function bus(context) {
    let gain = buses.get(context);
    if (!gain) {
      gain = context.createGain();
      gain.gain.value = level;
      connect.call(gain, context.destination);
      buses.set(context, gain);
      gains.add(new WeakRef(gain));
    }
    return gain;
  }
  // What is only computed is not heard.
  const heard = to => to instanceof AudioDestinationNode && to.context instanceof AudioContext;
  AudioNode.prototype.connect = function (to, ...rest) {
    if (this instanceof MediaElementAudioSourceNode && !piped.has(this.mediaElement)) {
      know(this.mediaElement);
      piped.add(this.mediaElement);
      apply(this.mediaElement);
    }
    if (!heard(to) || this === buses.get(to.context)) return connect.call(this, to, ...rest);
    connect.call(this, bus(to.context), ...rest);
    return to;
  };
  AudioNode.prototype.disconnect = function (...args) {
    if (heard(args[0]) && this !== buses.get(args[0].context)) args[0] = bus(args[0].context);
    return disconnect.apply(this, args);
  };

  const each = (refs, f) => refs.forEach(r => {
    const it = r.deref();
    if (it) f(it);
    else refs.delete(r);
  });
  document.addEventListener('smooth-opaline-sound', e => {
    if (!(e.detail >= 0 && e.detail <= 1)) return;
    level = e.detail;
    document.querySelectorAll('audio,video').forEach(know);
    each(known, apply);
    each(gains, g => g.gain.setTargetAtTime(level, g.context.currentTime, 0.015));
  });
})();
