use super::chrome::{glyph, icon_button, keyboard_control};
use super::*;
use crate::{
    proxy_pool::{self, RouteChoice},
    proxy_settings::ProxyDraft,
};
use muse_proxy::ProxyProtocol;
use uuid::Uuid;
use zeroize::Zeroizing;

#[path = "cookie_smoke.rs"]
pub(super) mod cookie_smoke;
#[path = "pool_view.rs"]
mod pool_view;
#[path = "proxy_batch_dialog.rs"]
mod proxy_batch_dialog;
use proxy_batch_dialog::BatchImport;
#[path = "account_locale_ui.rs"]
mod account_locale_ui;
use account_locale_ui::LocaleField;
#[path = "proxy_picker_ui.rs"]
mod proxy_picker_ui;
use proxy_picker_ui::NetworkFilter;
#[path = "pool_lists.rs"]
mod pool_lists;

struct ConnectionResult {
    draft: ProxyDraft,
    result: Result<(), String>,
}

pub(super) enum SourceFeedback {
    Reading(Uuid),
    Updated,
    Changed,
    Failed(String),
}

pub(super) struct PoolWindow {
    host: WeakEntity<MuseWindow>,
    focus: FocusHandle,
    frame: Option<crate::windows_caption::CaptionBridge>,
    border: Option<u32>,
}

impl Render for PoolWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = modal_border();
        if self.border != Some(border) {
            if let Some(frame) = &self.frame {
                frame.set_pool_border(border);
            }
            self.border = Some(border);
        }
        let panel = self
            .host
            .update(cx, |host, cx| {
                host.account_dialog
                    .as_ref()
                    .is_some_and(AccountDialog::is_drawer)
                    .then(|| host.render_account_dialog(window, cx))
            })
            .ok()
            .flatten();
        let host = self.host.clone();
        let save = host.clone();
        div()
            .relative()
            .size_full()
            .font_family(crate::theme::UI_FONT)
            .text_size(px(13.))
            .bg(rgb(colors().panel))
            .text_color(rgb(colors().text))
            .track_focus(&self.focus)
            .key_context("AccountDialog")
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "tab" {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev()
                    } else {
                        window.focus_next()
                    }
                    cx.stop_propagation();
                }
            })
            .on_action(move |_: &CancelAccountDialog, window, cx| {
                let _ = host.update(cx, |host, cx| host.close_account_dialog(window, cx));
            })
            .on_action(move |_: &SaveAccountDialog, window, cx| {
                let _ = save.update(cx, |host, cx| host.save_account_dialog(window, cx));
            })
            .children(panel)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PoolScreen {
    List,
    AddSubscription,
    DeleteSubscription(Uuid),
    Batch,
    Edit(Option<Uuid>),
    Remove(Uuid),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PoolTab {
    #[default]
    Subscriptions,
    Manual,
}

pub(super) struct AccountDialog {
    pub owner: Option<AccountId>,
    pub removing: bool,
    screen: Option<PoolScreen>,
    tab: PoolTab,
    parked: Option<Box<AccountDialog>>,
    pool_return_focus: Option<FocusHandle>,
    source: Option<Uuid>,
    batch: Option<BatchImport>,
    route: RouteChoice,
    picking: bool,
    network_transition: Option<TransitionState>,
    network_focus: FocusHandle,
    network_anchor: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    network_cursor: usize,
    network_filter: NetworkFilter,
    proxy_search: Entity<TextInput>,
    proxy_scroll: ScrollHandle,
    proxy_endpoints: HashMap<Uuid, String>,
    proxy_search_revision: u64,
    locale_menu: Option<(LocaleField, TransitionState)>,
    form_focus: FocusHandle,
    language_focus: FocusHandle,
    timezone_focus: FocusHandle,
    cancel_focus: FocusHandle,
    save_focus: FocusHandle,
    name: Entity<TextInput>,
    cookie: Entity<TextInput>,
    host: Entity<TextInput>,
    port: Entity<TextInput>,
    user: Entity<TextInput>,
    secret: Entity<TextInput>,
    enabled: bool,
    protocol: ProxyProtocol,
    force: bool,
    language: Entity<TextInput>,
    timezone: Entity<TextInput>,
    message: String,
    /// Shown as the name placeholder and used when the name is left empty.
    default_name: String,
    test_ok: Option<bool>,
    pending: bool,
    refresh: Option<Uuid>,
    last_draft: ProxyDraft,
    sender: mpsc::Sender<ConnectionResult>,
    receiver: mpsc::Receiver<ConnectionResult>,
    transition: crate::motion::TransitionState,
}
impl AccountDialog {
    // 表单的 parked 保存原列表，列表的 parked 才是另一标签，二者不能混用。
    fn pool_list_mut(&mut self) -> &mut Self {
        if self.screen == Some(PoolScreen::List) || self.parked.is_none() {
            self
        } else {
            self.parked.as_deref_mut().unwrap().pool_list_mut()
        }
    }
    pub(super) fn is_drawer(&self) -> bool {
        self.screen.is_some()
    }
    fn new(
        owner: Option<AccountId>,
        removing: bool,
        name: &str,
        draft: ProxyDraft,
        cx: &mut Context<MuseWindow>,
    ) -> Self {
        let name = cx.new(|cx| {
            let mut input = TextInput::new(name, cx);
            input.set_placeholder("输入名称");
            input
        });
        let cookie = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.set_placeholder("hatch_sess=…; … 或 Cookie JSON");
            input.set_secure(true, cx);
            input
        });
        let host = cx.new(|cx| {
            let mut input = TextInput::new(&draft.host, cx);
            input.set_placeholder("例如 127.0.0.1");
            input
        });
        let port = cx.new(|cx| {
            let mut input = TextInput::new(&draft.port, cx);
            input.set_placeholder(&draft.protocol.default_port().to_string());
            input
        });
        let user = cx.new(|cx| {
            let mut input = TextInput::new(&draft.user, cx);
            input.set_placeholder("可选");
            input
        });
        let secret = cx.new(|cx| {
            let mut input = TextInput::new(&draft.secret, cx);
            input.set_placeholder("可选");
            input.set_secure(true, cx);
            input
        });
        let (sender, receiver) = mpsc::channel();
        let language = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.set_placeholder("跟随系统（留空）");
            input
        });
        let timezone = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.set_placeholder("跟随系统（留空）");
            input
        });
        let proxy_search = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.set_placeholder("搜索名称、协议或订阅…");
            input.set_font_size(13.);
            input
        });
        cx.observe(&proxy_search, |this, input, cx| {
            let revision = input.read(cx).revision();
            if let Some(dialog) = this.account_dialog.as_mut()
                && dialog.proxy_search.entity_id() == input.entity_id()
                && dialog.proxy_search_revision != revision
            {
                dialog.proxy_search_revision = revision;
                dialog.network_cursor = 0;
                dialog.proxy_scroll.set_offset(point(px(0.), px(0.)));
            }
            cx.notify();
        })
        .detach();
        let mut dialog = Self {
            owner,
            removing,
            screen: None,
            tab: PoolTab::default(),
            parked: None,
            pool_return_focus: None,
            source: None,
            batch: None,
            route: RouteChoice::System,
            picking: false,
            network_transition: None,
            network_focus: cx.focus_handle().tab_stop(true),
            network_anchor: std::rc::Rc::new(std::cell::Cell::new(None)),
            network_cursor: 0,
            network_filter: NetworkFilter::All,
            proxy_search,
            proxy_scroll: ScrollHandle::default(),
            proxy_endpoints: HashMap::new(),
            proxy_search_revision: 0,
            locale_menu: None,
            form_focus: cx.focus_handle(),
            language_focus: cx.focus_handle().tab_stop(true),
            timezone_focus: cx.focus_handle().tab_stop(true),
            cancel_focus: cx.focus_handle().tab_stop(true),
            save_focus: cx.focus_handle().tab_stop(true),
            name,
            cookie,
            host,
            port,
            user,
            secret,
            enabled: draft.enabled,
            protocol: draft.protocol,
            force: draft.force_proxy,
            language,
            timezone,
            message: String::new(),
            default_name: String::new(),
            test_ok: None,
            pending: false,
            refresh: None,
            last_draft: draft.clone(),
            sender,
            receiver,
            transition: crate::motion::TransitionState::entering(),
        };
        dialog.last_draft = dialog.proxy(cx);
        dialog
    }
    fn set_default_name(&mut self, value: String, cx: &mut App) {
        self.name
            .update(cx, |input, _| input.set_placeholder(&value));
        self.default_name = value;
    }
    fn reading_form(&mut self, ticket: Uuid) -> Option<&mut Self> {
        if self.refresh == Some(ticket) && !self.transition.is_exiting() {
            Some(self)
        } else {
            self.parked.as_deref_mut()?.reading_form(ticket)
        }
    }
    fn has_reading_form(&self, ticket: Uuid) -> bool {
        (self.refresh == Some(ticket) && !self.transition.is_exiting())
            || self
                .parked
                .as_deref()
                .is_some_and(|dialog| dialog.has_reading_form(ticket))
    }
    /// The typed name, or the suggested default when the box is left empty.
    fn name_or_default(&self, cx: &App) -> String {
        let name = self.name.read(cx).text();
        if name.trim().is_empty() {
            self.default_name.clone()
        } else {
            name
        }
    }
    fn proxy(&self, cx: &App) -> ProxyDraft {
        ProxyDraft {
            enabled: self.enabled,
            protocol: self.protocol,
            host: self.host.read(cx).text(),
            port: {
                let port = self.port.read(cx).text();
                if port.trim().is_empty() {
                    self.protocol.default_port().to_string()
                } else {
                    port
                }
            },
            user: self.user.read(cx).text(),
            secret: Zeroizing::new(self.secret.read(cx).text()),
            force_proxy: self.force,
        }
    }
    fn fill(&mut self, draft: ProxyDraft, cx: &mut App) {
        self.enabled = draft.enabled;
        self.protocol = draft.protocol;
        self.force = draft.force_proxy;
        self.host
            .update(cx, |input, cx| input.set_text(&draft.host, cx));
        self.port
            .update(cx, |input, cx| input.set_text(&draft.port, cx));
        self.user
            .update(cx, |input, cx| input.set_text(&draft.user, cx));
        self.secret
            .update(cx, |input, cx| input.set_text(&draft.secret, cx));
    }
}

