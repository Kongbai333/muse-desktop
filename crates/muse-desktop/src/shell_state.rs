use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Browser,
    Studio,
    Canvas,
    Proxies,
}

impl Page {
    pub const ALL: [Self; 4] = [Self::Browser, Self::Studio, Self::Canvas, Self::Proxies];
    pub fn label(self) -> &'static str {
        match self {
            Self::Browser => "浏览器",
            Self::Studio => "创作工作室",
            Self::Canvas => "画布",
            Self::Proxies => "代理池",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Self::Browser => "world",
            Self::Studio => "flask",
            Self::Canvas => "layout-grid",
            Self::Proxies => "shield-check",
        }
    }
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|page| *page == self).unwrap_or(0)
    }
    pub fn launch() -> Self {
        std::env::args()
            .collect::<Vec<_>>()
            .windows(2)
            .find(|pair| pair[0] == "--workspace-page")
            .map(|pair| match pair[1].as_str() {
                "studio" => Self::Studio,
                "canvas" => Self::Canvas,
                "proxies" => Self::Proxies,
                _ => Self::Browser,
            })
            .unwrap_or_else(|| {
                if std::env::args().any(|arg| arg == "--studio-layout-check") {
                    Self::Studio
                } else {
                    Self::Browser
                }
            })
    }
}

#[derive(Serialize, Deserialize)]
pub struct ShellState {
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default = "default_account_width")]
    pub account_width: f32,
    #[serde(skip)]
    pub page: Page,
}

fn default_account_width() -> f32 {
    236.
}
impl Default for ShellState {
    fn default() -> Self {
        Self {
            collapsed: false,
            account_width: default_account_width(),
            page: Page::Browser,
        }
    }
}

impl ShellState {
    pub fn load(root: &Path) -> Self {
        let path = root.join("shell-layout.json");
        let mut value: Self = std::fs::metadata(&path)
            .ok()
            .filter(|m| m.len() <= 4096)
            .and_then(|_| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        value.page = Page::launch();
        if !value.account_width.is_finite() || !(212. ..=400.).contains(&value.account_width) {
            value.account_width = default_account_width();
        }
        value
    }
    pub fn save(&self, root: &Path) -> Result<(), String> {
        let temporary = root.join(format!(".shell-{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(root)?;
            std::fs::write(&temporary, serde_json::to_vec(self)?)?;
            std::fs::rename(&temporary, root.join("shell-layout.json"))
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result.map_err(|_| "无法保存导航栏布局".into())
    }
}
