use super::chrome::{glyph, icon_button, keyboard_control};
use super::*;
use crate::shell_state::Page;

// 版本入口只打开项目仓库，应用不再检查或下载在线更新。
const SOURCE_REPOSITORY_URL: &str = "https://github.com/Kongbai333/muse-desktop";

impl MuseWindow {
    pub(super) fn shell_page(&self) -> Page {
        if !self.show_start_page {
            Page::Browser
        } else if self.shell.page == Page::Proxies {
            self.shell.page
        } else if self.canvas_open {
            Page::Canvas
        } else {
            Page::Studio
        }
    }

    pub(super) fn navigate_shell(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.transfer_commit_pending() || self.has_browser_overlay() {
            return;
        }
        if self.shell_page() == Page::Canvas && self.canvas_gallery.editor {
            self.request_canvas_leave((page != Page::Canvas).then_some(page), window, cx);
            return;
        }
        if page == self.shell_page() {
            return;
        }
        if page == Page::Proxies
            && let Some(pool) = self.pool_window
        {
            cx.defer(move |cx| {
                let _ = pool.update(cx, |_, window, _| window.activate_window());
            });
            return;
        }
        self.capture_page_zoom();
        self.clear_account_detail(cx);
        if self.shell_page() == Page::Proxies {
            self.park_embedded_pool();
        }
        self.shell.page = page;
        self.show_start_page = page != Page::Browser;
        self.canvas_open = page == Page::Canvas;
        self.inspector_open = false;
        if page == Page::Proxies {
            self.enter_embedded_pool(window, cx);
        }
        if page == Page::Canvas {
            self.canvas_gallery.editor = false;
            self.ensure_canvas_library(cx);
        }
        self.navigation_transition = TransitionState::entering();
        self.animate_chrome_layout(window, cx);
        self.sync_canvas(window);
        window.focus(&self.focus);
        cx.notify();
    }

