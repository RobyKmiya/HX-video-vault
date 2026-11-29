# 影匣（VideoVault）交接单

> 交接：2026-11-27 03:30 ｜ 交接人：workbuddy（深天玥）
> 本文件是**自包含**的：新代理零上下文，从这份 + 第五节开工清单就能接手。
> 接手第一步：`node D:/DSH/agent-dispatch/board.mjs check --project yingxia` 核对登记，
> 再读 `projects/yingxia/state.json` 的 notes（每轮的最新差异都在里面）。
> 细节资料索引见 `docs/handoff/README.md`。

---

## 一、一句话现状

影匣已装 **1.2.7**（FileVersion 1.2.7 / exe 9,710,080 B / exe 2026-11-28 13:40:18），
看板登记一致（**源码 HEAD 以 `board.mjs check` 实读为准**，不要信本文里的哈希 —— 文档一提交就过期）。
1.2.5～1.2.7 三批（2026-11-28）：`we-export` 导出后改 `sync-collections` 纯 SQL 增量同步、不再全库扫描；
hanime 直链媒体识别 + 油猴脚本从 DOM 抓真实直链；**按管理员浏览器抓包实测重写 hanime 解析器**；
新增 GitHub Actions 云端构建（打 `v*` tag 自动发 Release）。以上均未附带广播，17:08 由另一窗口统一收尾登记。
**管理员 2026-11-27 03:03 实机验收通过**：重复清理面板、网格缩放与 Ctrl+滚轮、去重后交互全部确认可用。

0.1.30/0.1.31 这批交付：**编号文件夹**（1、2、3…每夹 200，只往后追加，取消留空回填）、
**导入/位置计数**（detail 里可见，schema v8）、**启动与扫描时自动整理**（浏览器下到库根/老夹的视频自动归位）、
**每页独立排序记忆**、**收藏夹按分类分组**、**橙黑暗色主题（默认）+ 自定义主色**；0.1.31 修了整理时路径混写导致重复登记的坑。

0.1.29 这批交付 **Windows 风格的选择方式**：Ctrl+A 全选（按当前筛选把全部匹配条目选中，不止已加载一屏）、
Shift 连选区间、Ctrl 单击切换、**空白处拖拽框选**（拖到边缘自动滚动）、工具栏「全选」按钮、Esc 清空选择。

0.1.28 这批交付两项：**回收站彻底删除**（连磁盘文件一起删，删后不可恢复；批量栏/详情/右键三入口 + 二次确认）、
**修掉"全库扫描把回收站全部复活"的 Bug**（之前每扫一次就会撤销去重成果）。

0.1.27 这批交付的是 P0/P1 四项：清幽灵行 201 条（2149 → 1948，账面 113.5 GB 假占用消失）、
源码自动备份、视频网格缩放、**内容查重**（v7 迁移 + blake3 指纹，实测 57 组 / 35 GB，
59 个副本进回收站，剩余重复组 0）。

**没有半截功能。** 剩下的全是"需要人工点一遍"的实机验收项，和几件明确排期外的事（mpv 联调、hanime 插件）。接触表已于 11-27 上午用 `vaultctl sheets` 补满（1884/1884，0 失败）。
2026-11-27 03:58 起 `lib.rs` 已从 1893 行拆到 383 行：81 个命令按领域搬到 `src-tauri/src/commands/` 下 12 个子模块；04:30 起 `db.rs` 从 2876 行拆到 272 行：共享类型/helper 留原处，54 个业务函数 + 19 个测试搬到 `src-tauri/src/db/` 下 10 个子模块，`crate::db::xxx` 调用路径不变。04:40 起 `App.tsx` 从 1951 行拆到 1446 行：5 个独立子组件（BootSplash/ImportHud/SettingsModal/SheetPanel/CollectionManager）搬到 `src/components/`，正文逐字节一致。三批都是纯结构重构；连同回收站彻底删除一起随 **0.1.28** 发出。

**当前唯一源码 = `D:\VideoVault`**（内置盘）。E 盘源码副本已于 11-27 03:15 全部清空 —— E 盘是外置 USB NVMe，
出过两次 `ERROR_DEVICE_HARDWARE_ERROR(483)`，查明是线材/接触不良，但结论仍是：外置盘只放素材，不放唯一副本。

---

## 二、项目与工具链

| 项 | 值 |
|---|---|
| 源码 | `D:\VideoVault`（master） |
| 安装位置 | `C:\Users\Administrator\AppData\Local\影匣\video-vault.exe` |
| 技术栈 | Tauri 2 + Rust（`src-tauri/src/`）+ rusqlite 0.43 + WebView2 + React 19（`src/`） |
| 媒体库根 | `F:\Hthings\Supervideo`（数据库 `F:\Hthings\Supervideo\.vault\vault.db`） |
| 规模 | 后端 8,830 行 / 13 文件；前端 5,978 行 / 24 文件；Rust 单测 55 个 |
| 日常发版 | `node scripts/release.mjs`（补丁位 +1，自带检查→打包→装机；`--no-test` 只改前端时用，`--reopen` 装机后自动拉起） |
| 类型检查 | `npm run check`（tsc --noEmit） |
| 前端构建 | `npm run build`（tsc + vite build） |
| Rust 单测 | PowerShell 通道跑 `cargo test --manifest-path src-tauri/Cargo.toml --lib` |
| 命令行工具 | `npm run build:cli` → `src-tauri/target/release/vaultctl.exe` |
| 看板核对 | `node D:/DSH/agent-dispatch/board.mjs check --project yingxia` |
| 推水位 | `node D:/DSH/agent-dispatch/hooks/dsh-hook.mjs mark-synced --repo D:/VideoVault` |
| 广播 | `node D:/DSH/agent-dispatch/agentctl.mjs broadcast --as workbuddy --task T-VVxx --status 已完成 --title "…" --text "…"`（管理员要求：每完成一批实质工作**主动**广播，不等催） |
| 收尾三件套 | `projects/yingxia/state.json`（version/head/exeMtime/notes）+ `projects/yingxia/BOARD.md`（头部登记 + 时间线 + 待办）+ `prompts/31-yingxia.md`，然后 `board.mjs check` 必须"与登记状态一致" |

**环境注意**
- `cargo test` 在 Bash 通道会被 SIGTERM → **必须用 PowerShell 通道**。
- `cargo check` 会改 `Cargo.lock`，记得一并提交。
- **打包前必须手动关掉影匣**（Windows 锁住 exe 会让链接失败）。脚本刻意不调 taskkill —— 安全策略会拦。
- **影匣 GUI 开着时 `vaultctl` 会报 `attempt to write a readonly database`**，那不是权限问题，是 `video-vault.exe` 独占着库。跑 CLI 前先确认应用关了。
- 生产编译必须带 `--features tauri/custom-protocol`，漏了会编出连 `localhost:1421` 的开发版 exe。
- zip 去掉 lzma/xz（本机 lib.exe 1114 崩溃，LZMA 条目打不开）。
- 构建用 `CARGO_TARGET_DIR=D:/vv-target-rel`；提交若遇 EPERM，用 `git write-tree` + `commit-tree -F <msg>` + `update-ref`。

---

## 三、代码地图（新代理最容易迷路的模块）

### 后端 `src-tauri/src/`

| 模块 | 行数 | 职责 |
|---|---|---|
| `db.rs` | 272 | 只留 `SCHEMA_VERSION=7` / `VideoRecord` / `LibraryContext` / `VideoStamp` / 共享 helper（`now_secs` `map_video` `escape_like` `rel_dir_of` 家族等）+ `pub(crate) use` re-export。**业务函数已拆到 `src-tauri/src/db/` 下 9 个领域子模块**（schema / dedupe / videos / covers / tags / collections / folder / stats / downloads）+ `tests.rs`，`crate::db::xxx` 路径不变。`schema.rs` 含 `open_library(root)` 唯一入口、`migrate()` 逐版升级、`normalize_and_dedupe_videos()` 路径规范化与重复登记合并 |
| `lib.rs` | 383 | 只留 `Settings` / `AppInner` / `AppState`（`Arc<Mutex<AppInner>>`）+ settings 读写 + `library()` 辅助 + 单实例守卫 + `run()` 注册。**命令已拆到 `src-tauri/src/commands/` 下 12 个领域子模块**（settings / browse / collections / player / sheets / dedupe / downloads / editing / covers / imports / files / window），`mod.rs` 是共用导入 prelude；约 80 个命令，见下方分组 |
| `edit.rs` | 925 | 剪辑：裁剪/拼接/压缩，ffmpeg 前端最小封装。任务全程不持 AppState 锁 |
| `media.rs` | 659 | 探测/缩略图/指纹。`probe()` ffprobe 元数据；`contact_sheet()` 接触表（**要线性解码整片，实测 18 秒/条**）；`fingerprint()` = blake3(大小 + 首 8 MB + 尾 8 MB)，**不含 mtime**，为的是识别跨盘改名副本 |
| `importer.rs` | 524 | 拖拽导入。按 `<导入根>\0-199`、`200-399`… 每夹 200 条顺序装，删除产生的缺口由新导入**往前补**（优先填最小序号未满夹） |
| `downloader.rs` | 329 | 网页链接下载。HTTP 层用系统 curl（自带断点续传/TLS），**通用正则直链抽取**，无站点解析器、无 cookie、无 HLS |
| `models.rs` | 295 | `VideoRecord` 等结构。压缩包里每个视频条目都是独立一条（画匣是"一本=一个文件"，视频不能照搬） |
| `fileops.rs` | 284 | 重命名/移动/资源管理器定位。同盘走 `fs::rename` 元数据操作（毫秒级），跨卷才真复制 |
| `mpv.rs` | 256 | mpv JSON IPC 控制层。mpv 是**独立顶层窗口**（`--force-window`，不是嵌在 webview 里） |
| `player.rs` | 240 | 播放解析。`resolve()` 把条目解析成真实媒体路径（压缩包条目在这里解出来）；`backfill_meta()` 补时长/分辨率 |
| `proc.rs` | 40 | 子进程统一入口。设 `CREATE_NO_WINDOW` 避免 ffprobe/ffmpeg/curl 在屏幕上闪一片黑框 |
| `bin/vaultctl.rs` | 504 | 本地 JSON 接口，供脚本/agent 自动化。子命令见第四节 |

