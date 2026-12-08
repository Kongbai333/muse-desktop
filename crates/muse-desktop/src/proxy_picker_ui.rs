use super::*;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum NetworkFilter {
    #[default]
    All,
    Manual,
    Subscription,
}

struct NetworkChoice {
    route: RouteChoice,
    name: String,
    group: String,
    detail: String,
    protocol: String,
    enabled: bool,
}

impl MuseWindow {
    fn network_choices(&self, dialog: &AccountDialog) -> Vec<NetworkChoice> {
        let mut choices = vec![NetworkChoice {
            route: RouteChoice::System,
            name: "系统网络".into(),
            group: "默认连接".into(),
            detail: "沿用电脑当前的网络设置".into(),
            protocol: "SYSTEM".into(),
            enabled: true,
        }];
        if dialog.route == RouteChoice::Legacy {
            choices.push(NetworkChoice {
                route: RouteChoice::Legacy,
                name: "原有代理".into(),
                group: "当前绑定".into(),
                detail: "保留此账号原来的网络连接".into(),
                protocol: "LEGACY".into(),
                enabled: true,
            });
        }
        for profile in &self.workspace.proxy_profiles {
            let count = proxy_pool::references(&self.workspace, profile.id).len();
            choices.push(NetworkChoice {
                route: RouteChoice::Pool(profile.id),
                name: profile.name.clone(),
                group: "手动代理".into(),
                detail: format!(
                    "{} · {count} 个账号使用",
                    dialog
                        .proxy_endpoints
                        .get(&profile.id)
                        .map(String::as_str)
                        .unwrap_or("手动代理")
                ),
                protocol: profile.protocol.to_ascii_uppercase(),
                enabled: true,
            });
        }
        for sub in &self.workspace.subscriptions {
            for node in &sub.nodes {
                let current = dialog.route == RouteChoice::Node(node.id);
                if !node.selectable() && !current {
                    continue;
                }
                let count = self.workspace.accounts.iter().filter(|account| {
                    matches!(account.network, muse_core::AccountNetwork::SubscriptionNode { node_id, .. } if node_id == node.id)
                }).count();
                choices.push(NetworkChoice {
                    route: RouteChoice::Node(node.id),
                    name: node.name.clone(),
                    group: sub.name.clone(),
                    protocol: node.protocol.to_ascii_uppercase(),
                    enabled: node.selectable(),
                    detail: if node.selectable() {
                        format!("{count} 个账号使用")
                    } else if node.revision.is_some() {
                        "未加入代理池 · 当前绑定保留".into()
                    } else {
                        "节点不可用，请重新选择".into()
                    },
                });
            }
        }
        if !choices.iter().any(|choice| choice.route == dialog.route) {
            choices.push(NetworkChoice {
                route: dialog.route,
                name: "原连接不可用".into(),
                group: "当前绑定".into(),
                detail: "请重新选择网络连接".into(),
                protocol: "—".into(),
                enabled: false,
            });
        }
        choices
    }

    fn matching_networks(&self, dialog: &AccountDialog, cx: &App) -> Vec<NetworkChoice> {
        let query = dialog.proxy_search.read(cx).text().trim().to_lowercase();
        self.network_choices(dialog)
            .into_iter()
            .filter(|choice| {
                let category = match dialog.network_filter {
                    NetworkFilter::All => true,
                    NetworkFilter::Manual => {
                        matches!(choice.route, RouteChoice::Pool(_) | RouteChoice::Legacy)
                    }
                    NetworkFilter::Subscription => matches!(choice.route, RouteChoice::Node(_)),
                };
                category
                    && (query.is_empty()
                        || format!(
                            "{} {} {} {}",
                            choice.name, choice.group, choice.protocol, choice.detail
                        )
                        .to_lowercase()
                        .contains(&query))
            })
            .collect()
    }

