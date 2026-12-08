(() => {
  // 只同步 Muse 自身的主题类；其他网站继续使用浏览器的标准颜色偏好。
  if (window.top !== window || !['muse.ai', 'www.muse.ai'].includes(location.hostname)) return;
  if (window.__museDesktopThemeSync) {
    window.__museDesktopThemeSync();
    return;
  }

  const preference = matchMedia('(prefers-color-scheme: dark)');
  let observedRoot;
  const sync = () => {
    const root = document.documentElement;
    if (!root) return;
    const theme = preference.matches ? 'dark' : 'light';
    const other = preference.matches ? 'light' : 'dark';
    // 仅在状态有差异时写入，避免与网页初始化和主题监听形成循环。
    if (root.classList.contains(other)) root.classList.remove(other);
    if (!root.classList.contains(theme)) root.classList.add(theme);
    if (root.style.colorScheme !== theme) root.style.colorScheme = theme;
  };
  const observer = new MutationObserver(sync);
  const attach = () => {
    const root = document.documentElement;
    if (root && root !== observedRoot) {
      observer.disconnect();
      observedRoot = root;
      observer.observe(root, { attributes: true, attributeFilter: ['class'] });
    }
    sync();
  };
  window.__museDesktopThemeSync = attach;
  preference.addEventListener('change', sync);
  document.addEventListener('DOMContentLoaded', attach, { once: true });
  window.addEventListener('pageshow', attach);
  attach();
  // 初始化脚本可能早于 <html>，在根元素出现时立即接入，减少浅色闪屏。
  if (!document.documentElement) {
    const pending = new MutationObserver(() => {
      if (document.documentElement) {
        pending.disconnect();
        attach();
      }
    });
    pending.observe(document, { childList: true });
  }
})();
