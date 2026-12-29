//! Playing a video inside the preview, and handing one to the system's player.

use super::*;
use crate::ui::zoom::px;

/// One side of a video playing in the preview (`app::file_preview::playback`).
pub(super) struct VideoView {
    /// 0 for the old side, 1 for the new.
    pub(super) side: usize,
    /// `None` while the stored version is being copied out.
    pub(super) player: Option<Player>,
    pub(super) picture: Option<Arc<RenderImage>>,
    /// The number of the last picture drawn.
    pub(super) seen: u64,
    pub(super) status: Status,
    /// Where the progress bar was last drawn, for a click on it.
    pub(super) bar: Rc<Cell<Bounds<Pixels>>>,
    /// Set by a command: keep drawing until the picture it changes arrives (a paused seek draws
    /// one new picture), or this moment passes.
    pub(super) redraw_until: Option<std::time::Instant>,
    /// Copies the stored version out and starts the player.
    pub(super) _start: Task<()>,
}

/// A decoded picture as gpui draws it (BGRA already).
fn render_image(f: &playback::Frame) -> Option<Arc<RenderImage>> {
    let buf = ::image::RgbaImage::from_raw(f.width, f.height, f.bgra.clone())?;
    Some(Arc::new(RenderImage::new(vec![::image::Frame::new(buf)])))
}

impl Tab {
    /// Plays one side of a video inside the preview: the work-tree file where it is, or a
    /// stored version copied into the cache folder first (off the UI thread).
    pub(in crate::ui::tab) fn play_video(
        &mut self,
        target: &Target,
        ix: usize,
        cx: &mut Context<Self>,
    ) {
        let (Some(state), Some(cache)) = (self.repo.as_ref(), crate::app::settings::cache_dir())
        else {
            return;
        };
        let repo = state.repo.clone();
        let (old, new) = target_sides(target);
        let Some((source, path)) = (if ix == 0 { old } else { new }) else {
            return;
        };
        let dir = cache.join("file-preview");
        let target = target.clone();
        let start = cx.spawn({
            let target = target.clone();
            async move |this, cx| {
                let file = async move {
                    crate::app::file_preview::player::file_for(&repo, &source, &path, &dir).await
                }
                .await;
                let started = this.update(cx, |this, cx| {
                    let Some(v) = this
                        .file_view_mut(&target)
                        .and_then(|f| f.video.as_mut())
                        .filter(|v| v.side == ix)
                    else {
                        return false;
                    };
                    match file {
                        Ok(f) => {
                            v.player = Some(Player::start(f, true));
                            true
                        }
                        Err(e) => {
                            v.status.error = Some(read_error(&e));
                            cx.notify();
                            false
                        }
                    }
                });
                if started.unwrap_or(false) {
                    let _ = this.update(cx, |_, cx| cx.notify());
                }
            }
        });
        if let Some(fv) = self.file_view_mut(&target) {
            let gone = fv.video.take().and_then(|v| v.picture);
            fv.video = Some(VideoView {
                side: ix,
                player: None,
                picture: None,
                seen: 0,
                status: Status::default(),
                bar: Rc::new(Cell::new(Bounds::default())),
                redraw_until: None,
                _start: start,
            });
            if let Some(p) = gone {
                cx.drop_image(p, None);
            }
            cx.notify();
        }
    }

