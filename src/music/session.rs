//! Media sessions from Windows' media controls (GSMTC): every app that shows
//! up in the Windows volume flyout — browser tabs, Spotify, media players.
//!
//! All WinRT work happens on threadpool/MTA threads; the UI thread only gets
//! `AppEvent::Media` snapshots and calls `act` for buttons (non-blocking).

use std::sync::{Arc, Mutex, Weak};

use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::SystemInformation::{GetSystemTimeAsFileTime, GetTickCount64};
use windows::core::Result;

use super::timeline::{SessionState, art_retry_due, pick_session};
use super::{MediaSnapshot, MusicAction};
use crate::events::{AppEvent, EventSender};
use crate::log;

/// Largest thumbnail we read (bytes); art is small, this guards odd sources.
const MAX_ART_BYTES: u32 = 4 * 1024 * 1024;
const TICKS_PER_MS: i64 = 10_000;

struct Tracked {
    session: Session,
    id: String,
    playing: bool,
    last_active_ms: u64,
    tokens: [i64; 3],
}

#[derive(Default)]
struct State {
    manager: Option<Manager>,
    sessions: Vec<Tracked>,
    art_key: Option<(String, String)>,
    art: Option<Arc<Vec<u8>>>,
    /// Late-art lookups already made for this track.
    art_tries: (Option<(String, String)>, u8),
    last_sent: Option<Option<MediaSnapshot>>,
}

/// Wait between looks for art that arrives after the title.
const ART_RETRY_MS: u64 = 700;

/// The session buttons act on, kept apart so the UI never waits on `State`.
#[derive(Default)]
struct Shown {
    session: Option<Session>,
    start_ticks: i64,
    duration_ms: u64,
}

struct Shared {
    tx: EventSender,
    state: Mutex<State>,
    shown: Mutex<Shown>,
}

pub struct MusicService {
    shared: Arc<Shared>,
}

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// Converts a WinRT DateTime (100 ns since 1601, same as FILETIME) to tick ms.
fn datetime_to_tick_ms(universal: i64) -> u64 {
    let ft = unsafe { GetSystemTimeAsFileTime() };
    let now_ft = ((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64;
    let now = now_ms();
    if universal <= 0 || universal > now_ft {
        return now;
    }
    now.saturating_sub(((now_ft - universal) / TICKS_PER_MS) as u64)
}

impl MusicService {
    pub fn start(tx: EventSender) -> Self {
        let shared = Arc::new(Shared { tx, state: Mutex::new(State::default()), shown: Mutex::new(Shown::default()) });
        let weak = Arc::downgrade(&shared);
        let spawned = std::thread::Builder::new().name("music".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            if let Err(e) = init(&weak) {
                log::debug(&format!("media sessions unavailable: {e}"));
            }
        });
        if let Err(e) = spawned {
            log::debug(&format!("music thread failed: {e}"));
        }
        MusicService { shared }
    }

    /// Sends a button press to the shown session. Never blocks the caller.
    pub fn act(&self, a: MusicAction) {
        let Ok(shown) = self.shared.shown.lock() else { return };
        let Some(s) = &shown.session else { return };
        let r = match a {
            MusicAction::PlayPause => s.TryTogglePlayPauseAsync().map(drop),
            MusicAction::Next => s.TrySkipNextAsync().map(drop),
            MusicAction::Prev => s.TrySkipPreviousAsync().map(drop),
            MusicAction::Seek(f) => {
                let ms = (f.clamp(0.0, 1.0) as f64 * shown.duration_ms as f64) as i64;
                s.TryChangePlaybackPositionAsync(shown.start_ticks + ms * TICKS_PER_MS).map(drop)
            }
        };
        if let Err(e) = r {
            log::debug(&format!("media action failed: {e}"));
        }
    }
}

impl Drop for MusicService {
    fn drop(&mut self) {
        if let Ok(mut st) = self.shared.state.lock() {
            for t in st.sessions.drain(..) {
                unsubscribe(&t);
            }
            if let Some(m) = st.manager.take() {
                drop(m);
            }
        }
    }
}

fn init(weak: &Weak<Shared>) -> Result<()> {
    let manager = Manager::RequestAsync()?.join()?;
    let w = weak.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        refresh(&w);
        Ok(())
    }))?;
    let w = weak.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        refresh(&w);
        Ok(())
    }))?;
    if let Some(shared) = weak.upgrade() {
        if let Ok(mut st) = shared.state.lock() {
            st.manager = Some(manager);
        }
    }
    refresh(weak);
    Ok(())
}

fn subscribe(session: &Session, weak: &Weak<Shared>) -> [i64; 3] {
    let mk = || {
        let w = weak.clone();
        move || refresh(&w)
    };
    let a = mk();
    let b = mk();
    let c = mk();
    [
        session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            a();
            Ok(())
        })),
        session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            b();
            Ok(())
        })),
        session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
            c();
            Ok(())
        })),
    ]
    .map(|r| r.unwrap_or(0))
}

fn unsubscribe(t: &Tracked) {
    let [a, b, c] = t.tokens;
    let _ = t.session.RemoveMediaPropertiesChanged(a);
    let _ = t.session.RemovePlaybackInfoChanged(b);
    let _ = t.session.RemoveTimelinePropertiesChanged(c);
}

fn is_playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).map(|st| st == Status::Playing).unwrap_or(false)
}

