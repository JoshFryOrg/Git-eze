//! The clone dialog (the simplicity plan's S4c, audit 16): the address, "Save in" with a Choose
//! button, and one quiet line saying where the copy will land, updated as you type (the
//! repository's name is added inside a folder that already holds files). The shared dialog
//! footer: Cancel, then Clone (primary, regular), which stays off until there is an address.
//! Enter in either field clones.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};

use super::*;
use crate::git::branch_ops;
use crate::ui::button::{self, Size};
use crate::ui::tab::branches::error_text;
use crate::ui::zoom::px;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::checkbox::Checkbox;
use std::cell::Cell;
use std::rc::Rc;

/// The clone dialog's More options (N3c), closed by default.
#[derive(Clone, Default)]
struct Extra {
    open: Rc<Cell<bool>>,
    partial: Rc<Cell<bool>>,
    sparse: Rc<Cell<bool>>,
}

impl Extra {
    fn options(&self) -> crate::git::large::CloneOptions {
        crate::git::large::CloneOptions {
            partial: self.partial.get(),
            sparse: self.sparse.get(),
        }
    }
}

/// `path` with one kind of separator (git reports folders with forward slashes on Windows).
fn shown_path(path: &std::path::Path) -> String {
    let shown = path.display().to_string();
    match cfg!(windows) {
        true => shown.replace('/', "\\"),
        false => shown,
    }
}

/// What the New repository dialog asks.
#[derive(Clone)]
struct NewRepo {
    name: Entity<InputState>,
    folder: Entity<InputState>,
    branch: Entity<InputState>,
    /// Start with a README and a first commit.
    readme: Rc<Cell<bool>>,
    more: Rc<Cell<bool>>,
}

impl NewRepo {
    /// The folder to make, once there is a name, a place and a first branch.
    fn target(&self, cx: &App) -> Option<PathBuf> {
        let text = |i: &Entity<InputState>| i.read(cx).value().trim().to_string();
        let (name, folder) = (text(&self.name), text(&self.folder));
        let whole = !name.is_empty() && !folder.is_empty() && !text(&self.branch).is_empty();
        whole.then(|| PathBuf::from(folder).join(name))
    }

    fn body(&self, tab: &WeakEntity<Tab>, cx: &App) -> Div {
        let field = |label: s::Text, input: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(rems(0.25))
                .child(div().text_sm().child(label))
                .child(input)
        };
        let input = |i: &Entity<InputState>| {
            crate::ui::size::field(Input::new(i).cleanable(true)).into_any_element()
        };
        let (tab, folder) = (tab.clone(), self.folder.clone());
        let place = div()
            .flex()
            .items_center()
            .gap(rems(0.5))
            .child(div().flex_1().min_w_0().child(input(&self.folder)))
            .child(
                button::secondary("new-repo-choose", Size::Regular)
                    .label(s::CLONE_CHOOSE)
                    .on_click(move |_, w, cx| {
                        let folder = folder.clone();
                        let _ = tab.update(cx, |this, cx| this.clone_choose(folder, w, cx));
                    }),
            );
        let (readme, more) = (self.readme.clone(), self.more.clone());
        div()
            .flex()
            .flex_col()
            .gap(rems(0.75))
            .w_full()
            .child(field(s::NEW_REPO_NAME, input(&self.name)))
            .child(field(s::CLONE_SAVE_IN, place.into_any_element()))
            .child(
                Checkbox::new("new-repo-readme")
                    .label(s::NEW_REPO_README)
                    .checked(self.readme.get())
                    .on_click(move |on: &bool, w, _| {
                        readme.set(*on);
                        w.refresh();
                    }),
            )
            .child(
                div().flex().child(
                    button::secondary("new-repo-more", Size::Small)
                        .label(format!(
                            "{} {}",
                            if more.get() { "▾" } else { "▸" },
                            s::SET_MORE
                        ))
                        .on_click(move |_, w, _| {
                            more.set(!more.get());
                            w.refresh();
                        }),
                ),
            )
            .when(self.more.get(), |d| {
                d.child(field(s::NEW_REPO_BRANCH, input(&self.branch)))
            })
            .children(self.target(cx).map(|path| {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(crate::msg!("new-repo-into", path = shown_path(&path)))
            }))
    }
}

