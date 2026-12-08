use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum LocaleField {
    Language,
    Timezone,
}

impl LocaleField {
    fn id(self) -> &'static str {
        match self {
            Self::Language => "account-language",
            Self::Timezone => "account-timezone",
        }
    }

    fn options(self) -> &'static [&'static str] {
        match self {
            Self::Language => muse_core::BROWSER_LANGUAGES,
            Self::Timezone => muse_core::BROWSER_TIMEZONES,
        }
    }

    fn input(self, dialog: &AccountDialog) -> &Entity<TextInput> {
        match self {
            Self::Language => &dialog.language,
            Self::Timezone => &dialog.timezone,
        }
    }

    fn focus(self, dialog: &AccountDialog) -> &FocusHandle {
        match self {
            Self::Language => &dialog.language_focus,
            Self::Timezone => &dialog.timezone_focus,
        }
    }

    fn label(self, value: &str) -> String {
        match value {
            "" => "跟随系统".into(),
            "zh-CN" => "简体中文 · zh-CN".into(),
            "zh-TW" => "繁體中文 · zh-TW".into(),
            "en-US" => "English · en-US".into(),
            "en-GB" => "English · en-GB".into(),
            "ja-JP" => "日本語 · ja-JP".into(),
            "ko-KR" => "한국어 · ko-KR".into(),
            "de-DE" => "Deutsch · de-DE".into(),
            "fr-FR" => "Français · fr-FR".into(),
            "es-ES" => "Español · es-ES".into(),
            "pt-BR" => "Português · pt-BR".into(),
            "UTC" => "协调世界时 · UTC".into(),
            "Asia/Shanghai" => "中国标准时间 · 上海".into(),
            "Asia/Hong_Kong" => "香港 · Asia/Hong_Kong".into(),
            "Asia/Taipei" => "台北 · Asia/Taipei".into(),
            "Asia/Tokyo" => "东京 · Asia/Tokyo".into(),
            "Asia/Singapore" => "新加坡 · Asia/Singapore".into(),
            "America/New_York" => "纽约 · America/New_York".into(),
            "America/Chicago" => "芝加哥 · America/Chicago".into(),
            "America/Los_Angeles" => "洛杉矶 · America/Los_Angeles".into(),
            "Europe/London" => "伦敦 · Europe/London".into(),
            "Europe/Berlin" => "柏林 · Europe/Berlin".into(),
            "Australia/Sydney" => "悉尼 · Australia/Sydney".into(),
            _ => value.into(),
        }
    }
}

