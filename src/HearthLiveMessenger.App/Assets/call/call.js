/* Hearth call surface: LiveKit media only. The window chrome, buttons and
   layouts around this page are native (the client's visual language); this
   page owns the camera, microphone, remote tracks and the tile/focus layout.

   The page is host-agnostic. It talks to its host through whichever bridge is
   present (WebView2's chrome.webview, an Android JavascriptInterface named
   HearthHost, or window.parent) and is driven through window.hearth.

   Host -> page:  hearth.preview(), hearth.join(url, token, {mic, cam}?),
                  hearth.setMic(on), hearth.setCamera(on), hearth.setMuted(id, on),
                  hearth.setLayout(mode, focusId), hearth.resumeAudio(), hearth.leave()
   Page -> host:  ready, preview, joined {identity, rejoined}, left {reason},
                  error {message, fatal}, participants {list, layout, focus},
                  local {mic, cam, micLive}  (report this to the server as call.state),
                  connection {state: reconnecting|reconnected|connected},
                  rejoin {reason}  (fetch a fresh token and call hearth.join again),
                  replaced  (this identity joined somewhere else; the page stops),
                  audioBlocked {blocked}

   Reliability rules, each one learnt from a real failure in LiveKit-based apps
   (see docs/CALL-RELIABILITY.md next to the client sources):
   - Tiles and audio are rebuilt from the room's current state on every event,
     never patched from one event, so a stale ParticipantDisconnected of a
     previous session with the same identity cannot remove the new one.
   - Remote audio is attached per track (track.attach), not per person, and
     every audio publication is kept subscribed.
   - The microphone is published before, and independently of, the camera: a
     missing or busy camera never leaves someone unheard. The join is reported
     as soon as the microphone is out; the camera follows on its own, so a
     camera that hangs while opening cannot hold up joining the call.
   - The camera of the preview is handed over to the call as the same
     LiveKit track, never stopped and opened again. Phones (Android Camera2)
     let one client hold the camera, and a preview that is still opening when
     Join is pressed used to collide with the call's own camera. A preview
     still starting is waited for, briefly, before the handover.
   - A microphone that LiveKit calls enabled but whose device track is dead
     (ended, or muted by the OS) is republished automatically: the
     "mute and unmute to be heard" dance, done for the person.
   - A remote voice that stops arriving while that person is speaking gets
     its subscription renewed (the receive-stall repair from Ember).
   - A connection LiveKit could not resume is joined again, first with the
     same token, then with a fresh one from the host; the call only ends when
     the person leaves or the server ends it. */