impl Tab {
    pub(super) fn clone_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Where the user keeps repositories, else the home folder.
        let save_in = (app_state::settings(cx).repos_folder.clone())
            .or_else(|| directories::UserDirs::new().map(|d| d.home_dir().to_path_buf()))
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        let extra = Extra::default();
        let url = cx.new(|cx| InputState::new(window, cx).placeholder(s::CLONE_URL_HINT));
        let folder = cx.new(|cx| InputState::new(window, cx).default_value(save_in));
        for input in [&url, &folder] {
            let (u, f, x) = (url.clone(), folder.clone(), extra.clone());
            cx.subscribe_in(input, window, move |this, _, ev: &InputEvent, w, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.clone_go(&u, &f, x.options(), w, cx);
                }
            })
            .detach();
        }
        let weak = cx.entity().downgrade();
        let (u0, f0) = (url.clone(), folder.clone());
        window.open_dialog(cx, move |dialog, _, cx| {
            let (u, f) = (u0.clone(), f0.clone());
            let x = extra.clone();
            let address = u.read(cx).value().trim().to_string();
            let save_in = f.read(cx).value().trim().to_string();
            let target = branch_ops::clone_target(&address, std::path::Path::new(&save_in));
            let theme = cx.theme().clone();
            let label = |text: &'static str| div().text_sm().child(text);
            let (wc, wo, wb) = (weak.clone(), weak.clone(), weak.clone());
            let (uc, fc, fb) = (u.clone(), f.clone(), f.clone());
            let body =
                div()
                    .flex()
                    .flex_col()
                    .gap(rems(0.75))
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(rems(0.25))
                            .child(label(s::CLONE_URL.get()))
                            .child(crate::ui::size::field(Input::new(&u).cleanable(true))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(rems(0.25))
                            .child(label(s::CLONE_SAVE_IN.get()))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(rems(0.5))
                                    .child(div().flex_1().min_w_0().child(crate::ui::size::field(
                                        Input::new(&f).cleanable(true),
                                    )))
                                    .child(
                                        button::secondary("clone-choose", Size::Regular)
                                            .label(s::CLONE_CHOOSE)
                                            .on_click(move |_, w, cx| {
                                                let fb = fb.clone();
                                                let _ = wb.update(cx, |this, cx| {
                                                    this.clone_choose(fb, w, cx)
                                                });
                                            }),
                                    ),
                            ),
                    )
                    .child({
                        let o = x.open.clone();
                        button::secondary("clone-more", Size::Small)
                            .label(if x.open.get() {
                                format!("▾ {}", s::SET_MORE)
                            } else {
                                format!("▸ {}", s::SET_MORE)
                            })
                            .on_click(move |_, w, _| {
                                o.set(!o.get());
                                w.refresh();
                            })
                    })
                    .when(x.open.get(), |d| {
                        let (p, sp) = (x.partial.clone(), x.sparse.clone());
                        d.child(
                            Checkbox::new("clone-partial")
                                .label(s::CLONE_PARTIAL)
                                .checked(x.partial.get())
                                .on_click(move |c: &bool, w, _| {
                                    p.set(*c);
                                    w.refresh();
                                }),
                        )
                        .child(
                            Checkbox::new("clone-sparse")
                                .label(s::CLONE_SPARSE)
                                .checked(x.sparse.get())
                                .on_click(move |c: &bool, w, _| {
                                    sp.set(*c);
                                    w.refresh();
                                }),
                        )
                    })
                    .when(!address.is_empty() && !save_in.is_empty(), |d| {
                        d.child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(crate::msg!("clone-into-path", path = target.display())),
                        )
                    });
            let footer = crate::ui::pattern::dialog_footer()
                .child(
                    button::secondary("clone-cancel", Size::Regular)
                        .label(s::CANCEL)
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = wo.update(cx, |_, cx| cx.notify());
                        }),
                )
                .child(
                    button::primary("clone-go", Size::Regular)
                        .label(s::CLONE)
                        .disabled(address.is_empty())
                        .on_click(move |_, w, cx| {
                            let o = x.options();
                            let _ = wc.update(cx, |this, cx| this.clone_go(&uc, &fc, o, w, cx));
                        }),
                );
            dialog
                .title(s::CLONE_TITLE)
                .w(px(520.))
                .child(body)
                .footer(footer)
        });
        url.update(cx, |i, cx| i.focus(window, cx));
    }

    /// Choose: a folder picker that fills "Save in".
    fn clone_choose(
        &mut self,
        folder: Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(s::CLONE_SAVE_IN.into()),
        });
        cx.spawn_in(window, async move |_, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = folder.update_in(cx, |i, w, cx| {
                    i.set_value(path.display().to_string(), w, cx)
                });
            }
        })
        .detach();
    }

    /// Clone (or Enter): closes the dialog and starts the clone, when there is an address.
    fn clone_go(
        &mut self,
        url: &Entity<InputState>,
        folder: &Entity<InputState>,
        opts: crate::git::large::CloneOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let address = url.read(cx).value().trim().to_string();
        if address.is_empty() {
            return;
        }
        let save_in = folder.read(cx).value().trim().to_string();
        let dest = branch_ops::clone_target(&address, std::path::Path::new(&save_in));
        window.close_dialog(cx);
        self.start_clone(address, dest, opts, window, cx);
    }

    /// New repository…: its name and where to put it, and behind More options the first branch's
    /// name. Create runs the user's `git init`, makes a first commit of a README (unless unticked)
    /// or, when the folder already holds files, asks about committing those, then opens it here.
    pub(super) fn new_repo_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Where the user keeps repositories, else beside the open one, else the home folder.
        let base = (app_state::settings(cx).repos_folder.clone())
            .or_else(|| self.root()?.parent().map(std::path::Path::to_path_buf))
            .or_else(|| directories::UserDirs::new().map(|d| d.home_dir().to_path_buf()))
            .unwrap_or_default();
        let form = NewRepo {
            name: cx.new(|cx| InputState::new(window, cx).placeholder(s::NEW_REPO_SUGGESTED)),
            folder: cx.new(|cx| InputState::new(window, cx).default_value(shown_path(&base))),
            branch: cx.new(|cx| InputState::new(window, cx).default_value("main")),
            readme: Rc::new(Cell::new(true)),
            more: Default::default(),
        };
        // The user's own choice of first branch is read off the UI thread and fills the field.
        let (git, log, field) = (self.settings.git(), self.log.clone(), form.branch.clone());
        cx.spawn_in(window, async move |_, cx| {
            let name = async move { branch_ops::default_initial_branch(&git, &log).await }.await;
            let _ = field.update_in(cx, |i, w, cx| {
                if i.value() == "main" && name != "main" {
                    i.set_value(name, w, cx);
                }
            });
        })
        .detach();
        for input in [&form.name, &form.folder, &form.branch] {
            let form = form.clone();
            cx.subscribe_in(input, window, move |this, _, ev: &InputEvent, w, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.new_repo_go(&form, w, cx);
                }
            })
            .detach();
        }
        let weak = cx.entity().downgrade();
        let name = form.name.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let ready = form.target(cx).is_some();
            let (go, form2) = (weak.clone(), form.clone());
            let footer = crate::ui::pattern::dialog_footer()
                .child(
                    button::secondary("new-repo-cancel", Size::Regular)
                        .label(s::CANCEL)
                        .on_click(|_, w, cx| w.close_dialog(cx)),
                )
                .child(
                    button::primary("new-repo-go", Size::Regular)
                        .label(s::NEW_REPO_CREATE)
                        .disabled(!ready)
                        .on_click(move |_, w, cx| {
                            let _ = go.update(cx, |this, cx| this.new_repo_go(&form2, w, cx));
                        }),
                );
            dialog
                .title(s::NEW_REPO_TITLE)
                .w(px(520.))
                .child(form.body(&weak, cx))
                .footer(footer)
        });
        name.update(cx, |i, cx| i.focus(window, cx));
    }

    /// Create (or Enter): closes the dialog, runs `git init` off the UI thread, makes the first
    /// commit (asking when it would take files already there), and opens the new repository.
    fn new_repo_go(&mut self, form: &NewRepo, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dir) = form.target(cx).filter(|_| !self.busy) else {
            return;
        };
        let name = form.branch.read(cx).value().trim().to_string();
        let readme = form.readme.get();
        window.close_dialog(cx);
        let (git, log) = (self.settings.git(), self.log.clone());
        self.busy = true;
        self.op_error = None;
        self.open_error = None;
        cx.spawn_in(window, async move |this, cx| {
            let target = dir.clone();
            // Whether it already holds files, and why a first commit failed (the repository is
            // made all the same).
            let result = async move {
                branch_ops::init_repo(&git, &target, &name, &log).await?;
                let files = branch_ops::has_files(&target);
                let first = match readme && !files {
                    true => {
                        let message = s::NEW_REPO_INITIAL_MESSAGE.get();
                        branch_ops::start_with_readme(&git, &target, message, &log).await
                    }
                    false => Ok(()),
                };
                Ok::<_, GitError>((files, first.err()))
            }
            .await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.busy = false;
                match result {
                    Ok((true, _)) => {
                        let d = dir.clone();
                        this.open(dir.clone(), cx);
                        this.confirm_as(
                            w,
                            cx,
                            ButtonVariant::Primary,
                            (s::NEW_REPO_COMMIT_TITLE.get(), s::NEW_REPO_COMMIT.get()),
                            s::NEW_REPO_COMMIT_DESC.to_string(),
                            move |this, _, cx| this.new_repo_first_commit(d.clone(), cx),
                        );
                    }
                    Ok((false, failed)) => {
                        this.open(dir.clone(), cx);
                        if let Some(e) = failed {
                            this.op_error = Some(error_text(&e));
                        }
                    }
                    Err(e) => {
                        let text = error_text(&e);
                        this.open_error = Some(text.clone());
                        this.op_error = Some(text);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The first commit the dialog offered: every file, "Initial commit", then a refresh.
    fn new_repo_first_commit(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let (git, log) = (self.settings.git(), self.log.clone());
        self.busy = true;
        cx.spawn(async move |this, cx| {
            let result = async move {
                branch_ops::first_commit(&git, &dir, s::NEW_REPO_INITIAL_MESSAGE.get(), &log).await
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                if let Err(e) = result {
                    this.op_error = Some(error_text(&e));
                }
                this.refresh(cx);
                cx.notify();
            });
        })
        .detach();
    }
}
