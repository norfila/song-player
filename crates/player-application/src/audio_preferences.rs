use crate::{AppResult, EqualizerSettings, GainGrouping, PlayerService, SleepMode, SongLoudness};
use std::collections::HashMap;

const EQUALIZER_LABEL: &str = "@songplayer-equalizer";
const GAIN_LABEL: &str = "@songplayer-replaygain";

/// The part of a loudness filter that mpv gives back as it is.
fn gain_of(filter: &str) -> &str {
    filter
        .split_once('[')
        .map_or(filter, |(_, gain)| gain.trim_end_matches(']'))
}

impl PlayerService {
    pub(crate) fn apply_equalizer(&mut self, value: &EqualizerSettings) -> AppResult<()> {
        value.validate()?;
        let Some(engine) = self.audio.as_mut() else {
            return Ok(());
        };
        if !value.enabled {
            // Removing an absent named filter is an mpv error: query first.
            if engine
                .get_property("af")
                .is_some_and(|s| s.contains("songplayer-equalizer"))
            {
                engine.command(&["af", "remove", EQUALIZER_LABEL])?;
            }
            return Ok(());
        }
        let protection = value.bands.iter().copied().fold(0f64, f64::max);
        let preamp = value.preamp.min(-protection);
        let mut filters = vec![format!("volume={preamp:.4}dB")];
        for (frequency, gain) in [60, 250, 1000, 4000, 12000].into_iter().zip(value.bands) {
            filters.push(format!("equalizer=f={frequency}:t=o:w=2:g={gain:.4}"));
        }
        let filter = format!("{EQUALIZER_LABEL}:lavfi=[{}]", filters.join(","));
        engine.command(&["af", "add", &filter])
    }
    pub(crate) fn apply_current_gain(&mut self) -> AppResult<()> {
        self.apply_gain_preferences(&self.state.settings.clone())
    }
    pub(crate) fn apply_gain_preferences(&mut self, settings: &crate::Settings) -> AppResult<()> {
        let filters = self.loudness_filters(settings);
        let others = match settings.gain_grouping {
            _ if !settings.replay_gain => "no",
            GainGrouping::Track => "track",
            GainGrouping::Album => "album",
            GainGrouping::Folder => "no",
        };
        let filter = self
            .active()
            .current_entry()
            .and_then(|entry| filters.get(&entry.track.path).cloned());
        let Some(engine) = self.audio.as_mut() else {
            return Ok(());
        };
        engine.set_song_loudness(SongLoudness {
            label: GAIN_LABEL.into(),
            filters,
            others: others.into(),
        });
        engine.set_property("replaygain", if filter.is_some() { "no" } else { others })?;
        let present = engine.get_property("af").unwrap_or_default();
        // What mpv has for the label, up to the next filter with a name.
        let present = present
            .split_once(GAIN_LABEL)
            .map(|(_, rest)| rest.split('@').next().unwrap_or_default());
        match (filter, present) {
            // Adding it again would build the filters anew in the middle of a song.
            (Some(filter), Some(present)) if present.contains(gain_of(&filter)) => Ok(()),
            (Some(filter), _) => engine.command(&["af", "add", &filter]),
            (None, Some(_)) => engine.command(&["af", "remove", GAIN_LABEL]),
            (None, None) => Ok(()),
        }
    }
    /// The filter for every song the app has calculated a value for, by its path.
    fn loudness_filters(&self, settings: &crate::Settings) -> HashMap<String, String> {
        if !settings.replay_gain {
            return HashMap::new();
        }
        let grouping = settings.gain_grouping;
        let tracks: HashMap<&str, &player_domain::Track> = self
            .state
            .tracks
            .iter()
            .chain(self.active().current_entry().map(|entry| &entry.track))
            .map(|track| (track.id.as_str(), track))
            .collect();
        let mut filters = HashMap::new();
        for value in &self.state.loudness_values {
            let Some(track) = tracks
                .get(value.track_id.as_str())
                .filter(|_| value.grouping == grouping)
            else {
                continue;
            };
            let belongs = grouping == GainGrouping::Track
                || value.group_key.as_ref().is_some_and(|key| {
                    let own = crate::loudness_group_key(track, grouping);
                    if cfg!(windows) && grouping == GainGrouping::Folder {
                        key.eq_ignore_ascii_case(&own)
                    } else {
                        *key == own
                    }
                });
            if !belongs {
                continue;
            }
            // Clamp gain against the measured peak to avoid analysis-induced clipping.
            let gain = if value.peak > 0. {
                value.gain.min(-20. * value.peak.log10())
            } else {
                value.gain
            };
            // The first value of a song counts.
            filters
                .entry(track.path.clone())
                .or_insert_with(|| format!("{GAIN_LABEL}:lavfi=[volume={gain:.4}dB]"));
        }
        filters
    }
    pub(crate) fn apply_sleep_loop(&mut self) -> AppResult<()> {
        let one = self.active().repeat == player_domain::RepeatMode::One
            && !self
                .sleep_timer
                .as_ref()
                .is_some_and(|t| matches!(t.mode, SleepMode::Track | SleepMode::Queue));
        if let Some(engine) = self.audio.as_mut() {
            engine.set_property("loop-file", if one { "inf" } else { "no" })?;
        }
        Ok(())
    }
    pub(crate) fn expire_sleep_timer(&mut self) -> bool {
        if self
            .sleep_deadline
            .is_some_and(|deadline| std::time::Instant::now() >= deadline)
        {
            self.finish_sleep_timer();
            return true;
        }
        false
    }
    pub(crate) fn finish_sleep_timer(&mut self) {
        if let Some(engine) = self.audio.as_mut() {
            if !self.engine_entries.is_empty() {
                let _ = engine.set_property("pause", "yes");
            }
        }
        if self.status == "playing" {
            self.status = "paused".into();
        }
        self.sleep_timer = None;
        self.sleep_deadline = None;
        let _ = self.apply_sleep_loop();
        self.revision += 1;
    }
}
