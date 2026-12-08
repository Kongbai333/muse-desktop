use super::chrome::glyph;
use super::*;
use crate::studio::Mode;

impl MuseWindow {
    pub(super) fn render_studio_workspace(
        &self,
        available: f32,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        // 历史记录常驻第二栏，参数集中在输入区，给作品留出完整的第三栏。
        let history_width = if available >= 800. { 236. } else { 208. };
        let content_width = (available - history_width).max(280.);
        let composer_width = (content_width - 48.).clamp(240., 900.);
        let entries = self
            .studio
            .entries
            .iter()
            .filter(|entry| entry.mode != Mode::Chat && entry.conversation == self.studio.active)
            .collect::<Vec<_>>();
        let mut results = div().flex_1().min_h_0().w_full().flex().flex_col();
        if entries.is_empty() {
            results = results
                .items_center()
                .justify_center()
                .px_5()
                .gap_4()
                .child(
                    div()
                        .size(px(56.))
                        .rounded(px(16.))
                        .bg(rgb(colors().selected))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(glyph("image", 26., colors().blue)),
                )
                .child(
                    div()
                        .text_size(px(22.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("让下一个想法，成为作品"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(colors().muted))
                        .child("描述画面，选择账号，开始创作。"),
                );
        } else {
            results = results.child(
                div()
                    .id("studio-results")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.studio.scroll)
                    .child(
                        div().p_5().flex().flex_col().gap_3().children(
                            entries.iter().map(|entry| {
                                self.render_studio_entry(entry, content_width - 40., cx)
                            }),
                        ),
                    ),
            );
        }
        let mut workspace = div()
            .id("studio-workspace")
            .relative()
            .size_full()
            .flex()
            .bg(rgb(colors().canvas))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_studio_panels(window, cx)),
            )
            .child(self.render_conversation_list(history_width, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(54.))
                            .px_5()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap_2()
                            .border_b_1()
                            .border_color(rgb(colors().line))
                            .child(glyph("image", 17., colors().blue))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(self.studio.title(self.studio.active)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(colors().muted))
                                    .child("创作工作室"),
                            ),
                    )
                    .child(results)
                    .child(
                        div()
                            .w_full()
                            .flex_none()
                            .flex()
                            .justify_center()
                            .px_5()
                            .pb_4()
                            .pt_2()
                            .child(self.render_studio_composer(composer_width, window, cx)),
                    ),
            );
        if let Some(menu) = self.render_studio_entry_menu(cx) {
            workspace = workspace.child(menu);
        }
        workspace
    }
}