    /// Takes the newest picture and status from any video playing in this tab; called on
    /// every frame. `true` while one is still starting or playing, so the caller asks for the
    /// next frame: gpui's own frame loop paces the video, not a timer (a timer's wakeup can
    /// wait for the next window event on Windows, `issues/gpui-windows-foreground-wake.md`).
    pub(in crate::ui::tab) fn poll_videos(&mut self, cx: &mut Context<Self>) -> bool {
        let mut views: Vec<&mut FileView> = Vec::new();
        if let Some(worktrees::DiffExtra::File(v)) = self.diff_extra.as_mut() {
            views.push(v.as_mut());
        }
        if let Some(v) = self.conflict.as_mut().and_then(|c| c.preview.as_mut()) {
            views.push(v);
        }
        let mut live = false;
        let mut gone = Vec::new();
        let mut shown = Vec::new();
        for fv in views {
            let Some(v) = fv.video.as_mut() else {
                continue;
            };
            let Some(player) = v.player.as_ref() else {
                live |= v.status.error.is_none();
                continue;
            };
            if let Some((n, f)) = player.frame_after(v.seen) {
                v.seen = n;
                v.redraw_until = None;
                if let Some(img) = render_image(&f) {
                    shown.push((fv.pictures.clone(), img.clone()));
                    gone.extend(v.picture.replace(img));
                }
            }
            v.status = player.status();
            // Keep drawing until the first picture is in and while it plays.
            live |= v.status.error.is_none() && (v.status.playing || v.picture.is_none());
            live |= v
                .redraw_until
                .is_some_and(|t| std::time::Instant::now() < t);
        }
        // So the last picture goes when the preview closes (`Pictures`).
        for (pictures, img) in shown {
            pictures.update(cx, |p, _| p.video = Some(img));
        }
        for p in gone {
            // The old picture leaves the window's texture store, or each frame would stay.
            cx.drop_image(p, None);
        }
        live
    }

    /// Sends `command` to the video playing at `target`.
    pub(in crate::ui::tab) fn video_command(
        &mut self,
        target: &Target,
        command: Command,
        cx: &mut Context<Self>,
    ) {
        if let Some(v) = self.file_view_mut(target).and_then(|f| f.video.as_mut())
            && let Some(p) = v.player.as_ref()
        {
            p.send(command);
            // The player's thread answers within a frame or two; half a second covers a slow
            // seek without drawing forever when a command changes no picture (mute).
            v.redraw_until =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
            cx.notify();
        }
    }

    /// Stops the video playing at `target` and removes it from the preview.
    pub(in crate::ui::tab) fn close_video(&mut self, target: &Target, cx: &mut Context<Self>) {
        let gone = self
            .file_view_mut(target)
            .and_then(|f| f.video.take())
            .and_then(|v| v.picture);
        if let Some(p) = gone {
            cx.drop_image(p, None);
        }
        cx.notify();
    }

