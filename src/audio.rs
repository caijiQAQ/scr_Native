#[cfg(feature = "audio")]
pub use imp::*;

#[cfg(not(feature = "audio"))]
pub struct Audio;

#[cfg(not(feature = "audio"))]
impl Audio {
    pub fn new() -> Option<Self> {
        None
    }
}

#[cfg(not(feature = "audio"))]
pub fn install(_scope: &mut v8::PinScope, _o: v8::Local<v8::Object>) {}

#[cfg(feature = "audio")]
mod imp {
    use std::collections::{HashMap, VecDeque};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SizedSample};
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{Decoder, DecoderOptions};
    use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    use symphonia::core::units::TimeBase;

    use crate::host::{arg_bool, arg_f64, arg_str, arg_u32, host, set_fn, set_val, with_bytes};

    pub struct Buf {
        data: Vec<i16>,
        channels: usize,
        frames: usize,
        rate: u32,
    }

    struct Stream {
        reader: Box<dyn FormatReader>,
        decoder: Box<dyn Decoder>,
        track: u32,
        rate: u32,
        time_base: TimeBase,
        webm_source: Option<Arc<[u8]>>,
        pcm: Vec<f32>,
        skip: u64,
        played: f64,
        eof: bool,
        sb: Option<SampleBuffer<f32>>,
    }

    const STREAM_SECONDS: f64 = 15.0;
    const MAX_ANALYSER_SAMPLES: usize = 32768;

    enum Sound {
        Pcm(Arc<Buf>),
        Packed(Arc<[u8]>),
    }

    enum Src {
        Buf(Arc<Buf>),
        Stream(Box<Stream>),
    }

    struct Voice {
        id: u32,
        src: Src,
        pos: f64,
        start: f64,
        looping: bool,
        rate: f64,
        gain: f32,
        analysis: Option<VecDeque<f32>>,
    }

    impl Voice {
        fn new(src: Src, pos: f64, start: f64, looping: bool, rate: f64, gain: f32) -> Voice {
            Voice {
                id: 0,
                src,
                pos,
                start,
                looping,
                rate,
                gain,
                analysis: None,
            }
        }
    }

    fn render_sample(
        out: &mut [f32],
        left: f32,
        right: f32,
        gain: f32,
        analysis: &mut Option<VecDeque<f32>>,
    ) {
        out[0] += left * gain;
        out[1] += right * gain;
        if let Some(history) = analysis {
            if history.len() == MAX_ANALYSER_SAMPLES {
                history.pop_front();
            }
            history.push_back((left + right) * 0.5);
        }
    }

    fn scale_time(value: u64, numer: u128, denom: u128) -> u64 {
        (u128::from(value) * numer / denom).min(u128::from(u64::MAX)) as u64
    }

    fn open_reader(
        data: Arc<[u8]>,
    ) -> Option<(
        Box<dyn FormatReader>,
        Box<dyn Decoder>,
        u32,
        u32,
        Option<u64>,
        TimeBase,
    )> {
        let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(data)), Default::default());
        let probed = symphonia::default::get_probe()
            .format(
                &Hint::new(),
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .ok()?;
        let reader = probed.format;
        let (decoder, track_id, rate, frames, time_base) =
            reader.tracks().iter().find_map(|track| {
                let params = &track.codec_params;
                let decoder = symphonia::default::get_codecs()
                    .make(params, &DecoderOptions::default())
                    .ok()?;
                let rate = params
                    .sample_rate
                    .filter(|rate| *rate != 0)
                    .unwrap_or(44100);
                let time_base = params.time_base.unwrap_or_else(|| TimeBase::new(1, rate));
                let frames = params.n_frames.map(|ticks| {
                    scale_time(
                        ticks,
                        u128::from(time_base.numer) * u128::from(rate),
                        u128::from(time_base.denom),
                    )
                });
                Some((decoder, track.id, rate, frames, time_base))
            })?;
        Some((reader, decoder, track_id, rate, frames, time_base))
    }

    impl Stream {
        fn open(data: Arc<[u8]>, offset: f64) -> Option<Stream> {
            let webm_source = data
                .starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
                .then(|| data.clone());
            let (reader, decoder, track, rate, _, time_base) = open_reader(data)?;
            let mut st = Stream {
                reader,
                decoder,
                track,
                rate,
                time_base,
                webm_source,
                pcm: Vec::new(),
                skip: 0,
                played: 0.0,
                eof: false,
                sb: None,
            };
            st.seek((offset * rate as f64) as u64);
            Some(st)
        }

        fn seek(&mut self, frame: u64) {
            self.eof = false;
            if frame == 0 && self.played == 0.0 {
                return;
            }
            let frames_numer = u128::from(self.time_base.numer) * u128::from(self.rate);
            let frames_denom = u128::from(self.time_base.denom);
            let seek_frame = if self.webm_source.is_some() {
                frame.saturating_sub(u64::from(self.rate) / 10)
            } else {
                frame
            };
            let ts = scale_time(seek_frame, frames_denom, frames_numer);
            if ts == 0 && self.webm_source.is_some() {
                self.skip = frame;
                return;
            }
            match self.reader.seek(
                SeekMode::Accurate,
                SeekTo::TimeStamp {
                    ts,
                    track_id: self.track,
                },
            ) {
                Ok(to) => {
                    self.decoder.reset();
                    self.skip =
                        frame.saturating_sub(scale_time(to.actual_ts, frames_numer, frames_denom));
                }
                Err(_) => self.eof = true,
            }
        }

        fn decode_more(&mut self) -> bool {
            loop {
                let pkt = match self.reader.next_packet() {
                    Ok(p) => p,
                    Err(_) => return false,
                };
                if pkt.track_id() != self.track {
                    continue;
                }
                let decoded = match self.decoder.decode(&pkt) {
                    Ok(d) => d,
                    Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
                    Err(_) => return false,
                };
                let spec = *decoded.spec();
                let ch = spec.channels.count();
                if self
                    .sb
                    .as_ref()
                    .map(|b| b.capacity() < decoded.capacity() * ch)
                    .unwrap_or(true)
                {
                    self.sb = Some(SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
                }
                let b = self.sb.as_mut().unwrap();
                b.copy_interleaved_ref(decoded);
                let mut frames = b.samples().chunks_exact(ch.max(1));
                while self.skip > 0 && frames.len() > 0 {
                    frames.next();
                    self.skip -= 1;
                }
                for fr in frames {
                    let l = fr[0];
                    let r = if ch >= 2 { fr[1] } else { l };
                    self.pcm.push(l);
                    self.pcm.push(r);
                }
                return true;
            }
        }

        fn ensure(&mut self, frames: usize, looping: bool) -> bool {
            while self.pcm.len() / 2 < frames {
                if !self.eof && self.decode_more() {
                    continue;
                }
                self.eof = true;
                if !looping || !self.rewind() || !self.decode_more() {
                    return false;
                }
                self.eof = false;
            }
            true
        }

        fn rewind(&mut self) -> bool {
            if let Some(source) = &self.webm_source {
                let Some((reader, decoder, ..)) = open_reader(source.clone()) else {
                    return false;
                };
                self.reader = reader;
                self.decoder = decoder;
            } else if self
                .reader
                .seek(
                    SeekMode::Accurate,
                    SeekTo::TimeStamp {
                        ts: 0,
                        track_id: self.track,
                    },
                )
                .is_err()
            {
                return false;
            }
            self.decoder.reset();
            self.skip = 0;
            true
        }
    }

    struct Mixer {
        voices: Vec<Voice>,
        ended: Vec<u32>,
        paused: bool,
        out_rate: u32,
    }

    pub struct Audio {
        buffers: HashMap<u32, Sound>,
        streams: HashMap<u32, (Arc<[u8]>, String, u32)>,
        stream_ids: HashMap<String, (u32, f64)>,
        next_buf: u32,
        mixer: Arc<Mutex<Mixer>>,
        frames: Arc<AtomicU64>,
        rate: u32,
        next_id: u32,
        _stream: cpal::Stream,
    }

    impl Audio {
        pub fn new() -> Option<Self> {
            let dev = cpal::default_host().default_output_device()?;
            let cfg = dev.default_output_config().ok()?;
            let rate = cfg.sample_rate().0;
            let mixer = Arc::new(Mutex::new(Mixer {
                voices: Vec::new(),
                ended: Vec::new(),
                paused: false,
                out_rate: rate,
            }));
            let frames = Arc::new(AtomicU64::new(0));
            let sc: cpal::StreamConfig = cfg.clone().into();
            let stream = match cfg.sample_format() {
                cpal::SampleFormat::F32 => build::<f32>(&dev, &sc, mixer.clone(), frames.clone()),
                cpal::SampleFormat::I16 => build::<i16>(&dev, &sc, mixer.clone(), frames.clone()),
                cpal::SampleFormat::U16 => build::<u16>(&dev, &sc, mixer.clone(), frames.clone()),
                _ => None,
            }?;
            stream.play().ok()?;
            Some(Audio {
                buffers: HashMap::new(),
                streams: HashMap::new(),
                stream_ids: HashMap::new(),
                next_buf: 1,
                mixer,
                frames,
                rate,
                next_id: 1,
                _stream: stream,
            })
        }
    }

    fn build<T: SizedSample + FromSample<f32>>(
        dev: &cpal::Device,
        cfg: &cpal::StreamConfig,
        mixer: Arc<Mutex<Mixer>>,
        frames: Arc<AtomicU64>,
    ) -> Option<cpal::Stream> {
        let ch = cfg.channels as usize;
        let mut tmp: Vec<f32> = Vec::new();
        dev.build_output_stream(
            cfg,
            move |out: &mut [T], _| {
                let n = out.len() / ch.max(1);
                tmp.clear();
                tmp.resize(n * 2, 0.0);
                if let Ok(mut m) = mixer.lock() {
                    m.mix(&mut tmp, n);
                }
                for i in 0..n {
                    for c in 0..ch {
                        let v = if c < 2 { tmp[i * 2 + c] } else { 0.0 };
                        out[i * ch + c] = T::from_sample(v.clamp(-1.0, 1.0));
                    }
                }
                frames.fetch_add(n as u64, Ordering::Relaxed);
            },
            |e| eprintln!("[audio] {e}"),
            None,
        )
        .ok()
    }

    impl Mixer {
        fn mix(&mut self, out: &mut [f32], n: usize) {
            if self.paused {
                return;
            }
            let out_rate = self.out_rate as f64;
            let mut finished = Vec::new();
            for v in self.voices.iter_mut() {
                let (rate, looping, gain) = (v.rate, v.looping, v.gain);
                let mut vpos = v.pos;
                if let Src::Stream(st) = &mut v.src {
                    let step = rate * st.rate as f64 / out_rate;
                    let mut done = false;
                    for i in 0..n {
                        let i0 = vpos as usize;
                        if !st.ensure(i0 + 2, looping) && st.pcm.len() / 2 <= i0 {
                            done = true;
                            break;
                        }
                        let i1 = (i0 + 1).min(st.pcm.len() / 2 - 1);
                        let f = (vpos - i0 as f64) as f32;
                        let left = st.pcm[i0 * 2] * (1.0 - f) + st.pcm[i1 * 2] * f;
                        let right = st.pcm[i0 * 2 + 1] * (1.0 - f) + st.pcm[i1 * 2 + 1] * f;
                        render_sample(&mut out[i * 2..], left, right, gain, &mut v.analysis);
                        vpos += step;
                    }
                    let used = (vpos as usize).min(st.pcm.len() / 2);
                    if used > 0 {
                        st.pcm.drain(..used * 2);
                        vpos -= used as f64;
                        st.played += used as f64;
                    }
                    v.pos = vpos;
                    if done {
                        finished.push(v.id);
                    }
                    continue;
                }
                let Src::Buf(b) = &v.src else { continue };
                if b.frames == 0 {
                    finished.push(v.id);
                    continue;
                }
                let step = rate * b.rate as f64 / out_rate;
                let stereo = b.channels >= 2;
                let mut done = false;
                for i in 0..n {
                    if vpos >= b.frames as f64 {
                        if looping {
                            vpos %= b.frames as f64;
                        } else {
                            done = true;
                            break;
                        }
                    }
                    let i0 = vpos as usize;
                    let i1 = if i0 + 1 < b.frames {
                        i0 + 1
                    } else if looping {
                        0
                    } else {
                        i0
                    };
                    let f = (vpos - i0 as f64) as f32;
                    let (l, r) = if stereo {
                        let c = b.channels;
                        let l = b.data[i0 * c] as f32 * (1.0 - f) + b.data[i1 * c] as f32 * f;
                        let r =
                            b.data[i0 * c + 1] as f32 * (1.0 - f) + b.data[i1 * c + 1] as f32 * f;
                        (l, r)
                    } else {
                        let m = b.data[i0] as f32 * (1.0 - f) + b.data[i1] as f32 * f;
                        (m, m)
                    };
                    render_sample(
                        &mut out[i * 2..],
                        l / 32768.0,
                        r / 32768.0,
                        gain,
                        &mut v.analysis,
                    );
                    vpos += step;
                }
                v.pos = vpos;
                if done {
                    finished.push(v.id);
                }
            }
            if !finished.is_empty() {
                self.voices.retain(|v| !finished.contains(&v.id));
                self.ended.extend(finished);
            }
        }
    }

    fn decode(
        mut format: Box<dyn FormatReader>,
        mut dec: Box<dyn Decoder>,
        track_id: u32,
        mut rate: u32,
    ) -> Option<Buf> {
        let mut channels = 0;
        let mut data: Vec<i16> = Vec::new();
        let mut sb: Option<SampleBuffer<i16>> = None;
        loop {
            let pkt = match format.next_packet() {
                Ok(p) => p,
                Err(_) => break,
            };
            if pkt.track_id() != track_id {
                continue;
            }
            let decoded = match dec.decode(&pkt) {
                Ok(d) => d,
                Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
                Err(_) => break,
            };
            let spec = *decoded.spec();
            rate = spec.rate;
            let src_ch = spec.channels.count();
            let need = decoded.capacity() as u64;
            if sb
                .as_ref()
                .map(|b| b.capacity() < need as usize * src_ch)
                .unwrap_or(true)
            {
                sb = Some(SampleBuffer::<i16>::new(need, spec));
            }
            let b = sb.as_mut().unwrap();
            b.copy_interleaved_ref(decoded);
            let keep = src_ch.min(2);
            channels = keep;
            if src_ch == keep {
                data.extend_from_slice(b.samples());
            } else {
                for fr in b.samples().chunks_exact(src_ch) {
                    data.extend_from_slice(&fr[..keep]);
                }
            }
        }
        if channels == 0 || data.is_empty() {
            return None;
        }
        data.shrink_to_fit();
        let frames = data.len() / channels;
        Some(Buf {
            data,
            channels,
            frames,
            rate,
        })
    }

    fn audio<R>(s: &mut v8::PinScope, f: impl FnOnce(&mut Audio) -> R) -> Option<R> {
        let h = host(s);
        let mut hb = h.borrow_mut();
        hb.audio.as_mut().map(f)
    }

    type Args<'a> = v8::FunctionCallbackArguments<'a>;
    type Rv<'a> = v8::ReturnValue<'a, v8::Value>;

    pub fn install(scope: &mut v8::PinScope, o: v8::Local<v8::Object>) {
        set_fn(
            scope,
            o,
            "analyse",
            |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
                let id = arg_u32(s, &a, 0);
                let Ok(view) = v8::Local::<v8::Float32Array>::try_from(a.get(1)) else {
                    return;
                };
                let len = view.byte_length() / size_of::<f32>();
                if len == 0 || len > MAX_ANALYSER_SAMPLES || view.data().is_null() {
                    return;
                }
                let captured = audio(s, |au| {
                    let Ok(mut mixer) = au.mixer.lock() else {
                        return false;
                    };
                    if mixer.paused {
                        return false;
                    }
                    let Some(voice) = mixer.voices.iter_mut().find(|voice| voice.id == id) else {
                        return false;
                    };
                    let history = voice
                        .analysis
                        .get_or_insert_with(|| VecDeque::with_capacity(MAX_ANALYSER_SAMPLES));
                    let output =
                        unsafe { std::slice::from_raw_parts_mut(view.data().cast::<f32>(), len) };
                    let count = len.min(history.len());
                    output[..len - count].fill(0.0);
                    for (dst, src) in output[len - count..]
                        .iter_mut()
                        .zip(history.iter().skip(history.len() - count))
                    {
                        *dst = *src;
                    }
                    true
                })
                .unwrap_or(false);
                rv.set_bool(captured);
            },
        );
        set_fn(
            scope,
            o,
            "decode",
            |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
                let sound = with_bytes(&a, 0, |bytes| {
                    let data: Arc<[u8]> = Arc::from(bytes);
                    let (reader, decoder, track_id, rate, frames, _) = open_reader(data.clone())?;
                    match frames {
                        Some(n) if n as f64 / rate as f64 > STREAM_SECONDS => {
                            Some((Sound::Packed(data), rate, n as usize, 2))
                        }
                        _ => {
                            let b = decode(reader, decoder, track_id, rate)?;
                            let info = (b.rate, b.frames, b.channels);
                            Some((Sound::Pcm(Arc::new(b)), info.0, info.1, info.2))
                        }
                    }
                })
                .flatten();
                let Some((sound, rate, frames, ch)) = sound else {
                    return rv.set_null();
                };
                let Some(id) = audio(s, |au| {
                    let id = au.next_buf;
                    au.next_buf += 1;
                    au.buffers.insert(id, sound);
                    id
                }) else {
                    return rv.set_null();
                };
                let obj = v8::Object::new(s);
                let vals: [(&str, f64); 5] = [
                    ("id", id as f64),
                    ("sampleRate", rate as f64),
                    ("length", frames as f64),
                    ("duration", frames as f64 / rate as f64),
                    ("channels", ch as f64),
                ];
                for (k, v) in vals {
                    let n = v8::Number::new(s, v);
                    set_val(s, obj, k, n.into());
                }
                rv.set(obj.into());
            },
        );
        set_fn(
            scope,
            o,
            "play",
            |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
                let id = arg_u32(s, &a, 0);
                let offset = arg_f64(s, &a, 1);
                let looping = arg_bool(s, &a, 2);
                let rate = arg_f64(s, &a, 3);
                let gain = arg_f64(s, &a, 4) as f32;
                let vid = audio(s, |au| {
                    let rate = if rate.is_finite() && rate > 0.0 {
                        rate
                    } else {
                        1.0
                    };
                    let voice = match au.buffers.get(&id)? {
                        Sound::Pcm(buf) => {
                            let pos = (offset * buf.rate as f64).max(0.0);
                            Voice::new(Src::Buf(buf.clone()), pos, 0.0, looping, rate, gain)
                        }
                        Sound::Packed(data) => {
                            let st = Stream::open(data.clone(), offset.max(0.0))?;
                            let start = offset.max(0.0) * st.rate as f64;
                            Voice::new(Src::Stream(Box::new(st)), 0.0, start, looping, rate, gain)
                        }
                    };
                    let vid = au.next_id;
                    au.next_id += 1;
                    au.mixer
                        .lock()
                        .ok()?
                        .voices
                        .push(Voice { id: vid, ..voice });
                    Some(vid)
                })
                .flatten()
                .unwrap_or(0);
                rv.set_uint32(vid);
            },
        );
        set_fn(
            scope,
            o,
            "streamOpen",
            |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
                let rel = arg_str(s, &a, 0);
                let h = host(s);
                let found = {
                    let mut hb = h.borrow_mut();
                    let cached = hb
                        .audio
                        .as_ref()
                        .and_then(|au| au.stream_ids.get(&rel).copied());
                    match cached {
                        Some(c) => {
                            if let Some(e) =
                                hb.audio.as_mut().and_then(|au| au.streams.get_mut(&c.0))
                            {
                                e.2 += 1;
                            }
                            Some(c)
                        }
                        None => {
                            let data: Option<Arc<[u8]>> = hb.assets.read(&rel).map(Arc::from);
                            let info = data.and_then(|d| {
                                let (_, _, _, rate, n, _) = open_reader(d.clone())?;
                                Some((d, n.map(|n| n as f64 / rate as f64).unwrap_or(f64::NAN)))
                            });
                            match (info, hb.audio.as_mut()) {
                                (Some((d, dur)), Some(au)) => {
                                    let id = au.next_buf;
                                    au.next_buf += 1;
                                    au.streams.insert(id, (d, rel.clone(), 1));
                                    au.stream_ids.insert(rel, (id, dur));
                                    Some((id, dur))
                                }
                                _ => None,
                            }
                        }
                    }
                };
                let Some((id, dur)) = found else {
                    return rv.set_null();
                };
                let obj = v8::Object::new(s);
                let iv = v8::Number::new(s, id as f64);
                set_val(s, obj, "id", iv.into());
                let dv = v8::Number::new(s, dur);
                set_val(s, obj, "duration", dv.into());
                rv.set(obj.into());
            },
        );
        set_fn(
            scope,
            o,
            "streamFree",
            |s: &mut v8::PinScope, a: Args, _rv: Rv| {
                let id = arg_u32(s, &a, 0);
                audio(s, |au| {
                    let gone = match au.streams.get_mut(&id) {
                        Some(e) => {
                            e.2 = e.2.saturating_sub(1);
                            e.2 == 0
                        }
                        None => false,
                    };
                    if gone {
                        if let Some((_, path, _)) = au.streams.remove(&id) {
                            au.stream_ids.remove(&path);
                        }
                    }
                });
            },
        );
        set_fn(
            scope,
            o,
            "free",
            |s: &mut v8::PinScope, a: Args, _rv: Rv| {
                let id = arg_u32(s, &a, 0);
                audio(s, |au| au.buffers.remove(&id));
            },
        );
        set_fn(
            scope,
            o,
            "streamPlay",
            |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
                let id = arg_u32(s, &a, 0);
                let offset = arg_f64(s, &a, 1).max(0.0);
                let looping = arg_bool(s, &a, 2);
                let rate = arg_f64(s, &a, 3);
                let gain = arg_f64(s, &a, 4) as f32;
                let vid = audio(s, |au| {
                    let data = au.streams.get(&id)?.0.clone();
                    let st = Stream::open(data, offset)?;
                    let vid = au.next_id;
                    au.next_id += 1;
                    let start = offset * st.rate as f64;
                    let rate = if rate.is_finite() && rate > 0.0 {
                        rate
                    } else {
                        1.0
                    };
                    au.mixer.lock().ok()?.voices.push(Voice {
                        id: vid,
                        ..Voice::new(Src::Stream(Box::new(st)), 0.0, start, looping, rate, gain)
                    });
                    Some(vid)
                })
                .flatten()
                .unwrap_or(0);
                rv.set_uint32(vid);
            },
        );
        set_fn(
            scope,
            o,
            "pos",
            |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
                let vid = arg_u32(s, &a, 0);
                let t = audio(s, |au| {
                    let m = au.mixer.lock().ok()?;
                    let v = m.voices.iter().find(|v| v.id == vid)?;
                    Some(match &v.src {
                        Src::Stream(st) => (v.start + st.played + v.pos) / st.rate as f64,
                        Src::Buf(b) => v.pos / b.rate as f64,
                    })
                })
                .flatten();
                match t {
                    Some(t) => rv.set_double(t),
                    None => rv.set_double(-1.0),
                }
            },
        );
        set_fn(scope, o, "set", |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let vid = arg_u32(s, &a, 0);
            let gain = arg_f64(s, &a, 1) as f32;
            let rate = arg_f64(s, &a, 2);
            let looping = arg_bool(s, &a, 3);
            audio(s, |au| {
                if let Ok(mut m) = au.mixer.lock() {
                    if let Some(v) = m.voices.iter_mut().find(|v| v.id == vid) {
                        v.gain = gain;
                        if rate.is_finite() && rate > 0.0 {
                            v.rate = rate;
                        }
                        v.looping = looping;
                    }
                }
            });
        });
        set_fn(
            scope,
            o,
            "stop",
            |s: &mut v8::PinScope, a: Args, _rv: Rv| {
                let vid = arg_u32(s, &a, 0);
                audio(s, |au| {
                    if let Ok(mut m) = au.mixer.lock() {
                        m.voices.retain(|v| v.id != vid);
                    }
                });
            },
        );
        set_fn(
            scope,
            o,
            "ended",
            |s: &mut v8::PinScope, _a: Args, mut rv: Rv| {
                let ended = audio(s, |au| {
                    au.mixer
                        .lock()
                        .map(|mut m| std::mem::take(&mut m.ended))
                        .unwrap_or_default()
                })
                .unwrap_or_default();
                let vals: Vec<v8::Local<v8::Value>> = ended
                    .iter()
                    .map(|v| v8::Integer::new_from_unsigned(s, *v).into())
                    .collect();
                let arr = v8::Array::new_with_elements(s, &vals);
                rv.set(arr.into());
            },
        );
        set_fn(
            scope,
            o,
            "time",
            |s: &mut v8::PinScope, _a: Args, mut rv: Rv| {
                let t = audio(s, |au| {
                    au.frames.load(Ordering::Relaxed) as f64 / au.rate as f64
                })
                .unwrap_or(0.0);
                rv.set_double(t);
            },
        );
        set_fn(
            scope,
            o,
            "sampleRate",
            |s: &mut v8::PinScope, _a: Args, mut rv: Rv| {
                let r = audio(s, |au| au.rate).unwrap_or(44100);
                rv.set_uint32(r);
            },
        );
        set_fn(
            scope,
            o,
            "pauseAll",
            |s: &mut v8::PinScope, a: Args, _rv: Rv| {
                let p = arg_bool(s, &a, 0);
                audio(s, |au| {
                    if let Ok(mut m) = au.mixer.lock() {
                        m.paused = p;
                    }
                });
            },
        );
    }
}
