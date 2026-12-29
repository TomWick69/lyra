//! Pretends to be a music player, through the real Windows media controls. Used to
//! test Lyra where there is no Spotify: copy it to Spotify.exe and run
//!
//!     Spotify.exe "Title" "Artist" <length> <start at>
//!
//! It prints the buttons Lyra presses. COVER in the environment is a picture file, and NEXT
//! the title of a song that comes afterwards. Like many players it names that one at once,
//! tells of its position a little later, and only a second later has its cover, NEXT_COVER.

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only");
}

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use windows::core::{factory, w, HSTRING};
    use windows::Foundation::{TimeSpan, TypedEventHandler};
    use windows::Media::*;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
    use windows::Win32::System::WinRT::{ISystemMediaTransportControlsInterop, RoInitialize, RO_INIT_SINGLETHREADED};
    use windows::Win32::UI::WindowsAndMessaging::*;

    struct State {
        playing: bool,
        position: f64,
        at: Instant,
        changed: bool,
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize, d: &str| args.get(i).cloned().unwrap_or_else(|| d.into());
    let (title, artist) = (arg(0, "Paper Boats"), arg(1, "Lyra"));
    let mut length: f64 = arg(2, "47").parse().unwrap_or(47.0);
    let start: f64 = arg(3, "0").parse().unwrap_or(0.0);

    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    let hwnd = unsafe {
        CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("player"), WS_OVERLAPPED, 0, 0, 10, 10, None, None, None, None)?
    };
    let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;

    let state = Arc::new(Mutex::new(State { playing: true, position: start, at: Instant::now(), changed: true }));
    let s = state.clone();
    controls.ButtonPressed(&TypedEventHandler::<SystemMediaTransportControls, SystemMediaTransportControlsButtonPressedEventArgs>::new(move |_, e| {
        let Some(e) = e.as_ref() else { return Ok(()) };
        let b = e.Button()?;
        println!("button {}", b.0);
        let mut s = s.lock().unwrap();
        if s.playing {
            s.position += s.at.elapsed().as_secs_f64();
        }
        s.at = Instant::now();
        match b {
            SystemMediaTransportControlsButton::Play => s.playing = true,
            SystemMediaTransportControlsButton::Pause => s.playing = false,
            _ => s.position = 0.0,
        }
        s.changed = true;
        Ok(())
    }))?;
    let s = state.clone();
    controls.PlaybackPositionChangeRequested(&TypedEventHandler::<SystemMediaTransportControls, PlaybackPositionChangeRequestedEventArgs>::new(move |_, e| {
        let Some(e) = e.as_ref() else { return Ok(()) };
        let to = e.RequestedPlaybackPosition()?.Duration as f64 / 1e7;
        println!("seek {to:.1}");
        let mut s = s.lock().unwrap();
        (s.position, s.at, s.changed) = (to, Instant::now(), true);
        Ok(())
    }))?;

    let show = controls.DisplayUpdater()?;
    show.SetType(MediaPlaybackType::Music)?;
    show.MusicProperties()?.SetArtist(&HSTRING::from(&artist))?;
    let name = |title: &str| {
        println!("playing {title} by {artist}");
        show.MusicProperties()?.SetTitle(&HSTRING::from(title))
    };
    let cover = |from: &str| -> windows::core::Result<()> {
        let Some(png) = std::env::var_os(from).and_then(|p| std::fs::read(p).ok()) else { return Ok(()) };
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
        writer.WriteBytes(&png)?;
        writer.StoreAsync()?.join()?;
        writer.FlushAsync()?.join()?;
        show.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)
    };
    name(&title)?;
    cover("COVER")?;
    show.Update()?;
    let mut next = std::env::var("NEXT").ok().filter(|n| !n.is_empty());
    let mut late: Option<Instant> = None;

    let span = |s: f64| TimeSpan { Duration: (s * 1e7) as i64 };
    let mut told = Instant::now();
    loop {
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        if late.is_some_and(|l| l.elapsed() > Duration::from_millis(1100)) {
            late = None;
            cover("NEXT_COVER")?;
            show.Update()?;
        }
        {
            let mut s = state.lock().unwrap();
            if s.playing && s.position + s.at.elapsed().as_secs_f64() >= length {
                if let Some(title) = next.take() {
                    name(&title)?;
                    show.Update()?;
                    std::thread::sleep(Duration::from_millis(700));
                    late = Some(Instant::now());
                    length = 47.0;
                    (s.position, s.at, s.changed) = (0.0, Instant::now(), true);
                }
            }
            // Like Spotify: a position now and then, not a steady stream.
            if s.changed || told.elapsed() > Duration::from_secs(5) {
                let now = s.position + if s.playing { s.at.elapsed().as_secs_f64() } else { 0.0 };
                (s.position, s.at, s.changed) = (now, Instant::now(), false);
                told = Instant::now();
                let t = SystemMediaTransportControlsTimelineProperties::new()?;
                t.SetStartTime(span(0.0))?;
                t.SetMinSeekTime(span(0.0))?;
                t.SetEndTime(span(length))?;
                t.SetMaxSeekTime(span(length))?;
                t.SetPosition(span(now))?;
                controls.UpdateTimelineProperties(&t)?;
                controls.SetPlaybackStatus(if s.playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