    pub(super) fn toggle_network_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .account_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.picking)
        {
            self.close_network_picker(window, cx);
            return;
        }
        let (selected, offset) = self
            .account_dialog
            .as_ref()
            .map(|dialog| {
                let choices = self.network_choices(dialog);
                let selected = choices
                    .iter()
                    .position(|choice| choice.route == dialog.route)
                    .unwrap_or(0);
                let mut offset: f32 = 0.;
                let mut previous = "";
                for choice in choices.iter().take(selected + 1) {
                    if previous != choice.group {
                        offset += 28.;
                        previous = &choice.group;
                    }
                    offset += 56.;
                }
                (selected, (offset - 180.).max(0.))
            })
            .unwrap_or((0, 0.));
        if let Some(dialog) = self.account_dialog.as_mut() {
            dialog.picking = true;
            dialog.locale_menu = None;
            dialog.network_filter = NetworkFilter::All;
            dialog.network_cursor = selected;
            dialog.proxy_scroll.set_offset(point(px(0.), -px(offset)));
            dialog.network_transition = Some(TransitionState::entering());
            dialog
                .proxy_search
                .update(cx, |input, cx| input.set_text("", cx));
            dialog.proxy_search_revision = dialog.proxy_search.read(cx).revision();
            window.focus(&dialog.proxy_search.read(cx).focus_handle(cx));
        }
        cx.notify();
    }

    pub(super) fn close_network_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.account_dialog.as_mut().filter(|dialog| dialog.picking) else {
            return;
        };
        dialog.picking = false;
        if dialog.network_focus.contains_focused(window, cx) {
            window.focus(&dialog.network_focus);
        }
        let Some(generation) = dialog
            .network_transition
            .as_mut()
            .and_then(|state| state.begin_exit())
        else {
            return;
        };
        self.schedule_overlay_removal(
            MotionKind::Popover,
            generation,
            window,
            cx,
            |this, generation, _, cx| {
                if let Some(dialog) = this.account_dialog.as_mut()
                    && dialog
                        .network_transition
                        .is_some_and(|state| state.finish_exit(generation))
                {
                    dialog.network_transition = None;
                    cx.notify();
                }
            },
        );
    }

    fn choose_network(&mut self, route: RouteChoice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.account_dialog.as_ref().filter(|dialog| dialog.picking) else {
            return;
        };
        if !self
            .network_choices(dialog)
            .iter()
            .any(|choice| choice.route == route && choice.enabled)
        {
            return;
        }
        if let Some(dialog) = self.account_dialog.as_mut() {
            dialog.route = route;
            dialog.message.clear();
            window.focus(&dialog.network_focus);
        }
        self.close_network_picker(window, cx);
    }

    fn network_picker_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event.keystroke.key.as_str(), "up" | "down") {
            return;
        }
        let Some(dialog) = self.account_dialog.as_ref().filter(|dialog| dialog.picking) else {
            return;
        };
        let choices = self.matching_networks(dialog, cx);
        let selectable = choices
            .iter()
            .enumerate()
            .filter(|(_, choice)| choice.enabled)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        if selectable.is_empty() {
            return;
        }
        let current = selectable
            .iter()
            .position(|index| *index == dialog.network_cursor)
            .unwrap_or(0);
        let next = if event.keystroke.key == "up" {
            current.saturating_sub(1)
        } else {
            (current + 1).min(selectable.len() - 1)
        };
        let index = selectable[next];
        let mut offset: f32 = 0.;
        let mut previous = "";
        for choice in choices.iter().take(index + 1) {
            if choice.group != previous {
                offset += 28.;
                previous = &choice.group;
            }
            offset += 56.;
        }
        if let Some(dialog) = self.account_dialog.as_mut() {
            dialog.network_cursor = index;
            dialog
                .proxy_scroll
                .set_offset(point(px(0.), -px((offset - 180.).max(0.))));
        }
        window.refresh();
        cx.stop_propagation();
        cx.notify();
    }

    fn accept_network_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.account_dialog.as_ref().filter(|dialog| dialog.picking)
            && let Some(choice) = self
                .matching_networks(dialog, cx)
                .get(dialog.network_cursor)
        {
            let route = choice.route;
            self.choose_network(route, window, cx);
        }
        cx.stop_propagation();
    }

    pub(super) fn render_dialog_network(
        &self,
        dialog: &AccountDialog,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let choices = self.network_choices(dialog);
        let current = choices
            .iter()
            .find(|choice| choice.route == dialog.route)
            .expect("current connection");
        let icon = if dialog.route == RouteChoice::System {
            "world"
        } else {
            "shield-check"
        };
        let width = (f32::from(window.viewport_size().width) - 96.).clamp(260., 568.);
        let anchor = dialog.network_anchor.clone();
        let control = keyboard_control(div().id("network-select"))
            .track_focus(&dialog.network_focus)
            .relative()
            .child(
                canvas(
                    move |bounds, window, _| {
                        if anchor.get() != Some(bounds) {
                            anchor.set(Some(bounds));
                            window.request_animation_frame();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .w_full()
            .h(px(66.))
            .px_3()
            .rounded_lg()
            .border_1()
            .border_color(rgb(if dialog.picking {
                colors().blue
            } else {
                colors().line
            }))
            .bg(rgb(colors().panel))
            .flex()
            .items_center()
            .gap_3()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(colors().fill_hover)))
            .child(
                div()
                    .size(px(36.))
                    .flex_none()
                    .rounded_lg()
                    .bg(rgb(colors().selected))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(glyph(icon, 18., colors().blue)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(current.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(if current.enabled {
                                colors().secondary
                            } else {
                                colors().attention
                            }))
                            .child(format!("{} · {}", current.group, current.detail)),
                    ),
            )
            .child(glyph("chevron-down", 15., colors().secondary))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| this.toggle_network_picker(window, cx)))
            .when_some(dialog.network_transition, |control, transition| {
                let choices = self.matching_networks(dialog, cx);
                let mut list = div()
                    .id("network-choice-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&dialog.proxy_scroll)
                    .p_1()
                    .flex()
                    .flex_col();
                let mut previous = String::new();
                for (index, choice) in choices.iter().enumerate() {
                    if choice.group != previous {
                        previous = choice.group.clone();
                        list = list.child(
                            div()
                                .h(px(28.))
                                .flex_none()
                                .px_3()
                                .flex()
                                .items_center()
                                .text_size(px(12.))
                                .text_color(rgb(colors().secondary))
                                .font_weight(FontWeight::MEDIUM)
                                .child(previous.clone()),
                        );
                    }
                    let route = choice.route;
                    let selected = route == dialog.route;
                    list = list.child(
                        keyboard_control(
                            div().id(SharedString::from(format!("network-{route:?}"))),
                        )
                        .h(px(56.))
                        .flex_none()
                        .px_3()
                        .rounded_md()
                        .flex()
                        .items_center()
                        .gap_3()
                        .when(selected, |el| el.bg(rgb(colors().selected)))
                        .when(index == dialog.network_cursor && !selected, |el| {
                            el.bg(rgb(colors().fill))
                        })
                        .when(choice.enabled && !transition.is_exiting(), |el| {
                            el.cursor_pointer()
                                .hover(|s| s.bg(rgb(colors().fill_hover)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.choose_network(route, window, cx);
                                }))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(choice.name.clone()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.))
                                        .text_color(rgb(colors().secondary))
                                        .child(choice.detail.clone()),
                                ),
                        )
                        .child(pool_lists::protocol_badge(&choice.protocol))
                        .child(
                            div().size(px(16.)).flex_none().when(selected, |el| {
                                el.child(glyph("circle-check", 16., colors().blue))
                            }),
                        ),
                    );
                }
                if choices.is_empty() {
                    list = list.child(
                        div()
                            .p_4()
                            .text_size(px(13.))
                            .text_color(rgb(colors().secondary))
                            .child("没有匹配的代理，试试名称、协议或订阅名。"),
                    );
                }
                let popup = div()
                    .id("network-picker")
                    .w(px(width))
                    .h(px(370.))
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(colors().line))
                    .bg(rgb(colors().panel))
                    .shadow_lg()
                    .occlude()
                    .flex()
                    .flex_col()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .on_key_down(cx.listener(Self::network_picker_key))
                    .on_action(cx.listener(|this, _: &SubmitAddress, window, cx| {
                        this.accept_network_cursor(window, cx)
                    }))
                    .child(
                        div()
                            .p_3()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(pool_lists::search_field(
                                "network-search",
                                dialog.proxy_search.clone(),
                            ))
                            .child(
                                div().flex().gap_1().children(
                                    [
                                        (NetworkFilter::All, "全部"),
                                        (NetworkFilter::Manual, "手动代理"),
                                        (NetworkFilter::Subscription, "订阅节点"),
                                    ]
                                    .map(|(filter, label)| {
                                        keyboard_control(div().id(SharedString::from(format!(
                                            "network-filter-{label}"
                                        ))))
                                        .h(px(28.))
                                        .flex_none()
                                        .child(label)
                                        .px_3()
                                        .rounded_md()
                                        .text_size(px(12.))
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .bg(rgb(if dialog.network_filter == filter {
                                            colors().selected
                                        } else {
                                            colors().panel
                                        }))
                                        .text_color(rgb(if dialog.network_filter == filter {
                                            colors().blue
                                        } else {
                                            colors().secondary
                                        }))
                                        .on_click(
                                            cx.listener(move |this, _, window, cx| {
                                                cx.stop_propagation();
                                                if let Some(dialog) = this.account_dialog.as_mut() {
                                                    dialog.network_filter = filter;
                                                    dialog.network_cursor = 0;
                                                    dialog
                                                        .proxy_scroll
                                                        .set_offset(point(px(0.), px(0.)));
                                                    window.focus(
                                                        &dialog
                                                            .proxy_search
                                                            .read(cx)
                                                            .focus_handle(cx),
                                                    );
                                                }
                                                cx.notify();
                                            }),
                                        )
                                    }),
                                ),
                            ),
                    )
                    .child(div().h(px(1.)).flex_none().bg(rgb(colors().line)))
                    .child(list)
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .flex_none()
                            .border_t_1()
                            .border_color(rgb(colors().line))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(colors().secondary))
                                    .child("↑ ↓ 选择 · Enter 确认 · Esc 返回"),
                            )
                            .child(link_button(
                                "picker-manage",
                                "管理代理池",
                                cx.listener(|this, _, window, cx| this.open_proxy_pool(window, cx)),
                            )),
                    );
                let position = dialog
                    .network_anchor
                    .get()
                    .map(|bounds| {
                        let below = bounds.bottom() + px(6.);
                        let top = if below + px(370.) <= window.viewport_size().height - px(12.) {
                            below
                        } else {
                            bounds.top() - px(376.)
                        };
                        point(bounds.left(), top.max(px(12.)))
                    })
                    .unwrap_or(point(px(24.), px(80.)));
                control.child(
                    deferred(
                        anchored()
                            .position(position)
                            .snap_to_window_with_margin(px(12.))
                            .child(crate::motion::animate(
                                popup,
                                transition,
                                self.motion_policy,
                                MotionKind::Popover,
                                4.,
                            )),
                    )
                    .with_priority(3),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(field_label("网络连接"))
                    .child(link_button(
                        "manage-proxy-pool",
                        "管理代理池",
                        cx.listener(|this, _, window, cx| this.open_proxy_pool(window, cx)),
                    )),
            )
            .child(control)
            .when(
                matches!(dialog.route, RouteChoice::Pool(_) | RouteChoice::Node(_)),
                |el| {
                    el.child(
                        keyboard_control(checkbox_row(
                            "force-pool-proxy",
                            "本机地址也经过此代理",
                            dialog.force,
                            cx.listener(|this, _, _, cx| {
                                if let Some(dialog) = this.account_dialog.as_mut() {
                                    dialog.force = !dialog.force;
                                }
                                cx.notify();
                            }),
                        ))
                        .mt_1(),
                    )
                },
            )
    }
}
