//! Global System Media Transport Controls (the media flyout's source), polled.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ::windows::core::{Result, BOOL, PWSTR};
use ::windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use ::windows::Storage::Streams::DataReader;
use ::windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use ::windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use ::windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use ::windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible};

use super::players::{self, Seen};
use super::{wait, Emitter, Msg, POLL};
use crate::model::{ArtRef, Command, PlayerChoice, PlayerEntry, PlayerState, Status, Track};

/// Seconds between 1601-01-01 (WinRT DateTime epoch) and 1970-01-01.
const EPOCH_DIFF_S: i64 = 11_644_473_600;

/// Last thumbnail per track (app + title + artist + album) and when it was read.
type ArtCache = Option<((String, String, String, String), Option<Arc<Vec<u8>>>, Instant)>;

/// Browsers publish the cover after the title, and until then GSMTC hands out the browser's own icon,
/// so the thumbnail is re-read during a track instead of kept from the first read.
const ART_REFRESH: Duration = Duration::from_secs(2);

pub(super) fn run(
    _tx: Sender<Msg>,
    rx: Receiver<Msg>,
    mut preferred: Option<String>,
    mut allow: Vec<PlayerEntry>,
    mut emit: Emitter,
) {
    // Ignoring the result: a fresh thread can't already be in a conflicting apartment.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let mut manager: Option<Manager> = None;
    let mut art: ArtCache = None;
    let mut sticky = players::StickySites::default();
    loop {
        if manager.is_none() {
            manager = Manager::RequestAsync().and_then(|op| op.join()).ok();
        }
        let (session, choices) = pick_session(manager.as_ref(), preferred.as_deref(), &allow, &mut sticky);
        emit.push_players(choices);
        emit.push(session.as_ref().and_then(|s| sample(s, &mut art).ok().flatten()));
        match wait(&rx, POLL) {
            None => return,
            Some(Some(Msg::Select(id))) => preferred = id,
            Some(Some(Msg::Allow(list))) => allow = list,
            Some(Some(Msg::Cmd(cmd))) => {
                if let Some(s) = &session {
                    match cmd {
                        Command::PlayPause => {
                            let _ = s.TryTogglePlayPauseAsync().and_then(|op| op.join());
                        }
                        Command::Next => {
                            let _ = s.TrySkipNextAsync().and_then(|op| op.join());
                        }
                        Command::Previous => {
                            let _ = s.TrySkipPreviousAsync().and_then(|op| op.join());
                        }
                        Command::Seek(ms) => {
                            let start = s
                                .GetTimelineProperties()
                                .and_then(|t| t.StartTime())
                                .map_or(0, |d| d.Duration);
                            let ticks = start.saturating_add((ms as i64).saturating_mul(10_000));
                            let _ = s.TryChangePlaybackPositionAsync(ticks).and_then(|op| op.join());
                            emit.push_seek(ms);
                        }
                        // shortcut: shuffle/repeat/volume not wired to SMTC yet (state reports None, so the card disables them).
                        Command::SetShuffle(_) | Command::SetRepeat(_) | Command::SetVolume(_) => {}
                    }
                }
            }
            Some(None) => {}
        }
    }
}

/// The pinned session, else the followed session earliest in `allow`, the system's current session winning ties.
/// GSMTC gives browser sessions no page title, so sites are matched by the browser's window titles (the active
/// tab's), as on Linux; `StickySites` keeps the match for background tabs and falls back to the album.
fn pick_session(
    manager: Option<&Manager>,
    preferred: Option<&str>,
    allow: &[PlayerEntry],
    sticky: &mut players::StickySites,
) -> (Option<Session>, Vec<PlayerChoice>) {
    let Some(m) = manager else { return (None, Vec::new()) };
    let current = m.GetCurrentSession().and_then(|s| s.SourceAppUserModelId()).map(|h| h.to_string()).ok();
    let mut choices = Vec::new();
    let mut pinned = None;
    let mut best: Option<(usize, Session)> = None;
    let mut live = Vec::new();
    // Read at most once per poll, and only when a browser has a session.
    let mut windows: Option<Vec<(&'static str, String)>> = None;
    if let Ok(list) = m.GetSessions() {
        for i in 0..list.Size().unwrap_or(0) {
            let Ok(s) = list.GetAt(i) else { continue };
            let Ok(id) = s.SourceAppUserModelId().map(|h| h.to_string()) else { continue };
            if id.is_empty() {
                continue;
            }
            let name = pretty_app_id(&id);
            let rank = match players::browser_token(&id, &name) {
                Some(browser) => {
                    let titles: Vec<String> = windows
                        .get_or_insert_with(browser_windows)
                        .iter()
                        .filter(|(b, _)| *b == browser)
                        .map(|(_, t)| t.clone())
                        .collect();
                    sticky.rank(allow, &Seen { id: &id, name: &name, titles: &titles }, &album(&s))
                }
                None => players::rank(allow, &Seen { id: &id, name: &name, titles: &[] }),
            };
            live.push(id.clone());
            if preferred == Some(id.as_str()) {
                pinned = Some(s);
            } else if let Some(rank) = rank {
                let rank = rank * 2 + usize::from(current.as_deref() != Some(id.as_str()));
                if best.as_ref().is_none_or(|(r, _)| rank < *r) {
                    best = Some((rank, s));
                }
            }
            if !choices.iter().any(|c: &PlayerChoice| c.id == id) {
                choices.push(PlayerChoice { id, name, followed: rank.is_some() });
            }
        }
    }
    sticky.retain(|id| live.iter().any(|x| x == id));
    choices.sort_by(|a, b| a.name.cmp(&b.name));
    (pinned.or(best.map(|(_, s)| s)), choices)
}

/// The session's album, or empty when it has none or can't be read.
fn album(session: &Session) -> String {
    session
        .TryGetMediaPropertiesAsync()
        .and_then(|op| op.join())
        .and_then(|p| p.AlbumTitle())
        .map(|h| h.to_string())
        .unwrap_or_default()
}

/// Titles of visible top-level windows, each with the browser token of its process's exe (msedge.exe -> "edge").
/// Windows of non-browser processes are skipped.
fn browser_windows() -> Vec<(&'static str, String)> {
    unsafe extern "system" fn push(hwnd: HWND, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<HWND>)).push(hwnd) };
        BOOL(1)
    }
    let mut hwnds: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(push), LPARAM(&mut hwnds as *mut Vec<HWND> as isize)) };
    let mut browsers: HashMap<u32, Option<&'static str>> = HashMap::new();
    let mut out = Vec::new();
    let mut buf = [0u16; 512];
    for hwnd in hwnds {
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            continue;
        }
        let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if n <= 0 {
            continue;
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let browser = *browsers.entry(pid).or_insert_with(|| exe_path(pid).and_then(|p| players::browser_token(&pretty_app_id(&p), "")));
        if let Some(b) = browser {
            out.push((b, String::from_utf16_lossy(&buf[..n as usize])));
        }
    }
    out
}

