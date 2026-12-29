//! The graph's right-click menu for a commit.

use super::*;

/// The right-click menu on a commit row: copy, create branch or tag here, checkout, then the
/// history operations (`history::commit_history_items`).
pub(super) fn commit_menu(
    weak: WeakEntity<Tab>,
    id: String,
    subject: String,
    is_head: bool,
    is_root: bool,
    marked: usize,
    github: Option<String>,
) -> impl Fn(
    gpui_kit::component::menu::PopupMenu,
    &mut Window,
    &mut Context<gpui_kit::component::menu::PopupMenu>,
) -> gpui_kit::component::menu::PopupMenu
+ 'static {
    // The everyday items at the top; related actions grouped into submenus (Reset, Rebase,
    // Compare, Tag, Patch, Bisect, Copy), every item with an icon (maintainer, 2026-12-16).
    move |menu, window, cx| {
        let action =
            |label: &'static str, f: fn(&mut Tab, String, &mut Window, &mut Context<Tab>)| {
                commit_action(&weak, label, &id, f)
            };
        let menu = menu
            .item(action(s::CREATE_BRANCH_HERE.get(), Tab::create_branch_at))
            .item(action(s::CHECKOUT_DETACHED.get(), Tab::checkout_commit))
            .item(action(s::CHERRY_PICK_MENU.get(), Tab::cherry_pick).disabled(is_head))
            .item(action(s::REVERT_MENU.get(), Tab::revert_commit))
            .item(if is_head {
                action(s::EDIT_MESSAGE_MENU.get(), Tab::edit_message)
            } else {
                action(s::EDIT_MESSAGE_MENU.get(), Tab::reword_older)
            });
        let menu = rebase::commit_marked_items(menu, &weak, marked).separator();
        let (w, i) = (weak.clone(), id.clone());
        let menu = crate::ui::menus::sub(menu, s::RESET_MENU.get(), window, cx, move |m, _, _| {
            history::reset_items(m, &w, &i)
        });
        let (w, i) = (weak.clone(), id.clone());
        let menu =
            crate::ui::menus::sub(menu, s::REBASE_SUBMENU.get(), window, cx, move |m, _, _| {
                let m = m.item(
                    commit_action(&w, s::REBASE_CURRENT_ONTO.get(), &i, Tab::rebase_onto)
                        .disabled(is_head),
                );
                rebase::commit_rebase_items(m, &w, &i, is_head, is_root).item(commit_action(
                    &w,
                    s::DROP_MENU.get(),
                    &i,
                    Tab::drop_commit,
                ))
            });
        let (w, i) = (weak.clone(), id.clone());
        let menu = crate::ui::menus::sub(
            menu,
            s::COMPARE_SUBMENU.get(),
            window,
            cx,
            move |m, _, _| {
                let m = m
                    .item(commit_action(
                        &w,
                        s::COMPARE_WITH_CURRENT.get(),
                        &i,
                        Tab::compare_with_current,
                    ))
                    .item(commit_action(
                        &w,
                        s::COMPARE_MENU.get(),
                        &i,
                        Tab::compare_with_worktree,
                    ));
                explore::commit_explore_items(m, &w, &i)
            },
        );
        let (w, i) = (weak.clone(), id.clone());
        let menu = crate::ui::menus::sub(menu, s::TAG_SUBMENU.get(), window, cx, move |m, _, _| {
            m.item(commit_action(
                &w,
                s::CREATE_TAG_HERE.get(),
                &i,
                |t, id, w, cx| t.create_tag_at(id, false, w, cx),
            ))
            .item(commit_action(
                &w,
                s::CREATE_ANNOTATED_TAG_HERE.get(),
                &i,
                |t, id, w, cx| t.create_tag_at(id, true, w, cx),
            ))
        });
        let (w, i) = (weak.clone(), id.clone());
        let menu =
            crate::ui::menus::sub(menu, s::PATCH_SUBMENU.get(), window, cx, move |m, _, _| {
                history::patch_items(m, &w, &i)
            });
        let (w, i) = (weak.clone(), id.clone());
        let menu =
            crate::ui::menus::sub(menu, s::BISECT_SUBMENU.get(), window, cx, move |m, _, _| {
                history::bisect_items(m, &w, &i)
            });
        let menu = menu
            .item(action(s::WT_CREATE.get(), |t, id, w, cx| {
                t.create_worktree(id, None, w, cx)
            }))
            .separator();
        let (full, subject) = (id.clone(), subject.clone());
        let link = history::commit_link(github.clone(), &id);
        crate::ui::menus::sub(menu, s::COPY_SUBMENU.get(), window, cx, move |m, _, _| {
            let copy = |label: &'static str, text: Option<String>| {
                crate::ui::menus::item(label)
                    .disabled(text.is_none())
                    .on_click(move |_, _, cx| {
                        if let Some(t) = &text {
                            cx.write_to_clipboard(ClipboardItem::new_string(t.clone()))
                        }
                    })
            };
            let short = full.get(..8).unwrap_or(&full).to_string();
            m.item(copy(s::COPY_SHA.get(), Some(full.clone())))
                .item(copy(s::COPY_SHORT_SHA.get(), Some(short)))
                .item(copy(s::COPY_SUBJECT.get(), Some(subject.clone())))
                .item(copy(s::COPY_COMMIT_LINK.get(), link.clone()))
        })
    }
}
