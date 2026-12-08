//! One writer per actual data directory, including path aliases/junctions.
use gpui::{
    App, AppContext, Application, Bounds, Context, Render, Window, WindowOptions, div, prelude::*,
    px, rgb, size,
};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::Path,
};

pub fn acquire(root: &Path) -> Result<File, String> {
    std::fs::create_dir_all(root).map_err(|_| "无法打开资料目录，请检查目录权限。".to_owned())?;
    // A share-denied handle is tied to the file, not its spelling. It also
    // releases on a crash; a leftover filename alone never blocks a restart.
    let mut file = OpenOptions::new().create(true).truncate(false).write(true).share_mode(0)
        .open(root.join(".muse-owner.lock"))
        .map_err(|error| match error.raw_os_error() {
            Some(32 | 33) => "此资料目录已在另一个 Muse 窗口中打开。请使用原窗口，或关闭它后重新打开。独立试用请从隔离演示入口启动。".to_owned(),
            _ => "无法独占打开资料目录，请检查目录权限后重试。".to_owned(),
        })?;
    file.set_len(0)
        .map_err(|_| "无法写入资料目录占用记录。".to_owned())?;
    writeln!(file, "{}", std::process::id())
        .map_err(|_| "无法写入资料目录占用记录。".to_owned())?;
    Ok(file)
}

struct Notice {
    message: String,
    directory: String,
}
impl Render for Notice {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let c = crate::theme::colors();
        div()
            .size_full()
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .font_family(crate::theme::UI_FONT)
            .text_size(px(13.))
            .bg(rgb(c.panel))
            .text_color(rgb(c.text))
            .child(
                div()
                    .text_size(px(crate::theme::HEADING))
                    .child("资料目录暂时不可用"),
            )
            .child(self.message.clone())
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(c.secondary))
                    .child(self.directory.clone()),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("close-owner-notice")
                    .h(px(34.))
                    .px_4()
                    .rounded_md()
                    .bg(rgb(c.primary))
                    .text_color(rgb(c.on_primary))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child("关闭")
                    .on_click(|_, _, cx| cx.quit()),
            )
    }
}
pub fn show(root: &Path, message: String) {
    let directory = root.display().to_string();
    if let Ok(bytes) = std::fs::read(root.join("display.json"))
        && let Ok(display) = serde_json::from_slice::<muse_core::DisplayPreferences>(&bytes)
    {
        crate::theme::set_mode(display.theme);
    }
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(560.), px(300.)), cx);
        let _ = cx.open_window(
            WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, cx| cx.new(|_| Notice { message, directory }),
        );
        cx.activate(true);
    });
}

pub fn browser_error(stage: &str, error: windows::core::Error) -> String {
    let code = error.code().0 as u32;
    match code {
        0x8007139F => format!(
            "此账号的浏览器资料仍被不同设置的浏览器环境占用（{stage}，0x{code:08X}）。请关闭使用同一资料目录的其他 Muse 窗口，等待原浏览器退出后点重试；账号资料和代理绑定会保留。"
        ),
        _ => format!(
            "浏览器{stage}失败（0x{code:08X}）。请重试；若仍失败，请检查 WebView2 状态与资料目录权限。"
        ),
    }
}
