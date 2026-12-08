use super::*;

impl MuseWindow {
    pub(super) fn new_pool_tab(&self, tab: PoolTab, cx: &mut Context<Self>) -> AccountDialog {
        let mut dialog = AccountDialog::new(
            None,
            false,
            "",
            ProxyDraft {
                enabled: true,
                port: String::new(),
                ..Default::default()
            },
            cx,
        );
        dialog.proxy_endpoints = self.proxy_endpoint_labels();
        dialog.screen = Some(PoolScreen::List);
        dialog.tab = tab;
        dialog.transition = TransitionState::visible();
        dialog
    }

    pub(super) fn select_pool_tab(&mut self, tab: PoolTab, cx: &mut Context<Self>) {
        if !self
            .account_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.screen == Some(PoolScreen::List) && dialog.tab != tab)
        {
            return;
        }
        let mut previous = self.account_dialog.take().unwrap();
        let mut next = previous
            .parked
            .take()
            .map(|dialog| *dialog)
            .unwrap_or_else(|| self.new_pool_tab(tab, cx));
        next.proxy_endpoints = self.proxy_endpoint_labels();
        next.parked = Some(Box::new(previous));
        next.transition = TransitionState::entering();
        self.account_dialog = Some(next);
        cx.notify();
    }

    pub(super) fn pool_content(&self, _dialog: &AccountDialog, screen: PoolScreen) -> PoolScreen {
        screen
    }

    pub(super) fn render_pool_view(
        &self,
        screen: PoolScreen,
        dialog: &AccountDialog,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        // 弹窗显示期间继续绘制原列表实体，搜索和滚动位置不重建。
        let dialog = if screen == PoolScreen::List {
            dialog
        } else {
            dialog
                .parked
                .as_deref()
                .filter(|list| list.screen == Some(PoolScreen::List))
                .unwrap_or(dialog)
        };
        let width = if self.embedded_pool() {
            self.chrome_layout(window, Instant::now()).width
        } else {
            f32::from(window.viewport_size().width)
        };
        let narrow = width < 760.;
        let padding = if narrow { 16. } else { 28. };
        let total_nodes = self
            .workspace
            .subscriptions
            .iter()
            .map(|sub| sub.nodes.len())
            .sum::<usize>();
        let ready = self
            .workspace
            .subscriptions
            .iter()
            .flat_map(|sub| &sub.nodes)
            .filter(|node| node.selectable())
            .count();
        let summary = format!(
            "{} 个手动代理 · {} 个订阅节点可选",
            self.workspace.proxy_profiles.len(),
            ready
        );
        let header = div()
            .px(px(padding))
            .pt_5()
            .pb_4()
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .size(px(42.))
                    .flex_none()
                    .rounded_lg()
                    .bg(rgb(colors().selected))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(glyph("shield-check", 22., colors().blue)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .when(!self.embedded_pool(), |el| {
                        el.window_control_area(gpui::WindowControlArea::Drag)
                    })
                    .child(
                        div()
                            .text_size(px(23.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("代理池"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(colors().secondary))
                            .child(summary),
                    ),
            )
            .when(!self.embedded_pool(), |el| {
                el.child(icon_button(
                    "pool-close",
                    "x",
                    "返回账号设置",
                    true,
                    false,
                    cx.listener(|this, _, window, cx| {
                        this.finish_pool_window(cx);
                        window.remove_window();
                    }),
                ))
            });
        let body = {
            div()
                .flex_1()
                .min_h_0()
                .px(px(padding))
                .pb(px(padding))
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .h(px(42.))
                        .flex_none()
                        .border_b_1()
                        .border_color(rgb(colors().line))
                        .flex()
                        .gap_5()
                        .children(
                            [
                                (PoolTab::Subscriptions, "订阅节点", total_nodes),
                                (
                                    PoolTab::Manual,
                                    "手动代理",
                                    self.workspace.proxy_profiles.len(),
                                ),
                            ]
                            .map(|(tab, label, count)| {
                                let active = tab == dialog.tab;
                                keyboard_control(
                                    div().id(SharedString::from(format!("pool-tab-{label}"))),
                                )
                                .h_full()
                                .flex_none()
                                .px_1()
                                .flex()
                                .items_center()
                                .gap_2()
                                .cursor_pointer()
                                .relative()
                                .when(active, |el| {
                                    el.child(
                                        div()
                                            .absolute()
                                            .bottom_0()
                                            .left_0()
                                            .right_0()
                                            .h(px(2.))
                                            .bg(rgb(colors().blue)),
                                    )
                                })
                                .text_size(px(14.))
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(rgb(if active {
                                    colors().blue
                                } else {
                                    colors().secondary
                                }))
                                .child(label)
                                .child(
                                    div()
                                        .px_2()
                                        .py(px(2.))
                                        .rounded_md()
                                        .bg(rgb(if active {
                                            colors().selected
                                        } else {
                                            colors().fill
                                        }))
                                        .text_size(px(11.))
                                        .child(count.to_string()),
                                )
                                .on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.select_pool_tab(tab, cx)
                                    }),
                                )
                            }),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(
                            pool_lists::search_field("pool-search", dialog.proxy_search.clone())
                                .w(px(if narrow { 230. } else { 320. })),
                        )
                        .child(div().flex_1())
                        .when(dialog.tab == PoolTab::Manual, |el| {
                            el.child(dialog_button(
                                "pool-batch",
                                "批量导入",
                                ButtonKind::Secondary,
                                cx.listener(|this, _, window, cx| {
                                    this.show_proxy_pool_screen(PoolScreen::Batch, window, cx)
                                }),
                            ))
                        })
                        .child(dialog_button(
                            "pool-add",
                            if dialog.tab == PoolTab::Manual {
                                "添加代理"
                            } else {
                                "添加订阅"
                            },
                            ButtonKind::Primary,
                            cx.listener(|this, _, window, cx| {
                                let manual = this
                                    .account_dialog
                                    .as_ref()
                                    .is_some_and(|dialog| dialog.tab == PoolTab::Manual);
                                this.show_proxy_pool_screen(
                                    if manual {
                                        PoolScreen::Edit(None)
                                    } else {
                                        PoolScreen::AddSubscription
                                    },
                                    window,
                                    cx,
                                );
                            }),
                        )),
                )
                .child(if dialog.tab == PoolTab::Subscriptions {
                    self.render_subscriptions(dialog, narrow, cx)
                } else {
                    self.render_pool_list(dialog, narrow, cx)
                })
                .when(!dialog.message.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(if dialog.test_ok == Some(true) {
                                colors().blue
                            } else {
                                colors().danger
                            }))
                            .child(dialog.message.clone()),
                    )
                })
        };
        div()
            .id("pool-panel")
            .relative()
            .size_full()
            .bg(rgb(colors().canvas))
            .flex()
            .flex_col()
            .child(header)
            .child(crate::motion::animate(
                body,
                dialog.transition,
                self.motion_policy,
                MotionKind::Popover,
                3.,
            ))
    }

    fn render_pool_editor(
        &self,
        screen: PoolScreen,
        dialog: &AccountDialog,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (title, description, save_label, kind) = match screen {
            PoolScreen::AddSubscription => (
                "添加订阅",
                "读取节点后，选择需要的出口加入代理池。",
                "读取并添加",
                ButtonKind::Primary,
            ),
            PoolScreen::Edit(None) => (
                "添加手动代理",
                "填写连接信息，保存后即可在账号中选择。",
                "保存代理",
                ButtonKind::Primary,
            ),
            PoolScreen::Edit(Some(_)) => (
                "编辑手动代理",
                "保存网络变更后，使用此代理的账号会重新连接。",
                "保存更改",
                ButtonKind::Primary,
            ),
            PoolScreen::Batch => (
                "批量导入代理",
                "预览并检查导入结果，再确认添加。",
                "确认导入",
                ButtonKind::Primary,
            ),
            PoolScreen::Remove(_) => (
                "删除代理",
                "请确认需要移除的连接。",
                "确认删除",
                ButtonKind::Danger,
            ),
            PoolScreen::DeleteSubscription(_) => (
                "删除订阅",
                "请确认订阅和账号绑定的影响。",
                "删除订阅",
                ButtonKind::Danger,
            ),
            PoolScreen::List => unreachable!(),
        };
        let fields = div().flex().flex_col().gap_5();
        let fields = match screen {
            PoolScreen::AddSubscription => fields
                .child(dialog_field("订阅名称", dialog.name.clone()))
                .child(dialog_field("订阅地址", dialog.secret.clone()))
                .child(
                    div()
                        .px_3()
                        .py_3()
                        .rounded_md()
                        .bg(rgb(colors().fill))
                        .text_size(px(12.))
                        .line_height(px(20.))
                        .text_color(rgb(colors().secondary))
                        .child("支持 Clash YAML 或节点列表。订阅地址加密保存在本机。"),
                ),
            PoolScreen::Edit(_) => fields
                .child(dialog_field("代理名称", dialog.name.clone()))
                .child(self.render_proxy_form(dialog, cx)),
            PoolScreen::Batch => fields.child(self.render_proxy_batch(dialog, cx)),
            PoolScreen::Remove(_) => {
                fields.child(div().text_size(px(14.)).line_height(px(24.)).child(format!(
                    "删除「{}」后无法恢复。",
                    dialog.name.read(cx).text()
                )))
            }
            PoolScreen::DeleteSubscription(id) => {
                fields.child(div().text_size(px(14.)).line_height(px(24.)).child(format!(
                    "删除「{}」会移除其节点，绑定该订阅的账号将停止联网，直到重新选择出口。",
                    self.workspace
                        .subscriptions
                        .iter()
                        .find(|sub| sub.id == id)
                        .map(|sub| sub.name.as_str())
                        .unwrap_or_default()
                )))
            }
            PoolScreen::List => unreachable!(),
        };
        let busy = dialog.refresh.is_some()
            || (screen == PoolScreen::Batch
                && dialog
                    .batch
                    .as_ref()
                    .is_none_or(|batch| !batch.can_confirm()));
        let viewport = window.viewport_size();
        let preferred_height: f32 = match screen {
            PoolScreen::Edit(_) => 680.,
            PoolScreen::Batch => 640.,
            PoolScreen::AddSubscription => 430.,
            _ => 320.,
        };
        let preferred_width: f32 = if screen == PoolScreen::Batch {
            720.
        } else {
            620.
        };
        let card = div()
            .id("pool-operation-dialog")
            .track_focus(&dialog.form_focus)
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab" {
                    this.tab_account_field(event.keystroke.modifiers.shift, window, cx);
                }
            }))
            .w(px(
                preferred_width.min((f32::from(viewport.width) - 48.).max(280.))
            ))
            .h(px(
                preferred_height.min((f32::from(viewport.height) - 80.).max(240.))
            ))
            .min_h_0()
            .flex()
            .flex_col()
            .rounded_lg()
            .border_1()
            .border_color(rgb(colors().line))
            .bg(rgb(colors().panel))
            .shadow_lg()
            .child(
                div()
                    .p_5()
                    .flex_none()
                    .border_b_1()
                    .border_color(rgb(colors().line))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(19.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(keyboard_control(icon_button(
                                "pool-dialog-close",
                                "x",
                                "关闭弹窗",
                                true,
                                false,
                                cx.listener(|this, _, window, cx| {
                                    this.close_account_dialog(window, cx)
                                }),
                            ))),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(21.))
                            .text_color(rgb(colors().secondary))
                            .child(description),
                    ),
            )
            .child(
                div()
                    .id("pool-editor-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_5()
                    .child(fields)
                    .when(
                        !dialog.message.is_empty() && !matches!(screen, PoolScreen::Edit(_)),
                        |el| {
                            el.child(
                                div()
                                    .mt_4()
                                    .p_3()
                                    .rounded_md()
                                    .bg(rgb(colors().fill))
                                    .text_size(px(12.))
                                    .line_height(px(20.))
                                    .text_color(rgb(if dialog.test_ok == Some(true) {
                                        colors().blue
                                    } else {
                                        colors().danger
                                    }))
                                    .child(dialog.message.clone()),
                            )
                        },
                    ),
            )
            .child(
                div()
                    .px_5()
                    .py_4()
                    .flex_none()
                    .border_t_1()
                    .border_color(rgb(colors().line))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.))
                            .text_color(rgb(colors().secondary))
                            .child("Ctrl+Enter 确认 · Esc 关闭"),
                    )
                    .child(
                        dialog_button(
                            "pool-cancel",
                            "取消",
                            ButtonKind::Secondary,
                            cx.listener(|this, _, window, cx| {
                                this.close_account_dialog(window, cx)
                            }),
                        )
                        .track_focus(&dialog.cancel_focus),
                    )
                    .child(if busy {
                        disabled_button(if dialog.refresh.is_some() {
                            "正在读取…"
                        } else {
                            save_label
                        })
                    } else {
                        dialog_button(
                            "pool-save",
                            save_label,
                            kind,
                            cx.listener(|this, _, window, cx| this.save_account_dialog(window, cx)),
                        )
                        .track_focus(&dialog.save_focus)
                        .into_any_element()
                    }),
            );
        card
    }

    pub(in crate::ui) fn render_pool_modal(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.account_dialog.as_ref().filter(|dialog| {
            dialog
                .screen
                .is_some_and(|screen| screen != PoolScreen::List)
        })?;
        let transition = dialog.transition;
        let overlay = div()
            .id("pool-modal-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_account_dialog(window, cx);
                }),
            )
            .child(crate::motion::fade(
                div().absolute().inset_0().bg(rgba(0x18181B47)),
                transition,
                self.motion_policy,
            ))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(crate::motion::animate(
                        self.render_pool_editor(dialog.screen.unwrap(), dialog, window, cx),
                        transition,
                        self.motion_policy,
                        MotionKind::Modal,
                        8.,
                    )),
            )
            .when(transition.is_exiting(), |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                )
            });
        Some(overlay.into_any_element())
    }
}