impl MuseWindow {
    pub(super) fn close_locale_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((field, state)) = self
            .account_dialog
            .as_mut()
            .and_then(|d| d.locale_menu.as_mut())
        else {
            return;
        };
        let Some(generation) = state.begin_exit() else {
            return;
        };
        let field = *field;
        if let Some(dialog) = self.account_dialog.as_ref()
            && field.focus(dialog).contains_focused(window, cx)
        {
            window.focus(field.focus(dialog));
        }
        self.schedule_overlay_removal(
            MotionKind::Popover,
            generation,
            window,
            cx,
            |this, generation, _, cx| {
                if let Some(dialog) = this.account_dialog.as_mut()
                    && dialog
                        .locale_menu
                        .is_some_and(|(_, state)| state.finish_exit(generation))
                {
                    dialog.locale_menu = None;
                    cx.notify();
                }
            },
        );
    }

    fn toggle_locale_menu(
        &mut self,
        field: LocaleField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.account_dialog.as_ref().is_some_and(|d| {
            d.locale_menu
                .is_some_and(|(current, state)| current == field && !state.is_exiting())
        }) {
            self.close_locale_menu(window, cx);
        } else if let Some(dialog) = self.account_dialog.as_mut() {
            dialog.picking = false;
            dialog.network_transition = None;
            dialog.locale_menu = Some((field, TransitionState::entering()));
            window.focus(field.focus(dialog));
            cx.notify();
        }
    }

    pub(super) fn render_locale_field(
        &self,
        field: LocaleField,
        dialog: &AccountDialog,
        cx: &Context<Self>,
    ) -> Div {
        let value = field.input(dialog).read(cx).text();
        let menu = dialog.locale_menu.filter(|(current, _)| *current == field);
        let open = menu.is_some_and(|(_, state)| !state.is_exiting());
        let control = keyboard_control(div().id(field.id()))
            .track_focus(field.focus(dialog))
            .relative()
            .w_full()
            .h(px(38.))
            .px_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(if open { colors().blue } else { colors().line }))
            .bg(rgb(colors().panel))
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .hover(|style| style.bg(rgb(colors().fill)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .child(field.label(&value)),
            )
            .child(glyph("chevron-down", 13., colors().secondary))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(
                cx.listener(move |this, _, window, cx| this.toggle_locale_menu(field, window, cx)),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "up" | "down" => {
                        if let Some(dialog) = this.account_dialog.as_mut() {
                            let options = std::iter::once("")
                                .chain(field.options().iter().copied())
                                .collect::<Vec<_>>();
                            let current = field.input(dialog).read(cx).text();
                            let index = options
                                .iter()
                                .position(|item| *item == current)
                                .unwrap_or(0);
                            let next = if event.keystroke.key == "up" {
                                index.saturating_sub(1)
                            } else {
                                (index + 1).min(options.len() - 1)
                            };
                            field
                                .input(dialog)
                                .update(cx, |input, cx| input.set_text(options[next], cx));
                            cx.notify();
                        }
                        cx.stop_propagation();
                    }
                    _ => {}
                }
            }));

        // 延迟绘制到表单之上，避免滚动容器裁掉下拉项；贴近窗口边缘时自动翻转。
        let control =
            control.when_some(menu, |element, (_, transition)| {
                let popup =
                    div()
                        .id(SharedString::from(format!("{}-options", field.id())))
                        .w(px(270.))
                        .max_h(px(220.))
                        .overflow_y_scroll()
                        .p_1()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgb(colors().line))
                        .bg(rgb(colors().panel))
                        .shadow_lg()
                        .occlude()
                        .flex()
                        .flex_col()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .children(
                            std::iter::once("")
                                .chain(field.options().iter().copied())
                                .enumerate()
                                .map(|(index, option)| {
                                    let selected = option == value;
                                    keyboard_control(div().id(SharedString::from(format!(
                                        "{}-option-{index}",
                                        field.id()
                                    ))))
                                    .h(px(32.))
                                    .flex_none()
                                    .px_2()
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_size(px(12.))
                                    .cursor_pointer()
                                    .when(selected, |e| {
                                        e.bg(rgb(colors().selected)).text_color(rgb(colors().blue))
                                    })
                                    .hover(|s| s.bg(rgb(colors().fill_hover)))
                                    .child(div().flex_1().child(field.label(option)))
                                    .when(selected, |e| {
                                        e.child(glyph("circle-check", 13., colors().blue))
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        if transition.is_exiting() {
                                            return;
                                        }
                                        if let Some(dialog) = this.account_dialog.as_mut() {
                                            field
                                                .input(dialog)
                                                .update(cx, |input, cx| input.set_text(option, cx));
                                            dialog.message.clear();
                                            window.focus(field.focus(dialog));
                                        }
                                        this.close_locale_menu(window, cx);
                                    }))
                                }),
                        );
                element.child(
                    deferred(anchored().offset(point(px(0.), px(42.))).child(
                        crate::motion::animate(
                            popup,
                            transition,
                            self.motion_policy,
                            MotionKind::Popover,
                            3.,
                        ),
                    ))
                    .with_priority(2),
                )
            });
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(field_label(match field {
                LocaleField::Language => "浏览器默认语言",
                LocaleField::Timezone => "时区",
            }))
            .child(control)
    }
}