/// Full image path of a process, or None when it can't be opened (elevated or exited).
fn exe_path(pid: u32) -> Option<String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let read = unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) };
    let _ = unsafe { CloseHandle(process) };
    read.ok()?;
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

fn pretty_app_id(id: &str) -> String {
    let base = id.rsplit(['\\', '/']).next().unwrap_or(id);
    let stem = base.strip_suffix(".exe").or_else(|| base.strip_suffix(".EXE")).unwrap_or(base);
    stem.split('!').next().unwrap_or(stem).to_owned()
}

fn sample(session: &Session, art: &mut ArtCache) -> Result<Option<PlayerState>> {
    let info = session.GetPlaybackInfo()?;
    let status = match info.PlaybackStatus()? {
        PlaybackStatus::Playing => Status::Playing,
        PlaybackStatus::Paused | PlaybackStatus::Changing => Status::Paused,
        PlaybackStatus::Closed => return Ok(None),
        _ => Status::Stopped,
    };
    let rate = info.PlaybackRate().and_then(|r| r.Value()).ok().filter(|r| *r > 0.0).unwrap_or(1.0);
    let props = session.TryGetMediaPropertiesAsync()?.join()?;
    let player = session.SourceAppUserModelId()?.to_string();
    let title = props.Title()?.to_string();
    if title.is_empty() {
        return Ok(None);
    }
    let artist = props.Artist()?.to_string();
    let album = props.AlbumTitle()?.to_string();

    let key = (player.clone(), title.clone(), artist.clone(), album.clone());
    let cached = art.as_ref().filter(|(k, _, _)| *k == key);
    let bytes = match cached {
        Some((_, b, read_at)) if read_at.elapsed() < ART_REFRESH => b.clone(),
        _ => {
            // A failed or empty read keeps what this track already had.
            let prev = cached.and_then(|(_, b, _)| b.clone());
            let b = read_thumbnail(&props).ok().filter(|b| !b.is_empty()).map(Arc::new).or(prev);
            *art = Some((key, b.clone(), Instant::now()));
            b
        }
    };

    let timeline = session.GetTimelineProperties()?;
    let start = timeline.StartTime()?.Duration;
    let end = timeline.EndTime()?.Duration;
    let mut position = (timeline.Position()?.Duration - start) as f64;
    if status == Status::Playing {
        // Apps update the timeline only on events; extrapolate from when they last did.
        let updated = timeline.LastUpdatedTime()?.UniversalTime;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| (d.as_nanos() / 100) as i64) + EPOCH_DIFF_S * 10_000_000;
        if updated > 0 {
            position += (now - updated).max(0) as f64 * rate;
        }
    }
    let length_ms = ((end - start).max(0) / 10_000) as u64;
    let mut position_ms = (position.max(0.0) / 10_000.0) as u64;
    if length_ms > 0 {
        position_ms = position_ms.min(length_ms);
    }

    Ok(Some(PlayerState {
        track: Track { title, artist, album, length_ms, art: bytes.map(ArtRef::Bytes), file_url: None, player },
        status,
        position_ms,
        at: Instant::now(),
        rate,
        shuffle: None,
        repeat: None,
        volume: None,
    }))
}

fn read_thumbnail(props: &Properties) -> Result<Vec<u8>> {
    let stream = props.Thumbnail()?.OpenReadAsync()?.join()?;
    let size = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream)?;
    let loaded = reader.LoadAsync(size)?.join()?;
    let mut buf = vec![0; loaded as usize];
    reader.ReadBytes(&mut buf)?;
    Ok(buf)
}
