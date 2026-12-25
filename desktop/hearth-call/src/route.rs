//! Which microphone and speakers a call uses. Only decides; `audio` opens and closes the devices.
//!
//! The person's own choice counts, or else the system's default. Earbuds or a headset connected during the call
//! take over both sides, as on Android, until they are gone or the person picks something else. That is for this
//! call only and never saved.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// A Bluetooth headset drops out for a moment when it changes between music and calls. Gone for longer than
/// this, it counts as newly connected when it returns.
const GRACE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: String,
    /// What the system's sound settings call it.
    pub name: String,
    /// False when nothing is plugged into it (an empty jack or HDMI port).
    pub plugged: bool,
    /// The same for the microphone and the speakers of one headset, whatever mode it is in.
    pub family: String,
    /// Worn on the head, or connected through Bluetooth.
    pub headset: bool,
    /// The telephone side of a Bluetooth headset that Windows lists apart from its music side.
    pub hands_free: bool,
}

#[derive(Default)]
struct Choice {
    wanted: Option<String>,
    /// The person picked something since the headset arrived, so this side doesn't follow it.
    own: bool,
}

impl Choice {
    /// The device to use; None is the system's default.
    fn device<'a>(&self, headset: Option<&str>, devices: &'a [Device]) -> Option<&'a Device> {
        let worn = headset.filter(|_| !self.own).and_then(|f| {
            let mut of = devices.iter().filter(|d| d.headset && d.plugged && d.family == f);
            let first = of.next()?;
            Some(if first.hands_free { of.find(|d| !d.hands_free).unwrap_or(first) } else { first })
        });
        worn.or_else(|| self.wanted.as_ref().and_then(|id| devices.iter().find(|d| d.id == *id)))
    }
}

pub struct Router {
    mic: Choice,
    speaker: Choice,
    /// Every headset seen, and since when it is missing.
    seen: HashMap<String, Option<Instant>>,
    started: bool,
    headset: Option<String>,
}

impl Router {
    pub fn new(mic: Option<String>, speaker: Option<String>) -> Router {
        let choice = |wanted| Choice { wanted, own: false };
        Router { mic: choice(mic), speaker: choice(speaker), seen: HashMap::new(), started: false, headset: None }
    }

    pub fn pick_mic(&mut self, id: Option<String>) {
        self.mic = Choice { wanted: id, own: true };
    }

    pub fn pick_speaker(&mut self, id: Option<String>) {
        self.speaker = Choice { wanted: id, own: true };
    }

    /// Takes in what is connected now. True when a headset was just connected; those that were there when the
    /// call began don't count.
    pub fn look(&mut self, mics: &[Device], speakers: &[Device], now: Instant) -> bool {
        let here = || mics.iter().chain(speakers).filter(|d| d.headset && d.plugged);
        for (family, missing) in self.seen.iter_mut() {
            if here().any(|d| d.family == *family) {
                if missing.is_some_and(|t| now.duration_since(t) < GRACE) {
                    *missing = None;
                }
            } else if missing.is_none() {
                *missing = Some(now);
            }
        }
        // Still marked as missing although it is here: it was gone for long.
        let arrived = here().find(|d| !matches!(self.seen.get(&d.family), Some(None))).map(|d| d.family.clone());
        for d in here() {
            self.seen.insert(d.family.clone(), None);
        }
        let first = !std::mem::replace(&mut self.started, true);
        match arrived.filter(|_| !first) {
            Some(f) => {
                self.headset = Some(f);
                self.mic.own = false;
                self.speaker.own = false;
                true
            }
            None => false,
        }
    }

    pub fn mic<'a>(&self, mics: &'a [Device]) -> Option<&'a Device> {
        self.mic.device(self.headset.as_deref(), mics)
    }

    pub fn speaker<'a>(&self, speakers: &'a [Device]) -> Option<&'a Device> {
        self.speaker.device(self.headset.as_deref(), speakers)
    }

    /// Whether the microphone should be the headset's, which so far only offers its speakers.
    #[cfg(any(target_os = "linux", test))]
    pub fn mic_missing(&self, mics: &[Device]) -> bool {
        !self.mic.own && self.headset.as_ref().is_some_and(|f| matches!(self.seen.get(f), Some(None)) && !mics.iter().any(|d| d.headset && d.family == *f))
    }
}

