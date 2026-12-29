基于上游 DegenView v0.6.0-rc.62 的中文增强分支（`xinyuzjj/degenview`），上游只作参考，内容按本 fork 的实际改动单独维护。

## 相对上游的主要改动
- **A 股数据**：腾讯源日线全历史翻页；报价 40 只/批、4 线程并行；新增「新浪财经（Sina Finance）」不复权日线源，可在交易所下拉切换或输入 `SINA:sh600519`；腾讯约 4 req/s、新浪 1 req/s，遇 403/418/429 整源冷却 60 秒。
- **财经日历**：常见宏观事件名中文化；方向提示——已公布按「实际值 vs 预测值」，未公布按「预测值 vs 前值」，通胀/利率/薪资/失业/库存偏高偏空，增长/景气/就业/消费偏高偏多。
- **副图指标**：右键数值轴拖动或滚轮缩放、双击重置、副图内上下拖动平移、副图右键/指标行菜单「Auto (fits data to screen)」；缩放和平移随脚本窗格保存。
- **样式 / Pine**：样式页分区，K 线阴线单独配色、精度下拉、plot 线型（实线/虚线/点线）、涨跌配色切换、成交量等数量按万/亿显示。
- **界面与数据**：时间轴沉底布局、自选列表重做、标题菜单、A 股 / A 股期货选股选项卡；预测市场（Polymarket / Kalshi）已屏蔽为占位拒绝。

## 安装
- **Windows x64**：下载 `DegenView-<tag>-windows-x64-setup.exe` 双击安装（每用户），或 `DegenView-<tag>-windows-x64.zip` 便携版解压运行 `degenview.exe`。
- **Windows arm64**：下载 `DegenView-<tag>-windows-arm64-setup.exe` 或 `DegenView-<tag>-windows-arm64.zip`，适用于 Windows on ARM。
- **macOS arm64**：下载 `DegenView-<tag>-macos-arm64.dmg` 或 `.zip`；构建未签名、未公证，首次打开需右键 → 打开，或执行 `xattr -dr com.apple.quarantine /Applications/DegenView.app`。
- **Linux x64 / arm64**：解压对应 `DegenView-<tag>-linux-<arch>.tar.gz` 后运行 `./degenview`（需要 glibc 2.35+）。
- **Linux Flatpak**：`flatpak install --user ./DegenView-<tag>-linux-<arch>.flatpak`（x64 与 arm64 各一个包）。
- 安装包均未做代码签名，Windows SmartScreen 可能提示，选择「仍要运行」。
- 数据目录：Windows `%APPDATA%\es.nico.degenview`；macOS `~/Library/Application Support/es.nico.degenview`；Linux `~/.local/share/es.nico.degenview`。