**命令分组（`lib.rs` 的 `generate_handler!`）**
- 库与设置：`app_settings` `set_library` `update_settings` `pick_directory` `scan` `stats`
- 浏览：`query_videos` `get_video` `patch_video` `list_folder_children` `video_cover`
- 标签/收藏夹：`list_tags` `create_tag` `update_tag` `set_tag_video` `bulk_tag` `list_collections` `create_collection` `rename_collection` `set_collection_group` `delete_collection` `restore_collection` `set_collection_video` `reorder_collections` `reorder_collection_videos`
- 播放：`playback_info` `play_external` `record_watch` `watch_history` `player_engines` `mpv_open` `mpv_command` `mpv_close`
- 封面/接触表：`make_contact_sheet(s)` `cancel_contact_sheets` `clear_contact_sheets` `sheet_status` `reset_folder_covers` `set_cover_image` `set_cover_from_time` `set_cover_from_mpv` `mpv_cover_path` `clear_cover`
- 文件编辑：`rename_video` `move_videos` `move_targets` `reveal_video` `trash_video` `import_videos` `import_status` `cancel_import`
- 剪辑：`trim_video` `concat_video` `compress_videos` `edit_status` `cancel_edit` `probe_media` `pick_video_files`
- 下载：`resolve_link` `list_downloads` `add_download` `remove_download` `start_downloads`
- 窗口：`set_immersive` `set_fullscreen` `hide_main_window` `get_boss_recall` `set_boss_recall`
- 查重（v7 新增）：`dedupe_scan` `dedupe_status` `dedupe_groups` `dedupe_apply` `dedupe_apply_selected` `purge_missing_trashed`

### 前端 `src/`

| 文件 | 行数 | 职责 |
|---|---|---|
| `App.tsx` | 1446 | 视图状态机 + 侧栏 + 网格 + 工具栏。**28 个 useEffect，仍是全仓最挤的文件，动之前先看清依赖**。5 个独立子组件已拆到 `src/components/`（BootSplash / ImportHud / SettingsModal / SheetPanel / CollectionManager），改弹窗别再翻 App.tsx |
| `components/Player.tsx` | 798 | 播放页。mpv 独立窗口 + 内嵌详情面板三态（384 常驻 / 780 加宽 / 58 折叠） |
| `components/DetailDrawer.tsx` | 548 | 详情抽屉。内联重命名、标签、封面、移动 |
| `types.ts` | 323 | 前后端共享类型 |
| `components/EditPanel.tsx` | 294 | 剪辑面板（三入口：侧栏/详情/批量栏） |
| `components/Sidebar.tsx` | 227 | 侧栏（收藏夹 + 磁盘文件夹镜像双区） |
| `components/DedupePanel.tsx` | 176 | 重复清理面板（进度条/分组明细/逐条勾选/一键清理） |
| `components/DownloadPanel.tsx` | 165 | 下载队列 |
| `api.ts` | 159 | 所有 `invoke` 的类型化封装，**加命令先来这里** |
| `components/VideoCard.tsx` | 137 | 卡片。进视口 600 px 内才请求中帧封面 |
| `shortcuts.ts` | 131 | 可绑定快捷键 |
| `cover.ts` | 116 | 封面加载与缓存键 |
| `components/ContextMenu.tsx` | 109 | 通用右键菜单（贴边回弹、Esc 不误退播放） |
| `components/Splitter.tsx` | 97 | 可拖分界线 |
| `layout.ts` | 77 | 布局尺寸持久化 |
| `gestures.ts` | 77 | 鼠标手势槽位（双击 + Ctrl+滚轮） |
| `components/Toast.tsx` | 39 | 分级轻提示（**onClose 不要传内联箭头函数**，会让自动消失的定时器反复续期） |

---

## 四、数据模型与目录约定