/// Re-reads all sessions, picks one, and sends a snapshot if anything changed.
fn refresh(weak: &Weak<Shared>) {
    let Some(shared) = weak.upgrade() else { return };
    let Ok(mut st) = shared.state.lock() else { return };
    let Some(manager) = st.manager.clone() else { return };
    let now = now_ms();

    // Sync the tracked list with the manager's sessions.
    let list: Vec<Session> = manager.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
    let mut kept = Vec::with_capacity(list.len());
    let mut old = std::mem::take(&mut st.sessions);
    for s in list {
        let t = match old.iter().position(|t| t.session == s) {
            Some(i) => old.swap_remove(i),
            None => Tracked {
                id: s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default(),
                tokens: subscribe(&s, weak),
                session: s,
                playing: false,
                last_active_ms: now,
            },
        };
        kept.push(t);
    }
    for gone in &old {
        unsubscribe(gone);
    }
    for t in &mut kept {
        let playing = is_playing(&t.session);
        if playing && !t.playing {
            t.last_active_ms = now;
        }
        t.playing = playing;
    }
    st.sessions = kept;

    let current = manager.GetCurrentSession().ok().and_then(|s| st.sessions.iter().position(|t| t.session == s));
    let current_id = current.map(|i| st.sessions[i].id.clone());
    let states: Vec<SessionState> = st
        .sessions
        .iter()
        .map(|t| SessionState { id: t.id.clone(), playing: t.playing, last_active_ms: t.last_active_ms })
        .collect();
    // Prefer exactly Windows' current session object when ids repeat (browser tabs).
    let pick = pick_session(&states, current_id.as_deref())
        .map(|i| if !states[i].playing && current.is_some() { current.unwrap_or(i) } else { i });

    let snap = pick.and_then(|i| snapshot(&mut st, i));
    if let Ok(mut shown) = shared.shown.lock() {
        *shown = match (&snap, pick) {
            (Some(s), Some(i)) => Shown {
                session: Some(st.sessions[i].session.clone()),
                start_ticks: st.sessions[i]
                    .session
                    .GetTimelineProperties()
                    .and_then(|t| t.StartTime())
                    .map(|t| t.duration)
                    .unwrap_or(0),
                duration_ms: s.duration_ms,
            },
            _ => Shown::default(),
        };
    }
    let retry = snap.as_ref().is_some_and(|s| wants_art_retry(&mut st, s));
    let changed = st.last_sent.as_ref() != Some(&snap);
    if changed {
        st.last_sent = Some(snap.clone());
    }
    drop(st);
    if changed {
        shared.tx.send(AppEvent::Media(snap));
    }
    if retry {
        let w = weak.clone();
        let spawned = std::thread::Builder::new().name("music-art".into()).spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(ART_RETRY_MS));
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            refresh(&w);
        });
        if let Err(e) = spawned {
            log::debug(&format!("art retry thread failed: {e}"));
        }
    }
}

/// Counts a late-art lookup for the shown track when its art is missing.
fn wants_art_retry(st: &mut State, s: &MediaSnapshot) -> bool {
    let key = (s.title.clone(), s.artist.clone());
    if st.art_tries.0.as_ref() != Some(&key) {
        st.art_tries = (Some(key), 0);
    }
    let due = art_retry_due(s.art.is_some(), st.art_tries.1);
    if due {
        st.art_tries.1 += 1;
    }
    due
}

fn snapshot(st: &mut State, i: usize) -> Option<MediaSnapshot> {
    let t = &st.sessions[i];
    let props = t.session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = props.Title().map(|h| h.to_string_lossy()).unwrap_or_default();
    let artist = props.Artist().map(|h| h.to_string_lossy()).unwrap_or_default();
    let album = props.AlbumTitle().map(|h| h.to_string_lossy()).unwrap_or_default();
    let info = t.session.GetPlaybackInfo().ok();
    let rate = info.as_ref().and_then(|p| p.PlaybackRate().ok()).and_then(|r| r.Value().ok()).unwrap_or(1.0);
    let (position_ms, duration_ms, updated_at_ms) = match t.session.GetTimelineProperties() {
        Ok(tl) => {
            let start = tl.StartTime().map(|d| d.duration).unwrap_or(0);
            let end = tl.EndTime().map(|d| d.duration).unwrap_or(0);
            let pos = tl.Position().map(|d| d.duration).unwrap_or(0);
            let upd = tl.LastUpdatedTime().map(|d| d.universal_time).unwrap_or(0);
            (
                ((pos - start).max(0) / TICKS_PER_MS) as u64,
                ((end - start).max(0) / TICKS_PER_MS) as u64,
                datetime_to_tick_ms(upd),
            )
        }
        Err(_) => (0, 0, now_ms()),
    };
    let playing = t.playing;
    let app_id = t.id.clone();

    let key = (title.clone(), artist.clone());
    if st.art_key.as_ref() != Some(&key) {
        // Apps often send the title first and the thumbnail a moment later;
        // only remember the key once art was actually read.
        st.art = read_thumbnail(&props).map(Arc::new);
        st.art_key = st.art.as_ref().map(|_| key);
    }
    Some(MediaSnapshot {
        app_id,
        title,
        artist,
        album,
        playing,
        position_ms,
        duration_ms,
        updated_at_ms,
        rate,
        art: st.art.clone(),
    })
}

fn read_thumbnail(props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Vec<u8>> {
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_ART_BYTES as u64 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let n = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut buf = vec![0u8; n as usize];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}