/// Older Windows shows a Bluetooth headset's speakers twice, and the music one is silent for as long as the headset's
/// microphone is open. The one to play on while `mic` is open.
#[cfg(any(windows, test))]
pub fn beside_mic<'a>(speaker: &'a Device, speakers: &'a [Device], mic: Option<&Device>) -> &'a Device {
    if speaker.hands_free || !mic.is_some_and(|m| m.headset && m.family == speaker.family) {
        return speaker;
    }
    speakers.iter().find(|d| d.hands_free && d.family == speaker.family).unwrap_or(speaker)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, family: &str, headset: bool, hands_free: bool) -> Device {
        Device { id: id.into(), name: id.into(), plugged: true, family: family.into(), headset, hands_free }
    }
    fn built_in(id: &str) -> Device {
        dev(id, id, false, false)
    }
    fn id(d: Option<&Device>) -> Option<&str> {
        d.map(|d| d.id.as_str())
    }

    #[test]
    fn earbuds_connected_mid_call_take_over_and_give_back() {
        let t = Instant::now();
        let (mics, spks) = (vec![built_in("array")], vec![built_in("realtek")]);
        let mut r = Router::new(None, Some("realtek".into()));
        assert!(!r.look(&mics, &spks, t));
        assert_eq!((id(r.mic(&mics)), id(r.speaker(&spks))), (None, Some("realtek")));

        // the speakers come first, the microphone a moment later
        let spks2 = vec![built_in("realtek"), dev("buds", "b", true, false)];
        assert!(r.look(&mics, &spks2, t));
        assert_eq!((id(r.mic(&mics)), id(r.speaker(&spks2))), (None, Some("buds")));
        assert!(r.mic_missing(&mics));
        let mics2 = vec![built_in("array"), dev("buds mic", "b", true, true)];
        assert!(!r.look(&mics2, &spks2, t));
        assert_eq!(id(r.mic(&mics2)), Some("buds mic"));
        assert!(!r.mic_missing(&mics2));

        r.look(&mics, &spks, t);
        assert_eq!((id(r.mic(&mics)), id(r.speaker(&spks))), (None, Some("realtek")));
        assert!(!r.mic_missing(&mics));
        // and again after a while
        assert!(r.look(&mics2, &spks2, t + Duration::from_secs(60)));
        assert_eq!(id(r.speaker(&spks2)), Some("buds"));
    }

    #[test]
    fn a_choice_made_during_the_call_stays_while_the_headset_changes_mode() {
        let t = Instant::now();
        let mut r = Router::new(None, None);
        let laptop = vec![built_in("realtek")];
        r.look(&[], &laptop, t);
        let music = vec![built_in("realtek"), dev("buds.a2dp", "b", true, false)];
        assert!(r.look(&[], &music, t));
        r.pick_speaker(Some("realtek".into()));
        assert_eq!(id(r.speaker(&music)), Some("realtek"));
        r.look(&[], &laptop, t + Duration::from_secs(1));
        let phone = vec![built_in("realtek"), dev("buds.hfp", "b", true, false)];
        assert!(!r.look(&[], &phone, t + Duration::from_secs(3)));
        assert_eq!(id(r.speaker(&phone)), Some("realtek"));
        // the microphone was not touched, so it still follows
        let mics = vec![dev("buds mic", "b", true, true)];
        r.look(&mics, &phone, t + Duration::from_secs(4));
        assert_eq!(id(r.mic(&mics)), Some("buds mic"));
    }

    #[test]
    fn what_was_there_from_the_start_or_is_no_headset_changes_nothing() {
        let t = Instant::now();
        let mut r = Router::new(None, None);
        let buds = dev("buds", "b", true, false);
        assert!(!r.look(&[], std::slice::from_ref(&buds), t));
        // its microphone appears once the call opens one
        let mics = vec![dev("buds mic", "b", true, true)];
        assert!(!r.look(&mics, std::slice::from_ref(&buds), t));
        assert_eq!(id(r.mic(&mics)), None);
        let spks = vec![buds, built_in("HDMI screen")];
        assert!(!r.look(&mics, &spks, t));
        assert_eq!(id(r.speaker(&spks)), None);
    }

    #[test]
    fn a_saved_device_is_used_whenever_it_is_there() {
        let r = Router::new(None, Some("dock".into()));
        assert_eq!(id(r.speaker(&[built_in("realtek")])), None);
        assert_eq!(id(r.speaker(&[built_in("realtek"), built_in("dock")])), Some("dock"));
    }

    #[test]
    fn the_telephone_side_is_used_only_while_the_headset_microphone_is_open() {
        let spks = vec![dev("Headset (Buds)", "b", true, true), dev("Headphones (Buds)", "b", true, false), built_in("realtek")];
        let mic = dev("Headset mic (Buds)", "b", true, true);
        let mut r = Router::new(None, None);
        r.look(&[], &spks[2..], Instant::now());
        r.look(&[], &spks, Instant::now());
        let music = r.speaker(&spks).unwrap();
        assert_eq!(music.id, "Headphones (Buds)");
        assert_eq!(beside_mic(music, &spks, Some(&mic)).id, "Headset (Buds)");
        assert_eq!(beside_mic(music, &spks, None).id, "Headphones (Buds)");
        assert_eq!(beside_mic(music, &spks, Some(&built_in("array"))).id, "Headphones (Buds)");
        assert_eq!(beside_mic(&spks[2], &spks, Some(&mic)).id, "realtek");
        // newer Windows lists it once
        assert_eq!(beside_mic(music, &spks[1..], Some(&mic)).id, "Headphones (Buds)");
    }
}