**库根**：`F:\Hthings\Supervideo`（settings.json 的 `library_root` 与 `import_root` 都是它）
- `.vault\vault.db` 数据库（WAL 模式），`.vault\cache\contacts\` 接触表缓存，`.vault\backups\` 每日库备份
- 视频按**编号夹**存放：`1`、`2`、`3`…每夹 200 条；`pick_target` **只往最后一号追加，满了才开下一号**（不再回头填空位）。旧的 `0-199` 区间夹会在启动/扫描整理时并入编号夹

**schema v8 七张表**

| 表 | 关键字段 |
|---|---|
| `videos` | `path` `file_name` `size_bytes` `mtime` `duration_sec` `width/height` `codec_*` `entry_index/entry_count` `added_at` `last_watched_at` `watch_count` `progress_sec` `completed` `rating` `note` `favorite` `trashed` `contact_sheet` `tag_text` + **v7 新增 `fingerprint`（空=未算）与 `dedup_of`（0=自己是保留项）**；**v8 新增 `import_seq`（导入计数）/ `folder_no` / `slot_no`（位置计数）**；唯一键 `(path, entry_index)` |
| `tags` / `video_tags` | 标签与多对多关联 |
| `collections` / `collection_videos` | `kind` 区分 `custom`（收藏夹，可编辑）与 `auto`（磁盘文件夹镜像，只读）；`group_name` `sort_order` `position` |
| `watch_history` | 观看流水（`from_sec`/`to_sec`/`finished`） |
| `video_covers` | 自定义封面，按 video_id 缓存 |
| `download_tasks` | 下载队列（`state` `progress` `bytes_done/total` `error`） |

**两条容易踩的约定**
1. **`entry_index > 0` 的记录数 = 0** —— 压缩包多集条目模型实际未启用，全是散文件。去重按整文件内容哈希即可，不用管条目边界。
2. **收藏夹 = custom（可编辑/拖拽/多夹并存），文件夹 = auto（磁盘结构镜像，只读）**。两者全链路解耦：详情 pills、管理面板、批量下拉都不该出现 auto。

**vaultctl 子命令**：`init` `stats` `search` `video` `tags` `collections` `scan` `import` `watch` `downloads` `probe` `dedupe`（`--limit/--apply/--purge`）`sheets`（3 worker 并发补接触表）
- ⚠️ **绝不能对区间夹子目录跑 `vaultctl scan --root <子目录>`**：`mark_missing` 是全局的（`path NOT IN _seen`），会把库内其它视频全标失效。只能 `import --paths`，或对库根做全量 scan。
- ⚠️ **vaultctl.exe 必须与库 schema 齐平**。库升 v7 后，只支持到 v6 的旧二进制会让 import/scan 全部失败。重编：`npm run build:cli`。

---

## 五、开工清单

**A. 需要管理员配合的（我做不了）**

1. ~~**上传 GitHub**~~ ✅ **已完成（2026-11-28 00:18，提 v1.2.0）**：公开仓库 `RobyKmiya/HX-video-vault`，master 已推、v1.2.0/v1.2.3/v1.2.4/v1.2.7 tag 已推；1.2.7 起云端构建走 `.github/workflows/build.yml`（打 `v*` tag 自动发 Release）。`.gitignore` 挡住 `target`/`node_modules`/`dist`/`*.db`/`*.db-shm`/`*.db-wal`/`tools/we-export/config.json`。源码容灾＝GitHub + `D:\VideoVault-backups` 双份。
2. ~~**接触表补满**~~ ✅ **已完成（2026-11-27 10:35）**：`vaultctl sheets` 后台一轮跑完 1178 条、0 失败，全库 1884/1884 满覆盖（10:40 实测 SQLite 只读查询核对）。
3. **历史 P0 实机验收**（第七节清单），全部只差人工点一遍。

**B. 待排期功能**

4. **hanime 插件**（管理员点名，当前全仓 `hanime` 零匹配）：抓视频直链、自动下载最高画质、采集 tag/作者/原链接进详情。建议抽 `SiteResolver` trait（`matches`/`resolve`），通用正则作 fallback，新站点只加 impl 不动主干；凭据走 Windows 凭据管理器或 DPAPI，**绝不进代码/明文库/日志/广播**。
5. **mpv 真机联调**：本机**还没装 mpv**，`mpv.rs` 只有 IPC 协议层 + 自测，装完要跑一次真实回传。
6. **拆巨头文件**：`App.tsx`(1951) / `db.rs`(2876) / `lib.rs`(1893) 三个吃 45% 体量，需单独批次做，别混在功能里。

**C. 架构方向（等画匣 1.2.0）**

7. **影匣 ↔ 画匣合并为"画影匣"**：已调研（`docs/handoff/03-接入画匣-调研与导入方案-20261126.md`），结论走**启动器**路线——双库分离、界面独立、播放器独立、收藏夹仅记名。**当前不动**，等画匣 1.2.0（网络浏览器一体化）落地后再评估。最大技术风险是 mpv 独立顶层窗口在合并后的窗口管理。

---

## 六、踩过的坑（每一条都真实翻过车）

**数据层**
1. **幽灵行**：回收站里的记录文件早没了，账面仍占 113.5 GB。`purge_missing_trashed` 清掉 201 条。统计"占用"永远别只看 DB 的 `size_bytes` 求和。
2. **v6 迁移把索引建在初始 batch 里会炸**：老库 `videos` 表已存在但没 `fingerprint` 列，批次里 `CREATE INDEX` 直接报 `no such column`。**索引必须放进 v7 迁移、补完列之后。**
3. **库版本单向**：库升到 v7 后，只认 v6 的 0.1.26 会打不开库（GUI 直接起不来）。改 schema 必须同步发版，别让旧版本碰到新库。
4. **`UNIQUE(path, entry_index)` 拦不住伪重复**：同一部片子在不同盘/改名/快捷方式引用会成多条。真重复要靠 `fingerprint`（blake3 大小+首尾各 8 MB，**不含 mtime**）。
5. 扫描要跳过符号链接与 `.lnk`，否则快捷方式指向的文件会被当成库内独立条目重复登记。

**性能**
6. **"分文件夹防卡顿"是失效假设**：扫描是递归全库，物理分夹对扫描零收益。真正的卡顿来自四层：全库递归、接触表缺失率高（现场抽帧）、文件夹 2×2 拼贴的 N+1 查询、重复条目放大工作量。
7. **接触表极其昂贵**：`contact_sheet` 要线性解码整片，18 秒/条。任何批量任务都要并发 + 可暂停 + 可续跑，别串行硬等。
8. 网格必须窗口化渲染（`calcGridMetrics` + `--card-min`/`--grid-gap` 两个 CSS 变量），卡片进视口 600 px 内才请求中帧封面，否则 1900 条一次性渲染直接卡死。

**前端**
9. **React #310**：`App.tsx` 里任何 hook 都必须放在 `if (!ready) return` **早退之前**。侧栏宽度的 `usePersistentSize` 曾放在早退之后，启动白屏（0.1.26 踩过）。
10. **Toast 的 `onClose` 不要传内联箭头函数**，每次渲染都是新引用，会让自动消失的定时器反复续期、永不消失。
11. 模态让位总线只接了设置面板，其它模态都漏了 —— 加新模态时检查一遍。

**窗口/播放器**
12. **mpv 是独立顶层窗口**（`--force-window`，前端不传 `wid`）：藏主窗时画面会残留（`hide_main_window` 已先 `mpv.stop()`）；改主窗尺寸也**不会**带动 mpv 窗口位置。
13. 沉浸（`set_immersive`）仍动系统窗口（不同于画匣 1.1.3 起的纯 CSS 方案），因为双击必须一步到位变无边框。晃动已用"最大化状态下取消最大化→切装饰→再最大化"压到最小。
14. 全局热键（老板键）注册可能失败：`set_boss_recall` 是**注册成功才落盘**，失败回滚设置面板的绑定并给中文原因。

**工具链**
15. `PowerShell 5.1` 读**无 BOM** 的 UTF-8 脚本会按 GBK 解析，中文注释里的引号会破坏语法 → 脚本必须存 UTF-8 with BOM。
16. `robocopy` 的 `/XD` 传相对路径不生效，必须 `Join-Path` 拼绝对路径，否则 `target`（31 GB）照样被复制。
17. **本环境回收站通道不可用**：`Add-Type` 与 `[Reflection.Assembly]::LoadWithPartialName` 都被安全策略拦，拿不到 `Microsoft.VisualBasic.FileIO.FileSystem`；`.vbs` 被归为 LOLBin 不许写。删除只能 `Remove-Item -Recurse -Force`，**删前必须自己确认活体 + 备份双份在手**。
18. `Get-PSDrive` 的 `Free` 有缓存，删完大目录要用 `Get-Volume` 或 `fsutil volume diskfree` 重读。
19. **改源码位置时，备份三件套必须一起改**：脚本默认参数、自启项、automation 的 prompt + `cwds`。11-27 就因为三处全指着旧路径（E 盘），每日备份静默断流一整轮——脚本报错被 `-Quiet` 吞掉，automation 因 `cwds` 不存在连启动都不启动，两条路都不报警。
20. **全库扫描会把回收站全部复活**（11-27 发现，`9b5d6b3` 修复、**已随 0.1.28 发出**）：`upsert_video` 原来每次扫到同一路径都无条件 `trashed=0`，跑一次「扫描库」就把回收站清空——包括内容去重标记的 59 个副本，去重成果被无声撤销。11-27 上午补接触表时我也踩了一次（活跃 1884→1954）。已改为**只在文件大小/mtime 变化时才清回收站**，未变化的文件尊重用户决定。0.1.28 起可以正常「扫描库」了；0.1.27 及更早版本仍有此问题。
22. **换了图标桌面还是旧的 = Windows 图标缓存**（11-27）：exe 里图标已换（可用 shell32.ExtractIconExW + DrawIconEx 采样像素验证：四角深色 (28,24,21)、中心橙 (243,113,22)），但桌面仍显示旧图。处理：`ie4uinit.exe -ClearIconCache` + 删 `%LOCALAPPDATA%\IconCache.db` 与 `%LOCALAPPDATA%\Microsoft\Windows\Explorer\iconcache_*.db`，再重启 explorer.exe。注意本环境 `Add-Type` 与 `-ComObject` 都被安全策略拦，重写 .lnk 只能靠 explorer 重建缓存。
21. **库内路径分隔符混写会让扫描把老记录判成丢失**（11-27 踩过，`0.1.31` 已修）：CLI 传 `--library F:/Hthings/Supervideo`（正斜杠）时，整理后写进库的是 `F:/Hthings/Supervideo\1\x.mp4`，而扫描 walk 出来是 `F:\Hthings\Supervideo\1\x.mp4`；`upsert_video` 按原始 `path` 匹配，于是**每条都当新文件再插一遍**，旧行被 `mark_missing` 打进回收站（实测多出 1883 条重复）。修法：整理前把库内 `path` 的 `/` 统一成 `\`，目标路径也按同规则生成。**教训：任何写 `path` 的地方都要与扫描 walk 的写法（反斜杠）保持一致。**
23. **GitHub Actions 云端发版必须显式给 `permissions: contents: write`**（11-28）：`.github/workflows/build.yml` 用 `softprops/action-gh-release@v2` + `generate_release_notes: true` 时，默认只读 GITHUB_TOKEN 会让「发布到 GitHub Release」1 秒失败，annotation 原文 `Resource not accessible by integration - .../generate-release-notes-content`，而「构建（含 NSIS 安装包）」其实已成功。修复＝workflow 顶层加 `permissions: contents: write`；重发要把 tag force-move 到修复后的提交再推（旧 tag 上的 run 重跑仍用旧 workflow）。
24. **从 WorkBuddy/Agent 启动影匣下载会失败——curl 继承了错误的代理**（11-28）：下载器走系统 curl，读 `http_proxy`/`https_proxy` 环境变量。从 Agent 会话启动 GUI 时，这两个变量被注入成 WorkBuddy 内部代理 `127.0.0.1:58509`（只代理工具流量，外网不通），curl 访问 hanime1.me 直接超时；而系统代理是 `127.0.0.1:30808`（v2rayN 的 velocore 混端口）。表现：`/download` 返回 `queued:true` 但队列始终空、无任何报错——桥把解析失败**静默吞了**。解决：启动影匣前先 `export http_proxy=https_proxy=http://127.0.0.1:30808`（大小写两套都要）。~~管理员正常双击桌面图标启动不受影响（继承系统代理）~~ —— **这句是错的**：curl 不读 WinINET 设置，双击启动时进程里没有 `http_proxy`，下载同样必失败。1.2.9 起由 `netproxy` 显式读系统代理并给 curl 加 `--proxy`（见坑 27）。1.2.8 已把桥的解析失败改为 `eprintln` 留痕、并把元数据写入下沉到后端闭环。
25. **下载面板填的标签/原链接/作者此前根本没挂到视频**（1.2.8 修）：`download_tasks.tags` 写入后全仓无人消费；桥 `/download` 只入队不写 `web_hooks`；前端 `download-progress` 监听只在 `DownloadPanel` 组件内，从桥/油猴脚本触发时面板没开 → 下载完成后没人 scan → 文件落在 `downloads/` 却没入库，`apply_pending_hooks` 永远没机会跑。修复三处：`ResolveReport` 加 `author`/`tags` 结构化字段；桥 `/download` 入队时先 `submit_hook`（原作品链接/作者/站点/标签/备注，同 URL 覆盖更新，`tags` 合并站点标签+用户填的）；`run_queue` 下载成功后在后端直接 `record_for_file`→`upsert_video`→`apply_pending_hooks`（ffprobe 放锁外）。实测 409438 下载完成即自动入库（id 5625），`source_url/source_author/source_site/note/tag_text` 全挂上、`applied_video_id=5625`。重下同一链接会走 `submit_hook` 的覆盖分支：把已挂视频恢复成未挂（清出处/note 尾巴/网页类标签）+ 重置 `applied_video_id=0`，让新解析器数据干净重挂（修完解析器重下即可刷新旧脏标签）。**另**：中文标签经 PowerShell `ConvertTo-Json`+`Invoke-RestMethod` 会变 `??`（PS 5.1 按 ANSI 编码 body），用 curl/python UTF-8 发送正常——这是客户端问题，不是桥的 bug。
26. **hanime 标签要读 `meta name=keywords`，别抓 `search?genre=`**（1.2.8 修）：真实页面顶部有 369 个 `search?` 链接，其中 `genre=` 一大半是站点导航栏目（裏番/泡麵番/Motion Anime/2.5D/AI生成/Cosplay/新番預告…），旧解析器全抓进来当作品标签；`query=` 的文本还带 `&nbsp;` 未解码（存成 `&nbsp 原神`）；历史 hook 的 `author` 甚至被抓成导航词「个人中心」。修法：`tags` 优先取 `<meta name="keywords" content="原神, 胡桃, 4K…">`（站点权威标签，无导航噪音），`genre=` 分支废弃，新增 `html_unescape()` 解码 `&nbsp;/&amp;/&quot;` 等，作者只取不带空格的 `query=` 链接。单测 `parse_hanime_watch_real_structure` 已覆盖。
27. **curl 不读 Windows 系统代理，双击启动下载必失败**（1.2.9 修）：`curl.exe` 只认 `http_proxy/https_proxy` 环境变量，不认 WinINET 注册表设置。管理员浏览器能打开 hanime 是因为浏览器走系统代理 `127.0.0.1:30808`，而影匣从桌面快捷方式启动时环境里没有这两个变量 → 解析/下载全超时，且表现为「点了没反应」。修法：新增 `src-tauri/src/netproxy.rs`，用 `RegGetValueW`（`Win32_System_Registry`）读 `HKCU\...\Internet Settings` 的 `ProxyEnable/ProxyServer`，规范化后给所有 curl 调用加 `--proxy`；顺序＝`VIDEO_VAULT_PROXY`（`none` 强制直连）→ 系统代理 → 环境变量。**只对 curl 子进程生效，不改进程环境变量**——否则 WebView2 会把 `127.0.0.1` 内置页面也丢给代理，界面直接 `ERR_CONNECTION_REFUSED`（1.2.8 手工注入代理时踩过）。

