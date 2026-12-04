use asterion_store::{scene, session::Session, Result};
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use serde_json::json;
use std::{
    path::PathBuf,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(
        args.next()
            .ok_or("Usage: asterion-studio FILE [--new ID] [--dep FILE] [--edit] [--wasm] [--inspect]")?,
    );
    let mut deps = vec![];
    let mut edit = false;
    let mut wasm = false;
    let mut new_id = None;
    let mut reading = true;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--edit") => edit = true,
            Some("--inspect") => reading = false,
            Some("--new") => {
                if new_id.is_some() {
                    return Err("duplicate --new option".into());
                }
                new_id = Some(args.next().ok_or("missing package ID")?);
                edit = true;
            }
            Some("--wasm") => wasm = true,
            Some("--dep") => deps.push(args.next().ok_or("missing dependency file")?.into()),
            _ => return Err("unknown host option".into()),
        }
    }
    if let Some(id) = new_id {
        asterion_store::Package::create_blank(
            &path,
            id.to_str().ok_or("E_TYPE: package identity encoding")?,
            "intelligence",
        )?;
    }
    let mut session = Session::open(&path, &deps, edit, wasm)?;
    session.reading = reading;
    if reading {session.reading_home()?;}
    let cancel = AtomicBool::new(false);
    let (mut width, mut height) = (920, 560);
    let mut win = Window::new(
        "Asterion Studio",
        width,
        height,
        WindowOptions {
            resize: true,
            ..Default::default()
        },
    )?;
    win.set_target_fps(60);
    let mut frame = scene::render(&session, width as u32, height as u32, &cancel)?;
    let mut buffer = vec![0; width * height];
    let mut dirty = true;
    let mut down = false;
    let mut press = None;
    let mut transport = None;
    let mut audio_checked = false;
    let mut last = Instant::now();
    while win.is_open() && !win.is_key_down(Key::Escape) {
        let size = win.get_size();
        if size.0 < 260 || size.1 < 200 || size.0.saturating_mul(size.1) > 4_194_304 {
            win.update();
            continue;
        }
        if size != (width, height) {
            (width, height) = size;
            dirty = true
        }
        let mut event = None;
        if let Some((_, dy)) = win.get_scroll_wheel() {
            session.scroll = session
                .scroll
                .saturating_add_signed(if dy < 0. { 1 } else { -1 })
                .min(
                    session.manifest["objects"]
                        .as_object()
                        .map_or(0, |m| m.len())
                        + session.manifest["embedded"]
                            .as_object()
                            .map_or(0, |m| m.len()),
                );
            dirty = true
        }
        let mouse = win.get_mouse_down(MouseButton::Left);
        if mouse && !down {
            press = win.get_mouse_pos(MouseMode::Discard);
        }
        if !mouse && down {
            if let (Some((ax, ay)), Some((bx, by))) =
                (press.take(), win.get_mouse_pos(MouseMode::Discard))
            {
                event = scene::gesture(&frame.hits, [ax, ay], [bx, by]);
            }
        }
        down = mouse;
        if win.is_key_pressed(Key::F2, KeyRepeat::No) {
            event = Some(json!({"method":"presentation","mode":if session.reading {"inspect"} else {"read"}}));
        }
        if win.is_key_pressed(Key::Space, KeyRepeat::No) {
            event = Some(json!({"method":"toggle"}));
        }
        for (key,next) in [(Key::Right,true),(Key::Left,false)] {
            if win.is_key_pressed(key,KeyRepeat::Yes) {
                let page = frame.hits.iter().find(|h|h.action["method"]=="publicationPage" &&
                    h.action["page"].as_u64().is_some_and(|p|if next{p>session.publication_page as u64}else{p<session.publication_page as u64}));
                if let Some(hit)=page{event=Some(hit.action.clone());}
                else if !session.reading || !session.package.object(&session.revision,&session.selected).is_ok_and(|o|
                    matches!(o["value"]["kind"].as_str(),Some("publication"|"page"))) {
                    event=Some(json!({"method":"tick","tick":if next{session.tick.wrapping_add(1)}else{session.tick.saturating_sub(1)}}));
                }
            }
        }
        for (key, step) in [(Key::A, -0.12), (Key::D, 0.12)] {
            if win.is_key_pressed(key, KeyRepeat::Yes) {
                session.yaw += step;
                dirty = true
            }
        }
        if let Some(q) = event {
            match session.request(&q, &cancel) {
                Ok(_) => dirty = true,
                Err(e) => eprintln!("{e}"),
            }
        }
        if !session.playing {
            transport = None;
            audio_checked = false;
        }
        if session.playing && !audio_checked {
            audio_checked = true;
            match asterion_store::playback::Playback::start(&session) {
                Ok(device) => transport = device,
                Err(e) => eprintln!("Audio device: {e}"),
            }
        }
        if let Some(device) = &mut transport {
            let tick = device.pump(&session)?;
            if tick != session.tick {
                session.tick = tick;
                dirty = true
            }
        } else if session.playing && last.elapsed() >= Duration::from_millis(50) {
            session.tick = session.tick.wrapping_add(1);
            last = Instant::now();
            dirty = true
        }
        if dirty {
            frame = scene::render(&session, width as u32, height as u32, &cancel)?;
            let title = if session.reading {
                format!("{} · Asterion",session.presentation_title())
            } else {
                format!("{} · {} · Asterion Studio",session.manifest["id"].as_str().unwrap_or("Package"),session.selected)
            };
            win.set_title(&title);
            buffer.clear();
            buffer.extend(
                frame
                    .pixels
                    .data()
                    .chunks_exact(4)
                    .map(|p| u32::from_be_bytes([0, p[0], p[1], p[2]])),
            );
            dirty = false;
        }
        win.update_with_buffer(&buffer, width, height)?;
    }
    Ok(())
}