(function () {
  'use strict';
  var LK = window.LivekitClient;
  var stage = document.getElementById('stage');

  var tiles = new Map();          // identity -> { el, video, label, identity, name, videoTrack }
  var audioEls = new Map();       // RemoteAudioTrack -> HTMLMediaElement
  var mutedForMe = new Set();     // identities silenced for this person only
  var room = null;
  var generation = 0;             // bumps on every join/leave; stale async work checks it
  var leaving = false;
  var lastUrl = null, lastToken = null;
  var want = { mic: true, cam: true };
  var previewTrack = null;         // LiveKit LocalVideoTrack shown before joining; published as the call's camera
  var previewPending = null;       // Promise while the preview camera is still opening
  var previewWanted = false;
  var layout = 'tile', focusId = null;
  var timers = [];
  var rejoinTimer = null, rejoinAttempts = 0, hostRejoinFallback = null;
  var micRepair = { bad: 0, last: 0 };
  var stalls = new Map();         // trackSid -> { bytes, since, attempts, repaired }
  var lastSpeech = new Map();     // identity -> ms
  var repairing = new Set();

  // ------------------------------------------------------------------ bridge

  function post(message) {
    var text = JSON.stringify(message);
    try {
      if (window.chrome && window.chrome.webview) { window.chrome.webview.postMessage(text); return; }
    } catch (e) { }
    try {
      if (window.HearthHost && window.HearthHost.postMessage) { window.HearthHost.postMessage(text); return; }
    } catch (e) { }
    try { if (window.parent && window.parent !== window) window.parent.postMessage(text, '*'); } catch (e) { }
  }

  function log(msg) { try { console.log('[hearth-call] ' + msg); } catch (e) { } }
  function now() { return Date.now(); }
  function current(r) { return r && r === room && !leaving; }

  // ------------------------------------------------------------------ tiles

  function makeTile(identity, name, isLocal) {
    var el = document.createElement('div');
    el.className = 'tile';
    el.dataset.identity = identity;
    var video = document.createElement('video');
    video.autoplay = true;
    video.playsInline = true;
    video.muted = true;               // tiles never carry sound; audio has its own elements
    el.appendChild(video);
    var label = document.createElement('div');
    label.className = 'label';
    label.textContent = name || identity;
    el.appendChild(label);
    stage.appendChild(el);
    var tile = { el: el, video: video, label: label, identity: identity, name: name, isLocal: isLocal, videoTrack: null };
    tiles.set(identity, tile);
    return tile;
  }

  function dropTile(identity) {
    var tile = tiles.get(identity);
    if (!tile) return;
    if (tile.videoTrack) { try { tile.videoTrack.detach(tile.video); } catch (e) { } }
    tile.video.srcObject = null;
    tile.el.remove();
    tiles.delete(identity);
  }

  function cameraTrackOf(p) {
    var pub = p.getTrackPublication(LK.Track.Source.Camera);
    if (!pub || pub.isMuted || !pub.track) return null;
    return pub.track;
  }

  /** Rebuild every tile from what the room holds now. */
  function syncTiles() {
    if (!room) return;
    var r = room;
    var people = [{ p: r.localParticipant, local: true }];
    r.remoteParticipants.forEach(function (p) { people.push({ p: p, local: false }); });

    var seen = new Set();
    people.forEach(function (item) {
      var p = item.p;
      var id = p.identity;
      seen.add(id);
      var name = item.local ? (p.name || 'You') : (p.name || id);
      var tile = tiles.get(id) || makeTile(id, name, item.local);
      tile.name = name;
      tile.label.textContent = name;
      var track = cameraTrackOf(p);
      if (track !== tile.videoTrack) {
        if (tile.videoTrack) { try { tile.videoTrack.detach(tile.video); } catch (e) { } }
        tile.videoTrack = track;
        if (track) { try { track.attach(tile.video); } catch (e) { } }
        else tile.video.srcObject = null;
      }
      tile.el.classList.toggle('speaking', !!p.isSpeaking);
      tile.el.classList.toggle('novideo', !track);
    });
    Array.from(tiles.keys()).forEach(function (id) {
      if (id !== 'preview' && !seen.has(id)) dropTile(id);
    });
    applyLayout();
  }

  function applyLayout() {
    stage.className = layout;
    tiles.forEach(function (tile, id) {
      tile.el.classList.toggle('focused', layout === 'focus' && id === focusId);
    });
    report();
  }

  function report() {
    var list = [];
    tiles.forEach(function (tile, id) {
      var p = null;
      if (room) p = id === room.localParticipant.identity ? room.localParticipant : room.remoteParticipants.get(id);
      list.push({
        id: id,
        name: tile.name || id,
        hasVideo: !!tile.videoTrack || (id === 'preview' && !!previewTrack),
        micOn: p ? !!p.isMicrophoneEnabled : false,
        muted: mutedForMe.has(id),
        speaking: tile.el.classList.contains('speaking'),
        local: !!tile.isLocal,
      });
    });
    post({ type: 'participants', list: list, layout: layout, focus: focusId });
  }

  // ------------------------------------------------------------------ remote audio

  /** Every remote voice attached once, every audio publication subscribed. */
  function reconcileAudio() {
    if (!room) return;
    var live = new Set();
    room.remoteParticipants.forEach(function (p) {
      p.audioTrackPublications.forEach(function (pub) {
        if (!pub.isSubscribed && !repairing.has(pub.trackSid)) { try { pub.setSubscribed(true); } catch (e) { } }
        var track = pub.track;
        if (!track || track.kind !== LK.Track.Kind.Audio) return;
        live.add(track);
        if (!audioEls.has(track)) {
          var el = track.attach();
          el.style.display = 'none';
          document.body.appendChild(el);
          audioEls.set(track, el);
        }
      });
      try { p.setVolume(mutedForMe.has(p.identity) ? 0 : 1); } catch (e) { }
    });
    audioEls.forEach(function (el, track) {
      if (live.has(track)) return;
      try { track.detach(el); } catch (e) { }
      el.remove();
      audioEls.delete(track);
    });
  }

  function dropAllAudio() {
    audioEls.forEach(function (el, track) { try { track.detach(el); } catch (e) { } el.remove(); });
    audioEls.clear();
  }

  function resumeAudio() {
    if (!room) return Promise.resolve();
    var r = room;
    return r.startAudio().then(function () {
      post({ type: 'audioBlocked', blocked: !r.canPlaybackAudio });
    }, function () { post({ type: 'audioBlocked', blocked: true }); });
  }

  /** Silence is normal. Repair only a voice that stops arriving while its owner speaks. */
  function stalled(key, bytes, speaking, t) {
    var s = stalls.get(key);
    if (!s) { s = { bytes: bytes, since: t, attempts: 0, repaired: 0 }; stalls.set(key, s); }
    if (!speaking || bytes !== s.bytes) { s.bytes = bytes; s.since = t; return false; }
    if (t - s.since < 6000 || s.attempts >= 2 || (s.attempts > 0 && t - s.repaired < 30000)) return false;
    s.attempts++; s.repaired = t; s.since = t;
    return true;
  }

  var sampling = false;
  function checkReceive(r) {
    if (sampling || !current(r)) return;
    sampling = true;
    var jobs = [];
    r.remoteParticipants.forEach(function (p) {
      var pub = p.getTrackPublication(LK.Track.Source.Microphone);
      var track = pub && pub.audioTrack;
      if (!pub || !track || !track.getReceiverStats) return;
      jobs.push(track.getReceiverStats().then(function (stats) {
        if (!current(r) || !stats || stats.bytesReceived === undefined) return;
        var t = now();
        var recent = p.isSpeaking || (lastSpeech.get(p.identity) || 0) > t - 1500;
        var eligible = recent && !pub.isMuted && !mutedForMe.has(p.identity);
        if (!stalled(pub.trackSid, stats.bytesReceived, eligible, t)) return;
        log('repairing stalled voice of ' + p.identity);
        repairing.add(pub.trackSid);
        pub.setSubscribed(false);
        return new Promise(function (res) { setTimeout(res, 250); }).then(function () {
          if (current(r) && p.getTrackPublication(LK.Track.Source.Microphone) === pub) pub.setSubscribed(true);
        }).finally(function () { repairing.delete(pub.trackSid); });
      }).catch(function () { }));
    });
    Promise.all(jobs).finally(function () { sampling = false; });
  }

  // ------------------------------------------------------------------ local media

  function micPublication(r) { return r.localParticipant.getTrackPublication(LK.Track.Source.Microphone); }

  function micLive(r) {
    var pub = micPublication(r);
    var media = pub && pub.track && pub.track.mediaStreamTrack;
    return !!pub && !pub.isMuted && !!media && media.readyState === 'live' && !media.muted && media.enabled !== false;
  }

  function camOn(r) {
    var pub = r.localParticipant.getTrackPublication(LK.Track.Source.Camera);
    return !!pub && !pub.isMuted && !!pub.track;
  }

  function postLocal() {
    // Between rooms (connecting, rejoining) say what the person asked for, so the host's buttons don't go stale.
    if (!room) { post({ type: 'local', mic: want.mic, cam: want.cam, micLive: false, wantMic: want.mic, wantCam: want.cam }); return; }
    post({ type: 'local', mic: room.localParticipant.isMicrophoneEnabled, cam: camOn(room), micLive: micLive(room), wantMic: want.mic, wantCam: want.cam });
  }

  /** Turn the mic on, trying the chosen device, then the default one. */
  function enableMic(r) {
    return r.localParticipant.setMicrophoneEnabled(true).catch(function (e) {
      log('mic failed (' + e.message + '), retrying on the default device');
      return new Promise(function (res) { setTimeout(res, 400); }).then(function () {
        if (!current(r)) return;
        return r.localParticipant.setMicrophoneEnabled(true, { deviceId: 'default' });
      });
    });
  }

  /**
   * The microphone can be "enabled" in LiveKit's state while the device track is
   * dead: another app took it, a headset was unplugged, the OS interrupted it,
   * or a full reconnect republished a stopped track. Republishing is exactly what
   * a manual mute/unmute does, so do it here instead of asking the person to.
   */
  var reasserting = false;
  function reassertMic(r, why) {
    if (!current(r) || !want.mic || reasserting) return Promise.resolve();
    if (micLive(r)) { micRepair.bad = 0; return Promise.resolve(); }
    reasserting = true;
    log('microphone not live (' + why + '): republishing');
    micRepair.last = now();
    return r.localParticipant.setMicrophoneEnabled(false).catch(function () { })
      .then(function () { return current(r) ? enableMic(r) : null; })
      .catch(function (e) { post({ type: 'error', message: 'Microphone unavailable: ' + e.message, fatal: false }); })
      .finally(function () { reasserting = false; postLocal(); report(); });
  }

  /** Every few seconds: is my microphone really live? Two bad looks in a row, then repair, at most every 8 s. */
  function micWatch(r) {
    if (!current(r) || !want.mic || r.state !== LK.ConnectionState.Connected) return;
    if (micLive(r)) { micRepair.bad = 0; return; }
    micRepair.bad++;
    if (micRepair.bad >= 2 && now() - micRepair.last > 8000) reassertMic(r, 'watchdog');
  }

  function delay(ms) { return new Promise(function (res) { setTimeout(res, ms); }); }

  /** A promise that gives up after ms (a camera that never finishes opening). The original keeps running. */
  function within(p, ms, what) {
    return Promise.race([p, delay(ms).then(function () { throw new Error(what + ' did not start in time'); })]);
  }

  function cameraFailed(e) {
    want.cam = false;
    post({ type: 'error', message: 'Camera unavailable: ' + (e && e.message || e), fatal: false });
  }

  /** Turns the camera on in the room. Phones release a camera some time after another user of it stops,
   *  so a busy camera is tried again with growing pauses. Each try is bounded: a hung open is not waited on forever. */
  function enableCamera(r) {
    var waits = [0, 700, 1500, 3000];
    var i = 0;
    var attempt = function (lastError) {
      if (!current(r) || !want.cam) return Promise.resolve();
      if (i >= waits.length) { cameraFailed(lastError); return Promise.resolve(); }
      var wait = waits[i++];
      return delay(wait).then(function () {
        if (!current(r) || !want.cam) return;
        var p = r.localParticipant.setCameraEnabled(true);
        // If this try is given up on but finishes later, honour what the person wants by then.
        p.then(function () { if (current(r) && !want.cam) r.localParticipant.setCameraEnabled(false).catch(function () {}); }, function () {});
        return within(p, 10000, 'The camera').then(function () {}, function (e) {
          log('camera try ' + i + ' failed: ' + (e && e.message));
          return attempt(e);
        });
      });
    };
    return attempt(null);
  }

  /** The call's camera after joining: the preview's own track when there is one, else a fresh one. Never blocks the join. */
  function startCallCamera(r) {
    var pending = previewPending ? within(previewPending, 6000, 'The preview camera').catch(function () {}) : Promise.resolve();
    return pending.then(function () {
      if (!current(r)) return;
      if (!want.cam) { stopPreview(); return; }
      var t = takePreviewTrack();
      if (t && t.mediaStreamTrack && t.mediaStreamTrack.readyState === 'live') {
        return within(r.localParticipant.publishTrack(t, { source: LK.Track.Source.Camera, name: 'camera' }), 10000, 'The camera')
          .catch(function (e) {
            log('handing the preview camera over failed: ' + (e && e.message));
            try { if (!r.localParticipant.getTrackPublication(LK.Track.Source.Camera)) t.stop(); } catch (_) {}
            return enableCamera(r);
          });
      }
      if (t) t.stop();
      return enableCamera(r);
    }).then(function () {
      if (!current(r)) return;
      syncTiles(); postLocal(); report();
    });
  }

  // ------------------------------------------------------------------ preview

  function preview() {
    previewWanted = true;
    if (previewTrack) return Promise.resolve();
    if (previewPending) return previewPending;
    var p = LK.createLocalVideoTrack({ resolution: LK.VideoPresets.h720.resolution }).then(function (track) {
      if (previewPending === p) previewPending = null;
      if (!previewWanted || room) {
        // Stopped, or the call started while the camera was opening: the call takes it if it wants it.
        if (previewWanted && room) { previewTrack = track; return; }
        track.stop();
        return;
      }
      previewTrack = track;
      var tile = makeTile('preview', 'You', true);
      tile.video.srcObject = new MediaStream([track.mediaStreamTrack]);
      applyLayout();
      post({ type: 'preview', ok: true });
    }, function (e) {
      if (previewPending === p) previewPending = null;
      if (!previewWanted) return;
      post({ type: 'preview', ok: false });
      post({ type: 'error', message: 'Camera unavailable: ' + e.message, fatal: false });
    });
    previewPending = p;
    return p;
  }

  /** Takes the preview's track for the call: the preview tile goes, the camera stays open. */
  function takePreviewTrack() {
    var t = previewTrack;
    previewTrack = null;
    previewWanted = false;
    dropTile('preview');
    return t;
  }

  function stopPreview() {
    previewWanted = false;
    if (previewTrack) { previewTrack.stop(); previewTrack = null; }
    dropTile('preview');
  }

  // ------------------------------------------------------------------ joining

  function clearTimers() {
    timers.forEach(function (t) { clearInterval(t); });
    timers = [];
  }

  function teardownRoom() {
    clearTimers();
    var r = room;
    room = null;
    dropAllAudio();
    Array.from(tiles.keys()).forEach(function (id) { if (id !== 'preview') dropTile(id); });
    stalls.clear(); lastSpeech.clear(); repairing.clear();
    micRepair = { bad: 0, last: 0 };
    if (r) {
      r.removeAllListeners();
      return r.disconnect().catch(function () { });
    }
    return Promise.resolve();
  }

  function wire(r) {
    var E = LK.RoomEvent;
    var refresh = function () { if (current(r)) { syncTiles(); reconcileAudio(); } };
    [E.ParticipantConnected, E.ParticipantDisconnected, E.TrackSubscribed, E.TrackUnsubscribed,
     E.TrackPublished, E.TrackUnpublished, E.TrackMuted, E.TrackUnmuted, E.LocalTrackPublished,
     E.LocalTrackUnpublished, E.ParticipantNameChanged, E.TrackSubscriptionFailed].forEach(function (ev) {
      if (ev) r.on(ev, refresh);
    });

    r.on(E.TrackSubscriptionFailed, function (sid, p) {
      // Try the subscription again shortly; a voice that never subscribes is a silent person.
      setTimeout(function () { if (current(r)) reconcileAudio(); }, 1000);
    });

    r.on(E.ActiveSpeakersChanged, function (speakers) {
      if (!current(r)) return;
      var t = now();
      speakers.forEach(function (s) { lastSpeech.set(s.identity, t); });
      tiles.forEach(function (tile, id) {
        tile.el.classList.toggle('speaking', speakers.some(function (s) { return s.identity === id; }));
      });
      report();
    });

    r.on(E.LocalTrackPublished, function () { postLocal(); });
    r.on(E.LocalTrackUnpublished, function (pub) {
      postLocal();
      // Something unpublished our voice while we still want it heard.
      if (pub && pub.source === LK.Track.Source.Microphone && want.mic && current(r))
        setTimeout(function () { reassertMic(r, 'unpublished'); }, 500);
    });
    r.on(E.TrackMuted, function (pub, p) {
      if (p === r.localParticipant) {
        postLocal();
        // LiveKit mutes a local track whose device ended; we still want it on.
        if (pub.source === LK.Track.Source.Microphone && want.mic) setTimeout(function () { reassertMic(r, 'muted by the engine'); }, 800);
      }
    });
    r.on(E.TrackUnmuted, function (pub, p) { if (p === r.localParticipant) postLocal(); });

    r.on(E.MediaDevicesChanged, function () {
      // A headset came or went: give the engine a moment to switch, then check the voice is live.
      setTimeout(function () { reassertMic(r, 'devices changed'); }, 1500);
    });

    r.on(E.AudioPlaybackStatusChanged, function () {
      if (!current(r)) return;
      if (!r.canPlaybackAudio) resumeAudio(); else post({ type: 'audioBlocked', blocked: false });
    });

    r.on(E.SignalReconnecting, function () { if (current(r)) post({ type: 'connection', state: 'reconnecting' }); });
    r.on(E.Reconnecting, function () { if (current(r)) post({ type: 'connection', state: 'reconnecting' }); });
    r.on(E.Reconnected, function () {
      if (!current(r)) return;
      stalls.clear();
      post({ type: 'connection', state: 'reconnected' });
      // A resumed session keeps the published track, but the device behind it may be gone.
      reassertMic(r, 'reconnected');
      refresh();
      postLocal();
      // Video asked for while the connection was down: start it now that the room is back.
      if (want.cam && !camOn(r)) startCallCamera(r);
    });

    r.on(E.Disconnected, function (reason) {
      if (r !== room || leaving) return;
      var R = LK.DisconnectReason || {};
      log('disconnected, reason ' + reason);
      if (reason === R.DUPLICATE_IDENTITY) {
        // The same person on the same device joined again elsewhere (another window, a restart): that one wins.
        teardownRoom();
        post({ type: 'replaced' });
        return;
      }
      if (reason === R.ROOM_DELETED || reason === R.PARTICIPANT_REMOVED || reason === R.CLIENT_INITIATED) {
        teardownRoom();
        post({ type: 'left', reason: 'ended' });
        return;
      }
      // Anything else (network gone for too long, server restart, signal closed): join again.
      scheduleRejoin(r, String(reason));
    });
  }

  function scheduleRejoin(r, why) {
    post({ type: 'connection', state: 'reconnecting' });
    var gen = generation;
    teardownRoom();
    rejoinAttempts++;
    var delay = Math.min(8000, 500 * Math.pow(2, Math.min(rejoinAttempts - 1, 4)));
    clearTimeout(rejoinTimer);
    rejoinTimer = setTimeout(function () {
      if (gen !== generation || leaving) return;
      // First with the token we have (still valid for hours); the host is asked for a fresh one if that fails.
      connect(lastUrl, lastToken, gen, true).catch(function (e) {
        if (gen !== generation || leaving) return;
        log('rejoin with the old token failed: ' + e.message);
        post({ type: 'rejoin', reason: why });
        // A host that does not answer rejoin within 20 s: treat the call as over for this page.
        clearTimeout(hostRejoinFallback);
        hostRejoinFallback = setTimeout(function () {
          if (gen === generation && !room && !leaving) post({ type: 'left', reason: 'connection lost' });
        }, 20000);
      });
    }, delay);
  }

  function connect(url, token, gen, rejoined) {
    var r = new LK.Room({
      adaptiveStream: true,
      dynacast: true,
      disconnectOnPageLeave: true,
      audioCaptureDefaults: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
    });
    room = r;
    wire(r);
    return r.connect(url, token).then(function () {
      if (gen !== generation || room !== r) { r.disconnect(); throw new Error('superseded'); }
      rejoinAttempts = 0;
      clearTimeout(hostRejoinFallback);
      // Audio first: a voice call must never wait on, or fail with, the camera.
      resumeAudio();
      var steps = [];
      if (want.mic) steps.push(enableMic(r).catch(function (e) {
        post({ type: 'error', message: 'Microphone unavailable: ' + e.message, fatal: false });
      }));
      return Promise.all(steps).then(function () {
        if (!current(r)) return;
        syncTiles();
        reconcileAudio();
        postLocal();
        timers.push(setInterval(function () { micWatch(r); }, 4000));
        timers.push(setInterval(function () { checkReceive(r); }, 3000));
        // Late checks, as Ember does: some voices only show up as unsubscribed a few seconds in.
        [2000, 4000, 8000].forEach(function (ms) { setTimeout(function () { if (current(r)) { reconcileAudio(); reassertMic(r, 'settle'); } }, ms); });
        post({ type: 'joined', identity: r.localParticipant.identity, rejoined: !!rejoined });
        post({ type: 'connection', state: 'connected' });
        report();
        // The camera on its own, after the join is out (see startCallCamera).
        if (want.cam || previewTrack || previewPending) startCallCamera(r);
      });
    }, function (e) {
      if (room === r) { room = null; r.removeAllListeners(); }
      throw e;
    });
  }

  function join(url, token, opts) {
    if (opts && typeof opts === 'object') {
      if (typeof opts.mic === 'boolean') want.mic = opts.mic;
      if (typeof opts.cam === 'boolean') want.cam = opts.cam;
    }
    // The preview is kept: its camera becomes the call's camera after connecting (startCallCamera).
    if (!want.cam) stopPreview();
    leaving = false;
    clearTimeout(rejoinTimer);
    clearTimeout(hostRejoinFallback);
    var gen = ++generation;
    var rejoined = !!lastToken;
    lastUrl = url; lastToken = token;
    return teardownRoom().then(function () {
      if (gen !== generation) return;
      // Three tries for a first connect: a busy network or a server that is restarting.
      var attempt = 0;
      var tryOnce = function () {
        attempt++;
        return connect(url, token, gen, rejoined).catch(function (e) {
          if (gen !== generation || leaving || e.message === 'superseded') return;
          var status = e && (e.status || (e.reason !== undefined ? e.reason : 0));
          if (attempt >= 3 || status === 401 || status === 403) throw e;
          return new Promise(function (res) { setTimeout(res, 800 * attempt); }).then(tryOnce);
        });
      };
      return tryOnce();
    }).catch(function (e) {
      if (gen !== generation) return;
      post({ type: 'error', message: 'Could not join: ' + e.message, fatal: true });
      post({ type: 'rejoin', reason: 'join failed' });
    });
  }

  // ------------------------------------------------------------------ host controls

  function setMic(on) {
    want.mic = !!on;
    if (!room) { postLocal(); return Promise.resolve(); }
    var r = room;
    var p = on ? enableMic(r) : r.localParticipant.setMicrophoneEnabled(false);
    return p.catch(function (e) {
      post({ type: 'error', message: 'Microphone unavailable: ' + e.message, fatal: false });
    }).then(function () { postLocal(); report(); });
  }

  function setCamera(on) {
    want.cam = !!on;
    if (!room) { postLocal(); return Promise.resolve(); }
    var r = room;
    // Still connecting: publishing now fails with "room disconnected before publication" and the camera is shut
    // again. The connect step starts the camera itself once the room is up (startCallCamera), so just remember it.
    if (on && LK.ConnectionState && r.state !== LK.ConnectionState.Connected) { log('camera wanted while ' + r.state + '; starting it once connected'); postLocal(); return Promise.resolve(); }
    var p = on ? enableCamera(r) : r.localParticipant.setCameraEnabled(false);
    return Promise.resolve(p).catch(function (e) {
      post({ type: 'error', message: 'Camera unavailable: ' + e.message, fatal: false });
    }).then(function () { syncTiles(); postLocal(); });
  }

  function setScreen(on) {
    if (!room) return Promise.resolve();
    return Promise.resolve(room.localParticipant.setScreenShareEnabled(!!on)).catch(function (e) {
      post({ type: 'error', message: 'Screen share unavailable: ' + e.message, fatal: false });
    }).then(function () { syncTiles(); });
  }

  function devices() {
    var md = navigator.mediaDevices;
    if (!md || !md.enumerateDevices) { post({ type: 'devices', list: [] }); return; }
    md.enumerateDevices().then(function (all) {
      post({ type: 'devices', list: all.map(function (d) { return { kind: d.kind, id: d.deviceId, label: d.label }; }) });
    }, function () { post({ type: 'devices', list: [] }); });
  }

  function useDevice(kind, id) {
    if (!room) return Promise.resolve();
    return Promise.resolve(room.switchActiveDevice(kind, id)).catch(function (e) {
      post({ type: 'error', message: 'Could not switch device: ' + e.message, fatal: false });
    });
  }

  function setMuted(identity, on) {
    if (on) mutedForMe.add(identity); else mutedForMe.delete(identity);
    reconcileAudio();
    report();
  }

  function setLayout(mode, focus) {
    layout = mode === 'focus' ? 'focus' : 'tile';
    focusId = focus || null;
    applyLayout();
  }

  function leave() {
    leaving = true;
    generation++;
    clearTimeout(rejoinTimer);
    clearTimeout(hostRejoinFallback);
    stopPreview();
    mutedForMe.clear();
    lastToken = null;
    return teardownRoom().then(function () {
      Array.from(tiles.keys()).forEach(dropTile);
      post({ type: 'left', reason: 'left' });
    });
  }

  // Autoplay can be refused until the person interacts; any interaction lets sound through.
  ['pointerdown', 'keydown'].forEach(function (ev) { document.addEventListener(ev, function () { resumeAudio(); }); });
  document.addEventListener('visibilitychange', function () {
    if (document.visibilityState === 'visible' && room) { resumeAudio(); reassertMic(room, 'visible again'); reconcileAudio(); }
  });
  window.addEventListener('online', function () { if (room) reassertMic(room, 'network back'); });

  window.hearth = {
    preview: preview,
    join: join,
    setCamera: setCamera,
    setMic: setMic,
    setMuted: setMuted,
    setScreen: setScreen,
    devices: devices,
    useDevice: useDevice,
    setLayout: setLayout,
    resumeAudio: resumeAudio,
    leave: leave,
    /** For diagnostics and tests: the live LiveKit room, if any. */
    room: function () { return room; },
    version: 2,
  };

  post({ type: 'ready', version: 2 });
})();
