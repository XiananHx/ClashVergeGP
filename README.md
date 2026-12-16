# Clash Verge GP

使用 **Rust + GPUI ([gpui-kit](https://gpui-kit.com))** 开发的跨平台 Clash (Mihomo) 图形客户端 MVP，支持 Windows、macOS 和 Linux。

## 已实现功能

- **Mihomo 内核与 Geo 数据库**：一键下载/更新 Mihomo 内核与 GeoIP/GeoSite/MMDB 数据库（支持 GitHub 镜像前缀），配置校验（`mihomo -t`）、启动、停止、重启，退出时自动清理子进程和系统代理。
- **系统托盘与开机自启**：跨平台系统托盘图标与右键菜单（显示窗口、切换规则/全局/直连模式、开关系统代理、退出），支持关闭窗口最小化到托盘与开机自启。
- **订阅配置与全局覆写 (Merge)**：导入远程 Clash 订阅链接、导入本地 YAML 配置、解析 `subscription-userinfo` 流量信息、手动/定时自动更新订阅（6h/12h/24h）、内置全局 YAML 覆写编辑器（支持 `prepend-rules` / `append-rules` 等指令与层级深度合并）。
- **代理节点**：展示代理组和节点列表，支持节点名称/协议搜索、默认/按延迟/按名称排序、隐藏超时节点，支持规则/全局/直连切换、节点切换与整组/单节点测延迟。
- **分流规则**：查看生效的分流规则（支持搜索过滤），管理并一键更新 Rule Providers（规则集）和 Proxy Providers（代理集合）。
- **系统代理、TUN 模式与终端代理**：基于 `sysproxy` 一键开关系统代理（支持 Bypass）；支持 TUN 虚拟网卡模式（可配 `mixed`/`system`/`gvisor` 协议栈、MTU、Strict Route，自动检测管理员/root 权限并注入 DNS）；一键复制 PowerShell / Bash / CMD 终端代理命令。
- **全局快捷键**：基于 `global-hotkey` 支持自定义全局热键（默认 `Alt+Shift+V` 显示/隐藏窗口、`Alt+Shift+P` 开关系统代理、`Alt+Shift+T` 开关 TUN、`Alt+Shift+M` 循环切换代理模式）。
- **备份与同步**：支持 WebDAV 云端备份/恢复与连接测试，也支持本地一键导出/导入完整配置 ZIP 包。
- **概览页**：显示内核状态、实时上传/下载速度、累计流量、活跃连接数、内核内存占用及最近 60 秒流量柱状图。
- **连接页**：查看活跃连接、按域名/IP/节点/进程过滤、断开单条或全部连接。
- **日志页**：实时接收内核日志流，按日志级别过滤、清空日志。
- **设置页**：配置混合端口、外部控制端口、Allow LAN、IPv6、测延迟 URL、GitHub 镜像、开机自启、关闭最小化到托盘、启动自动运行内核、深色/浅色主题切换。

## 目录结构

```text
src/
├── main.rs            # GPUI 应用入口、窗口初始化、退出清理
├── state.rs           # 响应式全局状态 AppState（异步任务、流式数据订阅）
├── core/              # 与 UI 解耦的核心逻辑
│   ├── mod.rs         # 流量/速度格式化工具
│   ├── paths.rs       # 跨平台配置与内核目录布局
│   ├── settings.rs    # 持久化应用设置
│   ├── profiles.rs    # 远程订阅下载、本地导入与 YAML 校验
│   ├── mihomo.rs      # 运行时配置生成、内核子进程管理与自动下载
│   ├── api.rs         # Mihomo REST API 与流式接口客户端
│   └── sysproxy.rs    # 跨平台系统代理开关
└── ui/                # GPUI 页面与组件
    ├── mod.rs         # 侧边栏导航与主视图容器
    ├── home.rs        # 概览页
    ├── proxies.rs     # 代理节点页
    ├── profiles.rs    # 订阅配置页
    ├── connections.rs # 连接页
    ├── logs.rs        # 日志页
    └── settings.rs    # 设置页
```

## 构建与运行

### 环境要求

- Rust 工具链（edition 2024）
- **Windows**：Visual Studio Build Tools（MSVC C++ 工具集）
- **macOS**：Xcode Command Line Tools
- **Linux**：Wayland / X11 开发库及 Vulkan/OpenGL 驱动

### 运行

```bash
cargo run
```

### 运行单元测试

```bash
cargo test
```

## 后续扩展方向

- Windows 服务模式 / macOS & Linux 提权助手（免每次管理员运行开启 TUN）
- JS 脚本增强（Script 覆写）
- PAC 自动代理脚本模式与系统代理守卫
- 多语言（i18n）与三平台安装包打包脚本（`.msi` / `.dmg` / `.AppImage`）
