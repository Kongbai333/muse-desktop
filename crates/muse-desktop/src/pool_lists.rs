use super::*;

pub(super) fn protocol_badge(protocol: &str) -> Div {
    div()
        .flex_none()
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgb(colors().fill))
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(colors().secondary))
        .child(protocol.to_ascii_uppercase())
}

pub(super) fn search_field(id: &'static str, input: Entity<TextInput>) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(36.))
        .min_w_0()
        .px_2()
        .rounded_md()
        .border_1()
        .border_color(rgb(colors().line))
        .bg(rgb(colors().panel))
        .flex()
        .items_center()
        .gap_2()
        .child(glyph("search", 16., colors().secondary))
        .child(div().flex_1().min_w_0().child(input))
}

pub(super) fn empty_state(title: &str, detail: &str) -> Div {
    div()
        .w_full()
        .flex_1()
        .min_h(px(180.))
        .py_6()
        .px_5()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .child(
            div()
                .size(px(48.))
                .rounded_lg()
                .bg(rgb(colors().fill))
                .flex()
                .items_center()
                .justify_center()
                .child(glyph("shield-check", 23., colors().secondary)),
        )
        .child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
        )
        .child(
            div()
                .max_w(px(450.))
                .text_center()
                .text_size(px(13.))
                .line_height(px(21.))
                .text_color(rgb(colors().secondary))
                .child(detail.to_owned()),
        )
}

impl MuseWindow {
    /// 只缓存可展示的服务器地址，认证信息不进入列表或搜索字段。
    pub(super) fn proxy_endpoint_labels(&self) -> HashMap<Uuid, String> {
        self.workspace
            .proxy_profiles
            .iter()
            .map(|profile| {
                let label = proxy_pool::load(&self.data_dir, profile)
                    .map(|draft| {
                        let host = if draft.host.contains(':') && !draft.host.starts_with('[') {
                            format!("[{}]", draft.host)
                        } else {
                            draft.host.clone()
                        };
                        format!("{host}:{}", draft.port)
                    })
                    .unwrap_or_else(|_| "连接信息不可读取".into());
                (profile.id, label)
            })
            .collect()
    }