impl MuseWindow {
    /// 延用既有启动入口，支持直接进入代理列表/表单，便于定位页面和检查布局。
    pub(super) fn open_proxy_location(
        &mut self,
        location: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_proxy_pool(window, cx);
        if matches!(location, "manual" | "add" | "batch") {
            self.select_pool_tab(PoolTab::Manual, cx);
        }
        if location == "add" {
            self.show_proxy_pool_screen(PoolScreen::Edit(None), window, cx);
        }
        if location == "batch" {
            self.show_proxy_pool_screen(PoolScreen::Batch, window, cx);
        }
        if location == "subscription" {
            self.show_proxy_pool_screen(PoolScreen::AddSubscription, window, cx);
        }
    }
    pub(super) fn open_account_network(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_network_picker(window, cx);
    }
    pub(super) fn enter_embedded_pool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pool_host_window = Some(window.window_handle());
        self.pool_focus = Some(self.focus.clone());
        self.account_dialog = self
            .pool_parked
            .take()
            .or_else(|| Some(self.new_pool_tab(PoolTab::Subscriptions, cx)));
        let endpoints = self.proxy_endpoint_labels();
        if let Some(dialog) = self.account_dialog.as_mut() {
            dialog.proxy_endpoints = endpoints;
        }
    }

    pub(super) fn park_embedded_pool(&mut self) {
        if self.pool_window.is_none() && self.proxy_drawer_visible() {
            self.pool_parked = self.account_dialog.take();
        }
    }

    fn pending_pool_form(&mut self, nonce: Uuid) -> Option<&mut AccountDialog> {
        if self
            .account_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.is_drawer() && dialog.has_reading_form(nonce))
        {
            self.account_dialog.as_mut()?.reading_form(nonce)
        } else {
            self.pool_parked.as_mut()?.reading_form(nonce)
        }
    }

    pub(super) fn render_embedded_pool(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        if let Some(dialog) = self
            .account_dialog
            .as_ref()
            .filter(|dialog| dialog.is_drawer())
        {
            return self
                .render_pool_view(dialog.screen.unwrap(), dialog, window, cx)
                .into_any_element();
        }
        div()
            .size_full()
            .bg(rgb(colors().canvas))
            .into_any_element()
    }

    pub(super) fn pool_modal_open(&self) -> bool {
        self.account_dialog.as_ref().is_some_and(|dialog| {
            dialog
                .screen
                .is_some_and(|screen| screen != PoolScreen::List)
        })
    }

    fn close_pool_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.account_dialog.as_mut().filter(|dialog| {
            dialog
                .screen
                .is_some_and(|screen| screen != PoolScreen::List)
        }) else {
            return;
        };
        let Some(generation) = dialog.transition.begin_exit() else {
            return;
        };
        // 取消新增订阅后不再接收异步读取结果，退出动画期间也不能追加节点。
        dialog.refresh = None;
        window.focus(&dialog.form_focus);
        self.schedule_overlay_removal(
            MotionKind::Modal,
            generation,
            window,
            cx,
            |this, generation, window, cx| {
                if this
                    .account_dialog
                    .as_ref()
                    .is_some_and(|dialog| dialog.transition.finish_exit(generation))
                {
                    this.restore_pool_list(window, cx);
                }
            },
        );
    }

    fn restore_pool_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.account_dialog.take();
        let focus = current
            .as_ref()
            .and_then(|dialog| dialog.pool_return_focus.clone());
        let mut list = current
            .and_then(|dialog| {
                if dialog.screen == Some(PoolScreen::List) {
                    Some(dialog)
                } else {
                    dialog.parked.map(|list| *list)
                }
            })
            .unwrap_or_else(|| self.new_pool_tab(PoolTab::Subscriptions, cx));
        if list
            .source
            .is_some_and(|id| !self.workspace.subscriptions.iter().any(|sub| sub.id == id))
        {
            list.source = None;
        }
        list.transition = TransitionState::visible();
        list.proxy_endpoints = self.proxy_endpoint_labels();
        self.account_dialog = Some(list);
        if let Some(focus) = focus.as_ref().or(self.pool_focus.as_ref()) {
            window.focus(focus);
        }
        cx.notify();
    }

    pub(super) fn embedded_pool(&self) -> bool {
        self.pool_window.is_none() && self.shell_page() == crate::shell_state::Page::Proxies
    }

    pub(super) fn tab_account_field(
        &self,
        backwards: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = &self.account_dialog else {
            return;
        };
        if dialog.screen == Some(PoolScreen::List) {
            return;
        }
        if backwards {
            window.focus_prev();
        } else {
            window.focus_next();
        }
        if !dialog.form_focus.contains_focused(window, cx) {
            let busy = dialog.refresh.is_some()
                || dialog
                    .batch
                    .as_ref()
                    .is_some_and(|batch| !batch.can_confirm());
            let first_is_name = dialog.screen.is_none() && !dialog.removing
                || matches!(
                    dialog.screen,
                    Some(PoolScreen::Edit(_) | PoolScreen::AddSubscription)
                );
            let target = if backwards && !busy {
                dialog.save_focus.clone()
            } else if first_is_name && !backwards {
                dialog.name.read(cx).focus_handle(cx)
            } else {
                dialog.cancel_focus.clone()
            };
            window.focus(&target);
        }
        cx.stop_propagation();
    }

    pub(super) fn poll_cookie_logins(&mut self) -> bool {
        use crate::cookie_import::{LoginOutcome, login_outcome};
        let finished = self
            .cookie_logins
            .iter()
            .filter_map(|(id, (identity, started))| {
                if !self.workspace.contains_identity(*identity) {
                    return Some((*id, None));
                }
                let account = self.workspace.account(*id)?;
                login_outcome(&account.quota, started.elapsed().as_millis() as u64)
                    .map(|outcome| (*id, Some(outcome)))
            })
            .collect::<Vec<_>>();
        for (id, outcome) in &finished {
            self.cookie_logins.remove(id);
            if self.workspace.active_account_id() == Some(*id) {
                self.status = match outcome {
                    Some(LoginOutcome::Confirmed) => "Cookie 登录已确认".into(),
                    Some(LoginOutcome::Rejected) => {
                        "Cookie 登录未生效，可能已过期或不适用于当前环境，请重新导出".into()
                    }
                    Some(LoginOutcome::Unconfirmed) => {
                        "Cookie 已导入，暂未确认登录状态；请查看网页，如仍需登录请重新导出".into()
                    }
                    None => continue,
                };
            }
        }
        !finished.is_empty()
    }

    pub(super) fn exercise_account_dialogs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(identity) = self.workspace.active_browser_identity() else {
            return false;
        };
        let before = self.workspace.to_json().unwrap_or_default();
        let count = self.workspace.accounts.len();
        self.open_account_dialog(None, false, window, cx);
        let hidden = self.browsers.visible(identity.tab_id) == Some(false);
        self.new_tab(&NewTab, window, cx);
        let background_blocked = self.workspace.to_json().unwrap_or_default() == before;
        self.close_account_dialog(window, cx);
        let old_exit = self
            .account_dialog
            .as_ref()
            .map(|dialog| dialog.transition.generation());
        let cancelled = self.workspace.to_json().unwrap_or_default() == before;
        self.open_account_dialog(Some(identity.account_id), false, window, cx);
        if let Some(generation) = old_exit {
            self.finish_account_dialog_exit(generation, window, cx);
        }
        let reopened = self.account_dialog.as_ref().is_some_and(|dialog| {
            dialog.owner == Some(identity.account_id) && !dialog.transition.is_exiting()
        });
        if let Some(dialog) = &self.account_dialog {
            dialog
                .name
                .update(cx, |input, cx| input.set_text("已编辑的测试账号", cx));
        }
        self.save_account_dialog(window, cx);
        let renamed = self
            .workspace
            .account(identity.account_id)
            .is_some_and(|a| a.name == "已编辑的测试账号")
            && self.workspace.contains_identity(identity)
            && self.browsers.view(identity.tab_id).is_some();
        self.open_account_dialog(None, false, window, cx);
        if let Some(dialog) = &self.account_dialog {
            dialog
                .name
                .update(cx, |input, cx| input.set_text("弹窗新增测试", cx));
        }
        self.save_account_dialog(window, cx);
        self.save_account_dialog(window, cx);
        let created = self.workspace.accounts.len() == count + 1
            && self
                .account_dialog
                .as_ref()
                .is_none_or(|dialog| dialog.transition.is_exiting());
        let added = self.workspace.active_account_id();
        if created && let Some(id) = added {
            self.open_account_dialog(Some(id), true, window, cx);
            self.save_account_dialog(window, cx);
        }
        hidden
            && background_blocked
            && cancelled
            && reopened
            && renamed
            && created
            && self.workspace.accounts.len() == count
            && self.workspace.contains_identity(identity)
            && self.browsers.view(identity.tab_id).is_some()
    }
    pub(super) fn open_account_dialog(
        &mut self,
        owner: Option<AccountId>,
        removing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.save_enabled
            || self.cookie_dialog.is_some()
            || self
                .account_dialog
                .as_ref()
                .is_some_and(|dialog| !dialog.transition.is_exiting())
        {
            return;
        }
        let name = owner
            .and_then(|id| self.workspace.account(id))
            .map(|a| a.name.clone())
            .unwrap_or_default();
        let mut dialog = AccountDialog::new(owner, removing, &name, ProxyDraft::default(), cx);
        if owner.is_none() {
            dialog.set_default_name(format!("账号 {}", self.workspace.accounts.len() + 1), cx);
        }
        dialog.proxy_endpoints = self.proxy_endpoint_labels();
        if let Some(account) = owner.and_then(|id| self.workspace.account(id)) {
            dialog.language.update(cx, |input, cx| {
                input.set_text(
                    account
                        .browser_locale
                        .language
                        .as_deref()
                        .unwrap_or_default(),
                    cx,
                )
            });
            dialog.timezone.update(cx, |input, cx| {
                input.set_text(
                    account
                        .browser_locale
                        .timezone
                        .as_deref()
                        .unwrap_or_default(),
                    cx,
                )
            });
            dialog.force = account.network == muse_core::AccountNetwork::Direct
                || account.network.force_proxy();
            dialog.route = RouteChoice::from(account.network);
        }
        if let Some(view) = self
            .workspace
            .active_browser_identity()
            .and_then(|id| self.browsers.view(id.tab_id))
        {
            let _ = view.focus_parent();
        }
        if removing {
            window.focus(&self.focus);
        } else {
            window.focus(&dialog.name.read(cx).focus_handle(cx));
        }
        self.account_dialog = Some(dialog);
        self.ensure_page_freeze();
        self.browsers
            .sync_visibility(self.visible_browser_identity(), self.browser_bounds(window));
        cx.notify();
    }
    pub(super) fn close_account_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .account_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.picking)
        {
            self.close_network_picker(window, cx);
            return;
        }
        if self.account_dialog.as_ref().is_some_and(|dialog| {
            dialog
                .locale_menu
                .is_some_and(|(_, state)| !state.is_exiting())
        }) {
            self.close_locale_menu(window, cx);
            return;
        }
        if self.pool_modal_open() {
            if self
                .pool_window
                .is_some_and(|handle| handle.window_id() != window.window_handle().window_id())
            {
                return;
            }
            self.close_pool_modal(window, cx);
            return;
        }
        if self.embedded_pool() {
            if self
                .account_dialog
                .as_ref()
                .is_some_and(|d| d.screen == Some(PoolScreen::List))
            {
                self.navigate_shell(crate::shell_state::Page::Browser, window, cx);
            } else {
                self.show_proxy_pool_screen(PoolScreen::List, window, cx);
            }
            return;
        }
        if self.pool_window.is_some() && self.proxy_drawer_visible() {
            if self.pool_window.map(|handle| handle.window_id())
                != Some(window.window_handle().window_id())
            {
                return;
            }
            if self
                .account_dialog
                .as_ref()
                .is_some_and(|d| d.screen == Some(PoolScreen::List))
            {
                self.finish_pool_window(cx);
                window.remove_window();
            } else {
                self.show_proxy_pool_screen(PoolScreen::List, window, cx);
            }
            return;
        }
        let Some(dialog) = self.account_dialog.as_mut() else {
            return;
        };
        match dialog.screen {
            Some(PoolScreen::List) if self.account_dialog_return.is_some() => {
                self.account_dialog = self.account_dialog_return.take();
                if let Some(dialog) = &self.account_dialog {
                    window.focus(&dialog.name.read(cx).focus_handle(cx));
                }
                cx.notify();
                return;
            }
            Some(PoolScreen::Edit(_) | PoolScreen::Remove(_) | PoolScreen::Batch) => {
                self.show_proxy_pool_screen(PoolScreen::List, window, cx);
                return;
            }
            _ => {}
        }
        let Some(generation) = dialog.transition.begin_exit() else {
            return;
        };
        dialog.cookie.update(cx, |input, cx| input.set_text("", cx));
        window.focus(&self.focus);
        self.schedule_overlay_removal(
            MotionKind::Modal,
            generation,
            window,
            cx,
            Self::finish_account_dialog_exit,
        );
    }

    /// Click outside the panel: leave proxy sub-screens and close, like Esc twice.
    fn dismiss_account_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .account_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.picking)
        {
            self.close_network_picker(window, cx);
            return;
        }
        let Some(dialog) = self
            .account_dialog
            .as_mut()
            .filter(|dialog| !dialog.transition.is_exiting())
        else {
            return;
        };
        dialog.picking = false;
        dialog.network_transition = None;
        dialog.locale_menu = None;
        if matches!(
            dialog.screen,
            Some(PoolScreen::Edit(_) | PoolScreen::Remove(_) | PoolScreen::Batch)
        ) {
            self.show_proxy_pool_screen(PoolScreen::List, window, cx);
        }
        self.close_account_dialog(window, cx);
    }

    fn finish_account_dialog_exit(
        &mut self,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self
            .account_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.transition.finish_exit(generation))
        {
            return;
        }
        self.account_dialog = None;
        window.focus(&self.focus);
        self.ensure_active(window);
        cx.notify();
    }
    pub(super) fn save_account_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .pool_window
            .is_some_and(|handle| handle.window_id() != window.window_handle().window_id())
        {
            return;
        }
        // 保存完成后直接退出表单，不让尚未收起的选项列表截住关闭流程。
        if let Some(dialog) = self.account_dialog.as_mut() {
            dialog.locale_menu = None;
            dialog.picking = false;
            dialog.network_transition = None;
        }
        let Some(dialog) = self
            .account_dialog
            .as_ref()
            .filter(|dialog| !dialog.transition.is_exiting())
        else {
            return;
        };
        let owner = dialog.owner;
        let removing = dialog.removing;
        let name = dialog.name_or_default(cx);
        if let Some(screen) = dialog.screen {
            self.save_pool_screen(self.pool_content(dialog, screen), &name, window, cx);
            return;
        }
        let (route, force) = (dialog.route, dialog.force);
        if removing {
            let Some(id) = owner else {
                return;
            };
            let mut candidate = self.workspace.clone();
            let commit = candidate
                .remove_account(id)
                .and_then(|()| candidate.save(&self.data_dir.join("workspace.json")));
            if let Err(error) = commit {
                self.account_dialog.as_mut().unwrap().message = error;
                cx.notify();
                return;
            }
            self.workspace = candidate;
            self.show_start_page = self.workspace.accounts.is_empty();
            self.navigation_transition = TransitionState::entering();
            self.browsers.invalidate_account(id);
            self.avatars.remove(id);
            self.plan_labels.remove(&id);
            self.invites.remove(&id);
            self.cached_accounts.remove(&id);
            crate::account_cache::remove(&self.data_dir, id);
            self.fail_studio_job(id, "账号已移除", cx);
            self.sync_fields(cx);
            self.close_account_dialog(window, cx);
            return;
        }
        if owner.is_none() {
            let text = Zeroizing::new(dialog.cookie.read(cx).text());
            if !text.trim().is_empty() {
                let result = crate::cookie_import::parse(
                    &text,
                    &self.home,
                    (crate::page_observer::now_ms() / 1000) as i64,
                )
                .map_err(str::to_owned)
                .and_then(|cookies| {
                    self.create_cookie_account(&name, route, force, cookies, window, cx)
                });
                if let Err(error) = result {
                    if let Some(dialog) = self.account_dialog.as_mut() {
                        dialog.message = error;
                    }
                }
                cx.notify();
                return;
            }
        }
        let locale = match muse_core::BrowserLocale::from_input(
            &dialog.language.read(cx).text(),
            &dialog.timezone.read(cx).text(),
        ) {
            Ok(locale) => locale,
            Err(error) => {
                self.account_dialog.as_mut().unwrap().message = error;
                cx.notify();
                return;
            }
        };
        match proxy_pool::save_account_with_locale(
            &self.data_dir,
            &mut self.workspace,
            owner,
            &name,
            route,
            force,
            locale,
        ) {
            Ok(saved) => {
                if saved.browser_changed {
                    self.browsers.invalidate_account(saved.id);
                }
                if owner.is_none() {
                    self.show_start_page = false;
                    self.navigation_transition = TransitionState::entering();
                    if self.home != HOME_URL
                        && let Some(identity) = self.workspace.active_browser_identity()
                    {
                        self.workspace
                            .apply_browser_event(identity, BrowserEvent::Url(self.home.clone()));
                        self.persist();
                    }
                }
                self.proxy_editor.owner = None;
                self.sync_fields(cx);
                self.status = if owner.is_some() {
                    "账号已更新"
                } else {
                    "账号已创建"
                }
                .into();
                self.close_account_dialog(window, cx);
            }
            Err(error) => self.account_dialog.as_mut().unwrap().message = error,
        }
        cx.notify();
    }

    fn create_cookie_account(
        &mut self,
        name: &str,
        route: RouteChoice,
        force: bool,
        cookies: crate::cookie_import::CookieImport,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (mut candidate, saved) =
            proxy_pool::prepare_account(&self.data_dir, &self.workspace, None, name, route, force)?;
        let locale = self
            .account_dialog
            .as_ref()
            .map(|d| {
                muse_core::BrowserLocale::from_input(
                    &d.language.read(cx).text(),
                    &d.timezone.read(cx).text(),
                )
            })
            .transpose()?
            .unwrap_or_default();
        candidate.set_browser_locale(saved.id, locale)?;
        let identity = candidate
            .active_browser_identity()
            .ok_or("无法准备新账号")?;
        candidate.apply_browser_event(identity, BrowserEvent::Url(self.home.clone()));
        let account = candidate.account(saved.id).ok_or("无法准备新账号")?;
        let profile = account.profile_dir(&self.data_dir.join("profiles"));
        self.browsers.stage_cookie_import(
            BrowserRequest {
                identity,
                url: "about:blank",
                profile: &profile,
                network: account.network,
                locale: &account.browser_locale,
                proxy_credentials: candidate.proxy_credentials(account),
                diagnostic_origin: self.diagnostic_origin.as_deref(),
            },
            &cookies,
            window,
            self.browser_bounds(window),
        )?;
        if let Err(error) = candidate.save(&self.data_dir.join("workspace.json")) {
            self.browsers.discard_cookie_import(identity, &cookies);
            return Err(error);
        }
        self.workspace = candidate;
        self.show_start_page = false;
        self.navigation_transition = TransitionState::entering();
        self.proxy_editor.owner = None;
        self.sync_fields(cx);
        self.status = match self.browsers.activate_cookie_import(identity, &self.home) {
            Ok(()) => {
                self.cookie_logins
                    .insert(saved.id, (identity, Instant::now()));
                "Cookie 已导入，正在由 Muse 确认登录状态".into()
            }
            Err(error) => {
                self.browsers.invalidate_account(saved.id);
                error
            }
        };
        self.close_account_dialog(window, cx);
        Ok(())
    }
    pub(super) fn poll_account_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(dialog) = self.account_dialog.as_mut().filter(|dialog| {
            !dialog.transition.is_exiting() && matches!(dialog.screen, Some(PoolScreen::Edit(_)))
        }) else {
            return false;
        };
        let mut changed = false;
        let current = dialog.proxy(cx);
        if current != dialog.last_draft {
            dialog.last_draft = current;
            dialog.message.clear();
            dialog.test_ok = None;
            changed = true;
        }
        while let Ok(result) = dialog.receiver.try_recv() {
            dialog.pending = false;
            changed = true;
            if dialog.proxy(cx) == result.draft {
                dialog.test_ok = Some(result.result.is_ok());
                dialog.message = match result.result {
                    Ok(()) => {
                        "兼容探测：muse.ai:443 隧道建立通过；保存后在账号窗口验证实际路由与页面"
                            .into()
                    }
                    Err(error) => error,
                };
                changed = true;
            }
        }
        changed
    }
    fn test_dialog_proxy(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self
            .account_dialog
            .as_mut()
            .filter(|dialog| !dialog.transition.is_exiting())
        else {
            return;
        };
        if dialog.pending {
            return;
        }
        let trace_context = muse_proxy::trace::Context {
            action: muse_proxy::trace::new_id(),
            source: Some(muse_proxy::trace::Source::PoolTest),
            ..Default::default()
        };
        muse_proxy::trace::Event::new(
            trace_context,
            muse_proxy::trace::Stage::ManualAction,
            muse_proxy::trace::Outcome::Start,
        )
        .emit();
        let draft = dialog.proxy(cx);
        let upstream = match draft
            .proxy_url()
            .and_then(|url| muse_proxy::Upstream::parse(&url).map_err(|e| e.to_string()))
        {
            Ok(value) => value,
            Err(error) => {
                muse_proxy::trace::Event::new(
                    trace_context,
                    muse_proxy::trace::Stage::ProbeEnd,
                    muse_proxy::trace::Outcome::Configuration,
                )
                .emit();
                dialog.message = error;
                dialog.test_ok = Some(false);
                cx.notify();
                return;
            }
        };
        let sender = dialog.sender.clone();
        dialog.test_ok = None;
        dialog.pending = true;
        dialog.message = "正在测试代理认证及 muse.ai:443 隧道…".into();
        cx.background_executor()
            .spawn(async move {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| "无法启动连接测试".to_owned())
                    .and_then(|runtime| {
                        runtime
                            .block_on(upstream.probe_traced(trace_context))
                            .map_err(|e| e.to_string())
                    });
                let _ = sender.send(ConnectionResult { draft, result });
            })
            .detach();
        cx.notify();
    }
    fn paste_dialog_proxy(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
            && let Some(dialog) = self
                .account_dialog
                .as_mut()
                .filter(|dialog| !dialog.transition.is_exiting())
        {
            match ProxyDraft::from_url(text.trim(), dialog.force) {
                Ok(draft) => {
                    dialog.fill(draft, cx);
                    dialog.last_draft = dialog.proxy(cx);
                    dialog.message = "已填入，保存后生效".into();
                    dialog.test_ok = None;
                }
                Err(error) => {
                    dialog.message = error;
                    dialog.test_ok = Some(false);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn open_proxy_pool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pool_window.is_none() && self.account_dialog.is_none() {
            self.navigate_shell(crate::shell_state::Page::Proxies, window, cx);
            return;
        }
        if let Some(existing) = self.pool_window {
            cx.defer(move |cx| {
                let _ = existing.update(cx, |_, window, _| window.activate_window());
            });
            return;
        }
        if !self.save_enabled || self.cookie_dialog.is_some() || self.transfer_dialog.is_some() {
            return;
        }
        if self
            .account_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.screen.is_some())
        {
            return;
        }
        if let Some(dialog) = self.account_dialog.as_mut() {
            dialog.picking = false;
            dialog.network_transition = None;
        }
        self.account_dialog_return = self
            .account_dialog
            .take()
            .filter(|dialog| !dialog.transition.is_exiting());
        self.account_context = None;
        if let Some(view) = self
            .workspace
            .active_browser_identity()
            .and_then(|identity| self.browsers.view(identity.tab_id))
        {
            let _ = view.focus_parent();
        }
        self.show_proxy_pool_screen(PoolScreen::List, window, cx);
        let host = cx.entity().downgrade();
        let focus = cx.focus_handle();
        self.pool_focus = Some(focus.clone());
        let display = window.display(cx).map(|display| display.id());
        let work = crate::windows_caption::work_area(window)
            .unwrap_or_else(|| Bounds::centered(display, size(px(1112.), px(792.)), cx));
        let bounds = Bounds::centered_at(
            work.center(),
            size(
                (work.size.width - px(32.)).clamp(px(1.), px(1080.)),
                (work.size.height - px(32.)).clamp(px(1.), px(760.)),
            ),
        );
        cx.defer(move |cx| {
            let owner = host.clone();
            let opened = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    display_id: display,
                    window_min_size: Some(size(
                        bounds.size.width.min(px(420.)),
                        bounds.size.height.min(px(360.)),
                    )),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Muse · 代理管理".into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    let on_close = host.clone();
                    window.on_window_should_close(cx, move |_, cx| {
                        let _ = on_close.update(cx, |host, cx| host.finish_pool_window(cx));
                        true
                    });
                    cx.new(|cx| {
                        if let Some(entity) = host.upgrade() {
                            cx.observe(&entity, |_, _, cx| cx.notify()).detach();
                            cx.observe_release_in(&entity, window, |_, _, window, _| {
                                window.remove_window()
                            })
                            .detach();
                        }
                        window.focus(&focus);
                        let frame =
                            crate::windows_caption::CaptionBridge::install_pool(window).ok();
                        PoolWindow {
                            host,
                            focus,
                            frame,
                            border: None,
                        }
                    })
                },
            );
            let _ = owner.update(cx, |host, cx| {
                match opened {
                    Ok(handle) => host.pool_window = Some(handle),
                    Err(_) => {
                        host.finish_pool_window(cx);
                        host.status = "无法打开代理管理窗口".into();
                    }
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    fn finish_pool_window(&mut self, cx: &mut Context<Self>) {
        self.pool_window = None;
        self.pool_focus = None;
        self.account_dialog = self.account_dialog_return.take();
        let endpoints = self.proxy_endpoint_labels();
        if let Some(dialog) = self.account_dialog.as_mut() {
            dialog.proxy_endpoints = endpoints;
        }
        cx.notify();
    }

    fn refresh_subscription(&mut self, existing: Option<Uuid>, cx: &mut Context<Self>) {
        let Some(dialog) = self.account_dialog.as_mut() else {
            return;
        };
        let Some(window) = self.pool_window.map(Into::into).or(self.pool_host_window) else {
            return;
        };
        if dialog.refresh.is_some()
            || existing.is_some_and(|id| {
                matches!(
                    self.pool_feedback.get(&id),
                    Some(SourceFeedback::Reading(_))
                )
            })
        {
            return;
        }
        let (name, url) = if let Some(id) = existing {
            let Some(sub) = self.workspace.subscriptions.iter().find(|sub| sub.id == id) else {
                return;
            };
            match crate::subscriptions::source(&self.data_dir, sub) {
                Ok(source) => (sub.name.clone(), source),
                Err(error) => {
                    self.pool_feedback.insert(id, SourceFeedback::Failed(error));
                    cx.notify();
                    return;
                }
            }
        } else {
            (
                dialog.name.read(cx).text().trim().to_owned(),
                Zeroizing::new(dialog.secret.read(cx).text().trim().to_owned()),
            )
        };
        if name.is_empty() || name.chars().count() > 48 || name.contains("://") {
            dialog.message = "请填写 1–48 字的订阅名称".into();
            cx.notify();
            return;
        }
        if existing.is_none() && url.is_empty() {
            dialog.message = "请填写订阅地址".into();
            cx.notify();
            return;
        }
        let nonce = Uuid::new_v4();
        if let Some(id) = existing {
            self.pool_feedback
                .insert(id, SourceFeedback::Reading(nonce));
        } else {
            dialog.refresh = Some(nonce);
            dialog.message.clear();
        }
        cx.spawn(async move |host, cx| {
            let (url, result) = cx
                .background_executor()
                .spawn(async move {
                    let result = crate::subscriptions::fetch(&url);
                    (url, result)
                })
                .await;
            let added = host.update(cx, |host, cx| {
                    if let Some(id) = existing {
                        if !matches!(host.pool_feedback.get(&id), Some(SourceFeedback::Reading(ticket)) if *ticket == nonce) { return None; }
                    } else {
                        host.pending_pool_form(nonce)?;
                    }
                    let result = result.and_then(|entries| {
                        crate::subscriptions::replace(
                            &host.data_dir,
                            &mut host.workspace,
                            existing,
                            &name,
                            &url,
                            entries,
                        )
                    });
                    match result {
                        Ok(affected) => {
                            let affected_count = affected.len();
                            for id in affected {
                                host.browsers.invalidate_account(id);
                                host.fail_studio_job(id, "绑定的节点已变更，请检查账号出口", cx);
                            }
                            if let Some(id) = existing.or_else(|| host.workspace.subscriptions.last().map(|sub| sub.id)) {
                                host.pool_feedback.insert(id, if affected_count == 0 { SourceFeedback::Updated } else { SourceFeedback::Changed });
                            }
                            cx.notify();
                            if existing.is_none() {
                                let id = host.workspace.subscriptions.last()?.id;
                                let dialog = host.pending_pool_form(nonce)?;
                                dialog.refresh = None;
                                dialog.source = Some(id);
                                dialog.name.update(cx, |input, cx| input.set_text("", cx));
                                dialog.secret.update(cx, |input, cx| input.set_text("", cx));
                                if dialog.screen == Some(PoolScreen::AddSubscription) { return Some(id); }
                            }
                        }
                        Err(error) => {
                            if let Some(id) = existing {
                                host.pool_feedback.insert(id, SourceFeedback::Failed(error));
                            } else if let Some(dialog) = host.pending_pool_form(nonce) {
                                dialog.refresh = None;
                                dialog.message = error;
                                dialog.test_ok = Some(false);
                            }
                        }
                    }
                    cx.notify();
                    None
            }).ok().flatten();
            if let Some(id) = added {
                let _ = window.update(cx, |_, window, cx| { let _ = host.update(cx, |host, cx| {
                    if host.proxy_drawer_visible() && host.account_dialog.as_ref().is_some_and(|dialog|dialog.source==Some(id)) {
                        host.show_proxy_pool_screen(PoolScreen::List, window, cx);
                        if let Some(dialog) = &mut host.account_dialog { dialog.pool_list_mut().source = Some(id); }
                    } else if host.pool_parked.as_ref().is_some_and(|dialog|dialog.source==Some(id)) && let Some(mut dialog) = host.pool_parked.take() {
                        if let Some(previous)=dialog.parked.take() { dialog=*previous; }
                        dialog.screen=Some(PoolScreen::List);dialog.source=Some(id);dialog.refresh=None;
                        host.pool_parked=Some(dialog);cx.notify();
                    }
                }); });
            }
        })
        .detach();
        cx.notify();
    }

    fn show_proxy_pool_screen(
        &mut self,
        screen: PoolScreen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if screen == PoolScreen::List {
            if self.pool_modal_open() {
                self.close_pool_modal(window, cx);
            } else {
                self.restore_pool_list(window, cx);
            }
            return;
        }
        if self.pool_modal_open() {
            return;
        }
        let mut name = String::new();
        let mut message = String::new();
        let mut draft = ProxyDraft {
            enabled: true,
            ..Default::default()
        };
        if let PoolScreen::Edit(Some(id)) | PoolScreen::Remove(id) = screen {
            let Some(profile) = self.workspace.proxy_profile(id) else {
                return;
            };
            name.clone_from(&profile.name);
            if matches!(screen, PoolScreen::Edit(_)) {
                match proxy_pool::load(&self.data_dir, profile) {
                    Ok(saved) => draft = saved,
                    Err(error) => message = error,
                }
            }
        }
        if screen == PoolScreen::Edit(None) {
            draft.port = String::new();
        }
        let mut dialog = AccountDialog::new(None, false, &name, draft, cx);
        if let Some(previous) = self
            .account_dialog
            .as_ref()
            .filter(|dialog| dialog.screen.is_some())
        {
            dialog.tab = previous.tab;
            dialog.source = previous.source;
        }
        if screen == PoolScreen::Edit(None) {
            dialog.set_default_name(
                format!("代理 {}", self.workspace.proxy_profiles.len() + 1),
                cx,
            );
        }
        dialog.screen = Some(screen);
        dialog.pool_return_focus = window.focused(cx);
        if screen == PoolScreen::AddSubscription {
            dialog
                .secret
                .update(cx, |input, _| input.set_placeholder("订阅地址"));
        }
        if screen == PoolScreen::Batch {
            dialog.batch = Some(BatchImport::new());
        }
        dialog.message = message;
        if self.account_dialog.is_some() || self.account_dialog_return.is_some() {
            dialog.transition = TransitionState::entering();
        }
        dialog.parked = self.account_dialog.take().map(Box::new);
        if matches!(screen, PoolScreen::Edit(_) | PoolScreen::AddSubscription) {
            window.focus(&dialog.name.read(cx).focus_handle(cx));
        } else {
            window.focus(&dialog.cancel_focus);
        }
        if let Some(list) = dialog.parked.as_deref_mut() {
            list.transition = TransitionState::visible();
        }
        self.account_dialog = Some(dialog);
        cx.notify();
    }

    fn save_pool_screen(
        &mut self,
        screen: PoolScreen,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = match screen {
            PoolScreen::AddSubscription => {
                self.refresh_subscription(None, cx);
                return;
            }
            PoolScreen::DeleteSubscription(id) => {
                crate::subscriptions::remove(&self.data_dir, &mut self.workspace, id)
            }
            PoolScreen::List => return,
            PoolScreen::Batch => {
                self.confirm_proxy_batch(window, cx);
                return;
            }
            PoolScreen::Remove(id) => {
                proxy_pool::remove(&self.data_dir, &mut self.workspace, id).map(|()| Vec::new())
            }
            PoolScreen::Edit(id) => {
                let draft = self
                    .account_dialog
                    .as_ref()
                    .expect("open proxy form")
                    .proxy(cx);
                proxy_pool::save(&self.data_dir, &mut self.workspace, id, name, &draft)
            }
        };
        match result {
            Ok(affected) => {
                if let PoolScreen::DeleteSubscription(id) = screen {
                    self.pool_feedback.remove(&id);
                }
                for id in affected {
                    self.browsers.invalidate_account(id);
                    self.fail_studio_job(id, "账号代理已更新，请重新提交", cx);
                }
                self.refresh_proxy_editor(cx);
                self.show_proxy_pool_screen(PoolScreen::List, window, cx);
                if let Some(dialog) = self.account_dialog.as_mut() {
                    let dialog = dialog.pool_list_mut();
                    dialog.test_ok = Some(true);
                    dialog.message = match screen {
                        PoolScreen::Edit(_) => "代理已保存".into(),
                        PoolScreen::Remove(_) => "代理已删除".into(),
                        PoolScreen::DeleteSubscription(_) => "订阅已删除".into(),
                        _ => String::new(),
                    };
                }
            }
            Err(error) => {
                if let Some(dialog) = self.account_dialog.as_mut() {
                    dialog.message = error;
                    dialog.test_ok = Some(false);
                }
                cx.notify();
            }
        }
    }

    fn render_proxy_form(&self, dialog: &AccountDialog, cx: &Context<Self>) -> Div {
        let segment = |id, label, selected, protocol: Option<ProxyProtocol>| {
            keyboard_control(div().id(id))
                .flex_1()
                .h(px(30.))
                .rounded_md()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(if selected {
                    (colors().panel << 8) | 0xFF
                } else {
                    0x00000000
                }))
                .text_color(rgb(if selected {
                    colors().text
                } else {
                    colors().secondary
                }))
                .text_size(px(12.))
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .cursor_pointer()
                .when(selected, |e| e.shadow_sm())
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(dialog) = this.account_dialog.as_mut() {
                        dialog.enabled = protocol.is_some();
                        if let Some(protocol) = protocol {
                            let port = dialog.port.read(cx).text();
                            if protocol != dialog.protocol
                                && port.trim() == dialog.protocol.default_port().to_string()
                            {
                                dialog.port.update(cx, |input, cx| {
                                    input.set_text(&protocol.default_port().to_string(), cx)
                                });
                            }
                            let hint = protocol.default_port().to_string();
                            dialog.port.update(cx, |input, cx| {
                                input.set_placeholder(&hint);
                                cx.notify();
                            });
                            dialog.protocol = protocol;
                        }
                    }
                    cx.notify();
                }))
        };
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label("协议"))
                    .child(
                        div()
                            .p(px(3.))
                            .rounded_lg()
                            .bg(rgb(colors().fill))
                            .flex()
                            .gap_1()
                            .children(ProxyProtocol::ALL.map(|protocol| {
                                segment(
                                    protocol.scheme(),
                                    protocol.label(),
                                    dialog.enabled && dialog.protocol == protocol,
                                    Some(protocol),
                                )
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(dialog_field("服务器", dialog.host.clone())),
                    )
                    .child(
                        div()
                            .w(px(96.))
                            .flex_none()
                            .child(dialog_field("端口", dialog.port.clone())),
                    ),
            )
            .child(
                div()
                    .pt_3()
                    .border_t_1()
                    .border_color(rgb(colors().line))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(field_label("身份认证（可选）"))
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(dialog_field("用户名", dialog.user.clone())),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(dialog_field("密码", dialog.secret.clone())),
                            ),
                    ),
            )
            .child(keyboard_control(checkbox_row(
                "dialog-force",
                "本机地址也经过此代理",
                dialog.force,
                cx.listener(|this, _, _, cx| {
                    if let Some(dialog) = this.account_dialog.as_mut() {
                        dialog.force = !dialog.force;
                    }
                    cx.notify();
                }),
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(dialog_button(
                        "dialog-paste",
                        "粘贴代理地址",
                        ButtonKind::Secondary,
                        cx.listener(|this, _, _, cx| this.paste_dialog_proxy(cx)),
                    ))
                    .child(if dialog.pending {
                        disabled_button("测试中…")
                    } else {
                        dialog_button(
                            "dialog-test",
                            "测试连接",
                            ButtonKind::Secondary,
                            cx.listener(|this, _, _, cx| this.test_dialog_proxy(cx)),
                        )
                        .into_any_element()
                    }),
            )
            .when(!dialog.message.is_empty(), |el| {
                el.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(if dialog.test_ok == Some(false) {
                            colors().danger
                        } else {
                            colors().secondary
                        }))
                        .child(dialog.message.clone()),
                )
            })
    }

    pub(super) fn render_account_dialog(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let dialog = self.account_dialog.as_ref().unwrap();
        if let Some(screen) = dialog.screen {
            return self
                .render_pool_view(screen, dialog, window, cx)
                .children(self.render_pool_modal(window, cx));
        }
        let transition = dialog.transition;
        let exiting = transition.is_exiting();
        let viewport = window.viewport_size();
        let (title, subtitle) = if dialog.removing {
            ("移除账号", "只从账号列表移除")
        } else if dialog.owner.is_some() {
            ("编辑账号", "管理账号资料、浏览器环境和网络连接。")
        } else {
            ("新增账号", "每个账号使用独立的浏览器环境，登录互不影响。")
        };

        let close = icon_button(
            "dialog-close",
            "x",
            "关闭",
            true,
            false,
            cx.listener(move |this, _, window, cx| {
                this.close_account_dialog(window, cx);
            }),
        );
        let heading = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(crate::theme::HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(colors().text))
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(rgb(colors().secondary))
                    .child(subtitle),
            );
        let header = div()
            .flex_none()
            .px_6()
            .pt_5()
            .pb_2()
            .flex()
            .items_start()
            .gap_3()
            .child(heading)
            .child(close);

        let mut body = div()
            .id("account-dialog-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_4()
            .px_6()
            .pt_3()
            .pb_2();
        body = if dialog.removing {
            body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(rgb(colors().text))
                            .child(format!("确认移除「{}」？", dialog.name.read(cx).text())),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(19.))
                            .text_color(rgb(colors().secondary))
                            .child("账号的浏览器数据和登录状态会保留在本机，之后可以重新导入。"),
                    ),
            )
        } else {
            body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(section_title("账号信息"))
                    .child(dialog_field("账号名称", dialog.name.clone()))
                    .when(dialog.owner.is_none(), |element| {
                        element.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(dialog_field("Cookie 登录（可选）", dialog.cookie.clone()))
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(rgb(colors().muted))
                                        .child("支持 Cookie 文本或 JSON，留空后可在网页中登录。"),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .p_4()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(colors().line))
                    .bg(rgb(colors().canvas))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(section_title("浏览器环境"))
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(self.render_locale_field(LocaleField::Language, dialog, cx))
                            .child(self.render_locale_field(LocaleField::Timezone, dialog, cx)),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(17.))
                            .text_color(rgb(colors().muted))
                            .child(if dialog.owner.is_some() {
                                "修改环境或网络后会重新打开该账号的标签页，登录状态保留。"
                            } else {
                                "设置应用于此账号的所有标签页，默认跟随系统。"
                            }),
                    ),
            )
            .child(self.render_dialog_network(dialog, window, cx))
        };
        let notice = (!dialog.message.is_empty()).then(|| {
            div()
                .flex_none()
                .px_3()
                .py_2()
                .rounded_lg()
                .bg(rgb(if dialog.test_ok == Some(true) {
                    colors().fill
                } else {
                    tone(0xFEF3F2, 0x3D2225)
                }))
                .text_size(px(12.))
                .line_height(px(19.))
                .text_color(rgb(if dialog.test_ok == Some(true) {
                    colors().secondary
                } else {
                    tone(0xB42318, 0xFF9B94)
                }))
                .child(dialog.message.clone())
        });
        body = body.children(notice);

        let (save_label, save_kind) = if dialog.removing {
            ("确认移除", ButtonKind::Danger)
        } else if dialog.owner.is_none() {
            ("创建账号", ButtonKind::Primary)
        } else {
            ("保存", ButtonKind::Primary)
        };
        let cancel = dialog_button(
            "dialog-cancel",
            "取消",
            ButtonKind::Secondary,
            cx.listener(|this, _, window, cx| this.close_account_dialog(window, cx)),
        )
        .track_focus(&dialog.cancel_focus);
        let confirm = dialog_button(
            "dialog-save",
            save_label,
            save_kind,
            cx.listener(|this, _, window, cx| this.save_account_dialog(window, cx)),
        )
        .track_focus(&dialog.save_focus)
        .into_any_element();
        let footer = div()
            .flex_none()
            .px_6()
            .pt_3()
            .pb_5()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .when(!dialog.removing, |element| {
                element.child(
                    div()
                        .flex_1()
                        .text_size(px(11.))
                        .text_color(rgb(colors().muted))
                        .child("Ctrl+Enter 保存 · Esc 取消"),
                )
            })
            .child(cancel)
            .child(confirm);

        let panel = div()
            .id("account-modal")
            .track_focus(&dialog.form_focus)
            .size_full()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_locale_menu(window, cx);
                    this.close_network_picker(window, cx);
                    cx.stop_propagation();
                }),
            )
            .bg(rgb(colors().panel))
            .flex()
            .flex_col()
            .child(header)
            .child(body)
            .child(footer);
        let surface = {
            let max_height = (f32::from(viewport.height) - 80.).max(360.);
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(crate::motion::animate(
                    panel
                        .w(px((f32::from(viewport.width) - 32.).clamp(300., 620.)))
                        .h_auto()
                        .max_h(px(max_height))
                        .rounded(px(14.))
                        .border_1()
                        .border_color(rgb(modal_border()))
                        .shadow_lg(),
                    transition,
                    self.motion_policy,
                    crate::motion::MotionKind::Modal,
                    8.,
                ))
        };
        div()
            .id("account-modal-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.dismiss_account_dialog(window, cx);
                }),
            )
            .child(crate::motion::fade(
                div().absolute().inset_0().bg(rgba(0x18181B47)),
                transition,
                self.motion_policy,
            ))
            .child(surface)
            .when(exiting, |element| {
                element.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                )
            })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ButtonKind {
    Primary,
    Secondary,
    Danger,
}