28. **重复贴同一链接会堆任务、重下会留重复文件**（1.2.9 修）：`create_download` 原来纯 INSERT，同一 URL 贴三次队列就三条；`upsert_video` 按 path 去重，而重下时文件先落 `downloads/`（新 path）→ 多一条「空壳行」，旧行被整理进编号夹后就成了孤儿文件。修法三层：入队前用作品页 `source_url` 查库（`find_by_url`，命中直接回「已在库中：xx（N 号夹 第 M 条）」不入队）；`create_download` 同 URL 复用行（`done` 的重置回 `queued`）；队列启动时 `prune_duplicate_downloads` 每 URL 只留最新一条，面板加「清空已完成」。另外 `submit_hook` 改成**幂等覆盖**：同一链接重复提交时先把旧 note 尾巴与 `category='网页'` 标签撤掉、再用新数据挂回同一条视频，**不再先清空再等下次扫描**（旧写法会让「已入库」的条目出现元数据空窗，实测把 409438 的出处/作者/标签抹掉过）。
29. **油猴脚本「下载视频」只传 CDN 直链会把过期令牌写成出处**（1.2.10 修）：hanime 直链形如 `vdownload.hembed.com/{id}-1080p.mp4?secure=令牌,过期戳`，脚本原先 `POST /download {url: 直链}`，桥把 `url` 同时当作品页写进 `web_hooks` → `source_url` 变成几小时后就失效的 CDN 链接，`find_by_url` 查重永远匹配不上，重复下载还会生成两条 hook 抢着挂同一条视频。修法：`/download` 新增可选 `page_url`（缺省回落到 `url`），查重与 `submit_hook` 都用它；并加 `is_direct_media` 判定——直链下载不再用解析结果覆盖元数据（作者/标签由脚本先前的 `/hook` 提供），避免空作者把已有 hook 冲掉。---
30. **同一任务被多个 curl 并发写同一个 `.part`**（1.2.14 修）：`start_downloads` 里调 `requeue_interrupted` 会把 `running` 打回 `queued`，而前端下载面板每 30 秒检查一次「有 queued/paused 就续跑」，于是每 30 秒叠一个 `run_queue` 线程；每个线程都用 `-C -`/`--continue-at` 往同一个 `.part` 追加，**字节顺序直接写乱**（实测 6 个 curl、分片 1.03GB ≠ 总长 1.39GB），面板还因为只在结束时回写而一直 0%。修法：`run_queue` 单飞闸门（`AtomicBool` + Drop 复位）；`requeue_interrupted` 只在启动时调；下载中每 600ms 轮询分片大小 + `HEAD` 拿总长回写进度。**看到「多条 curl 同一文件」立刻停应用清 curl，分片别留**（顺序已乱，续传只会得到坏文件）。
31. **并行入库的同名冲突**（1.2.18 修/恢复）：两个工人同时完成时 `organize_numbered` 会撞上 10 号夹**已存在的同名文件**（同一作品被下了两遍——直链令牌每次解析都变，按 URL 查重查不出来），整理整体 Err → 任务标 done 但成品散在 `downloads/*.part`、DB 行停在 0-0。修复：入队按标题防重（queued/running 同标题拒绝）、ingest 里整理失败只记日志（启动整理重试）、rename 失败退回复制+删源。恢复手法：`.part` 尺寸=总长就是拼接完的成品，改名回位后重启让启动整理收编；确认目标夹已有同内容时直接删 `.part` + 删幽灵行。
32. **WorkBuddy 环境里 `npm run build` 卡在 vite `emptyOutDir`**（safe-delete shim spawn 超时）：先手动删掉 `dist/` 再构建；tauri 重复构建用 `npx tauri build --bundles nsis --config '{"build":{"beforeBuildCommand":""}}'` 跳过前端步骤。
33. **tao 窗口标志失同步 → 窗口凭空消失**（1.2.20 修）：窗口被裸 Win32 `ShowWindow` 显示（单实例唤窗），tao 内部 VISIBLE 标志仍为 false；之后任何标志变动（`set_decorations`/`set_fullscreen`）触发 `apply_diff` 的 `SW_HIDE` 分支把窗口藏掉。规律：**绕过框架 API 直接改窗口状态的，都要把框架内部标志拉齐**；修法是入口 `if win.is_visible() { win.show() }`（is_visible 查系统真值，show 已可见零开销）。
34. **无边框沉浸的窗口拖动**：`data-tauri-drag-region` 属性在该 overlay 场景实测拖不动，改 `onMouseDown` 直调 `getCurrentWindow().startDragging()`（`e.detail !== 1` 跳过双击），`onDoubleClick` 手动切最大化/还原。另注意最大化窗口系统级就拖不动，别当成 bug 修。
35. **下载器 tag 断链与张冠李戴**（1.4.0 修）：入库挂元数据靠「文件名模糊匹配 hook 标题」，任务并发/删行/标题带特殊字符都会断链，甚至把 A 作品的出处挂给 B（同角色名部分匹配）。铁律：**入队时就把权威元数据（page_url+tags）存到任务行，入库按 page_url 直挂、挂完标 applied；没有 tag 不入库（wait_tag 状态 + hook/续跑/启动四个触发点补扫）**。另：tag 合并函数分隔表千万别放空格（多词 tag 会碎）。
36. **多并行「卡死」=进度事件洪流**（1.4.2 修）：工人越多、进度发射越密（600ms×N），面板每事件全量重渲染→点不动。判定法：任务管理器 Responding=True + ping 秒回 + IsHungAppWindow=0 = 前端被刷不是进程死。修法：report_progress 按任务节流（≥1.5s），完成/失败态不走节流照常即时。多并行功能必须配事件节流。
37. **节流实现本身别用数组取模**（1.4.3 修）：`task_id % 64` 槽位会让不同任务互相顶掉发射，被顶的那个任务在面板上「总量/速率未知」。按任务用 `Mutex<HashMap<id, Instant>>` 精确计时。配套：前端收到进度事件别逐条全量拉表，2 秒合并一次。
38. **补丁脚本覆盖丢修复**（1.4.4 修）：多段 python patch 里先 replace 后又 `io.open(path).read()` 重读盘，前一段已应用的修改被静默回滚——「1.4.0 已修的 merge 空格分隔」实际从未生效，带病运行到 1.4.4 才发现。铁律：**同一文件的多段修改在一个 patch() 调用里顺序做完、一次写盘；写完 grep 验证锚点真实存在**。
39. **多下载路径的统一收尾别写在分支内**（1.4.6 修）：single_stream 自己 rename、multi_segment 忘了 → 大文件（≥40MB）全留在 .part，DB 登记空路径。汇聚点统一做收尾 + 入库前自愈检查。判定法：`.part` 大小接近 total 但正式文件不存在 = 漏 rename，**不是下载损坏**。

