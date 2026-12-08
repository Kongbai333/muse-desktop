use super::chrome::{glyph, keyboard_control, text_button};
use super::*;
use crate::canvas_store::CanvasLibrary;
use serde_json::{Value, json};

const PAGE_SIZE: usize = 12;
pub(super) const CANVAS_HEADER: f32 = 54.;

enum LibraryReply {
    Index(u64, Result<CanvasLibrary, String>),
    Graph(u64, Result<(CanvasLibrary, Value), String>),
}

pub(super) struct CanvasGallery {
    pub library: Option<CanvasLibrary>,
    pub editor: bool,
    pub opening: bool,
    pub loaded: bool,
    pub error: String,
    pub target: Option<uuid::Uuid>,
    pub prepared: Option<(CanvasLibrary, Value)>,
    pub environment: Option<crate::canvas_host::CanvasEnvironment>,
    pub started: Option<Instant>,
    pub leave: Option<(uuid::Uuid, Option<crate::shell_state::Page>, Instant)>,
    loading: bool,
    generation: u64,
    sender: mpsc::Sender<LibraryReply>,
    receiver: mpsc::Receiver<LibraryReply>,
    search: Entity<TextInput>,
    page: usize,
    search_revision: u64,
    launch_target: Option<uuid::Uuid>,
    scroll: ScrollHandle,
}

impl CanvasGallery {
    pub fn load_token(&self) -> u64 {
        self.generation
    }
    pub fn loading_graph(&self) -> bool {
        self.loading
    }
    pub fn new(cx: &mut Context<MuseWindow>) -> Self {
        let search = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.set_placeholder("搜索画布名称…");
            input.set_font_size(13.);
            input
        });
        cx.observe(&search, |this, input, cx| {
            let revision = input.read(cx).revision();
            if revision != this.canvas_gallery.search_revision {
                this.canvas_gallery.search_revision = revision;
                this.canvas_gallery.page = 0;
                this.canvas_gallery.scroll.set_offset(point(px(0.), px(0.)));
            }
            cx.notify();
        })
        .detach();
        let (sender, receiver) = mpsc::channel();
        Self {
            library: None,
            editor: false,
            opening: false,
            loaded: false,
            error: String::new(),
            target: None,
            prepared: None,
            environment: None,
            started: None,
            leave: None,
            loading: false,
            generation: 0,
            sender,
            receiver,
            search,
            page: 0,
            search_revision: 0,
            launch_target: std::env::args()
                .collect::<Vec<_>>()
                .windows(2)
                .find(|pair| pair[0] == "--canvas-id")
                .and_then(|pair| pair[1].parse::<uuid::Uuid>().ok()),
            scroll: ScrollHandle::default(),
        }
    }
}

impl MuseWindow {
    pub(super) fn ensure_canvas_library(&mut self, cx: &mut Context<Self>) {
        if self.canvas_gallery.library.is_some() || self.canvas_gallery.loading {
            return;
        }
        if !self.save_enabled {
            self.canvas_gallery.error = "本地配置不可写，请先修复后打开画布。".into();
            return;
        }
        self.canvas_gallery.loading = true;
        self.canvas_gallery.error.clear();
        self.canvas_gallery.generation += 1;
        let generation = self.canvas_gallery.generation;
        let root = self.data_dir.clone();
        let sender = self.canvas_gallery.sender.clone();
        std::thread::spawn(move || {
            let result = CanvasLibrary::load_index(&root);
            let _ = sender.send(LibraryReply::Index(generation, result));
        });
        cx.notify();
    }