    /// The playing video: its picture, then play or pause, five seconds back and forward, the
    /// time, a progress bar a click jumps along, mute, and close.
    pub(super) fn render_video(
        &self,
        target: &Target,
        v: &VideoView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        const MAX_W: f32 = 640.;
        const MAX_H: f32 = 420.;
        let st = &v.status;
        if let Some(e) = &st.error {
            return crate::ui::pattern::error(e.clone(), cx).into_any_element();
        }
        let picture = match &v.picture {
            Some(p) => {
                let size = p.size(0);
                let (w, h) = fit(size.width.0 as u32, size.height.0 as u32, MAX_W, MAX_H);
                img(ImageSource::Render(p.clone()))
                    .w(px(w))
                    .h(px(h))
                    .into_any_element()
            }
            None => crate::ui::pattern::loading(s::FP_VIDEO_STARTING, cx).into_any_element(),
        };
        let step = |by: f32| -> Command {
            let d = st.duration.map_or(0., |d| d.as_secs_f32()).max(0.001);
            Command::Seek((st.position.as_secs_f32() + by) / d)
        };
        let button =
            |id: &str, icon, tip: &'static str, command: Command, cx: &mut Context<Self>| {
                let t = target.clone();
                crate::ui::toolbar::pointer(
                    crate::ui::button::ghost(target.id(id), crate::ui::button::Size::Small)
                        .icon(icon)
                        .tooltip(tip)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.video_command(&t, command, cx)),
                        ),
                    true,
                )
            };
        let (play_icon, play_tip, play_cmd) = if st.playing {
            (crate::ui::icons::PAUSE, s::FP_PAUSE, Command::Pause)
        } else {
            (crate::ui::icons::PLAY, s::FP_PLAY, Command::Play)
        };
        let (mute_icon, mute_tip) = if st.muted {
            (crate::ui::icons::SOUND_OFF, s::FP_UNMUTE)
        } else {
            (crate::ui::icons::SOUND_ON, s::FP_MUTE)
        };
        let done = playback::progress(st);
        let close_target = target.clone();
        let time = format!(
            "{} / {}",
            playback::clock(st.position),
            st.duration.map_or_else(|| "–".to_string(), playback::clock)
        );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .child(picture)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w(px(MAX_W))
                    .child(button("v-play", play_icon, play_tip.get(), play_cmd, cx))
                    .child(button(
                        "v-back",
                        crate::ui::icons::REWIND,
                        s::FP_BACK_5.get(),
                        step(-5.),
                        cx,
                    ))
                    .child(button(
                        "v-fwd",
                        crate::ui::icons::FAST_FORWARD,
                        s::FP_FORWARD_5.get(),
                        step(5.),
                        cx,
                    ))
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(time),
                    )
                    .child(self.render_seek_bar(target, v, done, cx))
                    .child(button(
                        "v-mute",
                        mute_icon,
                        mute_tip.get(),
                        Command::Mute(!st.muted),
                        cx,
                    ))
                    .child(crate::ui::toolbar::pointer(
                        crate::ui::button::ghost(
                            target.id("v-close"),
                            crate::ui::button::Size::Small,
                        )
                        .icon(crate::ui::icons::CLOSE)
                        .tooltip(s::FP_CLOSE_VIDEO)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.close_video(&close_target, cx)),
                        ),
                        true,
                    )),
            )
            .into_any_element()
    }

    /// The progress bar under a video: filled to `done`, a click jumps there.
    fn render_seek_bar(
        &self,
        target: &Target,
        v: &VideoView,
        done: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let bar = v.bar.clone();
        let seek_target = target.clone();
        div()
            .id(target.id("v-bar"))
            .relative()
            .flex_1()
            .h(px(crate::ui::layout::PROGRESS_BAR))
            .rounded_full()
            .bg(theme.border)
            .cursor_pointer()
            .tooltip(crate::ui::menus::tip(s::FP_SEEK_TIP))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .rounded_full()
                    .bg(theme.primary)
                    .w(relative(done)),
            )
            .child(
                canvas(move |bounds, _, _| bar.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let at = this
                        .file_view_mut(&seek_target)
                        .and_then(|f| f.video.as_ref())
                        .map(|v| v.bar.get());
                    if let Some(b) = at.filter(|b| b.size.width > px(0.)) {
                        let x = (e.position.x - b.origin.x) / b.size.width;
                        this.video_command(&seek_target, Command::Seek(x), cx);
                    }
                }),
            )
    }

    /// Hands one side of a video to the system's default player: the work-tree file as it is,
    /// or a stored version copied into the cache folder first (off the UI thread).
    pub(in crate::ui::tab) fn open_in_player(
        &mut self,
        target: &Target,
        ix: usize,
        cx: &mut Context<Self>,
    ) {
        let (Some(state), Some(cache)) = (self.repo.as_ref(), crate::app::settings::cache_dir())
        else {
            return;
        };
        let repo = state.repo.clone();
        let (old, new) = target_sides(target);
        let Some((source, path)) = (if ix == 0 { old } else { new }) else {
            return;
        };
        let dir = cache.join("file-preview");
        cx.spawn(async move |this, cx| {
            let file = async move {
                crate::app::file_preview::player::file_for(&repo, &source, &path, &dir).await
            }
            .await;
            let _ = this.update(cx, |this, cx| match file {
                Ok(f) => cx.open_with_system(&f),
                Err(e) => {
                    this.op_error = Some(read_error(&e));
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
