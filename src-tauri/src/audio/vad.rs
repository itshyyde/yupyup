/// Lightweight energy/hangover speech segmenter (Milestone 1).
/// Designed with the exact same interface we'll plug Silero VAD (ONNX) into in Milestone 2.
#[derive(Debug, Clone)]
pub struct VadConfig {
    /// Minimum RMS energy to consider a chunk active speech.
    pub speech_threshold: f32,
    /// Trailing silence (ms) before finalizing an utterance.
    pub hangover_ms: i64,
    /// Minimum utterance duration (ms) to avoid emitting tiny clicks/pops.
    pub min_utterance_ms: i64,
    /// Hard cap (ms) so long monologues still emit captions promptly.
    pub max_utterance_ms: i64,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            speech_threshold: 0.015,
            hangover_ms: 480,
            min_utterance_ms: 280,
            max_utterance_ms: 6500,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpeechSegment {
    pub start_ts_ms: i64,
    pub end_ts_ms: i64,
    pub sample_rate: u32,
    pub pcm16: Vec<i16>,
    pub peak_rms: f32,
}

pub struct SpeechSegmenter {
    cfg: VadConfig,
    in_speech: bool,
    start_ts_ms: i64,
    last_voice_ts_ms: i64,
    sample_rate: u32,
    buffer: Vec<i16>,
    peak_rms: f32,
}

impl SpeechSegmenter {
    pub fn new(cfg: VadConfig) -> Self {
        Self {
            cfg,
            in_speech: false,
            start_ts_ms: 0,
            last_voice_ts_ms: 0,
            sample_rate: 16000,
            buffer: Vec::with_capacity(16000 * 4),
            peak_rms: 0.0,
        }
    }

    pub fn is_in_speech(&self) -> bool {
        self.in_speech
    }

    /// Feed a new PCM16 audio chunk. Returns `Some(SpeechSegment)` when an utterance completes.
    pub fn push_chunk(
        &mut self,
        ts_ms: i64,
        sample_rate: u32,
        rms: f32,
        pcm16: &[i16],
    ) -> Option<SpeechSegment> {
        self.sample_rate = sample_rate;
        let is_voice = rms >= self.cfg.speech_threshold;

        if is_voice {
            if !self.in_speech {
                self.in_speech = true;
                self.start_ts_ms = ts_ms;
                self.buffer.clear();
                self.peak_rms = rms;
            } else if rms > self.peak_rms {
                self.peak_rms = rms;
            }
            self.last_voice_ts_ms = ts_ms;
            self.buffer.extend_from_slice(pcm16);

            if (ts_ms - self.start_ts_ms) >= self.cfg.max_utterance_ms {
                return self.finalize(ts_ms);
            }
            return None;
        }

        if self.in_speech {
            self.buffer.extend_from_slice(pcm16);
            if (ts_ms - self.last_voice_ts_ms) >= self.cfg.hangover_ms {
                return self.finalize(self.last_voice_ts_ms);
            }
        }

        None
    }

    fn finalize(&mut self, end_ts_ms: i64) -> Option<SpeechSegment> {
        self.in_speech = false;
        let duration = end_ts_ms.saturating_sub(self.start_ts_ms);
        let pcm16 = std::mem::take(&mut self.buffer);
        let peak_rms = self.peak_rms;
        self.peak_rms = 0.0;

        if duration < self.cfg.min_utterance_ms || pcm16.is_empty() {
            return None;
        }

        Some(SpeechSegment {
            start_ts_ms: self.start_ts_ms,
            end_ts_ms,
            sample_rate: self.sample_rate,
            pcm16,
            peak_rms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_segment_after_hangover_silence() {
        let mut seg = SpeechSegmenter::new(VadConfig::default());
        let chunk = vec![1000i16; 1600]; // 100ms at 16kHz

        assert!(seg.push_chunk(1000, 16000, 0.002, &chunk).is_none());
        assert!(seg.push_chunk(1100, 16000, 0.05, &chunk).is_none());
        assert!(seg.push_chunk(1300, 16000, 0.08, &chunk).is_none());
        assert!(seg.push_chunk(1500, 16000, 0.04, &chunk).is_none());
        assert!(seg.push_chunk(1700, 16000, 0.003, &chunk).is_none());

        let out = seg
            .push_chunk(2000, 16000, 0.002, &chunk)
            .expect("should finalize after hangover");
        assert_eq!(out.start_ts_ms, 1100);
        assert_eq!(out.end_ts_ms, 1500);
        assert!((out.peak_rms - 0.08).abs() < 1e-6);
    }

    #[test]
    fn splits_long_monologues_at_max_duration() {
        let mut seg = SpeechSegmenter::new(VadConfig {
            max_utterance_ms: 1000,
            ..Default::default()
        });
        let chunk = vec![500i16; 1600];
        assert!(seg.push_chunk(0, 16000, 0.05, &chunk).is_none());
        assert!(seg.push_chunk(500, 16000, 0.05, &chunk).is_none());
        let out = seg
            .push_chunk(1000, 16000, 0.05, &chunk)
            .expect("should split at max_utterance_ms");
        assert_eq!(out.end_ts_ms - out.start_ts_ms, 1000);
    }
}