    pub(super) fn open_canvas_card(
        &mut self,
        id: Option<uuid::Uuid>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.canvas_gallery.loading || self.canvas_gallery.opening || self.has_browser_overlay()
        {
            return;
        }
        let Some(mut library) = self.canvas_gallery.library.clone() else {
            self.ensure_canvas_library(cx);
            return;
        };
        if !self.save_enabled {
            return;
        }
        self.canvas_gallery.editor = true;
        self.canvas_gallery.loaded = false;
        self.canvas_gallery.opening = true;
        self.canvas_gallery.loading = true;
        self.canvas_gallery.error.clear();
        self.canvas_gallery.target = id;
        self.canvas_gallery.started = Some(Instant::now());
        self.canvas_gallery.generation += 1;
        let generation = self.canvas_gallery.generation;
        let sender = self.canvas_gallery.sender.clone();
        let root = self.data_dir.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let id = if let Some(id) = id {
                    id
                } else {
                    library.create(&root, &format!("未命名画布 {}", library.canvases.len() + 1))?;
                    library.active
                };
                let graph = library.select_graph(&root, id)?;
                Ok((library, graph))
            })();
            let _ = sender.send(LibraryReply::Graph(generation, result));
        });
        window.focus(&self.focus);
        self.sync_canvas(window);
        cx.notify();
    }

    pub(super) fn poll_canvas_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let messages = self.canvas_gallery.receiver.try_iter().collect::<Vec<_>>();
        for message in messages {
            let generation = match &message {
                LibraryReply::Index(g, _) | LibraryReply::Graph(g, _) => *g,
            };
            if generation != self.canvas_gallery.generation {
                continue;
            }
            self.canvas_gallery.loading = false;
            match message {
                LibraryReply::Index(_, Ok(library)) => self.canvas_gallery.library = Some(library),
                LibraryReply::Graph(_, Ok((library, graph))) => {
                    self.canvas_gallery.library = Some(library.clone());
                    if self.canvas_gallery.editor {
                        self.canvas_gallery.target = Some(library.active);
                        self.canvas_gallery.prepared = Some((library, graph));
                    }
                }
                LibraryReply::Index(_, Err(error)) | LibraryReply::Graph(_, Err(error)) => {
                    self.canvas_load_failed(error)
                }
            }
            cx.notify();
        }
        if self.canvas_open
            && self.canvas_gallery.library.is_some()
            && !self.canvas_gallery.loading
            && let Some(id) = self.canvas_gallery.launch_target.take()
        {
            self.open_canvas_card(Some(id), window, cx);
        }
        if self.canvas_gallery.opening && self.canvas_gallery.editor {
            if self
                .canvas_gallery
                .started
                .is_some_and(|started| started.elapsed() > Duration::from_secs(45))
            {
                self.canvas_load_failed("画布加载超时，请返回列表后重试。".into());
                cx.notify();
                return;
            }
            if self.canvas_gallery.prepared.is_some()
                && self.canvas.is_none()
                && self.canvas_gallery.environment.is_none()
            {
                match crate::canvas_host::CanvasEnvironment::start(&self.data_dir) {
                    Ok(environment) => self.canvas_gallery.environment = Some(environment),
                    Err(error) => {
                        self.canvas_load_failed(error);
                        cx.notify();
                    }
                }
            }
            if let Some(result) = self
                .canvas_gallery
                .environment
                .as_ref()
                .and_then(|environment| environment.poll())
            {
                self.canvas_gallery.environment = None;
                let result = result.and_then(|environment| {
                    let library = self
                        .canvas_gallery
                        .prepared
                        .as_ref()
                        .ok_or("画布内容尚未就绪")?
                        .0
                        .clone();
                    crate::canvas_host::CanvasHost::new(
                        window,
                        &self.data_dir,
                        self.canvas_bounds(window),
                        self.display.theme,
                        library,
                        environment,
                    )
                });
                match result {
                    Ok(canvas) => self.canvas = Some(canvas),
                    Err(error) => self.canvas_load_failed(error),
                }
                cx.notify();
            }
            if self.canvas.as_ref().is_some_and(|canvas| canvas.ready) {
                self.send_prepared_canvas();
            }
        }
        if self
            .canvas_gallery
            .leave
            .as_ref()
            .is_some_and(|(_, _, started)| started.elapsed() > Duration::from_secs(15))
        {
            self.canvas_gallery.leave = None;
            self.canvas_gallery.error = "保存尚未确认，请重试返回；当前内容已保留。".into();
            self.canvas_reply(json!({"kind":"leaveCancelled"}));
            cx.notify();
        }
    }

    fn canvas_load_failed(&mut self, error: String) {
        if self
            .canvas
            .as_ref()
            .is_some_and(|canvas| !canvas.ready && canvas.tasks.is_empty())
        {
            self.canvas = None;
        }
        self.canvas_reply(json!({"kind":"suspend"}));
        self.canvas_gallery.error = error;
        self.canvas_gallery.opening = false;
        self.canvas_gallery.loaded = false;
        self.canvas_gallery.environment = None;
        self.canvas_gallery.prepared = None;
        self.canvas_gallery.started = None;
    }

    pub(super) fn send_prepared_canvas(&mut self) {
        let Some(canvas) = self.canvas.as_mut().filter(|canvas| canvas.ready) else {
            return;
        };
        let Some((library, graph)) = self.canvas_gallery.prepared.take() else {
            return;
        };
        canvas.library = library;
        canvas.last_results.clear();
        let tasks=canvas.tasks.iter().map(|((id,node),(_,request))|json!({"canvasId":id,"nodeId":node,"requestId":request})).collect::<Vec<_>>();
        canvas.send(
            json!({"kind":"canvasLoaded","library":canvas.library,"canvasId":canvas.library.active,
            "graph":graph,"tasks":tasks,"force":true,"loadToken":self.canvas_gallery.generation}),
        );
    }

    pub(super) fn request_canvas_leave(
        &mut self,
        destination: Option<crate::shell_state::Page>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.canvas_gallery.leave.is_some() {
            return;
        }
        if self.canvas_gallery.opening
            || !self.canvas_gallery.loaded
            || self.canvas.as_ref().is_none_or(|canvas| !canvas.ready)
        {
            self.finish_canvas_leave(destination, window, cx);
            return;
        }
        self.canvas_gallery.error.clear();
        let request = uuid::Uuid::new_v4();
        self.canvas_gallery.leave = Some((request, destination, Instant::now()));
        self.canvas_reply(json!({"kind":"requestLeave","requestId":request}));
        cx.notify();
    }

    pub(super) fn finish_canvas_leave(
        &mut self,
        destination: Option<crate::shell_state::Page>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(canvas) = &self.canvas {
            let _ = canvas.view.focus_parent();
            if self.canvas_gallery.loaded {
                self.canvas_gallery.library = Some(canvas.library.clone());
            }
        }
        self.canvas_reply(json!({"kind":"suspend"}));
        self.canvas_gallery.editor = false;
        self.canvas_gallery.loaded = false;
        self.canvas_gallery.opening = false;
        self.canvas_gallery.target = None;
        self.canvas_gallery.prepared = None;
        self.canvas_gallery.environment = None;
        self.canvas_gallery.started = None;
        self.canvas_gallery.leave = None;
        self.canvas_gallery.error.clear();
        self.sync_canvas(window);
        window.focus(&self.focus);
        if let Some(destination) = destination {
            self.navigate_shell(destination, window, cx);
        }
        cx.notify();
    }

    pub(super) fn render_canvas_workspace(&self, width: f32, cx: &Context<Self>) -> Div {
        if self.canvas_gallery.editor {
            let title = self
                .canvas_gallery
                .target
                .and_then(|id| self.canvas_gallery.library.as_ref()?.info(id).ok())
                .map(|info| info.name.clone())
                .unwrap_or_else(|| "新画布".into());
            return div()
                .size_full()
                .flex()
                .flex_col()
                .bg(rgb(colors().canvas))
                .child(
                    div()
                        .h(px(CANVAS_HEADER))
                        .flex_none()
                        .px_4()
                        .border_b_1()
                        .border_color(rgb(colors().line))
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(text_button(
                            "canvas-back",
                            "← 全部画布",
                            false,
                            cx.listener(|this, _, window, cx| {
                                this.request_canvas_leave(None, window, cx)
                            }),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(colors().secondary))
                                .child(if self.canvas_gallery.leave.is_some() {
                                    "正在保存…".to_owned()
                                } else if self.canvas_gallery.opening {
                                    "正在打开…".into()
                                } else if !self.canvas_gallery.error.is_empty() {
                                    self.canvas_gallery.error.clone()
                                } else {
                                    "自动保存".into()
                                }),
                        ),
                )
                .when(
                    self.canvas_gallery.opening || !self.canvas_gallery.loaded,
                    |el| {
                        el.child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap_3()
                                .child(glyph("layout-grid", 30., colors().blue))
                                .child(div().text_size(px(16.)).child(
                                    if self.canvas_gallery.error.is_empty() {
                                        "正在打开画布…".to_owned()
                                    } else {
                                        self.canvas_gallery.error.clone()
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(colors().secondary))
                                        .child("只加载当前画布，其他画布保留在列表中。"),
                                ),
                        )
                    },
                );
        }
        let query = self
            .canvas_gallery
            .search
            .read(cx)
            .text()
            .trim()
            .to_lowercase();
        let canvases = self
            .canvas_gallery
            .library
            .as_ref()
            .map(|library| {
                library
                    .canvases
                    .iter()
                    .filter(|canvas| {
                        query.is_empty() || canvas.name.to_lowercase().contains(&query)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let total = canvases.len();
        let pages = total.div_ceil(PAGE_SIZE).max(1);
        let page = self.canvas_gallery.page.min(pages - 1);
        let columns = if width >= 1060. {
            4
        } else if width >= 760. {
            3
        } else {
            2
        };
        let card_width = ((width - 56. - 16. * (columns as f32 - 1.)) / columns as f32).max(180.);
        let cards = canvases
            .iter()
            .skip(page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .map(|info| {
                let id = info.id;
                let running = self
                    .canvas
                    .as_ref()
                    .map(|canvas| {
                        canvas
                            .tasks
                            .keys()
                            .filter(|(canvas, _)| *canvas == id)
                            .count()
                    })
                    .unwrap_or(0);
                let recent = self
                    .canvas_gallery
                    .library
                    .as_ref()
                    .is_some_and(|library| library.active == id);
                keyboard_control(div().id(id))
                    .w(px(card_width))
                    .h(px(186.))
                    .flex_none()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(colors().line))
                    .bg(rgb(colors().panel))
                    .cursor_pointer()
                    .hover(|style| {
                        style
                            .border_color(rgb(colors().blue))
                            .bg(rgb(colors().fill_hover))
                    })
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(104.))
                            .flex_none()
                            .rounded_t_lg()
                            .bg(rgb(colors().fill))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .child(
                                div()
                                    .size(px(36.))
                                    .rounded_lg()
                                    .bg(rgb(colors().panel))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(glyph("message", 18., colors().secondary)),
                            )
                            .child(div().w(px(18.)).h(px(1.)).bg(rgb(colors().line)))
                            .child(
                                div()
                                    .size(px(46.))
                                    .rounded_lg()
                                    .bg(rgb(colors().selected))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(glyph("image", 22., colors().blue)),
                            )
                            .child(div().w(px(18.)).h(px(1.)).bg(rgb(colors().line)))
                            .child(
                                div()
                                    .size(px(30.))
                                    .rounded_md()
                                    .bg(rgb(colors().panel))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(glyph("video", 16., colors().secondary)),
                            ),
                    )
                    .child(
                        div()
                            .p_3()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(info.name.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(px(12.))
                                    .text_color(rgb(colors().secondary))
                                    .child(if running > 0 {
                                        format!("{running} 项生成中")
                                    } else if recent {
                                        "最近打开".into()
                                    } else {
                                        "本地画布".into()
                                    })
                                    .child(glyph("arrow-up-right", 15., colors().secondary)),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_canvas_card(Some(id), window, cx)
                    }))
            })
            .collect::<Vec<_>>();
        let mut body = div()
            .size_full()
            .p(px(28.))
            .flex()
            .flex_col()
            .gap_5()
            .bg(rgb(colors().canvas))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(24.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("我的画布"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(rgb(colors().secondary))
                                    .child("选择一个画布，继续你的创作。"),
                            ),
                    )
                    .child(text_button(
                        "canvas-create",
                        "新建画布",
                        true,
                        cx.listener(|this, _, window, cx| this.open_canvas_card(None, window, cx)),
                    )),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(280.))
                            .h(px(36.))
                            .px_2()
                            .rounded_md()
                            .bg(rgb(colors().panel))
                            .border_1()
                            .border_color(rgb(colors().line))
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(glyph("search", 16., colors().secondary))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(self.canvas_gallery.search.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(colors().secondary))
                            .child(format!("{total} 个画布")),
                    ),
            );
        if !self.canvas_gallery.error.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_color(rgb(colors().danger))
                            .child(self.canvas_gallery.error.clone()),
                    )
                    .child(text_button(
                        "canvas-list-retry",
                        "重试",
                        false,
                        cx.listener(|this, _, _, cx| this.ensure_canvas_library(cx)),
                    )),
            );
        }
        body.child(
            div()
                .id("canvas-gallery-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.canvas_gallery.scroll)
                .child(div().flex().flex_wrap().gap_4().children(cards))
                .when(total == 0, |el| {
                    el.child(
                        div()
                            .p_6()
                            .text_size(px(14.))
                            .text_color(rgb(colors().secondary))
                            .child(if self.canvas_gallery.loading {
                                "正在读取画布列表…"
                            } else {
                                "没有匹配的画布"
                            }),
                    )
                }),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_end()
                .gap_3()
                .child(text_button(
                    "canvas-page-prev",
                    "上一页",
                    false,
                    cx.listener(move |this, _, _, cx| {
                        this.canvas_gallery.page = page.saturating_sub(1);
                        this.canvas_gallery.scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(colors().secondary))
                        .child(format!("{} / {pages}", page + 1)),
                )
                .child(text_button(
                    "canvas-page-next",
                    "下一页",
                    false,
                    cx.listener(move |this, _, _, cx| {
                        this.canvas_gallery.page = (page + 1).min(pages - 1);
                        this.canvas_gallery.scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }),
                )),
        )
    }
}