fn disabled_button(label: &'static str) -> AnyElement {
    div()
        .h(px(34.))
        .px_4()
        .flex()
        .items_center()
        .rounded_lg()
        .bg(rgb(colors().fill))
        .text_color(rgb(colors().muted))
        .child(label)
        .into_any_element()
}

fn section_title(label: &'static str) -> Div {
    div()
        .text_size(px(crate::theme::SECTION))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

fn column(width: f32, text: impl Into<SharedString>) -> Div {
    div().w(px(width)).flex_none().child(text.into())
}

pub(super) fn dialog_button(
    id: &'static str,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (background, hover, text) = match kind {
        ButtonKind::Primary => (
            colors().primary,
            colors().primary_hover,
            colors().on_primary,
        ),
        ButtonKind::Secondary => (colors().fill, colors().fill_hover, colors().text),
        ButtonKind::Danger => (
            colors().danger,
            tone(0xB42318, 0xFF9B94),
            colors().on_primary,
        ),
    };
    let label: SharedString = label.into();
    keyboard_control(div().id(id))
        .h(px(34.))
        .px_4()
        .flex_none()
        .rounded_lg()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(background))
        .text_color(rgb(text))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover)))
        .on_click(on_click)
        .child(label)
}

fn link_button(
    id: &'static str,
    label: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    keyboard_control(div().id(id))
        .px_1()
        .rounded_sm()
        .text_size(px(12.))
        .text_color(rgb(colors().blue))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(tone(0xEEF3FE, 0x24334F))))
        .on_click(on_click)
        .child(label)
}

fn checkbox_row(
    id: &'static str,
    label: &'static str,
    checked: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .child(
            div()
                .size(px(16.))
                .flex_none()
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(if checked {
                    colors().blue
                } else {
                    tone(0xC9C9CF, 0x60606D)
                }))
                .bg(rgb(if checked {
                    colors().blue
                } else {
                    colors().panel
                }))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.))
                .text_color(rgb(colors().on_primary))
                .child(if checked { "✓" } else { "" }),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(colors().secondary))
                .child(label),
        )
        .on_click(on_click)
}

fn field_label(label: &'static str) -> Div {
    div()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(colors().secondary))
        .child(label)
}

fn field_box(input: Entity<TextInput>) -> impl IntoElement {
    crate::input::InputField::new(
        input,
        div()
            .rounded_lg()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(tone(0xE4E4E7, 0x3F3F46)))
            .bg(rgb(colors().panel)),
    )
}

fn modal_border() -> u32 {
    tone(0xE4E4E7, 0x3F3F46)
}

pub(super) fn dialog_field(label: &'static str, input: Entity<TextInput>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(field_label(label))
        .child(field_box(input))
}