## 6.4 静默启动（隐私）

- 自动化/Agent 启动影匣**一律加 `--silent`**，窗口不会出现（管理员明确要求，屏幕留痕会泄露隐私）：
  `"C://Users//Administrator//AppData//Local//影匣//video-vault.exe" --silent`
- 普通双击快捷方式仍是可见启动（`tauri.conf.json` 里窗口 `visible:false`，setup 里非静默时才 `show`）。
- 临时藏/唤窗：`curl "http://127.0.0.1:17890/window?action=hide"`（`show` / `toggle`）。默认动作是 hide。
- 单实例：第二个实例带 `--silent` 时不会把已有窗口叫到前台。
- 验收现状不要截图，用 `/ping`、`/stats`、数据库只读查询确认。

## 6.4.1 新站点适配方法（含控制台取样脚本）

1. 先自己抓一次页面（影匣跑系统代理，命令行同样能通），存成 HTML 再慢慢拆。
2. 找线索：`og:title` / `<title>`、`meta[name=keywords]`、`<video src>`、`var flashvars = {...}`（KVS 内核，rule34video 就是）、`application/ld+json`。
3. 让管理员在浏览器 DevTools 控制台跑下面的取样脚本，把 JSON 粘回来（登录页/反爬页尤其需要）：

```js
(() => {
  const html = document.documentElement.innerHTML;
  const fv = (k) => (html.match(new RegExp(k + "\\s*:\\s*'([^']*)'")) || [])[1] || "";
  const pairs = [["video_url","video_url_text"],["video_alt_url","video_alt_url_text"],
                 ["video_alt_url2","video_alt_url2_text"],["video_alt_url3","video_alt_url3_text"],
                 ["video_alt_url4","video_alt_url4_text"]];
  const v = document.querySelector("video");
  const out = {
    url: location.href,
    title: fv("video_title") || document.querySelector('meta[property="og:title"]')?.content || document.title,
    author: fv("video_models") || document.querySelector('a[href*="/models/"]')?.textContent?.trim() || "",
    tags: (fv("video_tags") || document.querySelector('meta[name="keywords"]')?.content || "")
            .split(",").map(s => s.trim()).filter(Boolean),
    candidates: pairs.map(([u, t]) => ({ quality: fv(t), url: fv(u) })).filter(c => c.url),
    dom: { src: v ? (v.currentSrc || v.src) : "", sources: [...document.querySelectorAll("video source")].map(s => s.src) },
  };
  console.log(out);
  copy(JSON.stringify(out, null, 2));
  console.log("已复制 JSON，直接贴给 Agent");
})();
```

4. 写解析器：`downloader.rs` 的 `resolve()` 按域名分流，`page_meta()` 同步加分支（油猴面板自动填）；画质一律 `normalize_quality`；要来路的站点补 `run_queue` 里的 `referer`。
5. 两条测试：解析单测（裁剪真实 HTML）+ `#[ignore]` 真机自检。

## 6.5 网页入库（油猴脚本）

1. 装 Tampermonkey / Violentmonkey（Edge 扩展商店搜「篡改猴」）；
2. **从 GitHub 直装**（推荐，脚本头部带 `@updateURL`，以后仓库更新会自动升级）：
   `https://raw.githubusercontent.com/RobyKmiya/HX-video-vault/master/tools/userscript/yingxia-import.user.js`
   本地改脚本就用仓库里的 `tools/userscript/yingxia-import.user.js`（油猴面板 → 添加新脚本 → 粘贴全文）；
   安装说明与接口表见 `tools/userscript/README.md`；
3. 打开影匣（本地桥只随影匣启动，端口 `127.0.0.1:17890`）；
4. 在任意带视频的页面右下角点「影匣」：自动抓标题/作者/出处，可填标签与备注；
   - **记入影匣** → 元数据先存进 `web_hooks`，等文件入库后按标题自动挂上（标签、备注、原链接、原作者）；
   - **下载视频** → hanime1 直接 `POST /download` 交给影匣下最高画质（带 `page_url`，出处记作品页而不是过期直链）；其他站点走浏览器下载直链（m3u8/blob 会提示抓不到），落盘后开影匣「扫描库」即入库并挂元数据；
   - **查重** → 同一出处已在库里会直接告诉你第几号夹第几条。
5. 桥端口被占时影匣不会报错，脚本面板会显示「未连上影匣」，可在面板底部「桥地址」改端口。

## 6.6 hanime1 支持（0.1.34）

- 影匣下载器：贴 `https://hanime1.me/watch?v=ID` 进「下载」面板 → 走专用解析，拿 `/download?v=ID` 的画质列表（1080 优先），标题取 og:title，作者/标签从 `type=uploader|genre` 链接抓；下载带 `Referer: https://hanime1.me/`，落盘名 = 作品标题。
- 油猴脚本：hanime 页面自动填作者与标签；「下载视频」不再直接抓播放器，而是 `POST /download` 交给影匣下最高画质（下载完成入库后，之前「记入影匣」的标签/备注/原链接会自动挂上）。
- 注意：2026-11-28 管理员浏览器抓包实测后，**1.2.6/1.2.7 两轮重写解析器**（直链媒体识别 + DOM 抓真实直链 + 按真实页面结构重写），对应单测 `parse_hanime_watch_real_structure` 已绿、13:40 装机。本机代理仍把该站 502 掉，**真机下载链路仍需管理员点一遍**；若解析失败会回退到播放页候选，并给出「下载页」按钮手动挑画质。

## 七、待管理员实机验收（全部已装机，只差人工点）

- [ ] 剪辑：面板三入口、裁剪秒出与精确模式、混合参数拼接重编码、取消与进度条、成品入库（0.1.10）
- [ ] 封面：卡片中帧铺满观感、播放页"设为封面"（内置 + mpv 双链路）、恢复默认、详情"内容走向"（0.1.11/0.1.12）
- [ ] 收藏夹：侧栏拖拽排序、夹内卡片拖拽、红心→我的收藏联动、详情内联新建（0.1.14）
- [ ] 文件夹镜像：扫描后侧栏出现磁盘子目录树、移动/删除磁盘文件夹后重扫自动同步（0.1.15）
- [ ] 启动屏：暗色品牌动画、阶段文案与真实进度、淡出转场（0.1.17）
- [ ] 层级浏览：主页文件夹识图卡、面包屑、进夹自动切手动排序（0.1.18）
- [ ] 导航历史：侧键返回/前进跨层级回退、播放页侧键返回（0.1.19）
- [ ] 0.1.24 界面：16:9 对齐网格、文件夹模式层层进入、双击播放、沉浸无边框（Esc 先退沉浸）、右键多选、合集画廊、快捷键录制
- [ ] 文件编辑：详情内联重命名、MoveDialog 批量移动、资源管理器定位、18 GB 同盘移动手感
- [ ] 0.1.25：最近入库是否跨夹按最新在前、进夹排序保持、文件夹卡"最新入库"排序、网格滚动手感、首屏预热不卡
- [ ] 0.1.26：双击画面进沉浸、顶部拖动热区、右下角还原点、**播放器右键菜单各项**、侧栏拖宽记忆、老板键藏窗与 Ctrl+Shift+H 呼回
- [ ] 鼠标手势（滚轮音量 / 横滚 ±5s / 侧键切条）——`T-VV04` 明确写了"侧键在 WebView2 能否收到 = NOT TESTED"
- [ ] 播放页内嵌详情面板三态手感（384 / 780 / 58 + 拖拽调宽）
- [ ] WE 导出插件：壁纸引擎里右键"导出视频到影匣…"，看是否真落到 `F:\Hthings\Supervideo\<区间夹>`
- [ ] **0.1.28 回收站彻底删除**：回收站勾选 → 批量栏「彻底删除（N）」→ 确认框核对条数与大小 → 卡片消失、文件真从磁盘消失；详情抽屉对回收站条目点「彻底删除（连磁盘文件）」同样生效；右键菜单在回收站视图也是彻底删除
- [ ] **0.1.29 选择交互**：Ctrl+A 全选（看「已选 N 条」是否等于筛选总数）、Shift 点第二张应连选区间、Ctrl 点切换单条、空白处拖框应实时框住相交卡片且拖到上下边缘自动滚动、只点空白应清空、工具栏「全选」按钮、Esc 清空
- [ ] **0.1.30 编号夹与计数**：库根应只剩 `1`~`10` 号夹（每夹 200，第 7 号 201、第 9 号 199）；详情里「导入计数 / 位置计数」是否与实际夹内位置对得上；新拖入视频是否只往最后一号追加、满了才开新号（不再回填空位）
- [ ] **0.1.30 自动整理**：把视频直接丢进库根（模拟浏览器下载）→ 重开影匣，4 秒后应自动归位并弹出「已自动整理 N 个」；点「扫描库」也应先整理再扫描
- [ ] **0.1.30 交互与主题**：切换不同侧栏页面时排序是否各自保持（重启后也在）；橙黑暗色是否为默认、设置里切浅色与自定义主色是否即时生效；侧栏收藏夹是否按分类分组显示
- [ ] 旧接触表重算：预览图面板点"全部重做"，让全库接触表变成自适应格数