    pub(super) fn focus_account_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_browser_overlay() {
            return;
        }
        if self.shell_page() != Page::Browser {
            self.navigate_shell(Page::Browser, window, cx);
        }
        if let Some(identity) = self.workspace.active_browser_identity()
            && let Some(view) = self.browsers.view(identity.tab_id)
        {
            let _ = view.focus_parent();
        }
        self.account_search
            .update(cx, |input, cx| input.focus_and_select(window, cx));
        cx.notify();
    }

    pub(super) fn shell_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.has_browser_overlay() {
            return false;
        }
        if key.modifiers.control
            && key.key == "k"
            && matches!(self.shell_page(), Page::Browser | Page::Studio)
        {
            if self.shell_page() == Page::Studio {
                window.focus(&self.focus);
                self.toggle_studio_panel(super::studio_ui::StudioPanel::Picker, window, cx);
            } else {
                self.focus_account_search(window, cx);
            }
            return true;
        }
        if !self.show_start_page
            && key.modifiers.alt
            && !key.modifiers.control
            && let Ok(index) = key.key.parse::<usize>()
            && (1..=9).contains(&index)
        {
            self.select_shell_account_number(index, window, cx);
            return true;
        }
        if key.key == "enter" && self.account_search.read(cx).is_focused(window) {
            let id = self.filtered_shell_accounts(cx).first().map(|a| a.id);
            if let Some(id) = id {
                self.select_account(id, window, cx);
            }
            return true;
        }
        false
    }

    pub(super) fn shell_account_route(&self, a: &muse_core::Account) -> String {
        a.network
            .proxy_id()
            .and_then(|id| self.workspace.proxy_profile(id))
            .map(|p| p.name.clone())
            .unwrap_or_else(|| a.network.label().to_owned())
    }

    pub(super) fn prepare_shell_motion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.retarget_panel_layout(self.motion_policy.duration(MotionKind::Layout));
        self.navigation_selection.retarget(
            self.shell_page().index() as f32 * 44.,
            now,
            self.motion_policy.duration(MotionKind::Layout),
        );
        // 分组内容按高度展开，选中背景使用相同布局数据，跨分组切换不会偏位。
        let targets = self
            .shell_account_sections(cx)
            .iter()
            .map(|section| {
                (
                    section.id,
                    if section.collapsed {
                        0.
                    } else {
                        section.accounts.len() as f32 * super::account_cards::ACCOUNT_ROW_STRIDE
                    },
                )
            })
            .collect::<Vec<_>>();
        self.account_section_motion
            .retain(|id, _| targets.iter().any(|(current, _)| id == current));
        for (id, target) in targets {
            self.account_section_motion
                .entry(id)
                .or_insert_with(|| crate::motion::MotionValue::new(target, target, now, None))
                .retarget(
                    target,
                    now,
                    self.motion_policy.duration(MotionKind::Popover),
                );
        }
        let selected = self.workspace.active_account_id();
        if let Some(offset) = selected.and_then(|id| self.shell_account_offset(id, cx, now)) {
            let duration = self
                .account_selection_ready
                .then(|| self.motion_policy.duration(MotionKind::Modal))
                .flatten();
            self.account_selection.retarget(offset, now, duration);
            self.account_selection_ready = true;
        } else {
            self.account_selection_ready = false;
        }
        if self.navigation_motion.is_animating(now)
            || self.navigation_selection.is_animating(now)
            || self.account_selection.is_animating(now)
            || self
                .account_section_motion
                .values()
                .any(|motion| motion.is_animating(now))
            || crate::theme::theme_animating()
        {
            window.request_animation_frame();
        }
    }

    pub(super) fn render_shell_navigation(&self, width: f32, cx: &Context<Self>) -> Div {
        let expanded = width >= 128.;
        let active = self.shell_page();
        let mut entries = div().relative().flex().flex_col().gap(px(4.)).child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(self.navigation_selection.value_at(Instant::now())))
                .h(px(40.))
                .rounded(px(7.))
                .bg(rgb(colors().selected)),
        );
        for page in Page::ALL {
            let selected = page == active;
            entries = entries.child(
                keyboard_control(div().id(SharedString::from(format!("shell-{:?}", page))))
                    .relative()
                    .h(px(40.))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(if expanded { 10. } else { 0. }))
                    .when(!expanded, |e| e.justify_center())
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(!selected, |e| e.hover(|s| s.bg(rgb(colors().fill_hover))))
                    .text_color(rgb(if selected {
                        colors().blue
                    } else {
                        colors().secondary
                    }))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(glyph(
                        page.icon(),
                        18.,
                        if selected {
                            colors().blue
                        } else {
                            colors().secondary
                        },
                    ))
                    .when(expanded, |e| e.child(div().flex_1().child(page.label())))
                    .when(expanded && page == Page::Browser, |e| {
                        e.child(
                            div()
                                .text_size(px(11.))
                                .child(self.workspace.accounts.len().to_string()),
                        )
                    })
                    .tooltip(move |_, cx| {
                        cx.new(|_| super::chrome::AccountHint(page.label().into()))
                            .into()
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.navigate_shell(page, window, cx)
                    })),
            );
        }
        div()
            .w(px(width))
            .h_full()
            .flex_none()
            .overflow_hidden()
            .bg(rgb(colors().panel))
            .border_r_1()
            .border_color(rgb(colors().line))
            .flex()
            .flex_col()
            .px(px(9.))
            .pt(px(16.))
            .pb(px(12.))
            .when(expanded, |e| {
                e.child(
                    div()
                        .h(px(30.))
                        .pl_2()
                        .text_size(px(11.))
                        .text_color(rgb(colors().muted))
                        .child("工作空间"),
                )
            })
            .child(entries)
            .child(div().flex_1())
            .child(
                div()
                    .flex_none()
                    .mb_2()
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(!expanded, |el| el.flex_col())
                    .child(
                        keyboard_control(div().id("shell-source"))
                            .h(px(30.))
                            .px_2()
                            .rounded_md()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(expanded, |el| el.flex_1())
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(colors().fill_hover)))
                            .child(glyph("external-link", 15., colors().secondary))
                            .when(expanded, |el| {
                                el.child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(rgb(colors().secondary))
                                        .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                                )
                            })
                            .tooltip(|_, cx| {
                                cx.new(|_| {
                                    super::chrome::AccountHint("打开 Muse Desktop 开源仓库".into())
                                })
                                .into()
                            })
                            .on_click(|_, _, cx| cx.open_url(SOURCE_REPOSITORY_URL)),
                    )
                    .child(icon_button(
                        "shell-open-data",
                        "folder",
                        "打开资料目录",
                        true,
                        false,
                        cx.listener(|this, _, _, cx| cx.reveal_path(&this.data_dir)),
                    )),
            )
            .when(expanded, |e| e.child(self.render_theme_switch(cx)))
            .when(!expanded, |e| {
                e.child(icon_button(
                    "nav-theme",
                    "sun",
                    "切换亮暗主题",
                    true,
                    false,
                    cx.listener(|this, _, window, cx| {
                        let next = if this.display.theme == muse_core::ThemeMode::Light {
                            muse_core::ThemeMode::Dark
                        } else {
                            muse_core::ThemeMode::Light
                        };
                        this.set_theme(Some(next), window, cx);
                    }),
                ))
            })
    }
}