    pub(super) fn render_pool_list(
        &self,
        dialog: &AccountDialog,
        narrow: bool,
        cx: &Context<Self>,
    ) -> Div {
        let query = dialog.proxy_search.read(cx).text().trim().to_lowercase();
        let profiles = self
            .workspace
            .proxy_profiles
            .iter()
            .filter(|profile| {
                query.is_empty()
                    || format!(
                        "{} {} {}",
                        profile.name,
                        profile.protocol,
                        dialog
                            .proxy_endpoints
                            .get(&profile.id)
                            .map(String::as_str)
                            .unwrap_or_default()
                    )
                    .to_lowercase()
                    .contains(&query)
            })
            .collect::<Vec<_>>();
        let mut table = div()
            .flex_1()
            .min_h_0()
            .rounded_lg()
            .border_1()
            .border_color(rgb(colors().line))
            .bg(rgb(colors().panel))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .h(px(40.))
                    .px_4()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_3()
                    .bg(rgb(colors().surface))
                    .border_b_1()
                    .border_color(rgb(colors().line))
                    .text_size(px(12.))
                    .text_color(rgb(colors().secondary))
                    .child(div().flex_1().child("名称 / 服务器"))
                    .when(!narrow, |el| {
                        el.child(column(90., "协议"))
                            .child(column(100., "使用情况"))
                    })
                    .child(column(if narrow { 92. } else { 132. }, "操作")),
            );
        if profiles.is_empty() {
            table = table.child(empty_state(
                if query.is_empty() {
                    "还没有手动代理"
                } else {
                    "没有匹配的代理"
                },
                if query.is_empty() {
                    "添加 HTTP、HTTPS 或 SOCKS5 代理，也可以从文本批量导入。"
                } else {
                    "尝试其他名称或协议，或清空搜索查看全部代理。"
                },
            ));
        } else {
            table = table.child(
                div()
                    .id("manual-proxies")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&dialog.proxy_scroll)
                    .children(profiles.iter().map(|profile| {
                        let id = profile.id;
                        let count = proxy_pool::references(&self.workspace, id).len();
                        keyboard_control(div().id(SharedString::from(format!("manual-{id}"))))
                            .h(px(70.))
                            .px_4()
                            .flex_none()
                            .border_b_1()
                            .border_color(rgb(colors().line))
                            .flex()
                            .items_center()
                            .gap_3()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(colors().fill_hover)))
                            .child(
                                div()
                                    .size(px(34.))
                                    .rounded_lg()
                                    .bg(rgb(colors().selected))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(glyph("world", 17., colors().blue)),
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
                                            .child(profile.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(rgb(colors().secondary))
                                            .truncate()
                                            .child(
                                                dialog
                                                    .proxy_endpoints
                                                    .get(&id)
                                                    .cloned()
                                                    .unwrap_or_default(),
                                            ),
                                    ),
                            )
                            .when(!narrow, |el| {
                                el.child(
                                    div()
                                        .w(px(90.))
                                        .flex_none()
                                        .child(protocol_badge(&profile.protocol)),
                                )
                                .child(
                                    column(
                                        100.,
                                        if count == 0 {
                                            "未绑定账号".into()
                                        } else {
                                            format!("{count} 个账号")
                                        },
                                    )
                                    .text_size(px(12.))
                                    .text_color(rgb(colors().secondary)),
                                )
                            })
                            .child(
                                div()
                                    .w(px(if narrow { 92. } else { 132. }))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        dialog_button(
                                            "manual-edit",
                                            "编辑",
                                            ButtonKind::Secondary,
                                            cx.listener(move |this, _, window, cx| {
                                                cx.stop_propagation();
                                                this.show_proxy_pool_screen(
                                                    PoolScreen::Edit(Some(id)),
                                                    window,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .px_3()
                                        .h(px(30.)),
                                    )
                                    .child(icon_button(
                                        "manual-remove",
                                        "trash",
                                        if count == 0 {
                                            "删除代理"
                                        } else {
                                            "仍有账号使用，无法删除"
                                        },
                                        count == 0,
                                        false,
                                        cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.show_proxy_pool_screen(
                                                PoolScreen::Remove(id),
                                                window,
                                                cx,
                                            );
                                        }),
                                    )),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.show_proxy_pool_screen(PoolScreen::Edit(Some(id)), window, cx)
                            }))
                    })),
            );
        }
        table
    }

    pub(super) fn render_subscriptions(
        &self,
        dialog: &AccountDialog,
        narrow: bool,
        cx: &Context<Self>,
    ) -> Div {
        let query = dialog.proxy_search.read(cx).text().trim().to_lowercase();
        let sources = &self.workspace.subscriptions;
        let rows = sources
            .iter()
            .filter(|sub| dialog.source.is_none_or(|id| id == sub.id))
            .flat_map(|sub| {
                sub.nodes
                    .iter()
                    .filter(|node| {
                        query.is_empty()
                            || format!("{} {} {}", sub.name, node.name, node.protocol)
                                .to_lowercase()
                                .contains(&query)
                    })
                    .map(move |node| (sub, node))
            })
            .collect::<Vec<_>>();
        let mut content = div().flex_1().min_h_0().flex().flex_col().gap_3();
        if !sources.is_empty() {
            let chip = |source: Option<Uuid>, label: String, count: usize| {
                let active = dialog.source == source;
                keyboard_control(div().id(SharedString::from(format!("source-{source:?}"))))
                    .h(px(32.))
                    .px_3()
                    .flex_none()
                    .rounded_md()
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .bg(rgb(if active {
                        colors().selected
                    } else {
                        colors().panel
                    }))
                    .text_color(rgb(if active {
                        colors().blue
                    } else {
                        colors().secondary
                    }))
                    .text_size(px(12.))
                    .child(div().max_w(px(170.)).truncate().child(label))
                    .child(count.to_string())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(dialog) = this.account_dialog.as_mut() {
                            dialog.source = source;
                            dialog.message.clear();
                            dialog.proxy_scroll.set_offset(point(px(0.), px(0.)));
                        }
                        cx.notify();
                    }))
            };
            content = content.child(
                div()
                    .id("pool-source-tabs")
                    .h(px(40.))
                    .flex_none()
                    .overflow_x_scroll()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(chip(
                        None,
                        "全部订阅".into(),
                        sources.iter().map(|sub| sub.nodes.len()).sum(),
                    ))
                    .children(
                        sources
                            .iter()
                            .map(|sub| chip(Some(sub.id), sub.name.clone(), sub.nodes.len())),
                    ),
            );
            if let Some(sub) = sources.iter().find(|sub| Some(sub.id) == dialog.source) {
                let id = sub.id;
                let feedback = self.pool_feedback.get(&id);
                let reading = matches!(feedback, Some(SourceFeedback::Reading(_)));
                content = content.child(
                    div()
                        .px_4()
                        .py_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgb(colors().line))
                        .bg(rgb(colors().panel))
                        .flex()
                        .items_center()
                        .gap_3()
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
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(sub.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(colors().secondary))
                                        .child(format!(
                                            "{} 个节点 · {} 个已加入代理池",
                                            sub.nodes.len(),
                                            sub.nodes
                                                .iter()
                                                .filter(|node| node.selectable())
                                                .count()
                                        )),
                                ),
                        )
                        .child(if reading {
                            disabled_button("正在刷新…")
                        } else {
                            dialog_button(
                                "refresh-sub",
                                "刷新订阅",
                                ButtonKind::Secondary,
                                cx.listener(move |this, _, _, cx| {
                                    this.refresh_subscription(Some(id), cx)
                                }),
                            )
                            .into_any_element()
                        })
                        .child(icon_button(
                            "delete-sub",
                            "trash",
                            "删除订阅",
                            !reading,
                            false,
                            cx.listener(move |this, _, window, cx| {
                                this.show_proxy_pool_screen(
                                    PoolScreen::DeleteSubscription(id),
                                    window,
                                    cx,
                                );
                            }),
                        )),
                );
                if let Some(state) = feedback {
                    let (text, color) = match state {
                        SourceFeedback::Reading(_) => (
                            "正在读取订阅，完成后更新节点列表。".into(),
                            colors().secondary,
                        ),
                        SourceFeedback::Updated => ("订阅已更新".into(), colors().blue),
                        SourceFeedback::Changed => (
                            "订阅已更新，请检查受影响账号的绑定".into(),
                            colors().attention,
                        ),
                        SourceFeedback::Failed(reason) => (
                            format!("{reason} · 原节点与账号绑定已保留"),
                            colors().danger,
                        ),
                    };
                    content = content.child(
                        div()
                            .px_2()
                            .text_size(px(12.))
                            .text_color(rgb(color))
                            .child(text),
                    );
                }
            }
        }
        let mut table = div()
            .flex_1()
            .min_h_0()
            .rounded_lg()
            .border_1()
            .border_color(rgb(colors().line))
            .bg(rgb(colors().panel))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .h(px(40.))
                    .px_4()
                    .flex_none()
                    .bg(rgb(colors().surface))
                    .border_b_1()
                    .border_color(rgb(colors().line))
                    .flex()
                    .items_center()
                    .gap_3()
                    .text_size(px(12.))
                    .text_color(rgb(colors().secondary))
                    .child(div().flex_1().child("节点 / 订阅来源"))
                    .when(!narrow, |el| {
                        el.child(column(90., "协议"))
                            .child(column(100., "使用情况"))
                    })
                    .child(column(112., "代理池")),
            );
        if rows.is_empty() {
            table = table.child(empty_state(
                if sources.is_empty() {
                    "添加你的第一个订阅"
                } else {
                    "没有匹配的节点"
                },
                if sources.is_empty() {
                    "添加订阅后，选择需要的节点加入代理池，即可在账号里绑定。"
                } else {
                    "尝试其他关键词或切换到全部订阅。"
                },
            ));
        } else {
            table=table.child(div().id("pool-nodes").flex_1().min_h_0().overflow_y_scroll().track_scroll(&dialog.proxy_scroll)
                .children(rows.into_iter().map(|(sub,node)|{
                    let source=sub.id;let id=node.id;let ready=node.revision.is_some();let joined=node.selectable();
                    let count=self.workspace.accounts.iter().filter(|account|matches!(account.network,muse_core::AccountNetwork::SubscriptionNode{node_id,..}if node_id==id)).count();
                    let mut row=div().id(id).px_4().py_3().flex_none().border_b_1().border_color(rgb(colors().line)).flex().flex_col().gap_2();
                    row=row.child(div().flex().items_center().gap_3()
                        .child(div().size(px(34.)).rounded_lg().bg(rgb(if ready{colors().selected}else{colors().fill})).flex_none().flex().items_center().justify_center()
                            .child(glyph("shield-check",17.,if ready{colors().blue}else{colors().secondary})))
                        .child(div().flex_1().min_w_0().flex().flex_col().gap_1()
                            .child(div().truncate().text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(node.name.clone()))
                            .child(div().truncate().text_size(px(12.)).text_color(rgb(colors().secondary)).child(sub.name.clone())))
                        .when(!narrow,|el|el.child(div().w(px(90.)).flex_none().child(protocol_badge(&node.protocol)))
                            .child(column(100.,if count==0{"未绑定账号".into()}else{format!("{count} 个账号")}).text_size(px(12.)).text_color(rgb(colors().secondary))))
                        .child(keyboard_control(div().id(SharedString::from(format!("join-{id}"))))
                            .w(px(112.)).h(px(32.)).flex_none().rounded_md().flex().items_center().justify_center().gap_2()
                            .bg(rgb(if joined{colors().selected}else{colors().fill}))
                            .text_color(rgb(if joined{colors().blue}else{colors().secondary})).text_size(px(12.))
                            .child(glyph(if joined{"circle-check"}else if ready{"plus"}else{"help-circle"},14.,if joined{colors().blue}else{colors().secondary}))
                            .child(if joined{"已加入"}else if ready{"加入代理池"}else{"不可用"})
                            .when(ready,|el|el.cursor_pointer().hover(|s|s.bg(rgb(colors().fill_hover)))
                                .tooltip(move |_,cx|cx.new(|_|super::super::chrome::AccountHint(if joined{"点击移出可选列表，现有绑定保留"}else{"加入后可在账号中选择"}.into())).into())
                                .on_click(cx.listener(move |this,_,_,cx|{
                                    let result=proxy_pool::set_membership(&this.data_dir,&mut this.workspace,source,id,!joined);
                                    if let Some(dialog)=this.account_dialog.as_mut(){dialog.test_ok=Some(result.is_ok());dialog.message=result.err().unwrap_or_default();}cx.notify();
                                })))));
                    if !ready{row=row.child(div().pl(px(46.)).text_size(px(12.)).line_height(px(18.)).text_color(rgb(colors().attention))
                        .child(node.reason.clone().unwrap_or_else(||"刷新订阅以查看此节点的限制原因".into())));}
                    row
                })));
        }
        content.child(table)
    }
}