---

## 八、版本史速查（0.1.24 → 0.1.27，更早见 BOARD 时间线）

| 版本 | 一句话 |
|---|---|
| 0.1.24 | 文件编辑/排序重构/16:9 网格（T-VV18） |
| 0.1.25 | 最近入库视图 + 网格窗口化 + 进视口才抽帧 + v6 路径规范化去重；**库根收敛到 `F:\Hthings\Supervideo`** |
| 0.1.26 | 画匣特性迁移：真无边框沉浸 / 播放器右键菜单 / 侧栏可拖宽 / 老板键 / 手势槽位 / Toast 分级；修 React #310 白屏 |
| 1.2.17 | **并行数可设置 + 多连接分段下载**：① `Settings.download_parallel`（1~6，默认 2），下载面板队列头部下拉即时生效；`run_queue` 改**补位**模式（`ACTIVE_WORKERS` 计数，每次调用把工人数补齐到设置值），修掉旧单飞闸门「有人占用就整次忽略」导致**永远只有 1 个并行**的问题。② **多连接分段下载**：≥40MB 且能拿到总长的任务切 **4 段 Range 并发**（`*.seg{i}` 段级断点续传，全到齐拼接），绕开站点/代理的**按连接限速**——实测 rule34video 走代理单连接 ≈1.1MB/s，2 任务 ×4 段聚合 **10.5MB/s**；停滞按整包聚合判定，45 秒重试一轮。③ 面板显示每任务实时速度。 |
| 1.4.7 | **竖屏显示完整 + 比例可调 + 封面恢复**：① 历史偏好里存着「填充（会变形）」——竖屏视频被拉满/裁切，看着像「比例改不动」；`loadPrefs` 加**一次性迁移**把 fill→contain（写迁移标记，之后用户主动选填充仍有效），并在注释里记清原因。② 比例弹层 `z-index: 5` 被控制条（8）压着点不到——提到 12。③ 封面预热从 24 条扩到 48 条（42 条恢复的老片排在后面只能等滚动才抽帧）。**运维教训**：云端 NSIS 静默安装必须 `-ArgumentList '/S','/D=<安装目录>'`（缺 /D 会静默 no-op 不报错）；云端新 exe **首次启动要 3~4 分钟**（Defender 云扫描），别当成卡死提前杀——实测 225s 才起。本地构建卡死的真因是 Vite 清 dist 走了 WorkBuddy 的安全删除 shim（`genie-trash ETIMEDOUT`），手动先删 dist 再构建即可。 |
| 1.4.6 | **修「视频文件不存在」根因**：管理员反馈任务单不少视频损坏——实查是 **42 条分段下载的文件完整留在 `xxx.mp4.part`，DB 却登记了不存在的 `xxx.mp4`**。根因：`download_one` 里只有 `single_stream` 路径内部做了 `rename_or_copy(partial,target)`，而 `multi_segment`（≥40MB，绝大多数）拼完 .part **直接 return、漏掉转正**。修：把转正统一提到 `download_one` 两条路径的汇合处；并在入库前加自愈（target 不存在但同名 .part 完整就补 rename）。存量 42 条已安全转正（校验无活跃任务、文件完整），实测缺失归零、wait_tag 归零、备注异常归零。 |
| 1.4.5 | **下载面板预览 + 续跑反馈**：① 面板预览图之前只查自选封面/接触表（多数视频没有）→ 永远空盒子。任务行新增 `video_id`（已入库视频 id），前端 `TaskCover` 复用网格同一套**懒生成中帧**（带缓存限流）——已入库的任务直接出预览，没入库的画占位。② 续跑按钮点击即弹「唤醒队列（排队 X · 暂停 Y · 待标签 Z）」，下载/入库继续走小弹窗跟进。③ 实战：两条卡待标签的 hanime 重新过桥解析成功（Cloudflare 是间歇性的），hook 拿到真标题+47/72 字符 tag → 自动补入库，**wait_tag 清零**，新范式验证全通过（tag 干净、作者 sodeno19 在 tag 里、note=链接）。 |
| 1.4.4 | **入库范式修正 + 分段续传修复（管理员 2026-11-29 定范式）**：① **备注只留来源链接；作者并进 tag；全部 tag 进 tag_text**——之前把解析报告整段塞进 note、作者没进 tag，搜索不可用。② 真根因补刀：1.4.0 声称的「merge_tag_text 去空格分隔」**被当时的补丁脚本覆盖丢失从未生效**（脚本里 `s=io.open(...).read()` 重读盘覆盖了内存态），1.4.1–1.4.3 的 hook/tag 全是空格碎词——本轮重新落地并全量修复存量（82 行：从 note 的「标签：…」段解析回干净 tag + 作者入 tag + note 改链接；实测 0 误伤）。③ 分段校验失败**清坏段重传**：原来「分段长度校验失败」原样重试必然再败（坏段不动），现在校验出不一致的段直接删掉、下一轮从该段重新续传（attempt 0..4）；Rosaria 785MB 卡校验的就在重启续传时自动修好入库。④ 教训见坑 38：**补丁脚本禁止重读盘覆盖内存态；多段 patch 一个脚本里做完立即写盘**。 |
| 1.4.3 | **修「数据总量和速率全部未知」**：1.4.2 的节流用 `task_id % 64` 数组槽位——**不同任务撞槽位互相顶掉发射**，正在下载的任务几乎不落库不发事件 → 面板总量/速率全空。改 `OnceLock<Mutex<HashMap<task_id, Instant>>>` 按任务精确计时；前端进度事件不再逐条全量 `refresh()`（每条拉全表也是卡面板的帮凶），改 2 秒合并刷新，完成/失败态仍即时处理。实测：running 任务 已下/总量 正常回填、完成条目总量齐。 |
| 1.4.2 | **多链接批量导入 + 进度节流**：① 下载面板输入框换多行 textarea，一次可贴多条链接；>1 条自动走批量（逐条解析→勾最高画质→入队→统一开跑，汇总「新任务 X / 重复跳过 Y / 失败 Z」），Ctrl+Enter 也可触发。② **6 并行「卡死」修复**：OS 层窗口没挂、ping 秒回——是进度事件洪流（600ms×N 工人 ×每条 curl 轮询）刷死面板；`report_progress` 加**每任务 1.5s 节流**（完成态照常即时），并行设置回落 2。③ 批量实战：任务单 68 条链接（rule34+hanime）经桥全部入队 0 失败（7 条重复自动跳过）；rule34 的 59 条 hook 带自动解析的 tag 会直挂入库；2 条 hanime 因直连超时+代理 502 转待标签，等元数据自动补。**本地瘦身（管理员明令）**：事实源在 GitHub，构建产物（cargo target 8GB/dist）用完即清，本地只留源码+git。 |
| 1.4.0 | **下载器 tag 入库铁律（管理员 2026-11-29 明令：未打包 tag 不允许入库）**：① 数据修复：Sparkle/Topaz/Cipher/Silver Wolf 四条按任务表 tags 原文重挂 tag（含 "作者 Tir_Al"、作品页链接 source_url、site），修正 Sparkle 出处被模糊匹配挂错（挂到了 Tir_Al 另一部 3556022）；web_hooks 碎词 tags 用原文覆盖并标记 applied_video_id。② 根因：入库挂元数据走「文件名 vs hook 标题」**模糊匹配**——一竞争/删行就断，还会张冠李戴；且 `merge_tag_text` 分隔表含**空格**，多词 tag 全被拆碎。③ 整改：任务行新增 `page_url`（入队即存），入库时按作品页 URL **直取权威元数据直挂**（tag 原文/作者/备注/出处），挂完即把 hook 标记 applied——不再依赖模糊匹配；`merge_tag_text` 去掉空格分隔。④ **闸门**：下载完成时汇总元数据（任务 tags + hook），tag 为空 → 任务转 `wait_tag`（面板显示「待标签」），文件留 downloads/ 不入库；hook 到达/入队/续跑/启动四个触发点自动补入库（`retry_wait_tag`）；入库失败也转 failed 不再假标 done。 |
| 1.3.2 | **缩放窗口播放内容跟进 + 启动卡死双保险**：① 管理员反馈「缩放窗口时播放内容不跟进，时而变得很小」（缩在左上角）——视频尺寸是 JS 按 viewport 测量值算的固定像素，WebView2 拖拽缩放时 ResizeObserver 偶发漏发/只给中间态，测量值停在旧尺寸。修复：`contain/cover/fill` 三档改**原生 CSS**（width/height 100% + object-fit，浏览器自己跟手，不再依赖测量）；`origin/固定比例` 保留 JS 像素但加 window `resize` 事件兜底再同步。② 启动卡死（启动屏永远停在「正在打开影匣」）：后端 ping/stats 正常、无任务占锁，是前端 IPC 请求悬空。修复双保险：`getWallpaperLock` 3 秒不回=当没锁直接进；`api.settings()` 20 秒不回=强制进欢迎页并提示重启——启动屏从此不可能无限卡。 |
| 1.3.1 | **修「壁纸锁设置保存不了」**：设置弹窗底部「保存」是**整份覆盖** `update_settings`，而旧 draft 里可能没有 `wallpaper_lock` 字段（serde default=None）→ 一点保存就把壁纸锁配置抹掉，表现为「开关存不上/应用不成功」。修复：`update_settings` 里 `wallpaper_lock` 为 None 时保留原值——它只归壁纸锁自己的命令管（get/save/set_password/verify/cache_urls），其余保存路径一律不得触碰。**注意：壁纸锁只在下次启动生效**，当前会话开着不改窗口。 |
| 1.3.0 | **壁纸锁（画匣同款）+ 废除 --silent 静默守护 + 沉浸拖动修复**：管理员 2026-11-29「不要静默挂起的守护脚本，学习画匣做个壁纸锁」。① **壁纸锁**：启动先整屏壁纸，输密码（默认无密码点一下即进）才进库；配置存 settings.json `wallpaper_lock`（FNV-1a 哈希+盐，哈希不下发前端）；壁纸本地缓存（AppData/wallpaper-cache，外接盘睡眠不卡锁屏）；救急=安装目录 `关闭壁纸锁.cmd`（只写 flag 文件）；设置 → 壁纸锁：开关/密码/轮换间隔/添加图片/取景裁剪（拖框定 object-position）。② **--silent 分支删除**：启动无条件显示窗口，隐私由锁屏承担；传入 --silent 参数被忽略（=普通启动）。**自动化/Agent 以后启动影匣一律普通启动，不要再传 --silent**。单实例唤窗保留 1.2.20 的桥优先方案。③ **沉浸顶部拖动**：`data-tauri-drag-region` 属性注入实测失效，改 JS 直调 `getCurrentWindow().startDragging()`（单击拖动、双击切最大化）。**注意：最大化窗口本来就拖不动**——沉浸进入时若窗口原是最大化会被重新最大化，这是系统行为。 |
| 1.2.20 | **修「双击切沉浸 → 影匣整个消失」**：真根因是 tao 内部 VISIBLE 标志失同步——`--silent` 隐藏实例被单实例 `focus_existing` 用**裸 Win32 `ShowWindow(SW_RESTORE)`** 叫出来时，tao 不知道窗口已显示（内部 VISIBLE=false）；随后任何窗口标志变动（双击切沉浸/全屏 → `set_decorations`）走进 tao `apply_diff` 的 `if !new.contains(VISIBLE) { ShowWindow(SW_HIDE) }` 分支，**窗口被顺手藏掉**。这也解释了 1.2.19 改入口无效。修复：① `set_immersive`/`set_fullscreen` 入口加 `sync_visible_flag`（系统可见就 show() 同步标志，已可见零开销；系统不可见绝不动——保 `--silent` 隐私）；② `focus_existing` 优先走本机桥 `POST /window {action:"show"}`（tauri 路径天然同步标志），桥不在才退裸 Win32。实测桥 show/hide 往返正常。**画匣同款实现没翻车是因为它不用 --silent + 裸唤窗组合**。 |
| 1.2.19 | **网格双击/播放改「内置沉浸观影」**：管理员反馈双击视频「主窗最小化不见了」——根因是双击走 `mpv_open` 外部接管，mpv 独立进程窗口抢焦点把影匣主窗挤到后面，看起来像消失。修复：网格双击与卡片播放键（`openPlayer`）改走 **内置播放器 + 自动沉浸**（mp4/webm/mov/m4v 直接播；mkv/avi 等冷门格式仍交 mpv）；详情抽屉/菜单/上一条下一条等入口行为不变。`openById` 加 `opts{builtin,immersive}`。**CDN 直连结论：rule34video 站点与 CDN 直连均超时（过不了墙），必须走代理，10.5MB/s 的分段方案就是最优解** |
| 1.2.18 | **修并行入库竞态 + 数据恢复**：两个工人同时完成时，`organize_numbered` 撞上 10 号夹**已存在的同名文件**（同内容被下了两遍）→ 整理整体报错 → 任务标 done 但文件散在 `downloads/*.part`、行停在 0-0。修复：① 入队按**标题**防重（queued/running 里已有同标题就拒绝——直链令牌每次解析都变，按 URL 查重查不到）；② `ingest_downloaded` 里整理失败不再让入库报错（启动整理会重试收编）；③ `rename_or_copy`：rename 失败退回复制+删源。数据恢复：Cipher 重复份 783MB `.part` 删除（10-112 已有同一部片）、幽灵行 5642 删除；Silver Wolf 成品 `.part` 改名回位 → 启动整理收进 **10-113**。另坑 32（WorkBuddy safe-delete 卡 vite emptyOutDir 的绕法）。 |
| 1.2.16 | **播放进度条命中区加高**：管理员反馈 5px 的进度条纵向太难点中。`.seek` **视觉与布局完全不变**，只加一层透明 `::before` 命中层（`top/bottom: -9px`、`left/right: -2px`、圆角 10px），实际可点/可拖范围从 5px 变成 23px。 |
| 1.2.15 | **下载器状态保持 + 并行健康 + 导入防冲突 + 封面预览开关**：① 解析结果/链接/标签写入 `localStorage` 草稿（30 分钟 TTL），切界面/关面板再回来不丢；② 下载队列改 **2 worker 原子领取**（`claim_next_download`，带 `state='queued'` 条件），面板显示「并行 N 条 · X/s」与暂停数；③ 单任务 45 秒无字节增长自动杀 curl 并**续传重试一次**（curl 的 `--speed-limit/--speed-time` + 自建停滞计数）；④ 导入规划进锁并带**已排队落点预留**（连续拖两批同名文件不再算出同一个目标），分块 8MiB + 预占文件；⑤ `ResolveReport` 加 `poster`（og:image），`DownloadTask` 加 `cover`（自选封面→接触表），解析卡片显示海报、队列显示缩略图；设置新增「下载器显示图片预览」开关（`download_previews`，默认开）；CSP `img-src` 放开 `https:`。⑥ 新增 `docs/handoff/merge-huaxia.md`（影画匣全量融合调研，5 期方案）。68 测全绿 |
| 1.2.14 | **修下载叠跑 + 进度不动**：① `run_queue` 加**单飞闸门**（`QUEUE_ACTIVE` + Drop guard），前端 30 秒「续跑」/联网恢复重复调用时只跑一个队列线程——此前同一条任务被 **6 个 curl** 同时写同一个 `.part`，字节顺序写乱且白耗流量。② `start_downloads` 不再调 `requeue_interrupted`（它会把正在下载的 `running` 打回 `queued`，一触发就叠出第二个下载）；重启恢复只在启动时做一次，并在启动后**自动续跑** queued（静默启动前端没开也能继续下）。③ 下载进度改为**轮询分片大小** + `HEAD` 取 `Content-Length`，每 600ms 写库并发 `download-progress`；此前只在 curl 结束才回写，1GB+ 的大文件面板一直显示 0%，看起来像卡死。④ 数据修复：删掉被并写乱的 1.03GB `.part` 重新下载（2160p 总计 1,453,710,409 B）。68 测全绿 |
| 1.2.13 | **单击不再进多选 + rule34video 适配**：① 网格交互改为「普通单击只开详情」，批量栏只在 **Ctrl/⌘ 切换、Shift 连选、框选、全选** 时出现；选择清空（批量操作完成/取消/移回收站/播放）自动退出多选。② 新增 `rule34video.com` 解析（KVS 内核）：从 `var flashvars` 取 `video_url`(+`video_alt_url`/`2`/`3`/`4`) 与 `*_text`，标题 `video_title`、作者 `video_models`、标签 `video_tags`；画质标签归一化（站点把 2160p 写成 `4k`，`normalize_quality` 统一为 2160p/1440p/1080p/720p/480p/360p），按档位排序取最高；下载带 `Referer: https://rule34video.com/`、文件名用作品标题（直链名是 `3160935_2160p.mp4`）；`/meta` 同步支持，油猴面板可自动填。**真机**：3160935 解析出 5 档 360p→2160p（最高 2160p、作者 Sodeno19、24 个标签），2160p 直链 HEAD 200 / 1,453,710,409 B。68 测全绿 |
| 1.2.12 | **静默启动 + 显隐端点**：窗口配置改 `visible:false`，普通启动在 setup 里显式 `show()`，`--silent`/`--hidden` 启动则**全程不显示**（桥/下载/导出守护照常）；单实例冲突时静默启动**不会**把已在跑的窗口叫到前台（`focus_existing` 跳过）。桥新增 `GET/POST /window?action=hide|show|toggle`，供自动化藏窗/唤出。另修：候选「最高画质」标注只在**同名多画质**时出现，不同文件（剧集列表）显示「默认选中」，避免误标。**管理员要求：以后 Agent 启动影匣一律静默，不得弹窗（隐私）** |
| 1.2.11 | **候选画质可见 + 默认最高画质**：`MediaCandidate` 加 `quality` 字段（2160p/1440p/1080p/720p/480p，`downloader::quality_of` 只看文件名、**不看 `?token=`**——实测令牌 `14kBIe…` 会把 480p 误判成 4K）；hanime 作品页没 2160p 时再抓下载页取并集，并按画质去重（同一画质有 vdownload-7/8 多镜像）。解析 note 改「找到 N 个画质 · 最高 720p（已默认勾选）」。面板候选从多选改**单选**（同名多画质只能选一个，避免覆盖），每行显示画质徽标、最高那条标「最高画质」，默认按画质取最高，按钮显示所选画质。真机自检 110652（该片真实最高就是 720p）通过；67 测全绿 + 1 个默认跳过的真机解析自检 |
| 1.2.10 | **Edge 油猴脚本上 GitHub 并同步**：脚本升 **0.2.0**，头部加 `@updateURL`/`@downloadURL` 指向仓库 master raw（篡改猴自动升级）、`@homepageURL`/`@supportURL`；hanime 标签改读 `meta[name=keywords]`（不再抓 `search?genre=` 的 300+ 导航栏目）；「下载视频」改带 `page_url`，桥 `/download` 支持 `page_url` 并以作品页查重、**直链下载不再把过期 CDN 令牌当出处**；下载前先本地查重；Release 产物同时附 `yingxia-import.user.js`；新增 `tools/userscript/README.md`（安装/用法/接口表/限制）。坑 29 |
| 1.2.9 | **下载器实装（丢链接 → 自动下载 → 入库打标 → 收进编号夹）**：`netproxy` 自动读 Windows 系统代理（curl 不读 WinINET，双击启动不再必失败；代理只给 curl 子进程，避免 WebView2 走代理）；GUI 与油猴桥统一 `enqueue_download`（作品页查重 → 写 hook → 入队）；`create_download` 同 URL 去重 + 启动时 `prune_duplicate_downloads` + 面板「清空已完成」；`ingest_downloaded` 复用 `upsert_video`/`apply_pending_hooks`/`organize_numbered`（每夹 200、`import_seq` 身份证、`folder_no/slot_no` 回填）；`submit_hook` 改幂等覆盖。实测 154607 全链（无代理环境变量）：解析 3 画质 → 下载 47MB → 入库 id 5631 → **10 号夹 第 116 条**，`source_url/author/site/note/tag_text` 全挂上（20 个标签，含手填）；重复贴 409438 不再入队。坑 24 更正、27～28 |
| 1.2.8 | **链接下载元数据闭环**：贴链接下载后自动写 `web_hooks`（原链接/作者/站点/标签/备注）+ 后端下载完成即入库并挂元数据（不再依赖下载面板是否打开）；修 hanime 标签用 `meta keywords`（去掉站点导航栏目与 `&nbsp;`）；桥解析失败留 eprintln 日志。实测 409438 下载→入库→`source_url`/`source_author`/`tag_text` 全挂上。坑 24～26 |
| 1.2.7 | **hanime 解析器按真实页面重写**（管理员浏览器抓包实测）：`downloader.rs` 与油猴脚本同步改；13:40 装机。17:08 统一收尾：版本号提交 `af94cd0`、push master、打 v1.2.7 tag 走 GitHub Actions 云端 Release。首发 run `46129131771` 构建成功但发布步骤因工作流缺 `contents: write` 权限失败（17:17）；`8c8f95f` 补权限后把 v1.2.7 tag force-move 到修复提交，run `46131603070` **构建+发布均成功**（17:49:14 Release v1.2.7 已发布，asset `_1.2.7_x64-setup.exe` / label `影匣_1.2.7_x64-setup.exe` / 3,753,079 B / sha256 `f3036a0d…a99e811aa48a`；云端产物中文前缀被剥掉但下载链接正常） |
| 1.2.6 | **WE 导出增量同步 + hanime 直链 + 云端构建**：`we-export` 导出后改 `sync-collections` 纯 SQL 增量同步（不再全库扫描）；hanime 直链媒体识别、油猴脚本从 DOM 抓真实直链；新增 `.github/workflows/build.yml`（打 `v*` tag 自动发 Release）；12:05 装机 |
| 1.2.5 | 03:01 装机（本地包在 `src-tauri/target/release/bundle/nsis/`，无广播、未打 tag）；内容沿 1.2.4 主线，至 1.2.6 才补登记 |
| 1.2.4 | **壁纸导出状态可视化**：助手加 `/status`（进度/成功失败/最近结果），copy 改异步+进度；面板加「导出状态」卡（进度条/阶段/当前文件 + 成功/失败/跳过徽标）与「最近导出」列表，原始日志折叠为排查用 |
| 1.2.3 | **壁纸导出助手收进影匣托管 + 面板**：新增 `we_export.rs`（影匣拉起/守护 helper.mjs，15 秒探活自动重启）+「壁纸导出」面板（状态/启停/自检/配置/日志）；`install.mjs` 停用开机自启（改 removeAutostart），根治「端口 51789 反复失联」 |
| 1.2.0 | **首个公开发行版（推 GitHub）**：版本号 0.1.38 → 1.2.0；仓库 `RobyKmiya/HX-video-vault`（公开）已建，master + v1.2.0 tag 已推，GitHub Release 附 `VideoVault_1.2.0_x64-setup.exe` |
| 0.1.38 | **回收站交互打磨**：移入回收站去提示（磁盘不动、可恢复）；彻底删除改「一个按钮按两次」（弃独立弹框，覆盖批量栏/右键/详情抽屉三处）；滚动条加 color-scheme + ::-webkit-scrollbar 跟随主题，不再出系统默认白条 |
| 0.1.37 | **彻底删除改站内两步确认**：弃用 `window.confirm`（原生框默认「确定」，空格/回车点按钮时同一次按键会误确认，11-27 误删 12 条/4.91 GB），改为影匣自绘确认框——列条目+合计大小+必须勾选「已确认无法恢复」才可删，并加 purgingRef 防重入 |
| 0.1.35 | **修排序方向失效**（加载 effect 依赖漏 `sortRev`）+ 换排序回顶；桥加 `GET /meta`（服务端抓标题/作者/标签）、`POST /download` 改异步；脚本 0.1.1（超时 45s、自动填标签） |
| 0.1.34 | **hanime1 适配**：作品页解析画质列表（1080 优先）+ 标题/作者/标签；下载按站点补 Referer；桥加 `POST /download`（脚本只给作品页，解析/入队/下载都在影匣）；落盘名用作品标题，方便入库后按标题挂元数据 |
| 0.1.33 | **网页入库**：本地桥 `127.0.0.1:17890`（/ping /check /hook /stats）+ `tools/userscript/yingxia-import.user.js` 油猴脚本；schema v9 加出处字段与 `web_hooks` 表，扫描后按标题自动挂标签/备注/出处；排序加「导入顺序」；**图标换橙黑统一样式** |
| 0.1.32 | 导入计数修正：新视频取 `MAX(import_seq)+1`（只增不复用）、历史 0 值补号；详情加「全局位置」与「导入/位置差」 |
| 0.1.31 | 修整理路径归一化（`/` 混写 → 扫描重复登记）+ 收尾按实际落点重算位置计数；vaultctl 加 `organize` |
| 0.1.30 | **编号文件夹 1/2/3…（200 满开下一号，取消留空回填）** + 导入/位置计数（schema v8）+ 启动/扫描自动整理 + 每页独立排序 + 收藏分类 + 橙黑暗色主题与自定义主色 |
| 0.1.29 | **Windows 风格选择**：Ctrl+A 全选 / Shift 连选 / Ctrl 切换 / 空白拖拽框选（边缘自动滚动）/ 全选按钮 / Esc 清空 |
| 0.1.28 | **回收站彻底删除（连磁盘文件，不可恢复）** + 修「全库扫描复活回收站」；lib.rs/db.rs/App.tsx 三批拆分随本版发出 |
| 0.1.27 | 清幽灵行 201 条 / 源码自动备份 / 网格缩放 / **内容查重（v7 + blake3）**；**管理员验收通过** |

---

## 九、新窗口开场

> 「读 `D:\VideoVault\HANDOFF.md` 交接单，先跑 `board.mjs check --project yingxia` 核对，
> 然后从第五节开工清单挑一件干。管理员说：验收通过的那批已完成，剩下的等排期。」

管理员习惯：喜欢当天闭环、每轮可验；发版后**不自动拉起应用**，留他手动检查；
反馈常带截图；重要架构决策会自己拍板（如"库根只选 `F:\Hthings\Supervideo`"、"先不合并，等画匣 1.2.0"）。
工作语言中文，讲究"干活不报流水账，做完留一句人话"。

---

## 十、凭据与安全

交接文本、代码、日志、广播里**都不写 cookie / token / 密码**。
下载器的登录态设计是走 Windows 凭据管理器或 DPAPI 加密配置，**不入库明文、不落日志**。
（管理员曾贴过一份 hanime cookie 进对话，已提醒重登使其失效；任何新凭据一律按上述规则处理。）
