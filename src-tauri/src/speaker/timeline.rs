use std::collections::{BTreeMap, VecDeque};

use crate::types::{ActiveSpeaker, SpeakerAttribution, SpeakerSpan};

#[derive(Debug, Clone)]
struct TimelineObservation {
    ts_ms: i64,
    names: Vec<String>,
}

/// Tracks active Discord green-ring speakers over time and correlates them with audio utterances.
/// Handles single speakers, back-and-forth turns, and overlapping speech (Level 1 timeline hints).
pub struct SpeakerTimeline {
    history: VecDeque<TimelineObservation>,
    max_window_ms: i64,
}

impl SpeakerTimeline {
    pub fn new(max_window_ms: i64) -> Self {
        Self {
            history: VecDeque::new(),
            max_window_ms,
        }
    }

    pub fn record(&mut self, ts_ms: i64, active: &[ActiveSpeaker]) {
        let names: Vec<String> = active.iter().map(|s| s.name.clone()).collect();
        self.history.push_back(TimelineObservation { ts_ms, names });

        let cutoff = ts_ms - self.max_window_ms;
        while let Some(front) = self.history.front() {
            if front.ts_ms < cutoff {
                self.history.pop_front();
            } else {
                break;
            }
        }
    }

    /// Attribute an utterance `[start_ts_ms, end_ts_ms]` to the speaker(s) whose green rings
    /// were lit during that window (with a small 220ms lookback/lookahead padding for UI latency).
    pub fn attribute(&self, start_ts_ms: i64, end_ts_ms: i64) -> SpeakerAttribution {
        let pad_ms = 220;
        let win_start = start_ts_ms - pad_ms;
        let win_end = end_ts_ms + pad_ms;

        // Track min/max observed timestamp per speaker name within the window
        let mut bounds: BTreeMap<String, (i64, i64)> = BTreeMap::new();

        for obs in &self.history {
            if obs.ts_ms < win_start || obs.ts_ms > win_end {
                continue;
            }
            for name in &obs.names {
                bounds
                    .entry(name.clone())
                    .and_modify(|(min_t, max_t)| {
                        if obs.ts_ms < *min_t {
                            *min_t = obs.ts_ms;
                        }
                        if obs.ts_ms > *max_t {
                            *max_t = obs.ts_ms;
                        }
                    })
                    .or_insert((obs.ts_ms, obs.ts_ms));
            }
        }

        if bounds.is_empty() {
            return SpeakerAttribution {
                display_label: "Unknown Speaker".to_string(),
                spans: vec![],
                is_overlap: false,
                prompt_hint: None,
            };
        }

        let mut spans: Vec<SpeakerSpan> = bounds
            .into_iter()
            .map(|(name, (s, e))| {
                let rel_start_ms = s.saturating_sub(start_ts_ms).max(0) as u64;
                let rel_end_ms = (e.saturating_sub(start_ts_ms).max(0) as u64).max(rel_start_ms);
                SpeakerSpan {
                    name,
                    rel_start_ms,
                    rel_end_ms,
                }
            })
            .collect();

        spans.sort_by_key(|s| (s.rel_start_ms, s.name.clone()));

        let is_overlap = spans.len() >= 2;
        let display_label = match spans.len() {
            1 => spans[0].name.clone(),
            2 => format!("{} & {}", spans[0].name, spans[1].name),
            _ => format!("{} +{} others", spans[0].name, spans.len() - 1),
        };

        let prompt_hint = if is_overlap {
            let parts: Vec<String> = spans
                .iter()
                .map(|s| {
                    format!(
                        "{} ({:.1}–{:.1}s)",
                        s.name,
                        s.rel_start_ms as f64 / 1000.0,
                        s.rel_end_ms as f64 / 1000.0
                    )
                })
                .collect();
            Some(format!(
                "Multiple speakers overlap here: {}. Separate and translate each.",
                parts.join(", ")
            ))
        } else {
            None
        };

        SpeakerAttribution {
            display_label,
            spans,
            is_overlap,
            prompt_hint,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(name: &str) -> ActiveSpeaker {
        ActiveSpeaker {
            name: name.to_string(),
            confidence: 0.95,
            x: 0.1,
            y: 0.2,
            layout: "sidebar".to_string(),
        }
    }

    #[test]
    fn detects_overlapping_speakers_with_timeline_hint() {
        let mut tl = SpeakerTimeline::new(30_000);
        tl.record(1000, &[mk("Lucas")]);
        tl.record(1500, &[mk("Lucas")]);
        tl.record(2300, &[mk("Lucas"), mk("Pedro")]);
        tl.record(3000, &[mk("Pedro")]);

        let attr = tl.attribute(1000, 3100);
        assert!(attr.is_overlap);
        assert_eq!(attr.display_label, "Lucas & Pedro");
        assert_eq!(attr.spans.len(), 2);
        assert!(attr
            .prompt_hint
            .as_deref()
            .unwrap()
            .contains("Lucas (0.0–1.3s)"));
        assert!(attr
            .prompt_hint
            .as_deref()
            .unwrap()
            .contains("Pedro (1.3–2.0s)"));
    }

    #[test]
    fn falls_back_when_no_green_ring_visible() {
        let tl = SpeakerTimeline::new(30_000);
        let attr = tl.attribute(1000, 2500);
        assert!(!attr.is_overlap);
        assert_eq!(attr.display_label, "Unknown Speaker");
    }
}
